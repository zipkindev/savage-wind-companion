"""Content-verified stages and cancellable processes. No shell command interpolation."""
import hashlib
import json
import os
import re
import signal
import shutil
import stat
import subprocess
import threading
import time
import uuid
from contextlib import contextmanager
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
from pathlib import Path


class Cancelled(Exception):
    pass


def digest(path, cancel=None):
    h = hashlib.sha256()
    with Path(path).open('rb') as f:
        while block := f.read(8 * 1024 * 1024):
            if cancel and cancel.is_set():
                raise Cancelled()
            h.update(block)
    return h.hexdigest()


def fingerprint(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()


def runtime_environment():
    # Local build hooks must not override a signed release's compiler/generator,
    # data paths or compatibility checks without being part of its fingerprint.
    return {k: v for k, v in os.environ.items()
            if not k.upper().startswith('SAVAGEWIND_') and k.upper() != 'MNG_TITLE_KEYS'}


def atomic_json(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + '.part')
    with tmp.open('w', encoding='utf-8', newline='\n') as f:
        json.dump(value, f, indent=2, sort_keys=True)
        f.write('\n')
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def read_json(path, default=None):
    try:
        return json.loads(Path(path).read_text(encoding='utf-8-sig'))
    except (FileNotFoundError, ValueError):
        return default


def copy_tree(source, dest, runner, ignore=None):
    if os.name == 'nt' and os.environ.get('SWC_NATIVE_INVENTORY') == '1' and (ignore is None or isinstance(ignore, (tuple, list))):
        from .native_inventory import native_inventory
        native = native_inventory(source, runner.cancel, dest=dest, ignore=ignore)
        if native is not None:
            return dest
    windows_exclusions = tuple(ignore) if isinstance(ignore, (tuple, list)) else ()
    if os.name == 'nt' and (ignore is None or windows_exclusions and
                           set(windows_exclusions) <= {'.gamebuild', '*.log'}):
        source, dest = Path(source), Path(dest)
        if source.is_symlink() or source.is_junction():
            raise ValueError('Managed copy source cannot be a link')
        # Reserve a new destination. Robocopy must never merge into unknown files.
        dest.mkdir(parents=True)
        runner.event('step', step='copy', state='started', message='Copying verified deployment files')
        exclusions = ['/XD', *windows_exclusions, '/XF', *windows_exclusions] if windows_exclusions else []
        runner.process(['robocopy.exe', source, dest, '/E', '/COPY:DAT', '/DCOPY:DAT', '/XJ',
                        '/R:1', '/W:1', '/MT:16', '/NP', '/NFL', '/NDL', *exclusions],
                       'copy-tree-' + uuid.uuid4().hex[:12], success_codes=range(8))
        return dest
    if isinstance(ignore, (tuple, list)):
        ignore = shutil.ignore_patterns(*ignore)
    def copy_file(a, b):
        last = 0
        total = Path(a).stat().st_size
        done = 0
        with open(a, 'rb') as src, open(b, 'wb') as out:
            while block := src.read(8 * 1024 * 1024):
                runner.check()
                out.write(block)
                done += len(block)
                now = time.monotonic()
                if now - last > 1:
                    runner.event('progress', step='copy', fraction=done / max(total, 1), message=Path(a).name)
                    last = now
        # AppImages and bundled Unix tools must remain executable after deployment.
        shutil.copymode(a, b)
        return b
    return shutil.copytree(source, dest, copy_function=copy_file, ignore=ignore)


def inventory(root, cancel=None, required_files=None):
    root = Path(root)
    wanted = None if required_files is None else frozenset(required_files)
    if os.name == 'nt' and os.environ.get('SWC_NATIVE_INVENTORY') == '1':
        from .native_inventory import native_inventory
        native = native_inventory(root, cancel)
        if native is not None:
            return native if wanted is None else {k:v for k,v in native.items() if k in wanted}
    if not root.is_dir():
        raise ValueError(f'Missing output directory: {root}')
    if root.is_symlink() or root.is_junction():
        raise ValueError('Managed output root cannot be a link')
    result, directories, pending = {}, [root], {}
    stopped = threading.Event()
    class Token:
        def is_set(self):
            return stopped.is_set() or bool(cancel and cancel.is_set())
    token = Token()
    def collect():
        if token.is_set(): raise Cancelled()
        finished, _ = wait(pending, return_when=FIRST_COMPLETED)
        for future in finished:
            relative, size = pending.pop(future)
            result[relative] = [size, future.result()]
    # Bound both active reads and queued files. Small-file SMB latency must not
    # serialize full verification, nor should a large tree queue unbounded work.
    with ThreadPoolExecutor(max_workers=8, thread_name_prefix='verify') as pool:
        try:
            while directories:
                directory = directories.pop()
                with os.scandir(directory) as entries:
                    for entry in entries:
                        if token.is_set(): raise Cancelled()
                        # Windows enumeration caches this metadata. Reject all
                        # reparse points before traversing or scheduling a read.
                        info = entry.stat(follow_symlinks=False)
                        if stat.S_ISLNK(info.st_mode) or getattr(info, 'st_file_attributes', 0) & 0x400:
                            raise ValueError('Links are not allowed in managed output')
                        path = Path(entry.path)
                        if stat.S_ISDIR(info.st_mode):
                            directories.append(path)
                        elif stat.S_ISREG(info.st_mode):
                            relative = path.relative_to(root).as_posix()
                            if wanted is None or relative in wanted:
                                pending[pool.submit(digest, path, token)] = (relative, info.st_size)
                                if len(pending) >= 16: collect()
                        else:
                            raise ValueError('Managed output contains a special file')
            while pending: collect()
            if token.is_set(): raise Cancelled()
        finally:
            stopped.set()
            for future in pending: future.cancel()
    return dict(sorted(result.items()))


@contextmanager
def lock(path):
    """OS-held lock: crashes release it automatically; stale PID files do not block resume."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('a+b') as file:
        if os.name == 'nt':
            import msvcrt
            file.seek(0)
            try: msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
            except OSError: raise ValueError('Another operation is using this installation. Retry when it finishes.') from None
        else:
            import fcntl
            try: fcntl.flock(file.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError: raise ValueError('Another operation is using this installation. Retry when it finishes.') from None
        file.seek(0); file.truncate(); file.write(str(os.getpid()).encode()); file.flush()
        yield


class Runner:
    def __init__(self, work, emit=None, cancel=None):
        self.work = Path(work)
        self.work.mkdir(parents=True, exist_ok=True)
        self.emit = emit or (lambda e: print(json.dumps(e), flush=True))
        self.cancel = cancel or threading.Event()
        self.state_path = self.work / 'stages.json'
        self.state = read_json(self.state_path, {})

    def check(self):
        if self.cancel.is_set():
            raise Cancelled()

    def event(self, kind, **data):
        self.emit(dict(event=kind, **data))

    def stage(self, name, key, output, action):
        self.check()
        key = fingerprint(key)
        before = time.monotonic()
        record = self.state.get(name, {})
        if record.get('key') == key and Path(output).is_dir():
            self.event('step', step=name, state='checking')
            if inventory(output, self.cancel) == record.get('outputs'):
                self.event('step', step=name, state='skipped', seconds=time.monotonic() - before)
                return record
        self.state.pop(name, None)
        atomic_json(self.state_path, self.state)
        self.event('step', step=name, state='started')
        action()
        self.check()
        record = dict(key=key, outputs=inventory(output, self.cancel), seconds=time.monotonic() - before)
        if not record['outputs']:
            raise ValueError(f'{name} produced no output')
        self.state[name] = record
        atomic_json(self.state_path, self.state)
        self.event('step', step=name, state='done', seconds=record['seconds'])
        return record

    def process(self, args, name, env=None, cwd=None, progress_total=None, success_codes=(0,), stdin_path=None):
        self.check()
        logs = self.work / 'logs'
        logs.mkdir(exist_ok=True)
        log = logs / f'{name}.log'
        if log.exists():
            log.rename(log.with_name(f'{name}-{time.time_ns()}.log'))
        options = dict(creationflags=subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW) if os.name == 'nt' else dict(start_new_session=True)
        with open(stdin_path, 'rb') if stdin_path else open(os.devnull, 'rb') as input_file:
            p = subprocess.Popen([str(a) for a in args], stdin=input_file, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                 env=env, cwd=cwd, **options)
        def watch():
            while p.poll() is None:
                if self.cancel.wait(0.15):
                    if p.poll() is None:
                        if os.name == 'nt':
                            subprocess.run(['taskkill', '/PID', str(p.pid), '/T', '/F'],
                                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                        else:
                            try:
                                os.killpg(p.pid, signal.SIGKILL)
                            except ProcessLookupError:
                                pass
                    return
        watcher = threading.Thread(target=watch, daemon=True)
        watcher.start()
        saved = 0
        last_progress = 0
        with log.open('w', encoding='utf-8') as out:
            for raw in iter(p.stdout.readline, b''):
                # External tools can echo malformed key values: redact long hexadecimal strings.
                line = raw.decode('utf-8', errors='replace').rstrip()
                if name.startswith('extract-'):
                    line = re.sub(r'[0-9A-Fa-f]{32,}', '<hex removed>', line)
                out.write(line + '\n')
                out.flush()
                if name == 'remote-prepare':
                    try:
                        event = json.loads(line)
                    except ValueError:
                        event = None
                    if isinstance(event, dict) and event.get('event') in ('step', 'progress'):
                        self.emit(event)
                match = re.match(r'progress ([0-9.]+) (.*)', line)
                if match:
                    self.event('progress', step=name, fraction=float(match[1]), message=match[2])
                if progress_total and line.startswith('Saving '):
                    saved += 1
                    now = time.monotonic()
                    if now - last_progress > 0.5 or saved == progress_total:
                        self.event('progress', step=name, fraction=min(saved / progress_total, 1),
                                   message=f'Extracting RomFS: {saved:,} / {progress_total:,} files')
                        last_progress = now
        code = p.wait()
        watcher.join(timeout=1)
        self.check()
        if code not in success_codes:
            if name == 'prepare' and 'manifest_create Unexpected' in log.read_text(encoding='utf-8'):
                raise ValueError(f'The bundled Zig compiler could not create its cache manifest on this scratch filesystem. '
                                 f'Select the reviewed llvm-mingw Clang 23 override and resume. See {log}')
            if name == 'prepare' and env and env.get('SWC_CC_LOG_DIR'):
                links = list(Path(env['SWC_CC_LOG_DIR']).glob('link-*.log'))
                if links:
                    detail = max(links, key=lambda p: p.stat().st_mtime)
                    raise ValueError(f'{name} failed (exit {code}). Full linker diagnostics: {detail}; runtime log: {log}')
            raise ValueError(f'{name} failed (exit {code}). See {log}')
        return log.read_text(encoding='utf-8')
