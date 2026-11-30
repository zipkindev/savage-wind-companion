"""Match upstream's advisory save lock, including games started outside the launcher."""
from contextlib import contextmanager
import os
from pathlib import Path

@contextmanager
def runtime_save_lock(save_root):
    path=Path(str(save_root)+'.lock')
    path.parent.mkdir(parents=True,exist_ok=True)
    f=path.open('a+b')
    try:
        if os.name=='nt':
            import msvcrt
            if f.seek(0,2)==0: f.write(b'\0');f.flush()
            f.seek(0)
            try: msvcrt.locking(f.fileno(),msvcrt.LK_NBLCK,1)
            except OSError: raise ValueError('Close the running game before changing save files') from None
        else:
            import fcntl
            try: fcntl.flock(f.fileno(),fcntl.LOCK_EX|fcntl.LOCK_NB)
            except OSError: raise ValueError('Close the running game before changing save files') from None
        yield
    finally:
        f.close()
