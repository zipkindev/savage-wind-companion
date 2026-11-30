"""Verify and stage WSL-hosted TrueNAS trees without repeated UNC metadata round trips.

This optional adapter changes transport only. It uses the same inventory routine,
under the verified Linux project launcher, and never copies data to local storage.
"""
import os
import re
import subprocess
import uuid
from pathlib import Path, PurePosixPath


def wsl_path(value):
    match = re.match(r'^\\\\(?:wsl\.localhost|wsl\$)\\([^\\]+)(\\.*)$', str(value), re.I)
    if not match:
        return None
    path = PurePosixPath(match[2].replace('\\', '/'))
    if '..' in path.parts:
        raise ValueError('Unsafe WSL path')
    return match[1], str(path)


def native_inventory(root, cancel=None, dest=None, ignore=()):
    source = wsl_path(root)
    worker = wsl_path(Path(__file__).resolve().parent.parent / 'tools/native-inventory.py')
    if not source or not worker or source[0].casefold() != worker[0].casefold():
        return None
    if '/.scratch/savage-wind-companion/' not in source[1]:
        return None
    target = wsl_path(dest) if dest is not None else None
    if dest is not None and (not target or target[0].casefold() != source[0].casefold()
                             or '/.scratch/savage-wind-companion/' not in target[1]):
        return None
    distro, linux_root = source
    flag = Path(root).parent / ('.swc-cancel-' + uuid.uuid4().hex)
    linux_flag = wsl_path(flag)[1]
    repo = str(PurePosixPath(worker[1]).parent.parent)
    # Fixed shell program, with all variable paths passed as positional arguments.
    command = ['wsl.exe', '-d', distro, '--cd', repo, '--exec', 'bash', '-c',
               'exec "$HOME/.local/bin/codex-project-run" python3 "$@"',
               'swc-native-inventory', worker[1], '--root', linux_root, '--cancel', linux_flag]
    if target:
        command += ['--dest', target[1]]
        for pattern in ignore or ():
            command += ['--ignore', pattern]
    p = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         creationflags=subprocess.CREATE_NO_WINDOW)
    try:
        while p.poll() is None:
            if cancel and cancel.wait(0.1):
                flag.write_text('cancel', encoding='ascii')
                try:
                    p.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    p.kill()
                from .core import Cancelled
                raise Cancelled()
            if not cancel:
                import time
                time.sleep(0.1)
        text = p.communicate()[0].decode('utf-8', errors='replace')
        if p.returncode:
            raise ValueError('Native TrueNAS verification failed through the project launcher:\n' + text[-2000:])
        found = re.findall(r'^SWC_RESULT (.+)$', text, re.M)
        if len(found) != 1:
            raise ValueError('Native verification returned no manifest:\n' + text[-2000:])
        result = found[0].strip()
        # Results must come back from the same project scratch, never an arbitrary path.
        prefix = linux_root.split('/.scratch/savage-wind-companion/', 1)[0] + '/.scratch/savage-wind-companion/'
        if not result.startswith(prefix) or '..' in PurePosixPath(result).parts:
            raise ValueError('Native verification returned an unsafe result path')
        windows_result = Path('\\\\wsl.localhost\\' + distro + result.replace('/', '\\'))
        from .core import read_json
        outputs = read_json(windows_result)
        if not isinstance(outputs, dict):
            raise ValueError('Native verification returned an invalid manifest')
        return outputs
    finally:
        flag.unlink(missing_ok=True)


def enabled():
    return os.name == 'nt' and os.environ.get('SWC_NATIVE_INVENTORY') == '1'
