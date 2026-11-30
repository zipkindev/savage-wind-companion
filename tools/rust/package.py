"""Package a portable executable and dependency notices in the active artifact folder."""
import argparse
import json
import os
from pathlib import Path
import shutil
import re
import urllib.request
import hashlib
import subprocess
import zipfile

p = argparse.ArgumentParser()
p.add_argument('--executable', type=Path, required=True)
args = p.parse_args()
output = Path(os.environ['CODEX_OUTPUT_DIR'])
stage = Path(os.environ['CODEX_BUILD_DIR']) / 'preview-package'
if stage.exists():
    raise SystemExit('Package stage already exists; choose a fresh scratch run.')
stage.mkdir()
shutil.copyfile(args.executable, stage / 'Savage Wind Companion.exe')
source = Path(__file__).resolve().parents[2]
for name in ('LICENSE', 'THIRD_PARTY_NOTICES.md'):
    shutil.copyfile(source / name, stage / name)
(stage / 'portable.flag').touch()
(stage / 'README.txt').write_text(
    'Savage Wind Companion - portable release\n\n'
    'Open Savage Wind Companion.exe. No developer tools or Python are needed.\n'
    'Settings stay in companion-data beside the executable.\n\n'
    'Game files and keys are selected separately. Build tools download when needed.\n'
    'Manage builds, check updates, back up or import save files, and manage storage.\n'
    'Configure & Play opens Savage Wind Configuration; Play starts the game directly.\n'
    'Configuration opens after the first successful build unless changed in Settings.\n'
    'First setup needs an internet connection for verified managed dependencies.\n'
    'Choose Install Companion in Settings to copy the complete application.\n'
    'Local desktop preparation targets Windows x64. Steam Deck preparation can run over SSH.\n'
    'Remote preparation needs a paired SSH connection and Python 3.12+ on the device.\n'
    'Packages for Windows, Linux x64/ARM64 and Apple Silicon macOS can be downloaded.\n'
    'macOS packages have SHA-256 verification only; managed macOS preparation is unavailable.\n'
    'Illustrated guide: https://github.com/zipkindev/savage-wind-companion/blob/main/USAGE.md\n'
    'Screenshots and animated walkthroughs are available in that online guide.\n'
    'Usage, privacy and target setup details follow below.\n'
    'See the release notes for validation results and target-device testing limits.\n', encoding='utf-8')
with (stage / 'README.txt').open('a', encoding='utf-8') as text:
    for name in ('USAGE.md', 'PRIVACY.md', 'docs/targets.md', 'RELEASE_NOTES.md'):
        text.write('\n\n' + (source / name).read_text(encoding='utf-8'))
with (stage / 'THIRD_PARTY_NOTICES.md').open('a', encoding='utf-8') as text:
    text.write('\n\n' + (source / 'CREDITS.md').read_text(encoding='utf-8'))
metadata = json.loads(subprocess.check_output(
    [os.environ['RUSTUP_BIN'], 'run', '1.95.0', 'cargo', 'metadata', '--offline',
     '--locked', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-gnu'], cwd=source))
notices = stage / 'dependency-licenses'
notices.mkdir()
font_notices = notices / 'source-sans-3'
font_notices.mkdir()
for name in ('LICENSE.md', 'README.md'):
    shutil.copyfile(source / 'launcher/assets/fonts' / name, font_notices / name)
rows = []
# Only include the selected target's resolved dependency closure.
nodes = {node['id']: node for node in metadata['resolve']['nodes']}
active = set()
pending = list(metadata['workspace_members'])
while pending:
    item = pending.pop()
    if item in active:
        continue
    active.add(item)
    pending.extend(dep['pkg'] for dep in nodes.get(item, {}).get('deps', []))
source_licenses = {}
def upstream_licenses(package, root):
    repository = package.get('repository') or ''
    match = re.match(r'https://github.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)(?:/|$)', repository)
    vcs = root / '.cargo_vcs_info.json'
    if not match or not vcs.is_file():
        return []
    revision = json.loads(vcs.read_text())['git']['sha1']
    if not re.fullmatch('[0-9a-f]{40}', revision):
        raise SystemExit('Invalid dependency source revision.')
    repo = match[1].removesuffix(".git")
    key = (repo, revision)
    if key not in source_licenses:
        def fetch(url):
            request = urllib.request.Request(url, headers={'User-Agent':'SavageWindCompanion-license-packaging'})
            with urllib.request.urlopen(request, timeout=30) as response:
                data = response.read(2 * 1024 * 1024 + 1)
            if len(data) > 2 * 1024 * 1024:
                raise SystemExit('Dependency notice exceeded size limit.')
            return data
        tree = json.loads(fetch(f'https://api.github.com/repos/{repo}/git/trees/{revision}'))
        found = []
        for entry in tree.get('tree', []):
            name = entry['path']
            if entry['type'] != 'blob' or '/' in name or not name.upper().startswith(('LICENSE','LICENCE','COPYING','NOTICE','COPYRIGHT','UNLICENSE')):
                continue
            url = f'https://raw.githubusercontent.com/{repo}/{revision}/{name}'
            found.append((name, fetch(url), url))
        source_licenses[key] = found
    return source_licenses[key]
for package in sorted(metadata['packages'], key=lambda x: (x['name'], x['version'])):
    if package.get('source') is None or package['id'] not in active:
        continue
    root = Path(package['manifest_path']).parent
    destination = notices / (package['name'] + '-' + package['version'])
    candidates = []
    for item in root.iterdir():
        if item.is_file() and item.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'COPYRIGHT', 'UNLICENSE')):
            candidates.append(item)
        elif item.is_dir() and item.name.lower() in ('license', 'licenses'):
            candidates.extend(f for f in item.rglob('*') if f.is_file())
    candidates.extend(f for f in root.rglob('*') if f.is_file() and (f.name.upper() in ('OFL.TXT','UFL.TXT','LICENSE.TXT','LICENCE.TXT') or ('fonts' in f.parts and f.suffix.lower() == '.txt')))
    if package.get('license_file'):
        specified = root / package['license_file']
        if specified.is_file() and specified.resolve().is_relative_to(root.resolve()):
            candidates.append(specified)
    files = []
    for item in sorted(set(candidates)):
        if item.is_symlink() or not item.resolve().is_relative_to(root.resolve()):
            raise SystemExit('Unsafe dependency license path.')
        relative = item.relative_to(root)
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(item, target)
        files.append(relative.as_posix())
    provenance = []
    if not files and package['name'] == 'winapi-x86_64-pc-windows-gnu':
        # The generated import-library package omits notices; its source project
        # is the same repository and license as the accompanying winapi crate.
        donor = next(p for p in metadata['packages'] if p['name'] == 'winapi' and p.get('repository') == package.get('repository'))
        donor_root = Path(donor['manifest_path']).parent
        destination.mkdir(parents=True, exist_ok=True)
        for item in donor_root.glob('LICENSE*'):
            if item.is_file():
                shutil.copyfile(item, destination / item.name)
                files.append(item.name)
                provenance.append(dict(crate=donor['name'], version=donor['version'], file=item.name, sha256=hashlib.sha256(item.read_bytes()).hexdigest()))
    if not files and package.get('license') == 'CC0-1.0':
        url = 'https://raw.githubusercontent.com/spdx/license-list-data/v3.27.0/text/CC0-1.0.txt'
        with urllib.request.urlopen(url, timeout=30) as response:
            data = response.read(128 * 1024)
        destination.mkdir(parents=True, exist_ok=True)
        (destination / 'CC0-1.0.txt').write_bytes(data)
        files.append('CC0-1.0.txt')
        provenance.append(dict(url=url, sha256=hashlib.sha256(data).hexdigest()))
    if not files:
        for name, data, url in upstream_licenses(package, root):
            destination.mkdir(parents=True, exist_ok=True)
            (destination / name).write_bytes(data)
            files.append(name)
            provenance.append(dict(url=url, sha256=hashlib.sha256(data).hexdigest()))
    rows.append(dict(name=package['name'], version=package['version'], license=package.get('license'), files=files, provenance=provenance))
(notices / 'inventory.json').write_text(json.dumps(rows, indent=2) + '\n', encoding='utf-8')
# Record omissions honestly; a redistribution review is required for incomplete notices.
missing = [row['name'] + '-' + row['version'] for row in rows if not row['files']]
(notices / 'review-required.json').write_text(json.dumps(missing, indent=2) + '\n', encoding='utf-8')
if missing:
    raise SystemExit('Missing dependency notices; inspect review-required.json before packaging.')
version=re.search(r'^version\s*=\s*"([^"]+)"', (source/'launcher/Cargo.toml').read_text(),re.M).group(1)
files={item.relative_to(stage).as_posix():[item.stat().st_size,hashlib.sha256(item.read_bytes()).hexdigest()] for item in stage.rglob('*') if item.is_file()}
(stage/'launcher-package.json').write_text(json.dumps(dict(schema=1,version=version,target='windows-x64',files=files),indent=2)+'\n')
archive = output / 'Savage-Wind-Companion-windows-x64.zip'
with zipfile.ZipFile(archive, 'x', compression=zipfile.ZIP_DEFLATED) as bundle:
    for item in sorted(stage.rglob('*')):
        if item.is_file():
            bundle.write(item, item.relative_to(stage).as_posix())
print(f'Packaged portable release; dependencies inventoried: {len(rows)}; license texts requiring review: {len(missing)}')
print(f'Artifact: {archive}')
