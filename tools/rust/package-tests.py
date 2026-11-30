"""Prepare the cross-built synthetic tests for later execution on Windows."""
import hashlib
import json
import os
from pathlib import Path
import zipfile

root = Path(__file__).resolve().parents[2]
output = Path(os.environ['CODEX_OUTPUT_DIR'])
target = Path(os.environ['CARGO_TARGET_DIR']).resolve()
tests = {}
for line in (output / 'windows-tests.jsonl').read_text().splitlines():
    item = json.loads(line)
    executable = item.get('executable')
    if item.get('reason') != 'compiler-artifact' or not item.get('profile', {}).get('test') or not executable:
        continue
    path = Path(executable).resolve()
    if not path.is_relative_to(target) or path.suffix != '.exe' or not path.is_file():
        raise SystemExit('Invalid Windows test artifact')
    if path.name in tests:
        raise SystemExit('Duplicate Windows test artifact')
    tests[path.name] = path
if not tests or not any(name.startswith('services-') for name in tests):
    raise SystemExit('Windows service test executable is missing')
manifest = {name: dict(size=path.stat().st_size, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
            for name, path in tests.items()}
archive = output / 'Savage-Wind-Companion-windows-checks.zip'
with zipfile.ZipFile(archive, 'x', compression=zipfile.ZIP_DEFLATED) as z:
    for name, path in sorted(tests.items()):
        z.write(path, 'tests/' + name)
    z.writestr('tests.json', json.dumps(manifest, indent=2) + '\n')
    z.write(root / 'tools/rust/Run-Checks-Windows.ps1', 'Run-Checks-Windows.ps1')
    z.write(root / 'tools/rust/Smoke-Windows.ps1', 'Smoke-Windows.ps1')
    z.writestr('README.txt',
               'Windows validation kit; these tests have been cross-built, not executed on Windows.\n'
               'Extract beside the preview package. Run Run-Checks-Windows.ps1 with -Executable\n'
               'pointing to the preview executable, through the approved project test launcher.\n'
               'The kit verifies test hashes, runs the synthetic tests and the native GUI smoke.\n'
               'Ignored real-game integration tests remain ignored. No game material is included.\n')
print(f'Prepared {len(tests)} cross-built Windows test executables; native execution is pending.')
print(f'Artifact: {archive}')
