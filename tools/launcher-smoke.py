"""Check the offline helper's parser and shared GPU cache identity on Windows."""
import os
import subprocess
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.deployment import gpu_cache_identity
script = Path(__file__).resolve().parent / 'Launch-Game.ps1'
result = subprocess.run(['powershell.exe', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
                         '-File', str(script), '-PrintCacheId'], capture_output=True, text=True)
if result.returncode:
    raise SystemExit(result.stdout + result.stderr)
if result.stdout.strip() != gpu_cache_identity():
    raise SystemExit('Offline and GUI GPU-cache identities differ')
print('Offline launcher parsed and matches the GUI machine/driver cache identity')
