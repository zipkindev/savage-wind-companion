"""Fetch pinned, licensed interface fonts into the approved build cache."""
import hashlib
import json
import os
from pathlib import Path
import urllib.request

source = Path(__file__).resolve().parents[2]
recipe = json.loads((source / 'recipes/interface-fonts.json').read_text())
root = Path(os.environ['XDG_CACHE_HOME']) / 'interface-fonts' / recipe['revision']
root.mkdir(parents=True, exist_ok=True)
for name, expected in recipe['files'].items():
    target = root / name
    if target.is_file() and hashlib.sha256(target.read_bytes()).hexdigest() == expected:
        continue
    url = f"https://raw.githubusercontent.com/adobe-fonts/source-sans/{recipe['revision']}/TTF/{name}"
    request = urllib.request.Request(url, headers={'User-Agent': 'SavageWindCompanion-build'})
    with urllib.request.urlopen(request, timeout=30) as response:
        data = response.read(4 * 1024 * 1024)
    if hashlib.sha256(data).hexdigest() != expected:
        raise SystemExit('Interface font failed digest verification')
    target.write_bytes(data)
print(root)
