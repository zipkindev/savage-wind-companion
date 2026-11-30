"""Private worker protocol for the Rust launcher; no developer infrastructure required."""
import argparse
import json
import os
from pathlib import Path
import sys
import threading
import time

# This entry also runs directly under an isolated private Python runtime.
sys.path.insert(0,str(Path(__file__).resolve().parent.parent))

def main():
    p=argparse.ArgumentParser()
    p.add_argument('command',choices=('remote-probe','fetch-releases','inspect','setup','save-preview','save-stage','save-install','save-list','save-backup','save-bundle-stage','save-bundle-delete','rollback','repair'))
    p.add_argument('--job',type=Path,required=True)
    args=p.parse_args()
    from companion.core import Cancelled, read_json, atomic_json
    job=read_json(args.job)
    if not job: raise ValueError('Job configuration is unavailable')
    cancel=threading.Event();done=threading.Event()
    def watch():
        while not done.wait(.15):
            if Path(job['cancel_file']).exists():cancel.set()
    threading.Thread(target=watch,daemon=True).start()
    def emit(event): print(json.dumps(event),flush=True)
    def bootup():
        import re
        from companion.core import read_json, digest
        library=Path(job['library']);pointer=read_json(library/'current.json')
        if not pointer or not pointer.get('current'):raise ValueError('Select an installed build first')
        version=pointer['current']
        if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9.+-]*',version): raise ValueError('Invalid build pointer')
        root=library/'versions'/version
        relative='extracted/romfs/Pack/Bootup.pack'
        path=root/'runtime'/relative
        for part in (library,library/'versions',root,root/'runtime',*list(path.parents)[:4],path):
            if part.is_symlink() or part.is_junction(): raise ValueError('Installed game files cannot be links')
        manifest=read_json(root/'companion-manifest.json',{})
        expected=manifest.get('files',{}).get(relative)
        if not expected or not path.is_file() or [path.stat().st_size,digest(path,cancel)]!=expected:
            raise ValueError('Game conversion tables failed verification. Repair the selected build first.')
        return path
    inputs_verified = False
    try:
        if args.command == 'remote-probe':
            from companion.core import Runner
            from companion.remote import probe
            probe(job,Runner(job['work'],emit,cancel))
        elif args.command == 'fetch-releases':
            from companion.core import Runner
            from companion.releases import fetch_releases, published_releases
            report=fetch_releases(published_releases(),job.get('channel','preview'),job['package_directory'],
                                  Runner(job['work'],emit,cancel),job.get('targets'),job.get('release'))
            emit(dict(event='release-packages',packages=report))
        elif args.command in ('inspect','setup'):
            from companion.discovery import select_inputs
            emit(dict(event='key-validation',state='checking',message='Validating keys against selected game content'))
            selected=select_inputs(job,cancel,emit)
            inputs_verified = True
            emit(dict(event='key-validation',state='verified',message='Keys verified against selected game content'))
            emit(dict(event='selection',selection=selected))
            if args.command=='setup':
                from companion.workflow import run
                config=dict(selected,work=job['work'],build=job['library'],hactool=job['hactool'],
                            compiler=job.get('compiler',''),channel=job.get('channel','stable'),release=job.get('release'),native_inventory=False,
                            activate=job.get('activate',True),target=job.get('target'),
                            remote_host=job.get('remote_host') if job.get('remote_build') else None,remote_root=job.get('remote_root'),
                            remote_port=job.get('remote_port'),remote_identity=job.get('remote_identity'),
                            inputs=dict(source=job['source'],keys_folder=job['keys_folder'],
                                        base=selected['base'],update=selected['update'],
                                        dlc=[selected['dlc1'],selected['dlc2']]))
                run(config,emit,cancel)
        elif args.command=='save-preview':
            from companion.saves import describe, find_profiles
            profiles=find_profiles(job['save_source'])
            if len(profiles)>1:
                emit(dict(event='save-candidates',profiles=[str(p) for p in profiles]))
            else:
                report=describe(job['save_source'],bootup())
                report.pop('source_hashes',None)
                emit(dict(event='save-preview',report=report))
        elif args.command=='save-stage':
            from companion.saves import prepare_import
            emit(dict(event='progress',message='Preparing save files'))
            report=prepare_import(job['save_source'],bootup(),job['work'],cancel)
            emit(dict(event='save-stage',report=report))
        elif args.command in ('save-list','save-backup','save-bundle-stage','save-bundle-delete'):
            from companion.saves import list_bundles, backup_bundle, stage_bundle, delete_bundle, migrate_bundles
            userdata=Path(job['library'])/'userdata'
            if args.command=='save-list':
                try: migrate_bundles(userdata,cancel)
                except ValueError as error:
                    if 'Close the running game' not in str(error): raise
            elif args.command=='save-backup': backup_bundle(userdata,cancel)
            elif args.command=='save-bundle-stage':
                report=stage_bundle(userdata,job['bundle_id'],bootup(),job['work'],cancel)
                emit(dict(event='save-stage',report=report))
            elif args.command=='save-bundle-delete': delete_bundle(userdata,job['bundle_id'])
            emit(dict(event='save-bundles',report=list_bundles(userdata)))
        elif args.command=='save-install':
            from companion.saves import install_import
            library=Path(job['library'])
            emit(dict(event='progress',message='Installing save files'))
            result=install_import(job['save_stage'],library/'userdata/saves',library/'userdata/save-backups',cancel)
            emit(dict(event='save-installed',report=result))
            from companion.saves import list_bundles
            emit(dict(event='save-bundles',report=list_bundles(library/'userdata')))
        elif args.command=='rollback':
            from companion.deployment import rollback
            rollback(job['library'])
        elif args.command=='repair':
            from companion.deployment import activate
            library=Path(job['library']);pointer=read_json(library/'current.json')
            activate(library,pointer['current'])
        emit(dict(event='complete',ok=True))
        return 0
    except Cancelled:
        if args.command in ('inspect','setup') and not inputs_verified:
            emit(dict(event='key-validation',state='failed',message='Validation cancelled. Check files again before continuing.'))
        emit(dict(event='error',message='Cancelled. Completed stages and the working installation were preserved.'))
        return 3
    except Exception as error:
        if args.command in ('inspect','setup') and not inputs_verified:
            emit(dict(event='key-validation',state='failed',message='Validation failed. Check the keys, selected title and package integrity.'))
        emit(dict(event='error',message=str(error)))
        return 1
    finally:done.set()

if __name__=='__main__':sys.exit(main())
