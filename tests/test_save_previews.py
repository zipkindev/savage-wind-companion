"""Synthetic save catalog previews; no game resources are required."""
import os
from pathlib import Path
from fixture_support import ScratchDirectory
import unittest

from companion.core import atomic_json
from companion.saves import bundle_previews, list_bundles


class SavePreviewTests(unittest.TestCase):
    def setUp(self):
        self.temp = ScratchDirectory()
        self.addCleanup(self.temp.cleanup)

    def test_existing_bundles_get_slot_previews_without_changing_files(self):
        temporary = self.temp.name
        userdata=Path(temporary)
        bundle_id='a'*32
        bundle=userdata/'save-bundles'/bundle_id
        files=bundle/'files'
        for profile, slot in [('save_0','10'),('save_0','2'),('save_1','0')]:
            folder=files/profile/slot
            folder.mkdir(parents=True)
            (folder/'game_data.sav').write_bytes(b'synthetic save')
            os.utime(folder/'game_data.sav',(1700000000,1700000000))
        # Missing or undecodable screenshots still leave a recognizable slot.
        (files/'save_0/2/caption.jpg').write_bytes(b'synthetic invalid image')
        (files/'save_0/3').mkdir()
        atomic_json(bundle/'bundle.json',dict(id=bundle_id,kind='Backup',created='2026-01-01',files=4,bytes=50,hashes={}))
        before={p:p.read_bytes() for p in bundle.rglob('*') if p.is_file()}
        report=list_bundles(userdata)['bundles'][0]
        self.assertNotIn('hashes',report)
        self.assertEqual([(p['profile'],p['slot']) for p in report['previews']],
                         [('save_0','2'),('save_0','10'),('save_1','0')])
        self.assertEqual(report['previews'][0]['caption'],'save_0/2/caption.jpg')
        self.assertTrue(report['previews'][0]['modified'])
        self.assertEqual(before,{p:p.read_bytes() for p in bundle.rglob('*') if p.is_file()})

    def test_absent_tree_and_linked_slots_are_not_read(self):
        temporary = self.temp.name
        root=Path(temporary)
        self.assertEqual(bundle_previews(root/'missing'),[])
        outside=root/'outside'
        outside.mkdir()
        (outside/'game_data.sav').write_bytes(b'synthetic save')
        profile=root/'files/save_0'
        profile.mkdir(parents=True)
        try:
            (profile/'0').symlink_to(outside,target_is_directory=True)
        except OSError:
            self.skipTest('Creating symbolic links is unavailable')
        self.assertEqual(bundle_previews(root/'files'),[])
