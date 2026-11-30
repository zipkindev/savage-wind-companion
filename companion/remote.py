"""SSH orchestration for a native Linux build; keys never leave the source host."""
import os
import re
import shlex
import subprocess
import threading
import uuid
import zipfile
from pathlib import Path, PurePosixPath

from .core import Runner, atomic_json, digest, fingerprint, inventory, lock
from .extraction import extract
from .releases import choose, fetch_package, published_releases
from .targets import get_target


def connection(config):
    host = config.get('remote_host', '')
    if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.@-]*', host):
        raise ValueError('Enter an SSH host alias (optionally user@host), without shell options')
    root = PurePosixPath(config.get('remote_root', ''))
    if not root.is_absolute() or '..' in root.parts or len(root.parts) < 4:
        raise ValueError('Remote folder must be an absolute, dedicated subfolder on the device')
    try:
        port = int(config.get('remote_port') or 22)
    except (ValueError, TypeError):
        raise ValueError('SSH port must be between 1 and 65535') from None
    if not 1 <= port <= 65535:
        raise ValueError('SSH port must be between 1 and 65535')
    args = ['ssh', '-T', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=yes',
            '-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=15',
            '-o', 'ServerAliveCountMax=3', '-p', str(port)]
    if config.get('remote_identity'):
        identity = Path(config['remote_identity'])
        if not identity.is_file():
            raise ValueError('The selected SSH identity file is unavailable')
        args += ['-i', str(identity)]
    return args + [host], str(root)


def remote_command(config, mode, token, archive_sha=''):
    args, root = connection(config)
    agent = Path(__file__).with_name('remote_agent.py').read_text(encoding='utf-8')
    # OpenSSH executes a remote shell command even when local shell=False.
    # Quote every remote argument; never interpolate paths into Python or shell code.
    return args + [shlex.join(['python3', '-c', agent, mode, root, token, archive_sha])]


def probe(config, runner):
    return runner.process(remote_command(config, 'probe', 'probe', config.get('target') or 'linux-x64'), 'remote-probe')


def run(config, emit=None, cancel=None):
    from .workflow import reviewed_release, preflight
    target_name = config.get('target', 'linux-x64')
    target = get_target(target_name)
    if target.system != 'Linux':
        raise ValueError('Remote preparation currently supports Linux x64 and Linux ARM64 only')
    # Validate local extraction inputs using the local adapter; remote compilation
    # uses only the target's signed, bundled compiler, never a Windows override.
    local = dict(config, target=None, compiler='')
    preflight(local)
    connection(config)
    runner = Runner(config['work'], emit, cancel)
    with lock(runner.work / '.workflow.lock'):
        probe(config, runner)
        releases = published_releases()
        if config.get('release'):
            releases = [r for r in releases if r['tag_name'] == config['release']]
        release = choose(releases, config.get('channel', 'preview'), target_name, allow_nightly=config.get('release') == 'nightly')
        if not reviewed_release(release['tag_name'], target_name, release):
            raise ValueError('The selected release needs a reviewed build contract')
        archive, authentication = fetch_package(release, target_name, runner.work / 'downloads', runner)
        prepared = runner.work / 'remote-inputs/extracted'
        files = extract(local, runner, prepared)
        # Only verified extraction outputs, no source containers, keys or local settings.
        files = {name: row for name, row in files.items()
                 if name.split('/')[0] in ('exefs', 'romfs', 'aoc1', 'aoc2')}
        if not files:
            raise ValueError('No verified extracted inputs are available for transfer')
        job = dict(target=target_name, release=release['tag_name'], channel=config.get('channel', 'preview'),
                   archive_sha256=digest(archive), files=files, authentication=authentication)
        from .releases import release_version
        job['build_id'] = release_version(release, target_name) + '-' + fingerprint(job)[:12]
        token = uuid.uuid4().hex
        bundle = runner.work / ('remote-transfer-' + token + '.zip')
        runner.event('step', step='remote-package', state='started')
        with zipfile.ZipFile(bundle, 'x', compression=zipfile.ZIP_STORED, allowZip64=True) as z:
            import json
            z.writestr('job.json', json.dumps(job))
            z.write(archive, 'runtime/savagewind.AppImage')
            for name in ('__init__.py', 'core.py', 'deployment.py', 'targets.py'):
                z.write(Path(__file__).with_name(name), 'companion/' + name)
            source = Path(__file__).resolve().parent.parent
            for name in ('tools/Launch-Game.py', 'tools/Play.sh', 'LICENSE', 'THIRD_PARTY_NOTICES.md'):
                z.write(source / name, name)
            for name in files:
                runner.check()
                z.write(prepared / name, 'extracted/' + name)
        runner.event('step', step='remote-package', state='done')
        finished = threading.Event()
        cancellation_lock = threading.Lock()
        cancellation_requested = False
        def request_cancellation():
            nonlocal cancellation_requested
            with cancellation_lock:
                if cancellation_requested:
                    return
                cancellation_requested = True
                # This independent request must also run from the completion
                # path: the local process can finish before the watcher wakes.
                options = dict(creationflags=subprocess.CREATE_NO_WINDOW) if os.name == 'nt' else {}
                try:
                    subprocess.run(remote_command(config, 'cancel', token), stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20, **options)
                except (OSError, subprocess.TimeoutExpired):
                    pass
        def cancel_remote():
            while not finished.wait(.15):
                if runner.cancel.is_set():
                    request_cancellation()
                    return
        watcher = threading.Thread(target=cancel_remote, daemon=True)
        watcher.start()
        try:
            runner.event('step', step='remote-prepare', state='started')
            output = runner.process(remote_command(config, 'build', token, digest(bundle)),
                                    'remote-prepare', stdin_path=bundle)
        finally:
            finished.set()
            if runner.cancel.is_set():
                request_cancellation()
            watcher.join(timeout=21)
        import json
        deployed = []
        for line in output.splitlines():
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if isinstance(event, dict) and event.get('event') == 'remote-deployed' and event.get('target') == target_name:
                deployed.append(event)
        if len(deployed) != 1 or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9.+-]*', deployed[0].get('version', '')):
            raise ValueError('Remote worker did not confirm a verified deployment')
        report = dict(version=deployed[0]['version'], target=target_name, release=release['tag_name'],
                      deployment='remote', gameplay_observed=False)
        atomic_json(runner.work / 'remote-build.json', report)
        runner.event('step', step='remote-prepare', state='done')
        # A remote version must never be selected as a local Windows build.
        runner.event('remote-complete', **report)
        return report
