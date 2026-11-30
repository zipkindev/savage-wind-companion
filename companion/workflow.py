"""First complete setup pipeline using a matching upstream published toolchain."""
import os
import platform
import shutil
import time
from pathlib import Path

from . import __version__
from .core import Runner, atomic_json, copy_tree, digest, fingerprint, inventory, lock, read_json, runtime_environment
from .extraction import extract, inspect, load_keys, validate_prepared
from .releases import choose, fetch_package, published_releases, unpack, reviewed, release_version
from .targets import host_target, require_native
from .deployment import deploy, install_launcher, seed_shader_cache

def reviewed_release(tag, target, release=None):
    return reviewed(release or {'tag_name': tag}, target)


def cpu_identity():
    identity = dict(machine=platform.machine(), processor=platform.processor())
    if platform.system() == 'Linux':
        # processor() can be empty on Linux. Bind resume to the feature set used
        # by upstream's x86-64 v3/v2 choice, even after a workspace is moved.
        try:
            rows = Path('/proc/cpuinfo').read_text().splitlines()
            flags = [set(row.split(':', 1)[1].split()) for row in rows if row.startswith('flags') and ':' in row]
            identity['build_features'] = sorted(set.intersection(*flags) & {'avx2', 'fma', 'sse4_2'}) if flags else []
        except OSError:
            # An unavailable feature probe cannot authorize reuse of an older stage.
            identity['unprobed'] = time.time_ns()
    return identity


def contained(a, b):
    return a == b or a in b.parents or b in a.parents


def preflight(config):
    target = require_native(config.get('target') or host_target())
    if config.get('compiler') and target.system != 'Windows':
        raise ValueError('The compiler override is reviewed for Windows x64 only')
    work = Path(config['work']).resolve()
    work.parent.mkdir(parents=True, exist_ok=True)
    if not work.parent.is_dir():
        raise ValueError('Working storage is unavailable')
    sources = [Path(config[k]).resolve() for k in ('base', 'update', 'dlc1', 'dlc2', 'keys', 'hactool')]
    if config.get('compiler'):
        compiler = Path(config['compiler']).resolve()
        toolroot = compiler.parent.parent
        if not compiler.is_file() or not (toolroot / 'lib/clang').is_dir() or not (toolroot / 'x86_64-w64-mingw32').is_dir():
            raise ValueError('Compiler override must be an existing x64 llvm-mingw Clang toolchain')
        sources.append(compiler)
    title_keys = Path(config['keys']).with_name('title.keys')
    if title_keys.exists():
        sources.append(title_keys.resolve())
    for p in sources:
        if not p.is_file():
            raise ValueError(f'Input/dependency does not exist: {p}')
    build = Path(config['build']).resolve()
    dest = Path(config['dest']).resolve() if config.get('dest') else None
    if work == build or work in build.parents:
        raise ValueError('Working storage cannot contain the game library')
    if any(contained(work, build / name) for name in ('versions', 'userdata')):
        raise ValueError('Working storage overlaps game versions or save files')
    if dest and (contained(work, dest) or dest == build or build in dest.parents):
        raise ValueError('Prepared export and working storage must be separate')
    for p in sources:
        if any(contained(p, d) for d in (work, build / "versions", build / "userdata", *([dest] if dest else []))):
            raise ValueError('An output overlaps a source input')
    keys = load_keys(Path(config['keys']))
    keys['__title_keys_path__'] = str(Path(config['keys']).with_name('title.keys'))
    for role in ('base', 'update', 'dlc1', 'dlc2'):
        inspect(config[role], keys, role)
    if shutil.disk_usage(work.parent).free < 75 * 1024 ** 3:
        raise ValueError('Need at least 75 GiB free in working storage for extraction and preparation')
    parent = build
    while not parent.exists():
        parent = parent.parent
    if shutil.disk_usage(parent).free < 40 * 1024 ** 3:
        raise ValueError('Need at least 40 GiB free at the final destination')


def run(config, emit=None, cancel=None):
    if config.get('remote_host'):
        from .remote import run as run_remote
        return run_remote(config, emit, cancel)
    preflight(config)
    target_name = config.get('target') or host_target()
    target = require_native(target_name)
    os.environ['SWC_NATIVE_INVENTORY'] = '1' if config.get('native_inventory', False) else '0'
    runner = Runner(config['work'], emit, cancel)
    start = time.monotonic()
    with lock(runner.work / '.workflow.lock'):
        runner.event('step', step='preflight', state='done')
        releases = published_releases()
        if config.get('release'):
            releases = [r for r in releases if r['tag_name'] == config['release']]
        release = choose(releases, config.get('channel', 'stable'), target_name, allow_nightly=config.get('release') == 'nightly')
        tag = release['tag_name']
        if not reviewed_release(tag, target_name, release):
            raise ValueError(f'{tag} needs a reviewed input/build contract before this companion can install it')
        downloads = runner.work / 'downloads'
        archive, authentication = fetch_package(release, target_name, downloads, runner)
        runner.event('step', step='release-authentication', state='done', message=tag)
        runtime = runner.work / 'release' / (target_name + '-' + digest(archive)[:16])
        if target.system == 'Windows':
            runtime = unpack(archive, runtime)
        else:
            runtime.mkdir(parents=True, exist_ok=True)
            existing = inventory(runtime, runner.cancel)
            if existing and existing != {target.executable: [archive.stat().st_size, digest(archive)]}:
                raise ValueError('Unknown or damaged Linux runtime staging was preserved')
            executable = runtime / target.executable
            if not executable.exists():
                with archive.open('rb') as source, executable.open('xb') as out:
                    shutil.copyfileobj(source, out)
            if digest(executable) != digest(archive):
                raise ValueError('Staged AppImage checksum mismatch')
            executable.chmod(0o755)
        # Keep legacy Windows cache locations; other architectures have isolated trees.
        built = runner.work / ('built' if target_name == 'windows-x64' else 'built-' + target_name)
        prepared = built / 'extracted'
        prepared_hashes = extract(config, runner, prepared)
        runner.event('step', step='fingerprint-prepared', state='started')
        game_fingerprint = fingerprint(prepared_hashes)
        runner.event('step', step='fingerprint-prepared', state='done')
        compiler_identity = dict(kind='bundled', release_sha256=digest(archive))
        compiler_proxy = None
        if config.get('compiler'):
            runner.event('step', step='verify-compiler', state='started')
            version = runner.process([config['compiler'], '--version'], 'compiler-version')
            if not version.startswith(('clang version 23.1.4 ', 'clang version 23.1.4\n')) or 'Target: x86_64-w64-windows-gnu' not in version:
                raise ValueError('This adapter currently reviews llvm-mingw Clang 23.1.4 for x86_64 Windows GNU only')
            compiler_identity = dict(kind='llvm-mingw-clang', version=version.splitlines()[:2],
                                     tree_sha256=fingerprint(inventory(Path(config['compiler']).parent.parent, runner.cancel)))
            proxy_source = Path(__file__).resolve().parent.parent / 'tools/compiler_proxy.c'
            proxy_flags = ['-O2', '-municode']
            proxy_key = fingerprint(dict(source=digest(proxy_source), compiler=compiler_identity, flags=proxy_flags))[:16]
            tools = runner.work / 'tools'
            tools.mkdir(exist_ok=True)
            compiler_proxy = tools / ('compiler-proxy-' + proxy_key + '.exe')
            proxy_record = compiler_proxy.with_suffix('.json')
            recorded = read_json(proxy_record, {})
            if not (compiler_proxy.is_file() and recorded.get('sha256') == digest(compiler_proxy)):
                runner.process([config['compiler'], *proxy_flags, proxy_source, '-o', compiler_proxy], 'build-compiler-proxy')
                atomic_json(proxy_record, dict(sha256=digest(compiler_proxy)))
            compiler_identity['diagnostic_proxy_sha256'] = digest(compiler_proxy)
            runner.event('step', step='verify-compiler', state='done')
        key = dict(game=game_fingerprint, release=digest(archive), adapter=__version__,
                   target=target_name, cpu=cpu_identity(), compiler=compiler_identity)
        def prepare():
            built.mkdir(exist_ok=True)
            staged = built / 'extracted'
            # extract() has just verified this exact tree. Upstream supports preparing
            # it in place; a second staging tree would duplicate the entire game.
            runner.event('step', step='stage-local-game', state='skipped')
            compiler_record = built / 'compiler-fingerprint.json'
            if read_json(compiler_record) != compiler_identity:
                cached_objects = built / 'cache/gamecode'
                if cached_objects.exists():
                    shutil.rmtree(cached_objects)
                atomic_json(compiler_record, compiler_identity)
            env = dict(runtime_environment(), SAVAGEWIND_DATA_ROOT=str(built), SAVAGEWIND_NO_UPDATE_CHECK='1',
                       SAVAGEWIND_SETTINGS=str(built / 'savagewind.ini'), SAVAGEWIND_SAVE_DIR=str(built / 'saves'))
            if config.get('compiler'):
                compiler_logs = runner.work / 'logs/compiler'
                compiler_logs.mkdir(parents=True, exist_ok=True)
                env['SAVAGEWIND_CC'] = str(compiler_proxy)
                env['SWC_REAL_CC'] = str(config['compiler'])
                env['SWC_CC_LOG_DIR'] = str(compiler_logs)
            if target.system == 'Linux':
                # Upstream's supported FUSE-free AppImage entry point, including on SteamOS.
                env['APPIMAGE_EXTRACT_AND_RUN'] = '1'
                env['TMPDIR'] = str(built / 'tmp')
                (built / 'tmp').mkdir(exist_ok=True)
            runner.process([runtime / target.executable, '--prepare', '--game', built / 'extracted'], 'prepare', env, runtime)
            for name in (target.library, target.library + '.id'):
                if not (built / 'extracted' / name).is_file():
                    raise ValueError(f'Upstream setup did not produce {name}')
            validate_prepared(built / 'extracted')
        # The cache and logs are deliberately outside this stage's verified output.
        build_record = runner.stage('prepare' if target_name == 'windows-x64' else 'prepare-' + target_name,
                                    key, built / 'extracted', prepare)
        runner.check()
        runner.event('step', step='deploy', state='started')
        version = release_version(release, target_name) + '-' + fingerprint(key)[:12]
        if config.get('dest'):
            dest = Path(config['dest'])
            dest.mkdir(parents=True, exist_ok=True)
            for name in ('exefs', 'romfs', 'aoc1', 'aoc2'):
                export_target, source = dest / name, prepared / name
                if export_target.exists():
                    if inventory(export_target, runner.cancel) != inventory(source, runner.cancel):
                        raise ValueError(f'Existing different {name} was preserved')
                    continue
                copy_tree(source, export_target, runner)
        from .deployment import deploy_parts
        version = deploy_parts(runtime, built / 'extracted', config['build'], version, runner,
                               make_current=config.get('activate', True))
        seed_shader_cache(built / 'cache', config['build'], version, tag, runner)
        helper = 'Launch Savage Wind.ps1' if target.system == 'Windows' else 'Play Savage Wind.sh'
        if not (Path(config['build']) / helper).exists():
            install_launcher(config['build'], target_name)
        report = dict(companion=__version__, target=target_name, authentication=authentication,
                      channel=config.get('channel', 'stable'), release=tag, version=version, release_sha256=digest(archive),
                      game_fingerprint=game_fingerprint, build_fingerprint=fingerprint(key), compiler=compiler_identity,
                      prepare_seconds=build_record['seconds'], total_seconds=time.monotonic() - start,
                      gameplay_observed=False, stages=runner.state)
        atomic_json(runner.work / 'build-manifest.json', report)
        atomic_json(Path(config['build']) / 'versions' / version / 'companion-build.json',
                    dict(version=version, release=tag, channel=config.get('channel', 'stable'),
                         target=target_name, created_at=int(time.time()),
                         release_sha256=report['release_sha256']))
        atomic_json(Path(config['build']) / 'last-setup.json', report)
        if config.get('inputs'):
            # Private rebuild choices beside the build, never in the runtime payload.
            atomic_json(Path(config['build']) / 'versions' / version / 'companion-inputs.json', config['inputs'])
        runner.event('end', ok=True, version=version, seconds=report['total_seconds'])
        return report
