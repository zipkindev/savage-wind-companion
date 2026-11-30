"""Native read-only scratch verification; run only through codex-project-run."""
import argparse
import fnmatch
import os
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.core import Cancelled, atomic_json, copy_tree, inventory

p = argparse.ArgumentParser()
p.add_argument('--root', type=Path, required=True)
p.add_argument('--cancel', type=Path, required=True)
p.add_argument('--dest', type=Path)
p.add_argument('--ignore', action='append', default=[])
args = p.parse_args()
build = Path(os.environ['CODEX_BUILD_DIR']).resolve()
index = build.parts.index('.scratch')
scratch = Path(*build.parts[:index + 2])
if scratch.name != 'savage-wind-companion' or not args.root.resolve().is_relative_to(scratch):
    raise SystemExit('Native verification requires this project\'s verified TrueNAS scratch')
if args.dest:
    source, target = args.root.resolve(), args.dest.resolve()
    if (not target.is_relative_to(scratch) or source == target or source in target.parents or target in source.parents):
        raise SystemExit('Native copy requires separate source and destination in project scratch')

class CancelFile:
    def is_set(self):
        return args.cancel.exists()

class QuietRunner:
    def check(self):
        if args.cancel.exists():
            raise Cancelled()

    def event(self, *args, **kwargs):
        pass

try:
    outputs = inventory(args.root, CancelFile())
    if args.dest:
        outputs = {name: value for name, value in outputs.items()
                   if not any(fnmatch.fnmatchcase(part, pattern)
                              for part in Path(name).parts for pattern in args.ignore)}
        copy_tree(args.root, args.dest, QuietRunner(), ignore=tuple(args.ignore))
        if inventory(args.dest, CancelFile()) != outputs:
            raise ValueError('Native copy failed content verification')
    result = Path(os.environ['CODEX_OUTPUT_DIR']) / 'inventory.json'
    atomic_json(result, outputs)
    print('SWC_RESULT ' + str(result), flush=True)
except Cancelled:
    raise SystemExit(3)
