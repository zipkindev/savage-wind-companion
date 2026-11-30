"""Compare native WSL and Windows inventories using synthetic scratch fixtures."""
import os
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.core import Runner, copy_tree, inventory

root = Path(os.environ['CODEX_TEST_RESULTS_DIR']) / 'native-synthetic'
root.mkdir()
(root / 'nested').mkdir()
(root / 'nested' / 'unicode-ñ.txt').write_text('synthetic verification fixture', encoding='utf-8')
(root / 'empty').write_bytes(b'')
expected = inventory(root)
os.environ['SWC_NATIVE_INVENTORY'] = '1'
actual = inventory(root)
if actual != expected:
    raise SystemExit('Native inventory differs from Windows inventory')
print('Native and Windows inventories match for synthetic scratch fixtures')
dest = root.parent / 'native-copy-synthetic'
copy_tree(root, dest, Runner(root.parent / 'native-copy-work', lambda e: None))
if inventory(dest) != expected:
    raise SystemExit('Native copied output differs from source')
print('Native copy preserved all synthetic file contents')
(root / 'synthetic.log').write_text('local log, excluded from deployment')
filtered = root.parent / 'native-filtered-synthetic'
copy_tree(root, filtered, Runner(root.parent / 'native-filtered-work', lambda e: None), ignore=('*.log',))
if inventory(filtered) != expected:
    raise SystemExit('Native filtered copy differs from expected output')
print('Native copy honored deployment exclusions')
