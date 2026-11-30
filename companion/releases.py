"""Published target selection, verified downloads and bounded Windows ZIP handling."""
import hashlib
import json
import re
import shutil
import stat
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec, utils
from .core import digest
from .targets import TARGETS, get_target

API = 'https://api.github.com/repos/Revivedx/SavageWindRecomp/releases'
# Upstream runtime/platform/sw_update_key.h at release v0.6.0-alpha.6 (MIT).
PUBLIC_KEY = bytes.fromhex(
    '8964c4904547706f39e3ec01768ad657efab6ef858e07659cc6f3305b269b5a5'
    '8b2193d59c2b8563a2900169a249f406e4143818e4cbf2ec92c071d2bd88ffb8')


def version_key(tag):
    m = re.fullmatch(r'v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?', tag)
    if not m:
        raise ValueError(f'Unsupported release version: {tag}')
    pre = m[4]
    parts = []
    if pre:
        for p in pre.split('.'):
            if not p or (p.isdigit() and len(p) > 1 and p[0] == '0'):
                raise ValueError(f'Invalid prerelease: {tag}')
            parts.append((0, int(p)) if p.isdigit() else (1, p))
    return (int(m[1]), int(m[2]), int(m[3]), pre is None, tuple(parts))


def target_asset(release, target='windows-x64'):
    recipe = get_target(target)
    found = [a for a in release.get('assets', []) if re.fullmatch(recipe.asset_pattern, a['name'])]
    if len(found) != 1:
        raise ValueError(f'Release must contain exactly one {recipe.label} package')
    return found[0]


def windows_asset(release):
    return target_asset(release, 'windows-x64')


POLICY = json.loads((Path(__file__).resolve().parent.parent / 'recipes/game-releases.json').read_text())


def release_version(release, target='windows-x64'):
    if release['tag_name'] != 'nightly':
        version_key(release['tag_name'])
        return release['tag_name'].lstrip('v')
    name = target_asset(release, target)['name']
    match = re.fullmatch(r'(?:SavageWind|Savage_Wind)-(.+)-(?:windows\.zip|x86_64\.AppImage|aarch64\.AppImage)', name)
    if not match or '-nightly.' not in match[1]:
        raise ValueError('Nightly package has no timestamped version')
    version_key(match[1])
    return match[1]


def reviewed(release, target):
    tag = release['tag_name']
    if tag != 'nightly':
        return tag in POLICY['windows' if target == 'windows-x64' else 'linux'] and target != 'macos-arm64'
    try:
        asset = target_asset(release, target)
        expected = POLICY['nightly']['assets'][target]
        return (release_version(release, target) == POLICY['nightly']['version'] and
                asset['name'] == expected['name'] and asset.get('digest') == 'sha256:' + expected['sha256'])
    except (ValueError, KeyError):
        return False


def choose(releases, channel, target='windows-x64', allow_nightly=False):
    recipe = get_target(target)
    if channel not in ('stable', 'preview'):
        raise ValueError('Channel must be stable or preview')
    available = []
    for r in releases:
        if r.get('draft') or not r.get('published_at'):
            continue
        try:
            if r['tag_name'] == 'nightly' and not allow_nightly:
                continue
            key = version_key(release_version(r, target))
            target_asset(r, target)
        except ValueError:
            continue
        if channel == 'stable' and (r.get('prerelease') or not key[3]):
            continue
        available.append((key, r))
    if not available:
        raise ValueError(f'No published {channel} {recipe.label} release exists. Preview allows upstream prereleases.')
    return max(available, key=lambda item: item[0])[1]


def fetch_package(release, target, directory, runner):
    """Authenticate signed targets; macOS publishes only a GitHub SHA-256 digest."""
    asset = target_asset(release, target)
    signatures = [a for a in release['assets'] if a['name'] == asset['name'] + '.sig']
    if len(signatures) > 1 or (target != 'macos-arm64' and len(signatures) != 1):
        raise ValueError('Release must contain exactly one detached upstream signature')
    archive = download(asset, Path(directory) / asset['name'], runner)
    if signatures:
        signature = download(signatures[0], Path(directory) / signatures[0]['name'], runner)
        verify_signature(archive, signature, public_key=bytes.fromhex(POLICY['nightly']['public_key'])
                         if release['tag_name'] == 'nightly' else PUBLIC_KEY)
    return archive, 'ecdsa-p256' if signatures else 'github-sha256-only'


def fetch_releases(releases, channel, directory, runner, targets=None, release_tag=None):
    """Fetch every requested published package without executing foreign binaries."""
    from .core import atomic_json
    requested = list(TARGETS) if targets is None else list(targets)
    for target in requested:
        get_target(target)
    selected = {}
    # Resolve the whole request before downloading anything: missing targets fail explicitly.
    for target in requested:
        if release_tag:
            candidates = [r for r in releases if r['tag_name'] == release_tag]
            selected[target] = choose(candidates, channel, target, allow_nightly=release_tag == 'nightly')
        else:
            selected[target] = choose(releases, channel, target)
    result = {}
    for target, release in selected.items():
        archive, authentication = fetch_package(release, target, directory, runner)
        result[target] = dict(release=release['tag_name'], file=archive.name,
                              sha256=digest(archive), authentication=authentication)
    atomic_json(Path(directory) / 'release-packages.json', result)
    return result


def request(url):
    if not url.startswith('https://'):
        raise ValueError('Downloads require HTTPS')
    return urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'Savage-Wind-Companion/0.1',
                                                                      'Accept': 'application/vnd.github+json'}), timeout=60)


def published_releases():
    releases = []
    for page in range(1, 101):
        with request(f'{API}?per_page=100&page={page}') as response:
            data = json.load(response)
        releases.extend(data)
        if len(data) < 100:
            return releases
    raise ValueError('Release pagination exceeded limit')


def download(asset, target, runner):
    target = Path(target)
    expected = asset.get('digest', '')
    if not re.fullmatch(r'sha256:[a-fA-F0-9]{64}', expected or ''):
        raise ValueError('Release asset has no published SHA-256 digest')
    sha = expected.split(':')[1].lower()
    if target.is_file() and target.stat().st_size == asset['size'] and digest(target, runner.cancel) == sha:
        return target
    target.parent.mkdir(parents=True, exist_ok=True)
    part = target.with_suffix(target.suffix + '.part')
    try:
        with request(asset['browser_download_url']) as response, part.open('wb') as out:
            total = 0
            while block := response.read(1024 * 1024):
                runner.check()
                out.write(block)
                total += len(block)
                if total > asset['size']:
                    raise ValueError('Asset exceeds published size')
                runner.event('progress', step='download', fraction=total / asset['size'], message=asset['name'])
        if total != asset['size'] or digest(part, runner.cancel) != sha:
            raise ValueError('Release download checksum/size mismatch')
        part.replace(target)
    finally:
        part.unlink(missing_ok=True)
    return target


def verify_signature(archive, signature, public_key=PUBLIC_KEY):
    raw = bytes.fromhex(Path(signature).read_text(encoding='ascii').strip())
    if len(raw) != 64:
        raise ValueError('Invalid upstream signature length')
    key = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1(), b'\x04' + public_key)
    der = utils.encode_dss_signature(int.from_bytes(raw[:32], 'big'), int.from_bytes(raw[32:], 'big'))
    hashed = bytes.fromhex(digest(archive))
    key.verify(der, hashed, ec.ECDSA(utils.Prehashed(hashes.SHA256())))


def unpack(archive, dest):
    dest = Path(dest)
    if dest.exists():
        shutil.rmtree(dest)
    with zipfile.ZipFile(archive) as z:
        seen = set()
        total = 0
        for member in z.infolist():
            p = PurePosixPath(member.filename)
            parts = p.parts
            if (not parts or p.is_absolute() or '\\' in member.filename or '..' in parts or
                any(':' in s or s.endswith((' ', '.')) or re.match(r'(?i)^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)', s) for s in parts) or
                stat.S_ISLNK(member.external_attr >> 16)):
                raise ValueError(f'Unsafe archive path: {member.filename}')
            normalized = str(p).casefold()
            if normalized in seen:
                raise ValueError('Duplicate archive path')
            seen.add(normalized)
            total += member.file_size
            if total > 4 * 1024 ** 3 or len(seen) > 50000:
                raise ValueError('Release archive exceeds extraction limits')
        z.extractall(dest)
    found = list(dest.rglob('savagewind.exe'))
    if len(found) != 1:
        raise ValueError('Release must contain exactly one savagewind.exe')
    root = found[0].parent
    for name in ('swgen', 'zig'):
        if not (root / name).is_dir():
            raise ValueError(f'Release is missing its {name} toolchain')
    return root
