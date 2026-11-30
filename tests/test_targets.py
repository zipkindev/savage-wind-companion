import hashlib
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import unittest
from unittest.mock import patch
import zipfile

from fixture_support import ScratchDirectory
from companion.core import Runner, inventory, read_json
from companion.releases import choose, fetch_package, fetch_releases, target_asset
from companion.remote import connection, remote_command
from companion.remote_agent import extract_bundle, managed_root
from companion.targets import TARGETS, host_target, require_native

SOURCE = Path(__file__).resolve().parents[1]


class TargetTests(unittest.TestCase):
    def setUp(self):
        self.temp = ScratchDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.runner = Runner(self.root / 'work', lambda e: None)

    def release(self, version='0.7.0-beta.1'):
        names = [f'SavageWind-{version}-windows.zip', f'Savage_Wind-{version}-x86_64.AppImage',
                 f'Savage_Wind-{version}-aarch64.AppImage', f'Savage.Wind-{version}-macOS.dmg']
        return dict(tag_name='v' + version, prerelease='-' in version, draft=False, published_at='synthetic',
                    assets=[dict(name=name) for name in names])

    def test_target_selection_never_substitutes_architecture(self):
        release = self.release()
        for target in TARGETS:
            self.assertEqual(choose([release], 'preview', target), release)
            self.assertRegex(target_asset(release, target)['name'], TARGETS[target].asset_pattern)
        release['assets'] = release['assets'][:1]
        with self.assertRaisesRegex(ValueError, 'Linux x64'):
            choose([release], 'preview', 'linux-x64')
        release['assets'] *= 2
        with self.assertRaises(ValueError):
            target_asset(release, 'windows-x64')
        with self.assertRaises(ValueError):
            choose([release], 'preview', 'invalid')

    def test_all_downloads_preflight_missing_targets_and_signatures(self):
        release = self.release()
        with patch('companion.releases.download') as download:
            with self.assertRaisesRegex(ValueError, 'signature'):
                fetch_package(release, 'linux-x64', self.root, self.runner)
            download.assert_not_called()
        release['assets'] = release['assets'][:1]
        with patch('companion.releases.fetch_package') as fetch:
            with self.assertRaises(ValueError):
                fetch_releases([release], 'preview', self.root, self.runner)
            fetch.assert_not_called()

    def test_mac_download_marks_digest_only(self):
        package = self.root / 'synthetic.dmg'
        package.write_bytes(b'synthetic macOS package')
        with patch('companion.releases.download', return_value=package), patch('companion.releases.verify_signature') as sig:
            path, authentication = fetch_package(self.release(), 'macos-arm64', self.root, self.runner)
        self.assertEqual(path, package)
        self.assertEqual(authentication, 'github-sha256-only')
        sig.assert_not_called()

    def test_native_host_aliases_and_foreign_build_rejection(self):
        with patch('companion.targets.platform.system', return_value='Linux'), patch('companion.targets.platform.machine', return_value='AMD64'):
            self.assertEqual(host_target(), 'linux-x64')
            self.assertEqual(require_native('linux-x64').library, 'swgame.so')
            with self.assertRaisesRegex(ValueError, 'target device'):
                require_native('windows-x64')

    def test_ssh_options_and_remote_shell_quoting(self):
        config = dict(remote_host='synthetic-deck', remote_root="/synthetic/remote/build's folder", remote_port=2222)
        command = remote_command(config, 'probe', 'probe')
        self.assertIn('StrictHostKeyChecking=yes', command)
        self.assertIn('BatchMode=yes', command)
        remote_args = shlex.split(command[-1])
        self.assertEqual(remote_args[4], config['remote_root'])
        self.assertEqual(remote_args[:2], ['python3', '-c'])
        for host in ('-oProxyCommand=bad', 'deck;bad', 'deck\ncommand', ''):
            with self.assertRaises(ValueError):
                connection(dict(config, remote_host=host))
        for folder in ('/', '/home/deck', 'relative/path', '/home/deck/../other'):
            with self.assertRaises(ValueError):
                connection(dict(config, remote_root=folder))
        with self.assertRaises(ValueError):
            connection(dict(config, remote_port=65536))

    def test_remote_storage_preserves_unknown_content_and_rejects_archive_escape(self):
        folder = self.root / 'unknown'
        folder.mkdir()
        (folder / 'save').write_bytes(b'keep')
        with self.assertRaisesRegex(ValueError, 'preserved'):
            managed_root(folder)
        self.assertEqual((folder / 'save').read_bytes(), b'keep')
        archive = self.root / 'bad.zip'
        with zipfile.ZipFile(archive, 'w') as z:
            z.writestr('../escape', b'unsafe')
        with self.assertRaises(ValueError):
            extract_bundle(archive, self.root / 'unpack')
        self.assertFalse((self.root / 'escape').exists())

    @unittest.skipUnless(sys.platform.startswith('linux') and os.uname().machine == 'x86_64', 'native Linux x64 fixture')
    def test_local_linux_preparation_uses_so_and_preserves_executable_permissions(self):
        from companion.workflow import run
        archive = self.root / 'synthetic.AppImage'
        archive.write_text('''#!/usr/bin/env python3
import os
from pathlib import Path
p=Path(os.environ['SAVAGEWIND_DATA_ROOT'])/'extracted'
(p/'swgame.so').write_bytes(b'synthetic Linux library')
(p/'swgame.so.id').write_bytes(b'synthetic ID')
''')
        def extracted(config, runner, prepared):
            prepared.mkdir(parents=True, exist_ok=True)
            for name in ('exefs', 'romfs', 'aoc1', 'aoc2'):
                (prepared / name).mkdir()
                (prepared / name / 'synthetic-input').write_bytes(b'input')
            return inventory(prepared)
        library = self.root / 'native-library'
        config = dict(target='linux-x64', work=str(self.root / 'native-work'), build=str(library),
                      channel='preview', release='v0.7.0-beta.1', dest=str(self.root / 'export'))
        with patch('companion.workflow.preflight'), patch('companion.workflow.published_releases', return_value=[self.release()]), \
                patch('companion.workflow.fetch_package', return_value=(archive, 'ecdsa-p256')), \
                patch('companion.workflow.extract', side_effect=extracted), patch('companion.workflow.validate_prepared'):
            report = run(config, lambda e: None)
        payload = library / 'versions' / report['version'] / 'runtime'
        self.assertTrue((payload / 'extracted/swgame.so.id').is_file())
        self.assertFalse((payload / 'extracted/swgame.dll').exists())
        self.assertTrue(os.access(payload / 'savagewind.AppImage', os.X_OK))
        self.assertTrue((library / 'Play Savage Wind.sh').is_file())
        self.assertEqual((self.root / 'export/romfs/synthetic-input').read_bytes(), b'input')
        self.assertEqual(read_json(payload.parent / 'companion-build.json')['target'], 'linux-x64')

    @unittest.skipUnless(sys.platform.startswith('linux') and os.uname().machine == 'x86_64', 'native Linux x64 fixture')
    def test_remote_agent_activation_preserves_saves_and_rejects_corruption(self):
        prepared = self.root / 'prepared'
        prepared.mkdir()
        (prepared / 'synthetic-input').write_bytes(b'verified synthetic input')
        files = inventory(prepared)
        runtime = b'''#!/usr/bin/env python3
import os
from pathlib import Path
p=Path(os.environ['SAVAGEWIND_DATA_ROOT'])/'extracted'
(p/'swgame.so').write_bytes(b'synthetic Linux library')
(p/'swgame.so.id').write_bytes(b'synthetic compatibility ID')
print('progress 1.0 Synthetic preparation complete',flush=True)
'''
        bundle = self.root / 'transfer.zip'
        with zipfile.ZipFile(bundle, 'w') as z:
            z.writestr('runtime/savagewind.AppImage', runtime)
            z.writestr('job.json', json.dumps(dict(target='linux-x64', release='v0.7.0-beta.1', channel='preview',
                        archive_sha256=hashlib.sha256(runtime).hexdigest(), files=files, build_id='synthetic-linux')))
            z.write(prepared / 'synthetic-input', 'extracted/synthetic-input')
            for name in ('__init__.py', 'core.py', 'deployment.py', 'targets.py'):
                z.write(SOURCE / 'companion' / name, 'companion/' + name)
            for name in ('tools/Play.sh', 'tools/Launch-Game.py', 'LICENSE', 'THIRD_PARTY_NOTICES.md'):
                z.write(SOURCE / name, name)
        remote = self.root / 'device'
        agent = SOURCE / 'companion/remote_agent.py'
        def run_agent(token, sha):
            with bundle.open('rb') as stdin:
                return subprocess.run([sys.executable, '-B', agent, 'build', remote, token, sha], stdin=stdin,
                                      capture_output=True, text=True, timeout=60)
        bad = run_agent('a' * 32, '0' * 64)
        self.assertNotEqual(bad.returncode, 0)
        self.assertFalse((remote / 'library/current.json').exists())
        result = run_agent('b' * 32, hashlib.sha256(bundle.read_bytes()).hexdigest())
        self.assertEqual(result.returncode, 0, result.stderr)
        library = remote / 'library'
        self.assertEqual(read_json(library / 'current.json')['current'], 'synthetic-linux')
        payload = library / 'versions/synthetic-linux/runtime'
        self.assertEqual((payload / 'extracted/synthetic-input').read_bytes(), b'verified synthetic input')
        self.assertTrue(os.access(payload / 'savagewind.AppImage', os.X_OK))
        self.assertTrue(os.access(library / 'Play Savage Wind.sh', os.X_OK))
        self.assertEqual(read_json(payload.parent / 'companion-build.json')['target'], 'linux-x64')
        # Identical inputs reuse the verified deployment instead of replacing it.
        (library / 'userdata').mkdir(exist_ok=True)
        (library / 'userdata/save').write_bytes(b'keep live save')
        again = run_agent('c' * 32, hashlib.sha256(bundle.read_bytes()).hexdigest())
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual((library / 'userdata/save').read_bytes(), b'keep live save')
        # Corruption after deployment prevents launch and preserves the active pointer.
        (payload / 'extracted/swgame.so').write_bytes(b'corrupt')
        from companion.deployment import launch
        with patch('companion.deployment.subprocess.Popen') as popen:
            with self.assertRaisesRegex(ValueError, 'integrity'):
                launch(library)
            popen.assert_not_called()

    def test_nightly_is_explicit_and_bound_to_reviewed_assets(self):
        from companion.releases import POLICY, reviewed, release_version
        nightly = dict(tag_name='nightly', prerelease=True, draft=False, published_at='synthetic',
                       assets=[dict(name=a['name'], digest='sha256:' + a['sha256'])
                               for a in POLICY['nightly']['assets'].values()])
        release = self.release()
        self.assertEqual(choose([nightly, release], 'preview'), release)
        with self.assertRaises(ValueError):
            choose([nightly], 'preview')
        for target in ('windows-x64', 'linux-x64', 'linux-arm64'):
            self.assertEqual(choose([nightly], 'preview', target, allow_nightly=True), nightly)
            self.assertTrue(reviewed(nightly, target))
            self.assertEqual(release_version(nightly, target), POLICY['nightly']['version'])
        self.assertFalse(reviewed(nightly, 'macos-arm64'))
        nightly['assets'][0]['digest'] = 'sha256:' + '00' * 32
        target = next(iter(POLICY['nightly']['assets']))
        self.assertFalse(reviewed(nightly, target))
        self.assertFalse(reviewed(self.release('0.5.3-alpha.5'), 'windows-x64'))

    def test_nightly_and_regular_signature_keys_cannot_substitute(self):
        from cryptography.exceptions import InvalidSignature
        from cryptography.hazmat.primitives import hashes
        from cryptography.hazmat.primitives.asymmetric import ec, utils
        from companion.releases import POLICY
        keys = [ec.generate_private_key(ec.SECP256R1()) for _ in range(2)]
        def public(key):
            n = key.public_key().public_numbers()
            return n.x.to_bytes(32, 'big') + n.y.to_bytes(32, 'big')
        archive = self.root / 'synthetic.zip'
        archive.write_bytes(b'synthetic signed runtime; never executed')
        signature = self.root / 'synthetic.sig'
        for nightly in (False, True):
            release = self.release()
            if nightly:
                release['tag_name'] = 'nightly'
            name = release['assets'][0]['name']
            release['assets'].append(dict(name=name + '.sig'))
            for signing_key in (0, 1):
                r, s = utils.decode_dss_signature(keys[signing_key].sign(archive.read_bytes(), ec.ECDSA(hashes.SHA256())))
                signature.write_text((r.to_bytes(32, 'big') + s.to_bytes(32, 'big')).hex())
                with patch('companion.releases.PUBLIC_KEY', public(keys[0])), patch.dict(POLICY['nightly'], public_key=public(keys[1]).hex()), patch('companion.releases.download', side_effect=lambda a, *_: signature if a['name'].endswith('.sig') else archive):
                    if signing_key == int(nightly):
                        self.assertEqual(fetch_package(release, 'windows-x64', self.root, self.runner)[1], 'ecdsa-p256')
                    else:
                        with self.assertRaises(InvalidSignature):
                            fetch_package(release, 'windows-x64', self.root, self.runner)
