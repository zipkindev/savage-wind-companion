"""Synthetic fixture directories under the active approved test storage."""
import os
from pathlib import Path
import shutil
import uuid

class ScratchDirectory:
    def __init__(self):
        parent = Path(os.environ['TMPDIR'])
        if '.scratch' not in str(parent) or not parent.is_dir():
            raise RuntimeError('Tests require available project scratch storage')
        path = parent / ('fixture-' + uuid.uuid4().hex)
        # Python 3.13+ requests a special DACL for mode 0700 on Windows.
        # NAS fixtures inherit their explicitly selected scratch parent's ACL.
        path.mkdir(mode=0o777 if os.name == 'nt' else 0o700)
        self.name = str(path)

    def cleanup(self):
        shutil.rmtree(self.name)
