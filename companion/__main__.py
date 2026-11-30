import argparse
import json
import signal
import sys
import threading
from pathlib import Path

from . import ABOUT
from .core import Cancelled


def main():
    p = argparse.ArgumentParser(description='Savage Wind Companion — independent setup')
    sub = p.add_subparsers(dest='command')
    for name in ('setup', 'inspect', 'remote-probe'):
        child = sub.add_parser(name)
        child.add_argument('--config', type=Path, required=True, help='private local JSON configuration')
    for name in ('launch', 'rollback', 'install-launcher'):
        child = sub.add_parser(name)
        child.add_argument('--build', type=Path, required=True)
    sub.add_parser('about')
    fetch = sub.add_parser('fetch-releases', help='download verified upstream packages for any device')
    fetch.add_argument('--directory', type=Path, required=True)
    fetch.add_argument('--channel', choices=('stable', 'preview'), default='preview')
    fetch.add_argument('--release')
    from .targets import TARGETS
    fetch.add_argument('--target', action='append', choices=tuple(TARGETS),
                       help='repeat to select targets; omitted downloads all targets')
    sub.add_parser('gui').add_argument('--config', type=Path)
    args = p.parse_args()
    cancel = threading.Event()
    signal.signal(signal.SIGINT, lambda *_: cancel.set())
    if hasattr(signal, 'SIGBREAK'):
        signal.signal(signal.SIGBREAK, lambda *_: cancel.set())
    try:
        if args.command in (None, 'gui'):
            from .gui import main as gui
            gui(getattr(args, 'config', None))
        elif args.command == 'about':
            print(ABOUT)
        elif args.command == 'fetch-releases':
            from .core import Runner
            from .releases import fetch_releases, published_releases
            report = fetch_releases(published_releases(), args.channel, args.directory,
                                    Runner(args.directory / 'work', cancel=cancel),
                                    args.target, args.release)
            print(json.dumps(report))
        elif args.command == 'setup':
            from .workflow import run
            run(json.loads(args.config.read_text(encoding='utf-8-sig')), cancel=cancel)
        elif args.command == 'remote-probe':
            from .core import Runner
            from .remote import probe
            config = json.loads(args.config.read_text(encoding='utf-8-sig'))
            probe(config, Runner(config['work'], cancel=cancel))
        elif args.command == 'inspect':
            from .extraction import inspect, load_keys
            config = json.loads(args.config.read_text(encoding='utf-8-sig'))
            keys = load_keys(Path(config['keys']))
            keys['__title_keys_path__'] = str(Path(config['keys']).with_name('title.keys'))
            for role in ('base', 'update', 'dlc1', 'dlc2'):
                record, _, _ = inspect(config[role], keys, role)
                print(json.dumps(dict(role=role, content=record)))
        else:
            from .deployment import install_launcher, launch, rollback
            if args.command == 'install-launcher':
                from .targets import host_target
                install_launcher(args.build, host_target())
            else:
                {'launch': launch, 'rollback': rollback}[args.command](args.build)
        return 0
    except Cancelled:
        print(json.dumps(dict(event='end', ok=False, cancelled=True)), flush=True)
        return 3
    except Exception as e:
        print(json.dumps(dict(event='error', message=str(e))), flush=True)
        return 1


if __name__ == '__main__':
    sys.exit(main())
