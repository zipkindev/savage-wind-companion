"""Measure an unchanged upstream prepare after a completed companion setup."""
import argparse
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.core import Runner, atomic_json, digest, fingerprint, inventory, lock, read_json, runtime_environment
from companion.measurements import preserve_library_pair

p = argparse.ArgumentParser()
p.add_argument('--config', type=Path, required=True)
args = p.parse_args()
config = read_json(args.config)
work = Path(config['work']).resolve()
launch = Path(os.environ['CODEX_BUILD_DIR']).resolve()
index = launch.parts.index('.scratch')
scratch = Path(*launch.parts[:index + 2])
if os.name != 'nt' or scratch.name != 'savage-wind-companion' or not work.is_relative_to(scratch):
    raise SystemExit('Run through this project\'s verified Windows TrueNAS launcher')
os.environ['SWC_NATIVE_INVENTORY'] = '1'
runner = Runner(launch / 'repeat-measurement')
with lock(work / '.workflow.lock'):
    record = read_json(work / 'stages.json', {}).get('prepare')
    if not record:
        raise SystemExit('Complete setup before measuring its unchanged repeat')
    built = work / 'built'
    if inventory(built / 'extracted', runner.cancel) != record['outputs']:
        raise SystemExit('Prepared output changed; resume setup before measuring')
    runtimes = list((work / 'release').rglob('savagewind.exe'))
    if len(runtimes) != 1:
        raise SystemExit('Expected one verified released runtime')
    runtime = runtimes[0]
    env = dict(runtime_environment(), SAVAGEWIND_DATA_ROOT=str(built),
               SAVAGEWIND_NO_UPDATE_CHECK='1', SAVAGEWIND_SETTINGS=str(built / 'savagewind.ini'),
               SAVAGEWIND_SAVE_DIR=str(built / 'saves'))
    if config.get('compiler'):
        identity = read_json(built / 'compiler-fingerprint.json')
        if fingerprint(inventory(Path(config['compiler']).parent.parent, runner.cancel)) != identity['tree_sha256']:
            raise SystemExit('Compiler SDK changed; resume setup before measuring')
        proxies = [q for q in (work / 'tools').glob('compiler-proxy-*.exe')
                   if digest(q) == identity['diagnostic_proxy_sha256']]
        if len(proxies) != 1:
            raise SystemExit('Expected the matching verified compiler adapter')
        logs = runner.work / 'logs/compiler'
        logs.mkdir(parents=True)
        env.update(SAVAGEWIND_CC=str(proxies[0]), SWC_REAL_CC=config['compiler'], SWC_CC_LOG_DIR=str(logs))
    before = {name: digest(built / 'extracted' / name) for name in ('swgame.dll', 'swgame.dll.id')}
    setup = read_json(work / 'build-manifest.json')
    if not setup or setup.get('build_fingerprint') != record['key']:
        raise SystemExit('Complete deployment for the verified inputs before measuring')
    version = setup.get('version') or setup['release'].lstrip('v') + '-' + record['key'][:12]
    if Path(version).name != version or version in ('.', '..'):
        raise SystemExit('Invalid reference deployment version')
    reference = Path(config['build']) / 'versions' / version / 'runtime/extracted'
    if {name: digest(reference / name) for name in before} != before:
        raise SystemExit('Installed reference pair differs; resume setup before measuring')
    start = time.monotonic()
    output = runner.process([runtime, '--prepare', '--game', built / 'extracted'], 'prepare-repeat', env, runtime.parent)
    elapsed = time.monotonic() - start
    preserved = preserve_library_pair(built / 'extracted', reference, before,
                                      Path(os.environ['CODEX_OUTPUT_DIR']) / 'regenerated-library')
    report = dict(kind='unchanged-upstream-headless-prepare', seconds=elapsed, exit_code=0,
                  **preserved, compatibility_id_unchanged=True,
                  game_compiler_invocations=len(list((runner.work / 'logs/compiler').glob('*.log'))),
                  shader_translation_warnings=output.count('translation failed:'),
                  scope='Upstream process and output capture; input verification and final deployment excluded.')
    target = Path(os.environ['CODEX_TEST_RESULTS_DIR']) / 'repeat-prepare.json'
    atomic_json(target, report)
    print(f'Repeat measurement: {target}\nSeconds: {elapsed:.3f}; compatibility ID unchanged; '
          f"DLL byte-identical: {preserved['library_and_id_unchanged']}")
