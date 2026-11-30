"""Keep measurements separate from the verified library selected for deployment."""
import os
from pathlib import Path
import shutil

from .core import digest


def preserve_library_pair(staged, reference, before, artifacts):
    """Archive a byte-different relink and restore an already verified matching pair.

    Compatibility IDs are never rewritten. An unexpected ID or reference hash
    stops restoration before changing the staged files.
    """
    staged, reference, artifacts = Path(staged), Path(reference), Path(artifacts)
    names = ('swgame.dll', 'swgame.dll.id')
    after = {name: digest(staged / name) for name in names}
    if after['swgame.dll.id'] != before['swgame.dll.id']:
        raise ValueError('Repeat changed the compatibility ID; files preserved for inspection')
    if after == before:
        return dict(library_and_id_unchanged=True, restored_verified_pair=False)
    if {name: digest(reference / name) for name in names} != before:
        raise ValueError('Reference library pair does not match the verified baseline')
    artifacts.mkdir(parents=True)
    for name in names:
        shutil.copyfile(staged / name, artifacts / name)
        if digest(artifacts / name) != after[name]:
            raise ValueError('Measurement artifact copy failed verification')
    for name in names:
        temp = staged / (name + '.restore-partial')
        with (reference / name).open('rb') as source, temp.open('xb') as out:
            shutil.copyfileobj(source, out, 8 * 1024 * 1024)
        if digest(temp) != before[name]:
            raise ValueError('Baseline restoration copy failed verification')
        os.replace(temp, staged / name)
    return dict(library_and_id_unchanged=False, restored_verified_pair=True,
                regenerated_artifacts=str(artifacts), regenerated_sha256=after)
