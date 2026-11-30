"""Open and close the real Windows form without starting game setup."""
import os
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
os.environ['SWC_GUI_SELFTEST'] = '1'
from companion.gui import main
from companion.core import atomic_json
fixture = Path(os.environ['CODEX_TEST_RESULTS_DIR']) / 'gui-synthetic.local.json'
atomic_json(fixture, {'base': r'\\synthetic-server\synthetic-share' + '\\' + 'Long folder name / ' * 15 + 'synthetic.xci'})
main(fixture)
print('GUI smoke test completed')
