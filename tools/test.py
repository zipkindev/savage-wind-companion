"""Run synthetic tests with the embeddable Python, storing results in scratch."""
import sys
import unittest
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
suite = unittest.defaultTestLoader.discover(str(Path(__file__).resolve().parent.parent / 'tests'))
result = unittest.TextTestRunner(verbosity=2, stream=sys.stdout).run(suite)
sys.exit(0 if result.wasSuccessful() else 1)
