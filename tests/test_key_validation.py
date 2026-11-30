"""Synthetic encrypted packages: keys must prove bytes, never just filenames."""
import hashlib
import io
import json
import struct
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch
from contextlib import redirect_stdout
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from fixture_support import ScratchDirectory
from companion.discovery import BUILD_ID, select_inputs, validate_content_key
from companion.extraction import BASE, UPDATE, DLC, load_keys


def encrypt(key, mode, data):
    context = Cipher(algorithms.AES(key), mode).encryptor()
    return context.update(data) + context.finalize()


def pfs(files):
    names = b''
    table = b''
    payload = b''
    for name, data in files.items():
        table += struct.pack('<QQII', len(payload), len(data), len(names), 0)
        names += name.encode() + b'\0'
        payload += data
    return b'PFS0' + struct.pack('<III', len(files), len(names), 0) + table + names + payload


class KeyValidationTests(unittest.TestCase):
    def setUp(self):
        self.temp = ScratchDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.header_key = bytes(range(32))
        self.area_key = bytes(range(16))
        self.content_key = bytes(range(16, 32))

    def nca(self, title, kind, files=None, ivfc=False, bktr=False, rights=False):
        header = bytearray(0xc00)
        header[0x200:0x204] = b'NCA3'
        header[0x205] = kind
        struct.pack_into('<Q', header, 0x210, int(title, 16))
        if rights:
            header[0x230:0x240] = bytes(range(1, 17))
        header[0x300:0x340] = encrypt(self.area_key, modes.ECB(), bytes(32)+self.content_key+bytes(16))
        fs = bytearray(512)
        if ivfc:
            data = b'synthetic IVFC root'
            fs[2:5] = bytes([0, 3, 3])
            fs[8:12] = b'IVFC'
            struct.pack_into('<III', fs, 12, 0x20000, 32, 7)
            struct.pack_into('<QQI', fs, 0x18, 0, len(data), 5)
            fs[0xc8:0xe8] = hashlib.sha256(data+bytes(32-len(data))).digest()
        else:
            payload = pfs(files)
            hashes = hashlib.sha256(payload).digest()
            fs[2:5] = bytes([1, 2, 3])
            fs[8:40] = hashlib.sha256(hashes).digest()
            struct.pack_into('<IIQQQQ', fs, 0x28, 512, 2, 0, 32, 32, len(payload))
            data = hashes+payload
        data += bytes((-len(data)) % 512)
        struct.pack_into('<II', header, 0x240, 6, 6+len(data)//512)
        header[0x400:0x600] = fs
        header[0x280:0x2a0] = hashlib.sha256(fs).digest()
        if bktr:
            patch_fs = bytearray(512); patch_fs[4] = 4
            header[0x600:0x800] = patch_fs
            header[0x2a0:0x2c0] = hashlib.sha256(patch_fs).digest()
            struct.pack_into('<II', header, 0x250, 6, 7)
        struct.pack_into('<Q', header, 0x208, len(header)+len(data))
        encrypted_header = b''.join(encrypt(self.header_key, modes.XTS(i.to_bytes(16, 'big')), header[i*512:(i+1)*512]) for i in range(6))
        return encrypted_header + encrypt(self.content_key, modes.CTR((0xc00//16).to_bytes(16, 'big')), data), bytes(header)

    def packages(self):
        games = self.root/'games'; games.mkdir()
        keys = self.root/'keys'; keys.mkdir()
        self.keyfile = keys/'prod.keys'
        self.keyfile.write_text(f'header_key = {self.header_key.hex()}\nkey_area_key_application_00 = {self.area_key.hex()}\n')
        for role, title in [('base', BASE), ('update', UPDATE), ('dlc1', DLC[0]), ('dlc2', DLC[1])]:
            main = bytearray(0x80); main[:4] = b'NSO0'; main[0x40:0x48] = bytes.fromhex(BUILD_ID)
            content, _ = self.nca(BASE if role == 'update' else title, 4 if role.startswith('dlc') else 0,
                                  {'main': bytes(main)}, ivfc=role.startswith('dlc'), bktr=role == 'update')
            cnmt = struct.pack('<QI', int(title, 16), 65536) + bytes(20)
            meta, _ = self.nca(title, 1, {'synthetic.cnmt': cnmt})
            (games/(role+'.nsp')).write_bytes(pfs({'content.nca': content, 'metadata.nca': meta}))
        return dict(source=str(games), keys_folder=str(keys))

    def test_matching_keys_validate_all_roles_and_verified_title_revisions(self):
        selected = select_inputs(self.packages())
        self.assertEqual(selected['content']['update'], dict(title_id=UPDATE, revision=65536, version='1.9.0'))
        self.assertEqual(selected['content']['dlc2']['title_id'], DLC[1])

    def test_wrong_content_key_with_valid_headers_cannot_select_files(self):
        settings = self.packages()
        self.keyfile.write_text(f'header_key = {self.header_key.hex()}\nkey_area_key_application_00 = {bytes(16).hex()}\n')
        with self.assertRaisesRegex(ValueError, 'Could not validate base'):
            select_inputs(settings)

    def test_wrong_header_key_cannot_select_files(self):
        settings = self.packages()
        self.keyfile.write_text('header_key = '+bytes(range(32,64)).hex()+'\n')
        with self.assertRaisesRegex(ValueError, 'Could not validate base'):
            select_inputs(settings)

    def test_ivfc_and_rights_keys_are_proven_by_content_hashes(self):
        for rights in (False, True):
            blob, header = self.nca(DLC[0], 4, ivfc=True, rights=rights)
            path = self.root/'content.nca'; path.write_bytes(blob)
            keys = {'key_area_key_application_00': self.area_key, 'titlekek_00': self.area_key}
            tickets = {bytes(range(1,17)): encrypt(self.area_key, modes.ECB(), self.content_key)}
            validate_content_key(path, {'nca_offset':0}, header, keys, tickets)
            keys = {name: bytes(16) for name in keys}
            with self.assertRaisesRegex(ValueError, 'could not verify'):
                validate_content_key(path, {'nca_offset':0}, header, keys, tickets)
            with self.assertRaises(ValueError):
                validate_content_key(path, {'nca_offset':0}, header, {}, {})

    def test_missing_and_malformed_keys_do_not_expose_values(self):
        settings = self.packages()
        self.keyfile.write_text('other = 00\n')
        with self.assertRaisesRegex(ValueError, 'header_key'):
            select_inputs(settings)
        for text in ('header_key = 1234', 'titlekek_00 = not-a-key', 'key_area_key_application_00 = 00'):
            self.keyfile.write_text(text)
            with self.assertRaisesRegex(ValueError, 'key values are not logged'):
                load_keys(self.keyfile)

    def test_metadata_wrong_title_cannot_validate_content(self):
        settings = self.packages()
        from companion.discovery import verified_pfs_prefix
        def mismatched(*args):
            data = verified_pfs_prefix(*args)
            return bytes(8)+data[8:] if args[-1] == '.cnmt' else data
        with patch('companion.discovery.verified_pfs_prefix', side_effect=mismatched):
            with self.assertRaisesRegex(ValueError, 'Could not validate base'):
                select_inputs(settings)

    def test_worker_only_publishes_selection_after_key_validation(self):
        settings = self.packages()
        job = self.root/'job.json'
        settings['cancel_file'] = str(self.root/'cancel')
        job.write_text(json.dumps(settings))
        worker = Path(__file__).resolve().parents[1]/'companion/worker.py'
        def run():
            result = subprocess.run([sys.executable, str(worker), 'inspect', '--job', str(job)], capture_output=True, text=True)
            return result.returncode, [json.loads(line) for line in result.stdout.splitlines()]
        code, events = run()
        self.assertEqual(code, 0)
        verified = next(i for i, e in enumerate(events) if e.get('state') == 'verified')
        selected = next(i for i, e in enumerate(events) if e['event'] == 'selection')
        self.assertLess(verified, selected)
        self.keyfile.write_text('header_key = 00\n')
        code, events = run()
        self.assertEqual(code, 1)
        self.assertFalse(any(e['event'] == 'selection' for e in events))
        self.assertTrue(any(e.get('state') == 'failed' for e in events))

    def test_later_build_failure_or_cancellation_keeps_keys_verified(self):
        from companion.core import Cancelled
        from companion import worker
        settings = dict(self.packages(), work=str(self.root/'work'),
                        library=str(self.root/'library'), hactool='synthetic-extractor',
                        cancel_file=str(self.root/'cancel'))
        job = self.root/'job.json'
        job.write_text(json.dumps(settings))
        for error, expected_code in [(ValueError('Synthetic build failure'), 1), (Cancelled(), 3)]:
            with self.subTest(error=type(error).__name__):
                output = io.StringIO()
                with patch.object(sys, 'argv', ['worker', 'setup', '--job', str(job)]), \
                        patch('companion.workflow.run', side_effect=error), redirect_stdout(output):
                    self.assertEqual(worker.main(), expected_code)
                events = [json.loads(line) for line in output.getvalue().splitlines()]
                validation = [e['state'] for e in events if e['event'] == 'key-validation']
                self.assertEqual(validation, ['checking', 'verified'])
                self.assertEqual(events[-1]['event'], 'error')
