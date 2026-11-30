"""Read-only save detection and verified, recoverable import using upstream conversion."""
import json
import os
from pathlib import Path
import shutil
import stat
import time
import uuid
from .core import Cancelled, atomic_json, digest, inventory, lock, read_json
from .folders import candidates
from .vendor import botw_save_convert as converter


def _copy_save_tree(source, target, **options):
    """Retain file timestamps without carrying read-only backup attributes into live saves."""
    shutil.copytree(source,target,**options)
    for directory, folders, files in os.walk(target):
        for path in [Path(directory),*(Path(directory)/name for name in files)]:
            os.chmod(path,path.stat().st_mode | stat.S_IWUSR)


def _rename_save(source, target, cancel=None):
    # Windows readers can briefly retain handles after an antivirus or SMB read.
    for attempt in range(101):
        if cancel and cancel.is_set(): raise Cancelled()
        try:
            source.rename(target)
            return
        except PermissionError as error:
            if os.name!='nt' or getattr(error,'winerror',None) not in (5,32,33) or attempt==100:
                raise
            time.sleep(.1)


def find_profiles(source):
    source = Path(source)
    def looks(root):
        return any(p.is_dir() and p.name.isdigit() and (p/'game_data.sav').is_file() for p in root.iterdir())
    if not source.is_dir() or source.is_symlink() or source.is_junction():
        raise ValueError('Choose a regular save-backup folder')
    if looks(source): return [source]
    return sorted({p.parent.parent for p in candidates(source,{'.sav'})
                   if p.name=='game_data.sav' and p.parent.name.isdigit()})


def find_profile(source):
    roots=find_profiles(source)
    if len(roots)!=1:
        raise ValueError('Choose a folder containing one BotW profile with numbered save slots')
    return roots[0]


def describe(source, bootup=None):
    root = find_profile(source)
    files = inventory(root)
    if len(files)>10000 or sum(v[0] for v in files.values())>4*1024**3 or any(v[0]>128*1024**2 for v in files.values()):
        raise ValueError('Save backup exceeds supported size limits')
    slots, revisions, orders = [], set(), set()
    for path in sorted(root.iterdir()):
        if not path.name.isdigit() or not (path/'game_data.sav').is_file(): continue
        revision, endian, _ = converter.read_entries((path/'game_data.sav').read_bytes())
        revisions.add(revision);orders.add(endian);slots.append(path.name)
    if len(orders)!=1: raise ValueError('Save slots use mixed byte orders; choose a single profile')
    target = converter.Format(str(bootup)) if bootup else None
    # Native Switch saves are copied unchanged; the game handles its own revision migration.
    # A revision difference alone does not justify rewriting the player's flags.
    native = orders=={'<'}
    return dict(root=str(root),slots=slots,files=len(files),bytes=sum(v[0] for v in files.values()),
                format='Switch' if orders=={'<'} else 'Wii U', conversion=not native,
                revisions=sorted(revisions),target_revision=target.revision if target else None,
                source_hashes=files)


def prepare_import(source, bootup, workspace, cancel=None):
    report = describe(source,bootup)
    root=Path(report['root']);workspace=Path(workspace)
    workspace.mkdir(parents=True,exist_ok=True)
    stage=workspace/('save-import-'+uuid.uuid4().hex)
    stage.mkdir(); target=stage/'save_0';target.mkdir()
    try:
        if cancel and cancel.is_set(): raise Cancelled()
        if report['conversion']:
            fmt=converter.Format(str(bootup))
            _,results=converter.convert_profile(str(root),str(target),fmt,'<',None,'convert',False,dry_run=True)
            for relative,data in results.items():
                if cancel and cancel.is_set(): raise Cancelled()
                path=target/relative;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
            # Validate every converted flag file, not just the output directory.
            for path in target.rglob('*.sav'):
                if path.name not in fmt.files: continue
                revision,endian,_=converter.read_entries(path.read_bytes())
                if endian!='<' or revision!=fmt.revision: raise ValueError('Converted save validation failed')
        else:
            _copy_save_tree(root,target,dirs_exist_ok=True)
            if inventory(target,cancel)!=report['source_hashes']: raise ValueError('Save copy verification failed')
        if inventory(root,cancel)!=report['source_hashes']: raise ValueError('Source saves changed during import')
        hashes=inventory(stage,cancel)
        # Keep metadata outside the future runtime save directory.
        atomic_json(stage.with_suffix('.json'),dict(hashes=hashes,source=report))
        return dict(stage=str(stage),slots=report['slots'],files=report['files'],format=report['format'],conversion=report['conversion'])
    except BaseException:
        shutil.rmtree(stage,ignore_errors=True);raise


def install_import(stage, save_root, backup_root, cancel=None):
    stage,save_root,backup_root=Path(stage),Path(save_root),Path(backup_root)
    record=read_json(stage.with_suffix('.json'))
    if not record or inventory(stage,cancel)!=record['hashes']: raise ValueError('Staged save import failed verification')
    save_root.parent.mkdir(parents=True,exist_ok=True)
    with lock(save_root.parent/'.companion-save.lock'):
        # Upstream holds this OS lock while a game uses the save root.
        from .save_lock import runtime_save_lock
        with runtime_save_lock(save_root):
            if cancel and cancel.is_set(): raise Cancelled()
            bundle = record.get('bundle_id')
            if not bundle:
                bundle = _snapshot(stage, save_root.parent, 'Import', cancel, record.get('source', {}))
            if save_root.exists() and inventory(save_root,cancel):
                _snapshot(save_root, save_root.parent, 'Backup', cancel)
            backup_root.mkdir(parents=True,exist_ok=True)
            name='save-'+time.strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8]
            backup=backup_root/name
            if save_root.exists():
                if save_root.is_symlink() or save_root.is_junction(): raise ValueError('Save folder cannot be a link')
                inventory(save_root,cancel)
                # Backup next to saves first: same-filesystem rename keeps rollback reliable.
                retained=save_root.with_name(save_root.name+'.before-'+name)
                _rename_save(save_root,retained,cancel)
            else: retained=None
            try:
                # Staging can be on another drive; copy and verify before the final rename.
                incoming=save_root.with_name(save_root.name+'.incoming-'+uuid.uuid4().hex)
                _copy_save_tree(stage,incoming)
                if inventory(incoming,cancel)!=record['hashes']: raise ValueError('Save installation copy failed verification')
                if cancel and cancel.is_set(): raise Cancelled()
                _rename_save(incoming,save_root,cancel)
                atomic_json(save_root.parent/'active-save-bundle.json', dict(id=bundle))
            except BaseException:
                if not incoming.exists() and save_root.exists():
                    shutil.rmtree(save_root)

                if retained and not save_root.exists(): _rename_save(retained,save_root)
                if 'incoming' in locals() and incoming.exists():
                    shutil.rmtree(incoming,ignore_errors=True)
                raise
            if retained:
                # The atomic retained backup is authoritative if optional archive copying fails.
                try: _rename_save(retained,backup)
                except OSError: backup=retained
            shutil.rmtree(stage);stage.with_suffix('.json').unlink(missing_ok=True)
            return dict(backup=str(backup) if retained else None,imported=True,bundle_id=bundle)


def _bundle_root(userdata, bundle_id):
    import re
    if not isinstance(bundle_id,str) or not re.fullmatch(r'[a-f0-9]{32}',bundle_id):
        raise ValueError('Invalid save bundle')
    root=Path(userdata)/'save-bundles'/bundle_id
    for path in (Path(userdata), root.parent, root):
        if path.is_symlink() or path.is_junction(): raise ValueError('Save bundle folders cannot be links')
    return root


def _snapshot(source, userdata, kind, cancel=None, report=None):
    source=Path(source);before=inventory(source,cancel)
    if not before: raise ValueError('There are no save files to retain')
    bundle_id=uuid.uuid4().hex;root=_bundle_root(userdata,bundle_id)
    root.mkdir(parents=True)
    try:
        _copy_save_tree(source,root/'files')
        if inventory(root/'files',cancel)!=before or inventory(source,cancel)!=before:
            raise ValueError('Save files changed while creating the bundle')
        details=report or {}
        atomic_json(root/'bundle.json',dict(id=bundle_id,kind=kind,
            created=time.strftime('%Y-%m-%d %H:%M:%S'),files=len(before),
            bytes=sum(v[0] for v in before.values()),hashes=before,
            format=details.get('format'),slots=details.get('slots',[]),
            conversion=details.get('conversion',False)))
        return bundle_id
    except BaseException:
        shutil.rmtree(root,ignore_errors=True);raise


def bundle_previews(root):
    """Describe retained slots without modifying saves or interpreting unknown flags."""
    root=Path(root)
    previews=[]
    if not root.is_dir() or root.is_symlink() or root.is_junction(): return previews
    for profile in sorted(root.iterdir()):
        if not profile.name.startswith('save_') or not profile.is_dir() or profile.is_symlink() or profile.is_junction(): continue
        for slot in sorted(profile.iterdir(),key=lambda p: (int(p.name) if p.name.isdigit() else -1,p.name)):
            if not slot.name.isdigit() or not slot.is_dir() or slot.is_symlink() or slot.is_junction(): continue
            save=slot/'game_data.sav'
            try:
                if not save.is_file() or save.is_symlink() or save.is_junction(): continue
                modified=time.strftime('%Y-%m-%d %H:%M:%S',time.localtime(save.stat().st_mtime))
            except (OSError,ValueError,OverflowError):
                continue
            previews.append(dict(profile=profile.name,slot=slot.name,modified=modified,
                                 caption=(slot/'caption.jpg').relative_to(root).as_posix()))
    return previews


def list_bundles(userdata):
    userdata=Path(userdata);root=userdata/'save-bundles'
    if root.is_symlink() or root.is_junction(): raise ValueError('Save bundle folders cannot be links')
    bundles=[]
    if root.is_dir():
        for entry in root.iterdir():
            folder=_bundle_root(userdata,entry.name)
            if not folder.is_dir(): continue
            record=read_json(folder/'bundle.json')
            if record and record.get('id')==entry.name:
                details={k:v for k,v in record.items() if k!='hashes'}
                try: details['previews']=bundle_previews(folder/'files')
                except OSError: details['previews']=[]
                bundles.append(details)
    return dict(active=read_json(userdata/'active-save-bundle.json',{}).get('id'),
                bundles=sorted(bundles,key=lambda b:(b['created'],b['id']),reverse=True))


def backup_bundle(userdata, cancel=None):
    from .save_lock import runtime_save_lock
    userdata=Path(userdata)
    with lock(userdata/'.companion-save.lock'), runtime_save_lock(userdata/'saves'):
        return _snapshot(userdata/'saves',userdata,'Backup',cancel)


def stage_bundle(userdata, bundle_id, bootup, workspace, cancel=None):
    userdata=Path(userdata)
    with lock(userdata/'.companion-save.lock'):
        root=_bundle_root(userdata,bundle_id);record=read_json(root/'bundle.json')
        if not record or inventory(root/'files',cancel)!=record['hashes']:
            raise ValueError('Save bundle failed verification')
        workspace=Path(workspace);workspace.mkdir(parents=True,exist_ok=True)
        stage=workspace/('save-import-'+uuid.uuid4().hex)
        _copy_save_tree(root/'files',stage)
        converted=False;slots=[]
        try:
            profiles=[p for p in (root/'files').iterdir() if p.is_dir() and p.name.startswith('save_')]
            if not profiles: raise ValueError('Save bundle contains no runtime profiles')
            for profile in profiles:
                report=prepare_import(profile,bootup,workspace,cancel)
                prepared=Path(report['stage'])
                try:
                    slots.extend(report['slots'])
                    if report['conversion']:
                        converted=True
                        shutil.rmtree(stage/profile.name)
                        _copy_save_tree(prepared/'save_0',stage/profile.name)
                finally:
                    shutil.rmtree(prepared);prepared.with_suffix('.json').unlink(missing_ok=True)
            manifest=dict(hashes=inventory(stage,cancel),source=dict(format='Switch',slots=slots,conversion=converted))
            if not converted: manifest['bundle_id']=bundle_id
            atomic_json(stage.with_suffix('.json'),manifest)
            return dict(stage=str(stage),slots=slots,files=len(manifest['hashes']),format='Switch',conversion=converted)
        except BaseException:
            shutil.rmtree(stage,ignore_errors=True);raise



def delete_bundle(userdata, bundle_id):
    userdata=Path(userdata)
    with lock(userdata/'.companion-save.lock'):
        if read_json(userdata/'active-save-bundle.json',{}).get('id')==bundle_id:
            raise ValueError('Restore another bundle before deleting the active bundle')
        root=_bundle_root(userdata,bundle_id)
        if not read_json(root/'bundle.json'): raise ValueError('Save bundle is unavailable')
        inventory(root)
        shutil.rmtree(root)


def migrate_bundles(userdata, cancel=None):
    """Retain saves and older Companion backups once when upgrading the catalog."""
    from .save_lock import runtime_save_lock
    userdata=Path(userdata)
    with lock(userdata/'.companion-save.lock'):
        record=read_json(userdata/'save-bundle-migration.json',dict(backups=[]))
        done=set(record.get('backups',[]))
        backups=userdata/'save-backups'
        if backups.is_symlink() or backups.is_junction(): raise ValueError('Save backup folders cannot be links')
        if backups.is_dir():
            for folder in sorted(backups.iterdir()):
                if folder.name not in done and folder.is_dir():
                    hashes=inventory(folder,cancel)
                    if not hashes: continue
                    root=userdata/'save-bundles'
                    records=[read_json(_bundle_root(userdata,p.name)/'bundle.json',{}) for p in root.iterdir()] if root.is_dir() else []
                    if not any(r.get('kind')=='Backup' and r.get('hashes')==hashes for r in records):
                        _snapshot(folder,userdata,'Backup',cancel)
                    done.add(folder.name)
                    atomic_json(userdata/'save-bundle-migration.json',dict(backups=sorted(done)))
        saves=userdata/'saves'
        if not (userdata/'active-save-bundle.json').exists() and saves.is_dir() and inventory(saves,cancel):
            with runtime_save_lock(saves):
                bundle=_snapshot(saves,userdata,'Current saves',cancel)
                atomic_json(userdata/'active-save-bundle.json',dict(id=bundle))
