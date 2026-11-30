"""BotW-specific package selection and verified extraction with the user's hactool."""
import os
import re
import shutil
import time
from pathlib import Path

from .core import digest
from .vendor.extract_exefs import container_entries, common_tickets, nca_inventory, record_offset

BASE = '01007EF00011E000'
UPDATE = '01007EF00011E800'
DLC = ('01007EF00011F001', '01007EF00011F002')
EXEFS = ('main', 'main.npdm', 'rtld', 'sdk', 'subsdk0')


def load_keys(path):
    raw = Path(path).read_bytes()
    try:
        text = raw.decode('utf-16' if raw.startswith((b'\xff\xfe', b'\xfe\xff')) else 'utf-8-sig')
    except UnicodeError:
        raise ValueError('Invalid keys text encoding; key values are not logged') from None
    keys = {}
    for number, line in enumerate(text.splitlines(), 1):
        line = line.split('#', 1)[0].strip()
        if '|' in line and re.match(r'^[0-9A-Fa-f]{32}\s*\|', line):
            fields = line.split('|')
            line = fields[0].strip() + '=' + fields[1].strip()
        if '=' not in line:
            continue
        name, value = line.split('=', 1)
        name = name.strip().lower()
        try:
            decoded = bytes.fromhex(value.strip())
        except ValueError:
            raise ValueError(f'Invalid key encoding at line {number}; key values are not logged') from None
        size = 32 if name == 'header_key' else 16 if re.fullmatch(r'(?:titlekek_[0-9a-f]{2}|key_area_key_(?:application|ocean|system)_[0-9a-f]{2}|[0-9a-f]{32})', name) else None
        if size and len(decoded) != size:
            raise ValueError(f'Invalid key length at line {number}; key values are not logged')
        if name in keys and keys[name] != decoded:
            raise ValueError(f'Conflicting key at line {number}; key values are not logged')
        keys[name] = decoded
    return keys


def select(records, role):
    wanted = BASE if role in ('base', 'update') else DLC[int(role[-1]) - 1]
    # Retail cartridges may carry an older update in their secure partition.
    # Select the unique non-BKTR base program, ignoring the bundled update.
    allowed = {BASE, UPDATE} if role in ('base', 'update') else {wanted}
    if not records or any(r['title_id'] not in allowed for r, _ in records):
        found = ', '.join(f"{r['title_id']} (type {r['content_type']})" for r, _ in records)
        raise ValueError(f'{role}: wrong title or combined package: {found}')
    kinds = (4, 5) if role.startswith('dlc') else (0,)  # Data / PublicData
    matches = [(r, h) for r, h in records if r['content_type'] in kinds and r['title_id'] == wanted
               and (role != 'base' or not any(h[0x400 + i * 512 + 4] == 4 for i in range(4)))]
    if len(matches) != 1:
        found = ', '.join(f"{r['title_id']} (type {r['content_type']})" for r, _ in records)
        raise ValueError(f'{role}: expected one content NCA, found {len(matches)}; inventory: {found}')
    record, header = matches[0]
    bktr = any(header[0x400 + i * 512 + 4] == 4 for i in range(4))
    if role == 'update' and not bktr:
        raise ValueError('Update has no BKTR section')
    if role == 'base' and bktr:
        raise ValueError('Base input is an update')
    return record, header


def inspect(source, keys, role):
    source = Path(source)
    with source.open('rb') as f:
        kind, entries = container_entries(f, source.stat().st_size)
        if role != 'base' and kind != 'nsp':
            raise ValueError(f'{role}: only NSP is supported')
        record, header = select(nca_inventory(f, entries, keys), role)
        # Repacked key-area NCAs do not consume tickets. A stale personalized
        # ticket must not prevent reading unrelated key-area content.
        encrypted = any(header[0x400 + i * 512 + 4] in (3, 4) for i in range(4))
        try:
            tickets = common_tickets(f, entries) if header[0x230:0x240] != bytes(16) and encrypted else {}
        except ValueError as e:
            # A console's personalized ticket cannot yield a common title key.
            # Use only a matching key from the user's existing sibling title.keys.
            title_path = keys.get('__title_keys_path__')
            rights = header[0x230:0x240]
            supplied = load_keys(Path(title_path)) if title_path and Path(title_path).is_file() else {}
            value = supplied.get(rights.hex())
            if not value or len(value) != 16:
                raise ValueError(f'{role}: {e}; a matching user-provided title.keys beside prod.keys is required') from None
            tickets = {rights: value}
    return record, header, tickets


def validate_prepared(root, expected_count=41062, expected_bytes=15129626830, verified_files=None):
    root = Path(root)
    for name in EXEFS:
        p = root / 'exefs' / name
        if not p.is_file() or not p.stat().st_size:
            raise ValueError(f'Missing ExeFS module: {name}')
    with (root / 'exefs/main').open('rb') as f:
        header = f.read(0x100)
    if header[:4] != b'NSO0' or header[0x40:0x48].hex() != 'cd57b23fa4bbad65':
        raise ValueError('main is not the supported Switch BotW 1.9.0 build')
    version = (root / 'romfs/System/Version.txt').read_text(encoding='utf-8-sig').strip('\0\r\n ')
    if version != '1.9.0':
        raise ValueError(f'RomFS version is {version!r}; expected 1.9.0')
    if (root / 'romfs/System/AocVersion.txt').exists():
        raise ValueError('DLC is merged into main RomFS; select separate DLC inputs')
    if verified_files is None:
        files = [p for p in (root / 'romfs').rglob('*') if p.is_file()]
        count, size = len(files), sum(p.stat().st_size for p in files)
    else:
        records = [v for name, v in verified_files.items() if name.startswith('romfs/')]
        count, size = len(records), sum(v[0] for v in records)
    if count != expected_count or size != expected_bytes:
        raise ValueError('RomFS file count/byte total does not match upstream 1.9.0 contract')
    versions = []
    for i in (1, 2):
        p = root / f'aoc{i}/System/AocVersion.txt'
        if not p.is_file() or (p.parent / 'Version.txt').exists():
            raise ValueError(f'DLC {i} must have its own RomFS with System/AocVersion.txt')
        versions.append(p.read_text(encoding='utf-8-sig').strip('\0\r\n '))
    if not versions[0] or versions[0] != versions[1]:
        raise ValueError('DLC versions do not agree')


def copy_nca(source, record, target, runner):
    with Path(source).open('rb') as f, Path(target).open('wb') as out:
        f.seek(record_offset(record))
        remaining = record['size']
        last = 0
        h = __import__('hashlib').sha256()
        while remaining:
            runner.check()
            block = f.read(min(8 * 1024 * 1024, remaining))
            if not block:
                raise ValueError('Truncated NCA')
            out.write(block)
            h.update(block)
            remaining -= len(block)
            now = time.monotonic()
            if now - last > 1:
                runner.event('progress', step='copy-nca', fraction=1 - remaining / record['size'], message='Copying verified input content')
                last = now
        # Content-addressed NCA names bind the encrypted bytes too.
        if re.fullmatch(r'[0-9a-fA-F]{32}\.nca', record['name']) and h.hexdigest()[:32] != record['name'][:32].lower():
            raise ValueError('NCA content hash does not match its name')


def run_hactool(tool, nca, args, keys_path, tickets, runner, name):
    secret_dir = runner.work / 'secrets'
    # Windows inherits the selected working folder's ACL. Python's special
    # 0700 directory creation requests an explicit DACL that some SMB servers
    # cannot implement, even when ordinary directory/file access is supported.
    if os.name == 'nt':
        secret_dir.mkdir(exist_ok=True)
    else:
        secret_dir.mkdir(mode=0o700, exist_ok=True)
    prod = secret_dir / 'hactool.keys'
    title = secret_dir / 'title.keys'
    try:
        # hactool does not understand inline comments. Do not log any key values.
        with prod.open('w', encoding='ascii') as f:
            for k, v in load_keys(Path(keys_path)).items():
                f.write(f'{k} = {v.hex()}\n')
        with title.open('w', encoding='ascii') as f:
            for k, v in tickets.items():
                f.write(f'{k.hex()} = {v.hex()}\n')
        if os.name != 'nt':
            prod.chmod(0o600)
            title.chmod(0o600)
        env = dict(os.environ, MNG_TITLE_KEYS=str(title))
        log = runner.process([tool, '-x', '-y', '--disablekeywarns', '--suppresskeys', '-k', prod, *args, nca], name, env,
                             progress_total=41062 if name == 'extract-romfs' else None)
        checked = '\n'.join(line for line in log.splitlines()
                            if not re.match(r'\s*(Fixed-Key Signature|NPDM Signature) \(FAIL\)', line))
        if re.search(r'\(FAIL\)|\(INVALID\)|Failed to|Error:', checked, re.I):
            raise ValueError(f'{name} failed integrity checks; see {runner.work / "logs" / (name + ".log")}')
        if any(str(a).startswith('--romfsdir=') for a in args):
            if not all(re.search(rf'Level {i} \(GOOD\)', log) for i in range(6)):
                raise ValueError(f'{name}: all six IVFC levels must verify')
    finally:
        prod.unlink(missing_ok=True)
        title.unlink(missing_ok=True)
        secret_dir.rmdir()


def extract(config, runner, prepared):
    keys = load_keys(Path(config['keys']))
    keys['__title_keys_path__'] = str(Path(config['keys']).with_name('title.keys'))
    inputs = {role: inspect(config[role], keys, role) for role in ('base', 'update', 'dlc1', 'dlc2')}
    tickets = {}
    for _, _, ts in inputs.values():
        for k, v in ts.items():
            if k in tickets and tickets[k] != v:
                raise ValueError('Conflicting common tickets')
            tickets[k] = v
    ncas = runner.work / 'ncas'
    ncas.mkdir(exist_ok=True)
    for role, (record, _, _) in inputs.items():
        output = ncas / role
        key = dict(source=digest(config[role], runner.cancel), record=record, adapter=1)
        def copy(role=role, record=record, output=output):
            if output.exists():
                shutil.rmtree(output)
            output.mkdir()
            copy_nca(config[role], record, output / 'content.nca', runner)
        runner.stage('copy-' + role, key, output, copy)
    prepared.mkdir(parents=True, exist_ok=True)
    tool = config['hactool']
    tool_key = digest(tool, runner.cancel)
    def one(name, role, args):
        output = prepared / name
        def action():
            if output.exists():
                shutil.rmtree(output)
            run_hactool(tool, ncas / role / 'content.nca', args, config['keys'], tickets, runner, 'extract-' + name)
        key = dict(nca=runner.state['copy-' + role]['key'], tool=tool_key, adapter=1)
        if name == 'romfs':
            key['base'] = runner.state['copy-base']['key']
        runner.stage('extract-' + name, key, output, action)
    one('exefs', 'update', [f'--exefsdir={prepared / "exefs"}'])
    one('romfs', 'update', [f'--basenca={ncas / "base/content.nca"}', f'--romfsdir={prepared / "romfs"}'])
    for i in (1, 2):
        one(f'aoc{i}', f'dlc{i}', [f'--romfsdir={prepared / f"aoc{i}"}'])
    # Each stage above has just re-hashed its output. Reuse those verified
    # snapshots instead of opening every asset again through Windows UNC.
    verified = {f'{folder}/{name}': value for folder in ('exefs', 'romfs', 'aoc1', 'aoc2')
                for name, value in runner.state['extract-' + folder]['outputs'].items()}
    runner.event('step', step='validate-prepared', state='started')
    validate_prepared(prepared, verified_files=verified)
    runner.event('step', step='validate-prepared', state='done')
    return verified
