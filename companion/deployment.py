"""Versioned deployment. Activation never writes saves, settings, or game inputs."""
import os
import platform
import hashlib
import re
import shutil
import subprocess
from pathlib import Path

from .core import atomic_json, copy_tree, digest, fingerprint, inventory, lock, read_json, runtime_environment
from .targets import get_target, require_native


def gpu_cache_identity():
    adapters = []
    if os.name == 'nt':
        import winreg
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                                r'SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}') as parent:
                for i in range(winreg.QueryInfoKey(parent)[0]):
                    name = winreg.EnumKey(parent, i)
                    if not name.isdigit():
                        continue
                    try:
                        with winreg.OpenKey(parent, name) as child:
                            adapters.append(tuple(str(winreg.QueryValueEx(child, value)[0])
                                                  for value in ('DriverDesc', 'DriverVersion', 'MatchingDeviceId')))
                    except OSError:
                        continue
        except OSError:
            pass
    rows = sorted('|'.join(row).lower() for row in adapters)
    canonical = '\n'.join([platform.node().split('.')[0].lower(), *rows])
    return hashlib.sha256(canonical.encode('utf-8')).hexdigest()[:16]


def install_launcher(build, target_name='windows-x64'):
    """Install original offline play helpers without replacing unknown files."""
    build = Path(build)
    build.mkdir(parents=True, exist_ok=True)
    source = Path(__file__).resolve().parent.parent
    files = [('tools/Launch-Game.ps1', 'Launch Savage Wind.ps1'),
             ('tools/Play.cmd', 'Play Savage Wind.cmd'),
             ('LICENSE', 'Companion-LICENSE.txt'),
             ('THIRD_PARTY_NOTICES.md', 'Companion-NOTICES.md')]
    if get_target(target_name).system == 'Linux':
        files = [('tools/Launch-Game.py', 'Launch Savage Wind.py'),
                 ('tools/Play.sh', 'Play Savage Wind.sh'),
                 ('LICENSE', 'Companion-LICENSE.txt'),
                 ('THIRD_PARTY_NOTICES.md', 'Companion-NOTICES.md')]
        files += [('companion/' + name, 'companion/' + name)
                  for name in ('__init__.py', 'core.py', 'deployment.py', 'targets.py')]
    for relative, filename in files:
        data = (source / relative).read_text(encoding='utf-8').replace('\r\n', '\n')
        data = (data.replace('\n', '\r\n') if get_target(target_name).system == 'Windows' else data).encode('utf-8')
        target = build / filename
        if any(p.is_symlink() or p.is_junction() for p in (target, *target.parents) if p == build or p.is_relative_to(build)):
            raise ValueError('Offline helper destinations cannot traverse links')
        target.parent.mkdir(parents=True, exist_ok=True)
        if target.exists():
            if target.read_bytes() != data:
                raise ValueError(f'Existing customized launcher/notice preserved: {target}')
        else:
            with target.open('xb') as out:
                out.write(data)
        if filename == 'Play Savage Wind.sh':
            target.chmod(0o755)


def seed_shader_cache(source, build, version, release, runner):
    """Retain completed prewarming for this machine/driver only; preserve live caches."""
    source, build = Path(source), Path(build)
    if not version or Path(version).name != version or version in ('.', '..'):
        raise ValueError('Invalid deployment version')
    if not source.is_dir() or not (source / 'last-version.txt').is_file():
        return False
    if (source / 'last-version.txt').read_text().strip().lstrip('v') != release.lstrip('v'):
        raise ValueError('Shader cache does not belong to the selected release')
    parent = build / 'userdata/cache' / gpu_cache_identity()
    parent.mkdir(parents=True, exist_ok=True)
    target = parent / version
    if target.exists():
        runner.event('step', step='seed-shader-cache', state='skipped', message='Existing machine cache preserved')
        return False
    stage = parent / (version + '.partial')
    if stage.exists():
        raise ValueError(f'Interrupted shader cache copy preserved: {stage}')
    runner.event('step', step='seed-shader-cache', state='started')
    stage.mkdir()
    expected = {}
    # Only runtime shader data and its original completion markers. Game-code
    # objects, compiler caches and updater state stay in build scratch.
    for name in ('xlate', 'spirv'):
        folder = source / name
        if not folder.is_dir():
            continue
        if folder.is_symlink() or folder.is_junction():
            raise ValueError('Shader cache contains a link')
        files = inventory(folder, runner.cancel)
        expected.update({f'{name}/{key}': value for key, value in files.items()})
        if os.name == 'nt':
            runner.process(['robocopy.exe', folder, stage / name, '/E', '/COPY:DAT', '/DCOPY:DAT',
                            '/XJ', '/R:1', '/W:1', '/MT:16', '/NP', '/NFL', '/NDL'],
                           'copy-shaders-' + name, success_codes=range(8))
        else:
            copy_tree(folder, stage / name, runner)
    for name in ('last-version.txt', 'shaders-reset-version.txt', 'precompiled.txt',
                 'vk_pipelines.bin', 'vk_precompiled.bin', 'vk_pipelines.list', 'vk_shader_keys.list'):
        path = source / name
        if path.is_file():
            if path.is_symlink() or path.is_junction():
                raise ValueError('Shader cache contains a link')
            expected[name] = [path.stat().st_size, digest(path)]
            shutil.copyfile(path, stage / name)
    if inventory(stage, runner.cancel) != expected:
        raise ValueError('Shader cache copy failed verification')
    stage.rename(target)
    runner.event('step', step='seed-shader-cache', state='done')
    return True


def verify_files(root, files):
    """Verify recorded payload files while allowing runtime-created logs/caches."""
    for relative in files:
        path = root / relative
        if Path(relative).is_absolute() or '..' in Path(relative).parts or not path.is_relative_to(root):
            raise ValueError('Unsafe manifest path')
    actual = inventory(root, required_files=files)
    if actual.keys() != files.keys():
        raise ValueError('Deployment payload file is missing')
    return actual


def activate(build, version, expected=None):
    build = Path(build)
    if not isinstance(version,str) or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9.+-]*',version):
        raise ValueError('Invalid deployment version')
    root = build / 'versions' / version
    manifest = read_json(root / 'companion-manifest.json')
    if not manifest:
        raise ValueError('Deployment manifest is missing')
    actual = verify_files(root / 'runtime', manifest['files'])
    if actual != manifest['files'] or (expected and actual != expected):
        raise ValueError('Deployment output integrity check failed')
    current = read_json(build / 'current.json', {})
    if current.get('current') == version:
        return
    atomic_json(build / 'current.json', dict(current=version, previous=current.get('current')))


def deploy(payload, build, version, runner):
    if not version or Path(version).name != version or version in ('.', '..'):
        raise ValueError('Invalid deployment version')
    build = Path(build)
    with lock(build / '.deployment.lock'):
        versions = build / 'versions'
        versions.mkdir(exist_ok=True)
        root = versions / version
        expected = inventory(payload, runner.cancel)
        if root.exists():
            previous = read_json(root / 'companion-manifest.json')
            if not previous:
                raise ValueError('Unknown version directory preserved without overwriting')
            if previous.get('files') != expected:
                # A compatible relink can differ in bytes with unchanged inputs.
                # Keep the prior artifact and give this complete payload its own name.
                version += '-' + fingerprint(expected)[:12]
                root = versions / version
            if root.exists():
                activate(build, version, expected)
                return version
        stage = versions / (version + '.partial')
        if stage.exists():
            # Only our explicit partial directory is disposable.
            shutil.rmtree(stage)
        stage.mkdir()
        copy_tree(payload, stage / 'runtime', runner)
        if inventory(stage / 'runtime', runner.cancel) != expected:
            raise ValueError('Copy verification failed; working version remains selected')
        atomic_json(stage / 'companion-manifest.json', dict(version=version, files=expected))
        stage.rename(root)
        activate(build, version, expected)
        return version


def deploy_parts(runtime, extracted, build, version, runner, make_current=True):
    """Assemble directly in a new version directory; no duplicate payload tree."""
    if not isinstance(version,str) or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9.+-]*',version):
        raise ValueError('Invalid deployment version')
    build, runtime, extracted = Path(build), Path(runtime), Path(extracted)
    build.mkdir(parents=True, exist_ok=True)
    expected = inventory(runtime, runner.cancel)
    game = {name: record for name, record in inventory(extracted, runner.cancel).items()
            if not name.startswith('.gamebuild/') and not name.endswith('.log')}
    expected.update({'extracted/' + name: record for name, record in game.items()})
    with lock(build / '.deployment.lock'):
        versions = build / 'versions'
        versions.mkdir(exist_ok=True)
        root = versions / version
        if root.exists():
            previous = read_json(root / 'companion-manifest.json')
            if not previous:
                raise ValueError('Unknown existing version was preserved')
            if previous.get('files') != expected:
                version += '-' + fingerprint(expected)[:12]
                root = versions / version
            if root.exists():
                if make_current:
                    activate(build, version, expected)
                else:
                    if verify_files(root / 'runtime', expected) != expected:
                        raise ValueError('Deployment output integrity check failed')
                return version
        stage = versions / (version + '.partial')
        marker=dict(version=version,files=expected)
        if stage.exists():
            if read_json(stage/'companion-stage.json')!=marker:
                raise ValueError('Unknown version staging was preserved. Choose another installation folder or review it manually.')
            inventory(stage,runner.cancel)
            shutil.rmtree(stage)
        stage.mkdir()
        atomic_json(stage/'companion-stage.json',marker)
        copy_tree(runtime, stage / 'runtime', runner)
        copy_tree(extracted, stage / 'runtime/extracted', runner, ignore=('.gamebuild', '*.log'))
        if verify_files(stage / 'runtime', expected) != expected:
            raise ValueError('New build verification failed; the active build was preserved')
        atomic_json(stage / 'companion-manifest.json', dict(version=version, files=expected))
        stage.rename(root)
        (root/'companion-stage.json').unlink()
        if make_current:
            activate(build, version, expected)
        return version


def rollback(build):
    build = Path(build)
    with lock(build / '.deployment.lock'):
        state = read_json(build / 'current.json', {})
        if not state.get('previous'):
            raise ValueError('No previous working version is retained')
        activate(build, state['previous'])


def launch(build, configuration=False):
    build = Path(build).resolve()
    with lock(build / '.deployment.lock'):
        state = read_json(build / 'current.json', {})
        version = state.get('current')
        if not version:
            raise ValueError('Set up a runtime first')
        activate(build, version)
        runtime = build / 'versions' / version / 'runtime'
        target_name = read_json(runtime.parent / 'companion-build.json', {}).get('target', 'windows-x64')
        target = get_target(target_name)
        if read_json(runtime.parent / 'companion-build.json', {}).get('target'):
            require_native(target_name)
        userdata = build / 'userdata'
        userdata.mkdir(exist_ok=True)
        (userdata / 'saves').mkdir(exist_ok=True)
        cache = userdata / 'cache' / gpu_cache_identity() / version
        cache.mkdir(parents=True, exist_ok=True)
        env = dict(runtime_environment(), SAVAGEWIND_DATA_ROOT=str(runtime),
                   SAVAGEWIND_SAVE_DIR=str(userdata / 'saves'),
                   SAVAGEWIND_SETTINGS=str(userdata / 'savagewind.ini'), SAVAGEWIND_NO_UPDATE_CHECK='1',
                   SAVAGEWIND_CACHE_DIR=str(cache))
        if target.system == 'Linux':
            env['APPIMAGE_EXTRACT_AND_RUN'] = '1'
        return subprocess.Popen([str(runtime / target.executable), '--config' if configuration else '--play'], cwd=runtime, env=env)
