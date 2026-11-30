"""Private SSH entry point. Stdlib bootstrap; no keys or dependency installation."""
import hashlib
import json
import os
import platform
import re
import shutil
import signal
import stat
import sys
import threading
import zipfile
from pathlib import Path, PurePosixPath


def managed_root(path):
    root = Path(path)
    if not root.is_absolute() or '..' in root.parts or len(root.parts) < 4:
        raise ValueError('Remote storage must be a dedicated absolute subfolder')
    for parent in (root, *root.parents):
        if parent.is_symlink():
            raise ValueError('Remote storage cannot traverse links')
    marker = root / '.companion-remote-v1'
    if root.exists() and not marker.is_file() and any(root.iterdir()):
        raise ValueError('Existing unrecognized remote folder was preserved; choose an empty dedicated folder')
    root.mkdir(parents=True, exist_ok=True)
    if not marker.exists():
        with marker.open('x') as out:
            out.write('Savage Wind Companion remote storage v1\n')
    if marker.is_symlink() or marker.read_text() != 'Savage Wind Companion remote storage v1\n':
        raise ValueError('Remote storage marker is invalid')
    return root


def extract_bundle(archive, destination):
    with zipfile.ZipFile(archive) as z:
        seen, size = set(), 0
        for member in z.infolist():
            path = PurePosixPath(member.filename)
            if (not path.parts or path.is_absolute() or '..' in path.parts or
                    '\\' in member.filename or stat.S_ISLNK(member.external_attr >> 16) or
                    member.filename in seen):
                raise ValueError('Unsafe remote transfer archive')
            seen.add(member.filename)
            size += member.file_size
            if size > 60 * 1024 ** 3 or len(seen) > 100_000:
                raise ValueError('Remote transfer archive exceeds limits')
        z.extractall(destination)


def main():
    os.umask(0o077)
    mode, folder, token, expected = sys.argv[1:5]
    if not re.fullmatch(r'[a-f0-9]{32}|probe', token):
        raise ValueError('Invalid remote job token')
    if platform.system() != 'Linux' or sys.version_info < (3, 12):
        raise ValueError('Remote preparation needs Linux and Python 3.12 or newer')
    root = managed_root(folder)
    if mode == 'probe':
        machine = {'amd64': 'x86_64', 'arm64': 'aarch64'}.get(platform.machine().lower(), platform.machine().lower())
        if machine != {'linux-x64': 'x86_64', 'linux-arm64': 'aarch64'}.get(expected):
            raise ValueError('The SSH device architecture does not match the selected Linux target')
        if shutil.disk_usage(root).free < 75 * 1024 ** 3:
            raise ValueError('Remote preparation requires 75 GiB free')
        print(json.dumps(dict(event='remote-probe', system='Linux', machine=platform.machine(),
                              python=list(sys.version_info[:3]))), flush=True)
        return
    jobs = root / 'jobs'
    if jobs.is_symlink():
        raise ValueError('Remote jobs folder cannot be a link')
    jobs.mkdir(exist_ok=True)
    jobdir = jobs / token
    if mode == 'cancel':
        if jobdir.is_dir() and not jobdir.is_symlink():
            if (jobdir / 'cancel').is_symlink():
                raise ValueError('Remote cancellation marker cannot be a link')
            (jobdir / 'cancel').touch()
        return
    if mode != 'build' or not re.fullmatch('[a-f0-9]{64}', expected):
        raise ValueError('Invalid remote operation')
    jobdir.mkdir()  # Never merge into a previous or unknown staging directory.
    cancelled = threading.Event()
    def stop(*_):
        cancelled.set()
    signal.signal(signal.SIGHUP, stop)
    signal.signal(signal.SIGTERM, stop)
    def watch():
        while not cancelled.wait(.15):
            if (jobdir / 'cancel').exists():
                cancelled.set()
    threading.Thread(target=watch, daemon=True).start()
    archive = jobdir / 'transfer.zip'
    sha, size = hashlib.sha256(), 0
    with archive.open('xb') as out:
        while block := sys.stdin.buffer.read(1024 * 1024):
            if cancelled.is_set():
                raise ValueError('Remote build cancelled')
            size += len(block)
            if size > 60 * 1024 ** 3:
                raise ValueError('Remote transfer exceeds limit')
            sha.update(block)
            out.write(block)
    if sha.hexdigest() != expected:
        raise ValueError('Remote transfer checksum mismatch')
    extract_bundle(archive, jobdir)
    sys.path.insert(0, str(jobdir))
    from companion.core import Runner, atomic_json, digest, inventory, lock, read_json, runtime_environment
    from companion.deployment import activate, deploy_parts, install_launcher, seed_shader_cache
    from companion.targets import require_native
    job = read_json(jobdir / 'job.json')
    target = require_native(job['target'])
    if target.system != 'Linux':
        raise ValueError('Remote build target must be Linux')
    runner = Runner(jobdir / 'work', cancel=cancelled)
    executable = jobdir / 'runtime' / target.executable
    if digest(executable) != job['archive_sha256'] or inventory(jobdir / 'extracted', cancelled) != job['files']:
        raise ValueError('Remote inputs failed verification')
    executable.chmod(0o755)
    # Move the verified files rather than duplicating the full input tree again.
    built = jobdir / 'built'
    built.mkdir()
    (jobdir / 'extracted').rename(built / 'extracted')
    (built / 'tmp').mkdir()
    library = root / 'library'
    for path in (library, library / 'versions', library / 'userdata'):
        if path.is_symlink():
            raise ValueError('Remote deployment folders cannot be links')
    with lock(root / '.remote-build.lock'):
        env = dict(runtime_environment(), SAVAGEWIND_DATA_ROOT=str(built),
                   SAVAGEWIND_NO_UPDATE_CHECK='1', SAVAGEWIND_SETTINGS=str(built / 'savagewind.ini'),
                   SAVAGEWIND_SAVE_DIR=str(built / 'saves'), APPIMAGE_EXTRACT_AND_RUN='1',
                   TMPDIR=str(built / 'tmp'))
        runner.process([executable, '--prepare', '--game', built / 'extracted'], 'prepare', env, jobdir)
        for name in (target.library, target.library + '.id'):
            if not (built / 'extracted' / name).is_file():
                raise ValueError('Remote setup did not produce its complete game library')
        version = deploy_parts(jobdir / 'runtime', built / 'extracted', library, job['build_id'], runner,
                               make_current=False)
        atomic_json(library / 'versions' / version / 'companion-build.json',
                    dict(version=version, release=job['release'], channel=job['channel'], target=job['target']))
        seed_shader_cache(built / 'cache', library, version, job['release'], runner)
        if not (library / 'Play Savage Wind.sh').exists():
            install_launcher(library, job['target'])
        runner.check()
        with lock(library / '.deployment.lock'):
            activate(library, version)
        print(json.dumps(dict(event='remote-deployed', version=version, target=job['target'])), flush=True)


if __name__ == '__main__':
    main()
