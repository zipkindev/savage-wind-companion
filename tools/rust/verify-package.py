"""Check the actual portable artifact against its manifest and current worker sources."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import struct
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument('package', type=Path)
args = parser.parse_args()
source = Path(__file__).resolve().parents[2]
with zipfile.ZipFile(args.package) as z:
    names = z.namelist()
    if len(names) != len(set(name.casefold() for name in names)):
        raise SystemExit('Duplicate package paths')
    for name in names:
        path = PurePosixPath(name)
        if path.is_absolute() or '..' in path.parts or '\\' in name:
            raise SystemExit('Unsafe package path')
    manifest = json.loads(z.read('launcher-package.json'))
    version = re.search(r'^version\s*=\s*"([^"]+)"', (source / 'launcher/Cargo.toml').read_text(), re.M).group(1)
    if manifest.get('schema') != 1 or manifest.get('version') != version or manifest.get('target') != 'windows-x64':
        raise SystemExit('Unexpected preview identity')
    if set(manifest['files']) != set(names) - {'launcher-package.json'}:
        raise SystemExit('Package inventory does not cover its complete contents')
    for name, expected in manifest['files'].items():
        data = z.read(name)
        if [len(data), hashlib.sha256(data).hexdigest()] != expected:
            raise SystemExit('Package content failed verification')
    executable = z.read('Savage Wind Companion.exe')
    if executable[:2] != b'MZ':
        raise SystemExit('Preview is not a Windows executable')
    pe = struct.unpack_from('<I', executable, 0x3c)[0]
    if executable[pe:pe + 4] != b'PE\0\0' or struct.unpack_from('<H', executable, pe + 4)[0] != 0x8664:
        raise SystemExit('Preview executable does not target Windows x64')
    embedded = source / 'launcher/src/worker_sources.rs'
    count = 0
    for relative in re.findall(r'include_bytes!\("([^"]+)"\)', embedded.read_text()):
        if (embedded.parent / relative).read_bytes() not in executable:
            raise SystemExit('Preview embeds stale or incomplete worker sources')
        count += 1
    if b'hactool.exe' not in executable:
        raise SystemExit('Preview is missing its embedded extraction bundle')
    if json.loads(z.read('dependency-licenses/review-required.json')):
        raise SystemExit('Dependency notices require review')
    if b'# Game targets and Steam Deck preparation' not in z.read('README.txt'):
        raise SystemExit('Preview is missing the target setup guide')
    for value in (str(Path.home()), os.environ.get('CARGO_HOME', '')):
        if value and value.encode() in executable:
            raise SystemExit('Preview contains an unremapped development path')
print(f'Preview {version}: complete manifest, Windows x64 PE, {count} current embedded sources, extraction bundle and dependency notices verified.')
print('Native Windows execution remains a separate validation step.')
