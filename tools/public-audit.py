"""Audit public source and reachable Git history without reporting private values."""
import argparse
import getpass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def git(*args, **kwargs):
    return subprocess.check_output(['git', '-C', str(ROOT), *args], **kwargs)


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--export', type=Path)
    args = p.parse_args()
    if not os.environ.get('CODEX_RUN_DIR'):
        raise SystemExit('Run this audit through the approved project launcher.')
    raw = git('log', '--all', '--format=%H%x1f%an%x1f%ae%x1f%cn%x1f%ce%x1f%B%x1e').decode('utf-8', 'replace')
    identities, commits, messages = set(), 0, []
    for row in raw.split('\x1e'):
        fields = row.strip().split('\x1f', 5)
        if len(fields) != 6:
            continue
        commits += 1
        identities.update(fields[1:5])
        messages.append(fields[5])
    tokens = {str(Path.home()), getpass.getuser()}
    tokens.update(value for value in identities if '@' in value or (' ' in value and len(value) > 5))
    tokens = {value for value in tokens if len(value) > 3 and 'contributors' not in value.lower()
              and 'example.' not in value.lower()}
    # Public project/upstream URLs and mandatory upstream copyright names remain attribution.
    url = re.compile(rb'https://(?:[A-Za-z0-9.-]+/)[^\s\x00<>\)"\']+')
    rules = {
        'machine-launcher-path': rb'(?:[A-Z]:[\\/]+CodexScratch[\\/]|/mnt/tnas[-]git/)',
        'private-home-path': rb'(?:/home/(?!user(?:/|\b)|example(?:/|\b)|deck(?:/|\b)|synthetic)[A-Za-z0-9_.-]+|/Users/(?!example|user|synthetic)[A-Za-z0-9_.-]+|[A-Z]:[\\/]+Users[\\/]+(?!Example|User|Synthetic)[^\s"\']+)',
        'private-network-address': rb'\b(?:192\.168\.\d{1,3}\.\d{1,3}|10\.\d{1,3}\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3})\b',
        'credential': rb'(?:-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}|AKIA[A-Z0-9]{16})\b|https?://[^\s/:]+:[^\s/@]+@)',
    }
    compiled = {name: re.compile(pattern, re.I) for name, pattern in rules.items()}
    forbidden = {'.nsp', '.xci', '.nca', '.nsz', '.xcz', '.keys', '.sav', '.bfttf', '.nso',
                 '.dll', '.exe', '.so', '.dylib', '.zip', '.pem', '.pfx', '.p12', '.log'}
    def redact(value):
        for token in sorted(tokens, key=len, reverse=True):
            value = re.sub(re.escape(token), '<private>', value, flags=re.I)
        return value
    def scan(data, name):
        findings = []
        if Path(name).suffix.lower() in forbidden:
            findings.append(dict(category='private-or-generated-file', path=redact(name)))
        if data.startswith(b'\x89PNG\r\n\x1a\n'):
            offset = 8
            while offset + 12 <= len(data):
                size = struct.unpack_from('>I', data, offset)[0]
                kind = data[offset + 4:offset + 8]
                if kind in (b'tEXt', b'zTXt', b'iTXt', b'eXIf'):
                    findings.append(dict(category='image-metadata-review', path=redact(name)))
                offset += size + 12
            return findings
        if b'\x00' in data:
            return findings
        masked = url.sub(b'<public-url>', data)
        for category, pattern in compiled.items():
            # Credentials in URLs must be checked before URL masking.
            content = data if category == 'credential' else masked
            for match in pattern.finditer(content):
                findings.append(dict(category=category, path=redact(name), line=content[:match.start()].count(b'\n') + 1))
        for token in tokens:
            if token.encode().lower() in masked.lower():
                findings.append(dict(category='local-identity', path=redact(name)))
        return findings
    names = sorted(set(name.decode() for name in git('ls-files', '-z', '--cached', '--others', '--exclude-standard').split(b'\0') if name))
    current, inventories = [], {}
    for name in names:
        path = ROOT / name
        if path.is_symlink() or not path.is_file():
            current.append(dict(category='linked-or-missing-source', path=redact(name)))
            continue
        data = path.read_bytes()
        current.extend(scan(data, name))
        inventories[name] = dict(size=len(data), sha256=hashlib.sha256(data).hexdigest())
    history, objects = [], {}
    for row in git('rev-list', '--objects', '--all').decode().splitlines():
        oid, _, name = row.partition(' ')
        objects[oid] = name
    checked = git('cat-file', '--batch-check', input=('\n'.join(objects) + '\n').encode()).decode().splitlines()
    reader = subprocess.Popen(['git', '-C', str(ROOT), 'cat-file', '--batch'], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        for row in checked:
            oid, kind, size = row.split()
            if kind != 'blob':
                continue
            if int(size) > 10 * 1024 * 1024:
                history.append(dict(category='large-history-blob-review', path=redact(objects[oid]), object=oid))
                continue
            reader.stdin.write((oid + '\n').encode()); reader.stdin.flush()
            header = reader.stdout.readline().decode().split()
            data = reader.stdout.read(int(header[2])); reader.stdout.read(1)
            history.extend(dict(item, object=oid) for item in scan(data, objects[oid]))
    finally:
        reader.stdin.close(); reader.wait()
    message_findings = sum(bool(scan(message.encode(), '<commit-message>')) for message in messages)
    private_identities = sum(1 for value in identities if value in tokens)
    report = dict(schema=1, current_files=len(inventories), current_findings=current,
                  history_findings=history, reachable_commits=commits,
                  private_identity_fields=private_identities, commit_messages_with_findings=message_findings,
                  automatic_scan_limits='Visible image content and attribution require human review; absence of matches is not proof of absence.')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    if args.export:
        if current:
            raise SystemExit('Current-source findings must be resolved before export; inspect the private audit report.')
        if args.export.exists():
            raise SystemExit('Public export destination already exists; it was preserved.')
        args.export.mkdir(parents=True)
        for name in inventories:
            target = args.export / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, target)
            target.chmod((ROOT / name).stat().st_mode & 0o777)
        # Deliberately exclude the original Git database, refs, remotes and identity metadata.
        (args.export / 'SOURCE-MANIFEST.json').write_text(json.dumps(inventories, indent=2) + '\n')
        report['exported_files'] = len(inventories)
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    print(f'Audited {len(inventories)} current files and {commits} reachable commits.')
    print(f'Current-source findings: {len(current)}; history findings: {len(history)}; private identity fields in history: {private_identities}.')
    print('Original Git history was preserved. Audit details remain in the external report.')


if __name__ == '__main__':
    main()
