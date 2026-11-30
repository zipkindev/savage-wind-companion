"""Bounded package discovery and content-based BotW input selection."""
import hashlib
import io
import struct
from pathlib import Path
from .core import Cancelled
from .extraction import BASE, UPDATE, DLC, inspect, load_keys
from .vendor.extract_exefs import container_entries, nca_inventory, decrypt, nca_ctr_key, partition_entries, record_offset

BUILD_ID = 'cd57b23fa4bbad65'

from .folders import candidates


def validate_content_key(source, record, header, keys, tickets):
    """Prove the content key with a bounded, hashed PFS/IVFC root read.

    BKTR uses a virtual merged filesystem; the update's ordinary ExeFS proves
    that NCA's shared CTR key instead. Full integrity is checked on extraction.
    """
    from cryptography.hazmat.primitives.ciphers import modes
    proved = False
    encrypted = False
    checked = False
    with Path(source).open('rb') as file:
        for i in range(4):
            start, end = struct.unpack_from('<II', header, 0x240 + 16*i)
            if not start:
                continue
            fs = header[0x400+512*i:0x600+512*i]
            if hashlib.sha256(fs).digest() != header[0x280+32*i:0x2a0+32*i]:
                raise ValueError('Content filesystem header failed integrity verification')
            encrypted |= fs[4] != 1
            if fs[4] == 4:
                continue
            if fs[4] not in (1, 3):
                raise ValueError('Unsupported content encryption for key validation')
            if fs[2:4] == b'\x01\x02':
                offset, size = struct.unpack_from('<QQ', fs, 0x30)
                expected = fs[8:40]
                padded = size
            elif fs[2:4] == b'\x00\x03' and fs[8:12] == b'IVFC':
                master_size, levels = struct.unpack_from('<II', fs, 0x10)
                offset, size, exponent = struct.unpack_from('<QQI', fs, 0x18)
                if master_size != 32 or levels != 7 or not 5 <= exponent <= 24:
                    raise ValueError('Unsupported content integrity layout')
                padded = 1 << exponent
                expected = fs[0xc8:0xe8]
                if size > padded:
                    raise ValueError('Unsupported content integrity root size')
            else:
                raise ValueError('Unsupported content filesystem for key validation')
            if not 0 < size <= 16*1024**2 or offset+size > (end-start)*512:
                raise ValueError('Content integrity root is out of bounds')
            absolute = start*512+offset
            aligned = absolute & ~15
            file.seek(record_offset(record)+aligned)
            raw = file.read(size+absolute-aligned)
            if len(raw) != size+absolute-aligned:
                raise ValueError('Truncated content integrity root')
            if fs[4] == 3:
                key = nca_ctr_key(header, keys, tickets)
                iv = fs[0x140:0x148][::-1]+(aligned//16).to_bytes(8,'big')
                raw = decrypt(key, modes.CTR(iv), raw)
            raw = raw[absolute-aligned:]
            if hashlib.sha256(raw+bytes(padded-size)).digest() != expected:
                raise ValueError('Keys could not verify decrypted content; check the keys and package integrity')
            checked = True
            proved |= fs[4] == 3
    if not checked or (encrypted and not proved):
        raise ValueError('No supported encrypted section could validate the content key')


def verified_pfs_prefix(source, record, header, keys, tickets, suffix):
    """Read a bounded file prefix through the PFS hash table and data hashes."""
    from cryptography.hazmat.primitives.ciphers import modes
    with Path(source).open('rb') as file:
        for i in range(4):
            start, end = struct.unpack_from('<II', header, 0x240 + 16 * i)
            fs = header[0x400 + 512*i:0x600 + 512*i]
            if not start or fs[2:4] != b'\x01\x02' or fs[4] not in (1, 3):
                continue
            if hashlib.sha256(fs).digest() != header[0x280+32*i:0x2a0+32*i]:
                raise ValueError('Program filesystem header failed integrity verification')
            block, levels = struct.unpack_from('<II', fs, 0x28)
            ho, hs, po, ps = struct.unpack_from('<QQQQ', fs, 0x30)
            if levels != 2 or not 16 <= block <= 16*1024**2 or hs > 16*1024**2 or ps > 512*1024**2:
                raise ValueError('Unsupported program filesystem layout')
            def read(relative, size):
                if relative < 0 or size < 0 or relative+size > (end-start)*512:
                    raise ValueError('Program section read is out of bounds')
                absolute = start*512 + relative
                aligned = absolute & ~15
                iv = fs[0x140:0x148][::-1] + (aligned//16).to_bytes(8,'big')
                file.seek(record_offset(record)+aligned)
                raw = file.read(size+absolute-aligned)
                if len(raw) != size+absolute-aligned:
                    raise ValueError('Truncated program section')
                if fs[4] == 3:
                    raw = decrypt(nca_ctr_key(header, keys, tickets), modes.CTR(iv), raw)
                return raw[absolute-aligned:]
            hashes = read(ho, hs)
            if hashlib.sha256(hashes).digest() != fs[8:40]:
                raise ValueError('Program hash table failed verification')
            def checked(offset, length):
                if offset < 0 or offset+length > ps:
                    raise ValueError('Program filesystem read is out of bounds')
                for index in range(offset//block, (offset+length-1)//block+1):
                    raw = read(po+index*block, min(block, ps-index*block))
                    if hashlib.sha256(raw).digest() != hashes[index*32:index*32+32]:
                        raise ValueError('Program data block failed verification')
                return read(po+offset, length)
            head = checked(0,16)
            if head[:4] != b'PFS0': continue
            count, strings = struct.unpack_from('<II',head,4)
            if count > 4096 or strings > 1024**2: raise ValueError('Invalid program file table')
            table = checked(0,16+count*24+strings)
            entries = partition_entries(io.BytesIO(table),0,ps)
            main = next((x for x in entries if (x[0] == 'main' if suffix == 'main' else x[0].endswith(suffix))), None)
            if not main: continue
            blob = checked(main[1],min(main[2],0x100))
            return blob
    raise ValueError('No supported ExeFS section found')


def program_id(source, record, header, keys, tickets):
    blob = verified_pfs_prefix(source, record, header, keys, tickets, 'main')
    if len(blob)<0x48 or blob[:4]!=b'NSO0': raise ValueError('Invalid main executable')
    return blob[0x40:0x48].hex()


def title_metadata(source, keys, role):
    """Read the title ID and numeric title revision from verified CNMT bytes."""
    wanted = BASE if role == 'base' else UPDATE if role == 'update' else DLC[int(role[-1])-1]
    with Path(source).open('rb') as file:
        _, entries = container_entries(file, Path(source).stat().st_size)
        records = nca_inventory(file, entries, keys)
    matches = [(r, h) for r, h in records if r['content_type'] == 1 and r['title_id'] == wanted]
    if len(matches) != 1:
        raise ValueError('Expected one matching title metadata NCA')
    record, header = matches[0]
    blob = verified_pfs_prefix(source, record, header, keys, {}, '.cnmt')
    if len(blob) < 0x20 or f'{struct.unpack_from("<Q", blob)[0]:016X}' != wanted:
        raise ValueError('Title metadata does not match the selected content')
    return dict(title_id=wanted, revision=struct.unpack_from('<I', blob, 8)[0])


def select_inputs(settings, cancel=None, emit=None):
    emit = emit or (lambda event: None)
    key_folder = Path(settings['keys_folder'])
    key_files = [p for p in key_folder.iterdir() if p.is_file() and p.name.lower()=='prod.keys']
    if len(key_files)!=1: raise ValueError('Choose a keys folder containing one prod.keys file')
    keys_path = key_files[0]
    keys = load_keys(keys_path)
    if len(keys.get('header_key', b'')) != 32:
        raise ValueError('prod.keys must contain a 32-byte header_key; key values are not logged')
    keys['__title_keys_path__'] = str(keys_path.with_name('title.keys'))
    paths = candidates(settings['source'], {'.xci','.nsp'})
    overrides = dict(base=settings.get('base'), update=settings.get('update'))
    dlc_overrides = [Path(path) for path in settings.get('dlc') or []]
    if len(dlc_overrides)>2: raise ValueError('Choose at most two DLC packages')
    result = dict(keys=str(keys_path), content={})
    for role in ('base','update','dlc1','dlc2'):
        options = dlc_overrides if role.startswith('dlc') and dlc_overrides else ([Path(overrides[role])] if overrides.get(role) else paths)
        matches = {}
        for index,path in enumerate(options):
            if cancel and cancel.is_set(): raise Cancelled()
            if path.suffix.lower() not in ('.xci','.nsp'): continue
            emit(dict(event='progress',step='inspect',fraction=(index+1)/max(len(options),1),message='Checking '+role))
            try:
                record,header,tickets = inspect(path,keys,role)
                validate_content_key(path,record,header,keys,tickets)
                if role=='update' and program_id(path,record,header,keys,tickets)!=BUILD_ID:
                    continue
                metadata = title_metadata(path, keys, role)
                if role == 'update': metadata['version'] = '1.9.0'
                matches.setdefault(record['name'].lower(),(str(path), metadata))
            except (ValueError,KeyError,StopIteration,OSError):
                # Report only fixed guidance: parser/crypto exceptions can contain
                # arbitrary file text. Never forward key values to the UI/log.
                continue
        if not matches: raise ValueError(f'Could not validate {role}: check the selected title, package integrity and matching prod.keys/title.keys. Expand its selection to choose a file.')
        if len(matches)>1: raise ValueError(f'Multiple different {role} packages found. Choose one in its expanded selection.')
        result[role], result['content'][role] = next(iter(matches.values()))
    return result
