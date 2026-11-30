"""Synthetic coverage for managed setup, input routing and save import."""
import io
import shutil
import json
import os
from pathlib import Path
import struct
from fixture_support import ScratchDirectory
from concurrent.futures import ThreadPoolExecutor
import threading
import unittest
from unittest.mock import patch
from types import SimpleNamespace
from companion.core import Cancelled, Runner, copy_tree, inventory, lock
from companion.deployment import deploy_parts
from companion.discovery import BUILD_ID, select_inputs
from companion.saves import describe, prepare_import, install_import
from companion.save_lock import runtime_save_lock
from companion.vendor import botw_save_convert as converter

class StandaloneTests(unittest.TestCase):
    def setUp(self):
        self.assertTrue(os.environ.get('CODEX_TEST_RESULTS_DIR'))
        self.temp=ScratchDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
    def test_inventory_filters_runtime_extras_and_checks_cancellation(self):
        root=self.root/'payload';(root/'nested').mkdir(parents=True)
        (root/'nested/data').write_bytes(b'verified payload')
        (root/'runtime.log').write_bytes(b'runtime-generated log')
        full=inventory(root)
        self.assertEqual(inventory(root,required_files=['nested/data']),{'nested/data':full['nested/data']})
        cancel=threading.Event();cancel.set()
        with self.assertRaises(Cancelled):inventory(root,cancel)
    def test_inventory_rejects_link_escape(self):
        root=self.root/'payload';root.mkdir()
        outside=self.root/'outside';outside.write_bytes(b'never traverse')
        try:(root/'escape').symlink_to(outside)
        except (OSError,NotImplementedError):self.skipTest('Storage does not support creating synthetic links')
        with self.assertRaises(ValueError):inventory(root)
    def test_inventory_cancels_inflight_reads_and_joins_workers(self):
        root=self.root/'payload';root.mkdir()
        for index in range(24):(root/str(index)).write_bytes(b'unchanged')
        started=threading.Event();cancel=threading.Event();guard=threading.Lock()
        active=0
        def reading(path,token):
            nonlocal active
            with guard:active+=1
            started.set()
            try:
                while not token.is_set():cancel.wait(.01)
                raise Cancelled()
            finally:
                with guard:active-=1
        with patch('companion.core.digest',side_effect=reading),ThreadPoolExecutor(max_workers=1) as pool:
            job=pool.submit(inventory,root,cancel)
            try:
                self.assertTrue(started.wait(3))
            finally:cancel.set()
            with self.assertRaises(Cancelled):job.result(timeout=3)
        self.assertEqual(active,0)
        self.assertTrue(all(p.read_bytes()==b'unchanged' for p in root.iterdir()))
    def test_filtered_deployment_copy_preserves_assets_and_omits_work_files(self):
        source=self.root/'source';(source/'.gamebuild').mkdir(parents=True)
        (source/'nested').mkdir()
        files={'nested/caf\u00e9.bin':b'asset','dialogue.log.bfstm':b'game sound',
               '.gamebuild/temporary.o':b'object','prepare.log':b'diagnostic'}
        for name,data in files.items():(source/name).write_bytes(data)
        destination=self.root/'destination';runner=Runner(self.root/'work',lambda event:None)
        copy_tree(source,destination,runner,ignore=('.gamebuild','*.log'))
        self.assertEqual(set(inventory(destination)),{'nested/caf\u00e9.bin','dialogue.log.bfstm'})
        self.assertTrue(all((source/name).read_bytes()==data for name,data in files.items()))
    def profile(self,endian='<',revision=1):
        root=self.root/'source';(root/'0').mkdir(parents=True)
        blob=struct.pack(endian+'III',revision,0xffffffff,1)+struct.pack(endian+'II',10,42)+b'\xff'*4
        (root/'0/game_data.sav').write_bytes(blob)
        (root/'0/caption.jpg').write_bytes(b'synthetic picture')
        (root/'album').mkdir();(root/'album/photo.jpg').write_bytes(b'synthetic album')
        return root
    def test_native_profile_copy_and_wrapping(self):
        source=self.profile();before=inventory(source)
        report=describe(source)
        self.assertEqual(report['format'],'Switch');self.assertFalse(report['conversion'])
        prepared=prepare_import(source,None,self.root/'work')
        self.assertEqual(inventory(Path(prepared['stage'])/'save_0'),before)
        self.assertEqual(inventory(source),before)
    def test_save_root_and_nested_bundle_detection(self):
        from companion.saves import find_profile, find_profiles
        source=self.profile()
        for relative in ['save/save_0','bundle/save/save_0','multiple/first/save_0']:
            destination=self.root/relative
            shutil.copytree(source,destination)
            self.assertEqual(find_profile(destination.parent),destination)
        shutil.copytree(source,self.root/'multiple/second/save_0')
        self.assertEqual(len(find_profiles(self.root/'multiple')),2)
        with self.assertRaises(ValueError):find_profile(self.root/'multiple')
    def test_read_only_backup_attributes_are_not_installed(self):
        import stat
        source=self.profile();file=source/'0/game_data.sav'
        file.chmod(stat.S_IREAD)
        try:
            before=inventory(source)
            report=prepare_import(source,None,self.root/'work')
            target=self.root/'userdata/saves'
            install_import(report['stage'],target,self.root/'userdata/save-backups')
            self.assertEqual(inventory(target/'save_0'),before)
            self.assertTrue((target/'save_0/0/game_data.sav').stat().st_mode & stat.S_IWUSR)
        finally:file.chmod(stat.S_IREAD|stat.S_IWRITE)
    def test_native_switch_revision_difference_is_a_direct_copy(self):
        source=self.profile('<',1);before=inventory(source)
        fmt=SimpleNamespace(revision=2)
        with patch('companion.saves.converter.Format',return_value=fmt):
            report=prepare_import(source,self.root/'synthetic.pack',self.root/'work')
        self.assertFalse(report['conversion'])
        self.assertEqual(inventory(Path(report['stage'])/'save_0'),before)
        self.assertEqual(inventory(source),before)
    def test_conversion_uses_target_table_and_preserves_values(self):
        source=self.profile('>',1);before=inventory(source)
        (source/'tracker').mkdir()
        (source/'tracker/00.sav').write_bytes(bytes(range(16)))
        before=inventory(source)
        fmt=SimpleNamespace(revision=2,files={'game_data.sav':[10,20]},flags={10:converter.Flag('synthetic',10,'s32',1,0),20:converter.Flag('added',20,'s32',1,7)})
        with patch('companion.saves.converter.Format',return_value=fmt):
            report=prepare_import(source,self.root/'synthetic.pack',self.root/'work')
        self.assertTrue(report['conversion'])
        rev,endian,values=converter.read_entries((Path(report['stage'])/'save_0/0/game_data.sav').read_bytes())
        self.assertEqual((rev,endian),(2,'<'));self.assertEqual(struct.unpack('<I',values[10][0])[0],42)
        self.assertEqual(struct.unpack('<I',values[20][0])[0],7)
        self.assertEqual((Path(report['stage'])/'save_0/tracker/00.sav').read_bytes(),converter.convert_tracker(bytes(range(16))))
        self.assertEqual(inventory(source),before)
    def test_import_retains_previous_saves_and_source(self):
        source=self.profile();before=inventory(source)
        target=self.root/'userdata/saves';target.mkdir(parents=True);(target/'existing').write_bytes(b'old save')
        prepared=prepare_import(source,None,self.root/'work')
        result=install_import(prepared['stage'],target,self.root/'userdata/save-backups')
        self.assertEqual((Path(result['backup'])/'existing').read_bytes(),b'old save')
        self.assertEqual(inventory(target/'save_0'),before);self.assertEqual(inventory(source),before)
    def test_import_backup_restore_and_delete_bundles(self):
        from companion.saves import list_bundles, backup_bundle, stage_bundle, delete_bundle
        source=self.profile();target=self.root/'userdata/saves'
        report=prepare_import(source,None,self.root/'work')
        imported=install_import(report['stage'],target,self.root/'userdata/save-backups')['bundle_id']
        initial=inventory(target)
        self.assertEqual(list_bundles(target.parent)['active'],imported)
        (target/'progress').write_bytes(b'new progress')
        progressed=inventory(target)
        backup=backup_bundle(target.parent)
        staged=stage_bundle(target.parent,imported,None,self.root/'work')
        install_import(staged['stage'],target,self.root/'userdata/save-backups')
        self.assertEqual(inventory(target),initial)
        self.assertTrue(any(b['id']==backup and b['kind']=='Backup' for b in list_bundles(target.parent)['bundles']))
        with self.assertRaises(ValueError):delete_bundle(target.parent,imported)
        staged=stage_bundle(target.parent,backup,None,self.root/'work')
        install_import(staged['stage'],target,self.root/'userdata/save-backups')
        self.assertEqual(inventory(target),progressed)
        delete_bundle(target.parent,imported)
        self.assertNotIn(imported,[b['id'] for b in list_bundles(target.parent)['bundles']])
        self.assertEqual(inventory(target),progressed)
        with self.assertRaises(ValueError):delete_bundle(target.parent,'../saves')
    def test_older_backups_become_bundles_once(self):
        from companion.saves import migrate_bundles, list_bundles
        source=self.profile();userdata=self.root/'userdata'
        shutil.copytree(source,userdata/'saves/save_0')
        shutil.copytree(source,userdata/'save-backups/old-backup/save_0')
        migrate_bundles(userdata)
        catalog=list_bundles(userdata)
        self.assertEqual(len(catalog['bundles']),2)
        self.assertIsNotNone(catalog['active'])
        migrate_bundles(userdata)
        self.assertEqual(list_bundles(userdata),catalog)
    def test_retained_import_backup_is_not_duplicated_on_restart(self):
        from companion.saves import migrate_bundles, list_bundles
        source=self.profile();userdata=self.root/'userdata'
        shutil.copytree(source,userdata/'saves/save_0')
        stage=prepare_import(source,None,self.root/'work')
        install_import(stage['stage'],userdata/'saves',userdata/'save-backups')
        before=list_bundles(userdata)
        migrate_bundles(userdata)
        self.assertEqual(list_bundles(userdata),before)
    def test_failed_active_pointer_write_restores_previous_saves(self):
        source=self.profile();target=self.root/'userdata/saves'
        target.mkdir(parents=True);(target/'keep').write_bytes(b'original')
        report=prepare_import(source,None,self.root/'work')
        import companion.saves as saves
        write=saves.atomic_json
        def fail_active(path,value):
            if Path(path).name=='active-save-bundle.json': raise OSError('synthetic metadata failure')
            return write(path,value)
        with patch('companion.saves.atomic_json',side_effect=fail_active):
            with self.assertRaises(OSError):install_import(report['stage'],target,self.root/'userdata/save-backups')
        self.assertEqual((target/'keep').read_bytes(),b'original')
    def test_tampered_bundle_cannot_replace_current_saves(self):
        from companion.saves import stage_bundle
        source=self.profile();target=self.root/'userdata/saves'
        report=prepare_import(source,None,self.root/'work')
        bundle=install_import(report['stage'],target,self.root/'userdata/save-backups')['bundle_id']
        before=inventory(target)
        (target.parent/'save-bundles'/bundle/'files/save_0/0/game_data.sav').write_bytes(b'corrupt')
        with self.assertRaises(ValueError):stage_bundle(target.parent,bundle,None,self.root/'work')
        self.assertEqual(inventory(target),before)
    def test_modified_stage_cannot_replace_saves(self):
        source=self.profile();prepared=prepare_import(source,None,self.root/'work')
        (Path(prepared['stage'])/'save_0/0/game_data.sav').write_bytes(b'corrupt')
        target=self.root/'saves';target.mkdir();(target/'existing').write_bytes(b'keep')
        with self.assertRaises(ValueError):install_import(prepared['stage'],target,self.root/'backups')
        self.assertEqual((target/'existing').read_bytes(),b'keep')
    def test_running_game_lock_prevents_import(self):
        source=self.profile();prepared=prepare_import(source,None,self.root/'work');target=self.root/'saves'
        with runtime_save_lock(target):
            with self.assertRaises(ValueError):install_import(prepared['stage'],target,self.root/'backups')
        self.assertFalse(target.exists())
    def test_cancelled_conversion_preserves_sources(self):
        source=self.profile();before=inventory(source);cancel=threading.Event();cancel.set()
        with self.assertRaises(Cancelled):prepare_import(source,None,self.root/'work',cancel)
        self.assertEqual(inventory(source),before)
    def test_multiple_profiles_need_a_more_specific_folder(self):
        source=self.profile();second=self.root/'other/0';second.mkdir(parents=True)
        (second/'game_data.sav').write_bytes((source/'0/game_data.sav').read_bytes())
        with self.assertRaises(ValueError):describe(self.root)
    def test_os_lock_releases_without_deleting_pid_file(self):
        path=self.root/'operation.lock'
        with lock(path):
            with self.assertRaises(ValueError):
                with lock(path):pass
        self.assertTrue(path.exists())
        with lock(path):pass
    def test_dlc_overrides_are_routed_by_content_not_picker_order(self):
        folder=self.root/'games';folder.mkdir();keys=self.root/'keys';keys.mkdir();(keys/'prod.keys').write_text('header_key = '+bytes(range(32)).hex()+'\n')
        paths={role:folder/(role+'.nsp') for role in ('base','update','dlc1','dlc2')}
        for path in paths.values():path.touch()
        def inspect(path,keys,role):
            if Path(path).stem!=role:raise ValueError('wrong content')
            return dict(name=role+'.nca'),bytes(0xc00),{}
        settings=dict(source=str(folder),keys_folder=str(keys),dlc=[str(paths['dlc2']),str(paths['dlc1'])])
        with patch('companion.discovery.inspect',side_effect=inspect),patch('companion.discovery.program_id',return_value=BUILD_ID),patch('companion.discovery.validate_content_key'),patch('companion.discovery.title_metadata',return_value={'revision':0}):
            selected=select_inputs(settings)
        self.assertEqual(selected['dlc1'],str(paths['dlc1']));self.assertEqual(selected['dlc2'],str(paths['dlc2']))
    def test_direct_deployment_and_rollback_keep_saves_separate(self):
        runtime=self.root/'runtime';runtime.mkdir();(runtime/'savagewind.exe').write_bytes(b'synthetic')
        extracted=self.root/'game';extracted.mkdir();(extracted/'swgame.dll').write_bytes(b'library');(extracted/'swgame.dll.id').write_bytes(b'id')
        library=self.root/'library';runner=Runner(self.root/'work')
        version=deploy_parts(runtime,extracted,library,'synthetic-v1',runner)
        self.assertEqual(version,'synthetic-v1');self.assertTrue((library/'versions'/version/'runtime/extracted/swgame.dll').is_file())
        self.assertFalse((runner.work/'payload').exists())
    def test_new_build_preserves_default_and_update_retains_rollback(self):
        from companion.core import read_json
        from companion.deployment import rollback
        runtime=self.root/'runtime';runtime.mkdir();(runtime/'savagewind.exe').write_bytes(b'synthetic runtime')
        extracted=self.root/'extracted';extracted.mkdir();(extracted/'swgame.dll').write_bytes(b'synthetic game')
        library=self.root/'library';runner=Runner(self.root/'work')
        deploy_parts(runtime,extracted,library,'old',runner)
        original=read_json(library/'current.json')
        deploy_parts(runtime,extracted,library,'new',runner,make_current=False)
        self.assertEqual(read_json(library/'current.json'),original)
        self.assertTrue((library/'versions/new/runtime/savagewind.exe').is_file())
        # Reusing an existing build still checks its actual bytes without activation.
        (library/'versions/new/runtime/savagewind.exe').write_bytes(b'tampered')
        with self.assertRaises(ValueError):
            deploy_parts(runtime,extracted,library,'new',runner,make_current=False)
        self.assertEqual(read_json(library/'current.json'),original)
        (library/'versions/new/runtime/savagewind.exe').write_bytes(b'synthetic runtime')
        deploy_parts(runtime,extracted,library,'new',runner)
        self.assertEqual(read_json(library/'current.json'),dict(current='new',previous='old'))
        rollback(library)
        self.assertEqual(read_json(library/'current.json')['current'],'old')

    def test_workflow_prepares_verified_tree_in_place(self):
        from companion.workflow import run
        work=self.root/'nested/work';library=self.root/'library'
        archive=self.root/'release.zip';archive.write_bytes(b'synthetic signed release')
        signature=self.root/'release.sig';signature.write_bytes(b'synthetic signature')
        runtime=self.root/'release';runtime.mkdir();(runtime/'savagewind.exe').write_bytes(b'synthetic runtime')
        release=dict(tag_name='v0.7.0-beta.1',prerelease=True,draft=False,published_at='synthetic',assets=[dict(name='SavageWind-0.7.0-beta.1-windows.zip'),dict(name='SavageWind-0.7.0-beta.1-windows.zip.sig')])
        def extracted(config,runner,prepared):
            self.assertEqual(prepared,work/'built/extracted')
            for name in ('exefs','romfs','aoc1','aoc2'):
                (prepared/name).mkdir(parents=True);(prepared/name/'synthetic').write_bytes(b'game fixture')
            return inventory(prepared)
        original_process=Runner.process
        def prepare(runner,args,*unused,**kwargs):
            if '--prepare' not in args:
                return original_process(runner,args,*unused,**kwargs)
            self.assertEqual(args[-1],work/'built/extracted')
            (args[-1]/'swgame.dll').write_bytes(b'synthetic library')
            (args[-1]/'swgame.dll.id').write_bytes(b'synthetic id')
            return ''
        from companion.targets import TARGETS
        with patch('companion.workflow.preflight'),patch('companion.workflow.require_native',return_value=TARGETS['windows-x64']),patch('companion.workflow.host_target',return_value='windows-x64'),patch('companion.workflow.published_releases',return_value=[release]),patch('companion.workflow.fetch_package',return_value=(archive,'ecdsa-p256')),patch('companion.workflow.unpack',return_value=runtime),patch('companion.workflow.extract',side_effect=extracted),patch('companion.workflow.validate_prepared'),patch('companion.workflow.seed_shader_cache'),patch('companion.workflow.install_launcher'),patch.object(Runner,'process',new=prepare):
            inputs=dict(source='synthetic-games',keys_folder='synthetic-keys',base='base.nsp',update='update.nsp',dlc=['dlc1.nsp','dlc2.nsp'])
            report=run(dict(work=str(work),build=str(library),channel='preview',activate=False,inputs=inputs),lambda event:None)
        from companion.core import read_json
        self.assertEqual(read_json(library/'versions'/report['version']/'companion-inputs.json'),inputs)
        self.assertFalse((library/'current.json').exists())
        self.assertEqual(report['release'],'v0.7.0-beta.1')
        self.assertTrue((library/'versions'/report['version']/'runtime/extracted/swgame.dll').is_file())
        self.assertTrue((work/'built/extracted/romfs/synthetic').is_file())
        self.assertFalse((work/'payload').exists())
    def test_interrupted_owned_deployment_resumes_and_unknown_stage_is_preserved(self):
        runtime=self.root/'runtime';runtime.mkdir();(runtime/'savagewind.exe').write_bytes(b'synthetic')
        extracted=self.root/'game';extracted.mkdir();(extracted/'swgame.dll').write_bytes(b'library');(extracted/'swgame.dll.id').write_bytes(b'id')
        library=self.root/'library';runner=Runner(self.root/'work',lambda event:None)
        with patch('companion.deployment.copy_tree',side_effect=Cancelled):
            with self.assertRaises(Cancelled):deploy_parts(runtime,extracted,library,'synthetic-v1',runner)
        self.assertTrue((library/'versions/synthetic-v1.partial/companion-stage.json').is_file())
        self.assertEqual(deploy_parts(runtime,extracted,library,'synthetic-v1',runner),'synthetic-v1')
        unknown=library/'versions/synthetic-v2.partial';unknown.mkdir();(unknown/'keep').write_bytes(b'unknown')
        with self.assertRaises(ValueError):deploy_parts(runtime,extracted,library,'synthetic-v2',runner)
        self.assertEqual((unknown/'keep').read_bytes(),b'unknown')
