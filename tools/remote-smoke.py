"""Exercise the real SSH transport with synthetic inputs and disposable host keys."""
import getpass
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from companion import remote
from companion.core import Cancelled, Runner, inventory, read_json


def main():
    if sys.platform != 'linux' or os.uname().machine != 'x86_64':
        raise SystemExit('This synthetic SSH integration check requires Linux x64.')
    if not os.environ.get('CODEX_TEST_RESULTS_DIR') or '.scratch' not in os.environ.get('TMPDIR', ''):
        raise SystemExit('Run through the approved project launcher.')
    sshd = shutil.which('sshd')
    if not sshd or not shutil.which('ssh-keygen'):
        raise SystemExit('OpenSSH server and key generation tools are required for this integration check.')
    root = Path(os.environ['CODEX_TEST_RESULTS_DIR']) / 'ssh-synthetic'
    root.mkdir(mode=0o700)
    for name in ('host', 'client'):
        subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', root / name], check=True)
    (root / 'authorized_keys').write_bytes((root / 'client.pub').read_bytes())
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    server_config = root / 'sshd_config'
    server_config.write_text('\n'.join([
        f'Port {port}', 'ListenAddress 127.0.0.1', f'HostKey "{root / "host"}"',
        f'PidFile "{root / "server.pid"}"', f'AuthorizedKeysFile "{root / "authorized_keys"}"',
        'StrictModes no', 'UsePAM no', 'PasswordAuthentication no',
        'KbdInteractiveAuthentication no', 'PermitRootLogin no',
        'AllowTcpForwarding no', 'X11Forwarding no', 'PermitTunnel no',
    ]) + '\n')
    known = root / 'known_hosts'
    host_key = ' '.join((root / 'host.pub').read_text().split()[:2])
    known.write_text(f'[127.0.0.1]:{port} {host_key}\n')
    client_config = root / 'ssh_config'
    client_config.write_text('\n'.join([
        'Host synthetic-deck', '    HostName 127.0.0.1', f'    User {getpass.getuser()}',
        f'    UserKnownHostsFile "{known}"', '    GlobalKnownHostsFile /dev/null',
        '    IdentitiesOnly yes', '    LogLevel ERROR',
    ]) + '\n')
    device = root / 'device'
    config = dict(target='linux-x64', remote_host='synthetic-deck', remote_root=str(device),
                  remote_port=port, remote_identity=str(root / 'client'), work=str(root / 'local-work'),
                  build=str(root / 'local-library'), channel='preview', release='v0.7.0-beta.1')
    archive = root / 'synthetic.AppImage'
    source = root / 'original-input'
    source.write_bytes(b'synthetic original game input')
    keys = root / 'private-keys-sentinel'
    keys.write_bytes(b'synthetic private key sentinel, never transferred')
    original_connection = remote.connection
    def connection(job):
        args, folder = original_connection(job)
        return args[:1] + ['-F', str(client_config)] + args[1:], folder
    def extract(job, runner, prepared):
        for name in ('exefs', 'romfs', 'aoc1', 'aoc2'):
            (prepared / name).mkdir(parents=True, exist_ok=True)
            (prepared / name / 'synthetic').write_bytes(source.read_bytes())
        return inventory(prepared)
    release = dict(tag_name='v0.7.0-beta.1', prerelease=True, draft=False, published_at='synthetic',
                   assets=[dict(name='Savage_Wind-0.7.0-beta.1-x86_64.AppImage')])
    server_log = (root / 'sshd.log').open('wb')
    server = subprocess.Popen([sshd, '-D', '-e', '-f', server_config], stdout=server_log,
                              stderr=subprocess.STDOUT, start_new_session=True)
    cancel = threading.Event()
    thread = None
    try:
        deadline = time.monotonic() + 10
        while True:
            if server.poll() is not None:
                raise RuntimeError('Disposable SSH server could not start; inspect its scratch log.')
            try:
                with socket.create_connection(('127.0.0.1', port), timeout=.2):
                    break
            except OSError:
                if time.monotonic() >= deadline:
                    raise RuntimeError('Disposable SSH server did not become ready')
                time.sleep(.05)
        with patch('companion.remote.connection', side_effect=connection):
            runner = Runner(root / 'probe-work', lambda e: None)
            result = remote.probe(config, runner)
            assert 'remote-probe' in result
            # A mismatched pinned key must reject the connection before remote execution.
            known.write_text('')
            try:
                remote.probe(config, runner)
                raise AssertionError('Untrusted SSH host was accepted')
            except ValueError:
                pass
            known.write_text(f'[127.0.0.1]:{port} {host_key}\n')
            archive.write_text('''#!/usr/bin/env python3
import os
from pathlib import Path
p=Path(os.environ['SAVAGEWIND_DATA_ROOT'])/'extracted'
(p/'swgame.so').write_bytes(b'synthetic Linux library')
(p/'swgame.so.id').write_bytes(b'synthetic compatibility ID')
print('progress 1.0 Synthetic preparation complete',flush=True)
''')
            # Keep the Windows-side pointer as a sentinel throughout remote operations.
            local = Path(config['build'])
            local.mkdir()
            pointer = local / 'current.json'
            pointer.write_text('{"current":"synthetic-local-default"}\n')
            before = pointer.read_bytes()
            with patch('companion.workflow.preflight'), patch('companion.remote.extract', side_effect=extract), \
                    patch('companion.remote.published_releases', return_value=[release]), \
                    patch('companion.remote.fetch_package', side_effect=lambda *a: (archive, 'synthetic-fixture')):
                report = remote.run(config, lambda e: None)
                current = read_json(device / 'library/current.json')
                assert current['current'] == report['version']
                assert pointer.read_bytes() == before
                for bundle in Path(config['work']).glob('remote-transfer-*.zip'):
                    with zipfile.ZipFile(bundle) as z:
                        assert not any('key' in name.lower() for name in z.namelist())
                assert source.read_bytes() == b'synthetic original game input'
                assert keys.read_bytes() == b'synthetic private key sentinel, never transferred'
                # Cancel a real SSH build while its stand-in preparer is running.
                archive.write_text('''#!/usr/bin/env python3
import os,time
from pathlib import Path
p=Path(os.environ['SAVAGEWIND_DATA_ROOT'])/'extracted'
(p/'preparer-started').write_text(str(os.getpid()))
while True: time.sleep(.1)
''')
                outcome = []
                def build():
                    try:
                        remote.run(config, lambda e: None, cancel)
                    except BaseException as error:
                        outcome.append(error)
                thread = threading.Thread(target=build, daemon=True)
                thread.start()
                deadline = time.monotonic() + 20
                while not list(device.glob('jobs/*/built/extracted/preparer-started')):
                    if not thread.is_alive() or time.monotonic() > deadline:
                        raise RuntimeError('Synthetic remote preparer did not start; inspect scratch logs')
                    time.sleep(.05)
                cancel.set()
                thread.join(timeout=30)
                assert not thread.is_alive(), 'SSH cancellation did not finish'
                assert len(outcome) == 1 and isinstance(outcome[0], Cancelled), outcome
                deadline = time.monotonic() + 10
                while any(process_exists(int(p.read_text())) for p in device.glob('jobs/*/built/extracted/preparer-started')):
                    if time.monotonic() > deadline:
                        raise AssertionError('Remote preparer survived cancellation')
                    time.sleep(.05)
                assert read_json(device / 'library/current.json') == current
                assert pointer.read_bytes() == before
        print('Real loopback SSH: pinned host verification, upload, native synthetic preparation, deployment, source preservation and cancellation passed.')
    finally:
        cancel.set()
        if thread:
            thread.join(timeout=25)
        for path in device.glob('jobs/*/built/extracted/preparer-started'):
            pid = int(path.read_text())
            if process_exists(pid):
                try:
                    os.killpg(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
        server.terminate()
        try:
            server.wait(timeout=10)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait()
        server_log.close()


def process_exists(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


if __name__ == '__main__':
    main()
