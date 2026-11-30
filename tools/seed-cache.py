"""Copy completed local shader prewarming to the installed machine cache."""
import argparse
import os
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.core import Runner, lock, read_json
from companion.deployment import seed_shader_cache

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
build = Path(config['build'])
with lock(work / '.workflow.lock'):
    state = read_json(build / 'current.json', {})
    report = read_json(build / 'last-setup.json')
    if not report or not state.get('current'):
        raise SystemExit('Complete setup first')
    with lock(build / '.deployment.lock'):
        seed_shader_cache(work / 'built/cache', build, state['current'], report['release'], Runner(work))
