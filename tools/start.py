"""Bootstrap for both standard and Windows embeddable Python."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.__main__ import main
sys.exit(main())
