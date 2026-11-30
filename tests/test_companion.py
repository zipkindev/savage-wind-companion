import io
import json
import os
from fixture_support import ScratchDirectory
import threading
import unittest
from unittest.mock import patch
import zipfile
from pathlib import Path
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec, utils

from companion.core import Cancelled, Runner, atomic_json, inventory, read_json, runtime_environment
from companion.deployment import deploy, install_launcher, launch, rollback, seed_shader_cache
from companion.extraction import BASE, DLC, load_keys, select, validate_prepared
from companion.releases import choose, download, published_releases, unpack, verify_signature, version_key
from companion.vendor.extract_exefs import partition_entries
from companion.native_inventory import wsl_path
from companion.measurements import preserve_library_pair


class Tests(unittest.TestCase):
    def setUp(self):
        if not os.environ.get('CODEX_TEST_RESULTS_DIR') or '.scratch' not in os.environ.get('TMPDIR', ''):
            self.fail('Tests require the TrueNAS project launcher')
        self.temp = ScratchDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.events = []
        self.runner = Runner(self.root / 'work', self.events.append)

    def test_resume_rehashes_and_invalidation(self):
        out = self.root / 'out'
        count = []
        def action():
            out.mkdir(exist_ok=True)
            (out / 'value').write_text('valid')
            count.append(1)
        self.runner.stage('x', {'version': 1}, out, action)
        self.runner.stage('x', {'version': 1}, out, action)
        self.assertEqual(len(count), 1)
        (out / 'value').write_text('wrong')
        self.runner.stage('x', {'version': 1}, out, action)
        self.assertEqual(len(count), 2)
        self.runner.stage('x', {'version': 2}, out, action)
        self.assertEqual(len(count), 3)

    def test_cleanup_of_derived_outputs_forces_rebuild_after_restart(self):
        import shutil
        out = self.root / 'work/built/extracted'
        calls = []
        def prepare():
            out.mkdir(parents=True, exist_ok=True)
            (out / 'synthetic-output').write_bytes(b'verified synthetic output')
            calls.append(1)
        self.runner.stage('prepare', {'source': 'synthetic'}, out, prepare)
        state_before = self.runner.state_path.read_bytes()
        shutil.rmtree(out)
        out.mkdir()
        restarted = Runner(self.root / 'work', self.events.append)
        self.assertEqual(restarted.state_path.read_bytes(), state_before)
        restarted.stage('prepare', {'source': 'synthetic'}, out, prepare)
        self.assertEqual(len(calls), 2)
        restarted.stage('prepare', {'source': 'synthetic'}, out, prepare)
        self.assertEqual(len(calls), 2)
        self.assertEqual((out / 'synthetic-output').read_bytes(), b'verified synthetic output')

    def test_failed_stage_never_completed(self):
        out = self.root / 'out'
        out.mkdir()
        (out / 'file').write_text('partial')
        def fail():
            raise ValueError('failure')
        with self.assertRaises(ValueError):
            self.runner.stage('x', {}, out, fail)
        self.assertNotIn('x', self.runner.state)
        self.runner.cancel.set()
        with self.assertRaises(Cancelled):
            self.runner.stage('x', {}, out, lambda: None)

    def test_title_and_bktr_checks(self):
        header = bytearray(0xc00)
        record = dict(title_id=BASE, content_type=0)
        self.assertEqual(select([(record, header)], 'base')[0], record)
        with self.assertRaises(ValueError):
            select([(record, header)], 'update')
        header[0x404] = 4
        self.assertEqual(select([(record, header)], 'update')[0], record)
        with self.assertRaises(ValueError):
            select([(record, header)], 'base')
        with self.assertRaises(ValueError):
            select([(dict(title_id=DLC[1], content_type=4), header)], 'dlc1')
        with self.assertRaises(ValueError):
            select([(record, header), (record, header)], 'update')

    def test_truncated_container(self):
        with self.assertRaises(ValueError):
            partition_entries(io.BytesIO(b'PFS0'), 0, 4)

    def test_cartridge_with_bundled_update(self):
        base = bytes(0xc00)
        patch = bytearray(base)
        patch[0x404] = 4
        records = [(dict(title_id=BASE, content_type=0), base),
                   (dict(title_id=BASE, content_type=0), patch),
                   (dict(title_id='01007EF00011E800', content_type=1), base)]
        self.assertEqual(select(records, 'base')[1], base)
        records.append((dict(title_id='0100000000000000', content_type=0), base))
        with self.assertRaises(ValueError):
            select(records, 'base')

    def test_public_dlc_and_user_key_text_formats(self):
        self.assertEqual(select([(dict(title_id=DLC[0], content_type=5), bytes(0xc00))], 'dlc1')[0]['content_type'], 5)
        path = self.root / 'synthetic.keys'
        # Synthetic values, never console keys.
        path.write_text('00' * 16 + '|' + '11' * 16 + '|synthetic label\n', encoding='utf-8-sig')
        self.assertEqual(load_keys(path)['00' * 16], bytes.fromhex('11' * 16))
        path.write_text('test = ' + '22' * 16 + ' # comment\n', encoding='utf-16')
        self.assertEqual(load_keys(path)['test'], bytes.fromhex('22' * 16))

    def test_cancel_stops_running_process(self):
        import sys
        timer = threading.Timer(0.5, self.runner.cancel.set)
        timer.start()
        self.addCleanup(timer.cancel)
        with self.assertRaises(Cancelled):
            self.runner.process([sys.executable, '-c', 'import time; time.sleep(30)'], 'cancel-test')

    def test_inherited_build_hooks_cannot_override_release_toolchain(self):
        with patch.dict(os.environ, {'SAVAGEWIND_CC': 'unreviewed-compiler',
                                     'SAVAGEWIND_DATA_ROOT': 'unrelated-save-folder',
                                     'MNG_TITLE_KEYS': 'private-key-path'}):
            env = runtime_environment()
        self.assertNotIn('SAVAGEWIND_CC', env)
        self.assertNotIn('SAVAGEWIND_DATA_ROOT', env)
        self.assertNotIn('MNG_TITLE_KEYS', env)
        self.assertIn('PATH', env)

    def test_powershell_utf8_bom_configuration(self):
        path = self.root / 'setup.local.json'
        path.write_text(json.dumps({'base': 'synthetic.xci'}), encoding='utf-8-sig')
        self.assertEqual(read_json(path)['base'], 'synthetic.xci')

    def test_native_scratch_path_mapping(self):
        self.assertEqual(wsl_path(r'\\wsl.localhost\SyntheticDistro\mnt\nas\file'),
                         ('SyntheticDistro', '/mnt/nas/file'))
        self.assertEqual(wsl_path(r'\\wsl$\SyntheticDistro\mnt\nas\file'),
                         ('SyntheticDistro', '/mnt/nas/file'))
        self.assertIsNone(wsl_path(r'\\ordinary-server\share\file'))
        self.assertIsNone(wsl_path(r'D:\synthetic\file'))
        with self.assertRaises(ValueError):
            wsl_path(r'\\wsl.localhost\SyntheticDistro\mnt\..\file')

    def release(self, version, pre=False, draft=False):
        return dict(tag_name=version, prerelease=pre, draft=draft, published_at='2026-01-01',
                    assets=[dict(name=f'SavageWind-{version}-windows.zip')])

    def test_release_channels_and_semver(self):
        releases = [self.release('1.0.0-alpha.9', True), self.release('1.0.0-alpha.10', True),
                    self.release('0.9.0'), self.release('2.0.0', draft=True)]
        self.assertEqual(choose(releases, 'preview')['tag_name'], '1.0.0-alpha.10')
        self.assertEqual(choose(releases, 'stable')['tag_name'], '0.9.0')
        self.assertGreater(version_key('1.0.0'), version_key('1.0.0-rc.99'))
        with self.assertRaises(ValueError):
            choose([self.release('1.0.0-alpha.1', True)], 'stable')

    def test_signature_and_tampering(self):
        key = ec.generate_private_key(ec.SECP256R1())
        numbers = key.public_key().public_numbers()
        public = numbers.x.to_bytes(32, 'big') + numbers.y.to_bytes(32, 'big')
        payload = self.root / 'payload'
        payload.write_bytes(b'synthetic public runtime')
        r, s = utils.decode_dss_signature(key.sign(payload.read_bytes(), ec.ECDSA(hashes.SHA256())))
        sig = self.root / 'payload.sig'
        sig.write_text((r.to_bytes(32, 'big') + s.to_bytes(32, 'big')).hex())
        verify_signature(payload, sig, public)
        payload.write_bytes(b'changed')
        with self.assertRaises(InvalidSignature):
            verify_signature(payload, sig, public)

    def test_asset_checksum_failure_does_not_publish_download(self):
        target = self.root / 'download.zip'
        asset = dict(name='synthetic.zip', browser_download_url='https://example.invalid/synthetic',
                     size=4, digest='sha256:' + '00' * 32)
        with patch('companion.releases.request', return_value=io.BytesIO(b'fake')):
            with self.assertRaisesRegex(ValueError, 'checksum'):
                download(asset, target, self.runner)
        self.assertFalse(target.exists())
        self.assertFalse(target.with_suffix('.zip.part').exists())

    def test_release_pagination_does_not_omit_older_stable(self):
        preview = [self.release(f'1.0.0-alpha.{i}', True) for i in range(100)]
        responses = [io.BytesIO(json.dumps(preview).encode()),
                     io.BytesIO(json.dumps([self.release('0.9.0')]).encode())]
        with patch('companion.releases.request', side_effect=responses) as mocked:
            result = choose(published_releases(), 'stable')
        self.assertEqual(result['tag_name'], '0.9.0')
        self.assertIn('page=2', mocked.call_args[0][0])

    def test_zip_traversal_and_windows_paths(self):
        for name in ('../escape', 'C:/escape', 'root/NUL.txt', 'root/dir./file', 'root\\escape'):
            archive = self.root / 'bad.zip'
            with zipfile.ZipFile(archive, 'w') as z:
                z.writestr(name, 'synthetic')
            with self.assertRaises(ValueError):
                unpack(archive, self.root / 'unpack')
        self.assertFalse((self.root / 'escape').exists())

    def test_rollback_preserves_user_data_and_refuses_corruption(self):
        build = self.root / 'Build'
        payload = self.root / 'payload'
        payload.mkdir()
        (payload / 'savagewind.exe').write_text('v1 synthetic')
        (payload / 'nested path').mkdir()
        (payload / 'nested path/ñ synthetic.txt').write_bytes(b'Unicode copy fixture')
        deploy(payload, build, 'v1', self.runner)
        user = build / 'userdata'
        user.mkdir()
        (user / 'save').write_text('keep me')
        (payload / 'savagewind.exe').write_text('v2 synthetic')
        deploy(payload, build, 'v2', self.runner)
        # A game launch adds logs and GPU-specific caches beside the runtime.
        (build / 'versions/v1/runtime/savagewind.log').write_text('runtime-created log')
        rollback(build)
        self.assertEqual(json.loads((build / 'current.json').read_text())['current'], 'v1')
        self.assertEqual((user / 'save').read_text(), 'keep me')
        self.assertEqual((build / 'versions/v1/runtime/nested path/ñ synthetic.txt').read_bytes(), b'Unicode copy fixture')
        (build / 'versions/v2/runtime/savagewind.exe').write_text('corrupted')
        with self.assertRaises(ValueError):
            rollback(build)
        self.assertEqual(json.loads((build / 'current.json').read_text())['current'], 'v1')

    def test_launch_uses_shared_saves_and_isolated_gpu_cache(self):
        build = self.root / 'Build'
        payload = self.root / 'payload'
        payload.mkdir()
        (payload / 'savagewind.exe').write_text('synthetic runtime')
        deploy(payload, build, 'v1', self.runner)
        with patch('companion.deployment.subprocess.Popen') as popen, \
                patch('companion.deployment.gpu_cache_identity', return_value='synthetic-machine-driver'):
            launch(build)
        env = popen.call_args.kwargs['env']
        self.assertEqual(Path(env['SAVAGEWIND_SAVE_DIR']), build / 'userdata/saves')
        self.assertEqual(Path(env['SAVAGEWIND_SETTINGS']), build / 'userdata/savagewind.ini')
        self.assertEqual(Path(env['SAVAGEWIND_CACHE_DIR']), build / 'userdata/cache/synthetic-machine-driver/v1')
        self.assertTrue(Path(env['SAVAGEWIND_CACHE_DIR']).is_dir())

    def test_offline_helpers_preserve_customized_files(self):
        build = self.root / 'Build'
        install_launcher(build)
        install_launcher(build)
        shortcut = build / 'Play Savage Wind.cmd'
        shortcut.write_bytes(b'custom user launcher')
        with self.assertRaisesRegex(ValueError, 'preserved'):
            install_launcher(build)
        self.assertEqual(shortcut.read_bytes(), b'custom user launcher')

    def test_shader_prewarming_excludes_build_cache_and_preserves_live_cache(self):
        source = self.root / 'prepared-cache'
        for name in ('xlate', 'spirv', 'gamecode'):
            (source / name).mkdir(parents=True)
            (source / name / 'synthetic.bin').write_bytes(name.encode())
        (source / 'last-version.txt').write_text('0.6.0-alpha.6\n')
        (source / 'shaders-reset-version.txt').write_text('0.6.0-alpha.6\n')
        build = self.root / 'Build'
        with patch('companion.deployment.gpu_cache_identity', return_value='synthetic-driver'):
            self.assertTrue(seed_shader_cache(source, build, 'v1', 'v0.6.0-alpha.6', self.runner))
            target = build / 'userdata/cache/synthetic-driver/v1'
            self.assertEqual((target / 'spirv/synthetic.bin').read_bytes(), b'spirv')
            self.assertFalse((target / 'gamecode').exists())
            (target / 'spirv/synthetic.bin').write_bytes(b'live cache')
            self.assertFalse(seed_shader_cache(source, build, 'v1', 'v0.6.0-alpha.6', self.runner))
            self.assertEqual((target / 'spirv/synthetic.bin').read_bytes(), b'live cache')
            with self.assertRaisesRegex(ValueError, 'selected release'):
                seed_shader_cache(source, build, 'v2', 'v0.7.0', self.runner)

    def test_byte_different_rebuild_retains_working_version(self):
        payload = self.root / 'payload'
        payload.mkdir()
        (payload / 'savagewind.exe').write_bytes(b'synthetic runtime')
        first = deploy(payload, self.root / 'Build', 'same-input-key', self.runner)
        (payload / 'savagewind.exe').write_bytes(b'compatible byte-different rebuild')
        second = deploy(payload, self.root / 'Build', 'same-input-key', self.runner)
        self.assertNotEqual(first, second)
        self.assertEqual((self.root / 'Build/versions' / first / 'runtime/savagewind.exe').read_bytes(), b'synthetic runtime')
        self.assertEqual(deploy(payload, self.root / 'Build', 'same-input-key', self.runner), second)
        rollback(self.root / 'Build')
        self.assertEqual(read_json(self.root / 'Build/current.json')['current'], first)

    def test_repeat_measurement_preserves_matching_library_pair(self):
        from companion.core import digest
        staged, reference = self.root / 'staged', self.root / 'reference'
        for folder in (staged, reference):
            folder.mkdir()
            (folder / 'swgame.dll').write_bytes(b'original synthetic library')
            (folder / 'swgame.dll.id').write_bytes(b'synthetic compatibility ID')
        before = {name: digest(reference / name) for name in ('swgame.dll', 'swgame.dll.id')}
        result = preserve_library_pair(staged, reference, before, self.root / 'unused')
        self.assertTrue(result['library_and_id_unchanged'])
        (staged / 'swgame.dll').write_bytes(b'compatible synthetic relink')
        result = preserve_library_pair(staged, reference, before, self.root / 'artifacts')
        self.assertTrue(result['restored_verified_pair'])
        self.assertEqual((self.root / 'artifacts/swgame.dll').read_bytes(), b'compatible synthetic relink')
        self.assertEqual({name: digest(staged / name) for name in before}, before)
        (staged / 'swgame.dll.id').write_bytes(b'unexpected ID')
        with self.assertRaisesRegex(ValueError, 'compatibility ID'):
            preserve_library_pair(staged, reference, before, self.root / 'refused')
        self.assertEqual((staged / 'swgame.dll.id').read_bytes(), b'unexpected ID')

    @unittest.skipUnless(os.name == 'nt', 'Windows offline launcher')
    def test_offline_launcher_checks_critical_hashes_without_starting_game(self):
        import subprocess
        build = self.root / 'Build'
        payload = self.root / 'payload'
        (payload / 'extracted').mkdir(parents=True)
        (payload / 'savagewind.exe').write_bytes(b'synthetic executable')
        (payload / 'extracted/swgame.dll').write_bytes(b'synthetic game library')
        (payload / 'extracted/swgame.dll.id').write_text('synthetic ABI ID')
        deploy(payload, build, 'v1', self.runner)
        install_launcher(build)
        args = ['powershell.exe', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
                '-File', str(build / 'Launch Savage Wind.ps1'), '-ValidateOnly']
        good = subprocess.run(args, capture_output=True, text=True)
        self.assertEqual(good.returncode, 0, good.stdout + good.stderr)
        (build / 'versions/v1/runtime/extracted/swgame.dll').write_bytes(b'changed')
        bad = subprocess.run(args, capture_output=True, text=True)
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn('integrity check failed', bad.stdout + bad.stderr)

    def test_prepared_contract_checks_more_than_counts(self):
        root = self.root / 'prepared'
        for dirname in ('exefs', 'romfs/System', 'aoc1/System', 'aoc2/System'):
            (root / dirname).mkdir(parents=True)
        for name in ('main', 'main.npdm', 'rtld', 'sdk', 'subsdk0'):
            (root / 'exefs' / name).write_bytes(b'x')
        with self.assertRaisesRegex(ValueError, 'supported Switch BotW'):
            validate_prepared(root, 0, 0)

    def test_contract_uses_fresh_verified_content_catalog(self):
        root = self.root / 'prepared'
        for dirname in ('exefs', 'romfs/System', 'aoc1/System', 'aoc2/System'):
            (root / dirname).mkdir(parents=True)
        header = bytearray(0x100)
        header[:4] = b'NSO0'
        header[0x40:0x48] = bytes.fromhex('cd57b23fa4bbad65')  # public version identifier, synthetic header
        (root / 'exefs/main').write_bytes(header)
        for name in ('main.npdm', 'rtld', 'sdk', 'subsdk0'):
            (root / 'exefs' / name).write_bytes(b'synthetic')
        (root / 'romfs/System/Version.txt').write_text('1.9.0')
        for i in (1, 2):
            (root / f'aoc{i}/System/AocVersion.txt').write_text('3.0')
        catalog = inventory(root)
        validate_prepared(root, 1, 5, verified_files=catalog)
        catalog['romfs/System/Version.txt'][0] = 4
        with self.assertRaisesRegex(ValueError, 'count/byte total'):
            validate_prepared(root, 1, 5, verified_files=catalog)


if __name__ == '__main__':
    unittest.main()
