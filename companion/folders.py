"""Bounded, link-free folder enumeration."""
from pathlib import Path

def candidates(root, extensions, limit=50000):
    root = Path(root)
    if not root.is_dir() or root.is_symlink() or root.is_junction():
        raise ValueError('Choose a regular source folder')
    found, stack, count = [], [(root, 0)], 0
    while stack:
        folder, depth = stack.pop()
        for path in sorted(folder.iterdir()):
            count += 1
            if count > limit:
                raise ValueError('Folder search limit reached; choose a more specific folder')
            if path.is_symlink() or path.is_junction():
                continue
            if path.is_dir() and depth < 10:
                stack.append((path, depth + 1))
            elif path.is_file() and path.suffix.lower() in extensions:
                found.append(path)
    return found
