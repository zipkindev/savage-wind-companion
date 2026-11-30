"""Offline native Linux entry point for a verified Companion installation."""
import sys
from pathlib import Path

from companion.deployment import launch

launch(Path(__file__).resolve().parent, configuration='--config' in sys.argv[1:])
