"""Observe a short desktop startup with isolated scratch saves/settings/caches.

This checks process/window startup, not gameplay correctness or frame times.
"""
import argparse
import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from companion.core import atomic_json, digest, read_json, runtime_environment

p = argparse.ArgumentParser()
p.add_argument('--config', type=Path, required=True)
p.add_argument('--seconds', type=int, default=30, choices=range(10, 121), metavar='10..120')
p.add_argument('--use-prepared-cache', action='store_true', help='reuse this setup\'s scratch shader prewarming')
args = p.parse_args()
config = read_json(args.config)
scratch = Path(os.environ['CODEX_BUILD_DIR']).resolve()
if os.name != 'nt' or '.scratch' not in scratch.parts:
    raise SystemExit('Run through the verified Windows TrueNAS project launcher')
index = scratch.parts.index('.scratch')
project = Path(*scratch.parts[:index + 2])
if project.name != 'savage-wind-companion' or not Path(config['work']).resolve().is_relative_to(project):
    raise SystemExit('Game staging must remain in this project\'s TrueNAS scratch')
build = Path(config['build'])
version = read_json(build / 'current.json', {}).get('current', '')
if not version or Path(version).name != version or version in ('.', '..'):
    raise SystemExit('Complete deployment first')
runtime = build / 'versions' / version / 'runtime'
data = Path(config['work']) / 'built'
for name in ('swgame.dll', 'swgame.dll.id'):
    if digest(runtime / 'extracted' / name) != digest(data / 'extracted' / name):
        raise SystemExit('Scratch and installed libraries differ')
isolated = scratch / 'boot'
for folder in ('saves', 'cache'):
    (isolated / folder).mkdir(parents=True, exist_ok=True)
env = dict(runtime_environment(), SAVAGEWIND_DATA_ROOT=str(data),
           SAVAGEWIND_SAVE_DIR=str(isolated / 'saves'), SAVAGEWIND_SETTINGS=str(isolated / 'savagewind.ini'),
           SAVAGEWIND_CACHE_DIR=str(data / 'cache' if args.use_prepared_cache else isolated / 'cache'),
           SAVAGEWIND_NO_UPDATE_CHECK='1')
user = ctypes.WinDLL('user32', use_last_error=True)
callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
user.EnumWindows.argtypes = [callback_type, wintypes.LPARAM]
user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user.IsWindowVisible.argtypes = [wintypes.HWND]
user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
windows = set()
log = Path(os.environ['CODEX_OUTPUT_DIR']) / 'desktop-boot.log'
with log.open('wb') as out:
    process = subprocess.Popen([str(runtime / 'savagewind.exe'), '--play'], env=env,
                               cwd=runtime, stdout=out, stderr=out, stdin=subprocess.DEVNULL)
    @callback_type
    def observe(window, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        if owner.value == process.pid and user.IsWindowVisible(window):
            windows.add(window)
        return True
    start = time.monotonic()
    try:
        while process.poll() is None and time.monotonic() - start < args.seconds:
            user.EnumWindows(observe, 0)
            time.sleep(0.25)
        alive = process.poll() is None
        for window in windows:
            owner = wintypes.DWORD()
            user.GetWindowThreadProcessId(window, ctypes.byref(owner))
            if owner.value == process.pid:
                user.PostMessageW(window, 0x0010, 0, 0)  # WM_CLOSE, only this process's windows
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            pass
    finally:
        forced = process.poll() is None
        if forced:
            subprocess.run(['taskkill', '/PID', str(process.pid), '/T', '/F'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            process.wait(timeout=10)
text = log.read_text(encoding='utf-8', errors='replace')
fatal = any(marker in text for marker in ('FATAL:', '*** exception', 'access violation'))
report = dict(kind='desktop-startup-smoke', requested_seconds=args.seconds,
              alive_at_end=alive, visible_window_found=bool(windows), forced_cleanup=forced,
              exit_code=process.returncode, fatal_log_detected=fatal, gameplay_observed=False,
              prepared_scratch_cache=args.use_prepared_cache, log=str(log))
target = Path(os.environ['CODEX_TEST_RESULTS_DIR']) / 'desktop-boot.json'
atomic_json(target, report)
print(f'Desktop startup report: {target}')
print(f'Visible window: {bool(windows)}; alive at {args.seconds}s: {alive}; exit: {process.returncode}')
if not alive or not windows or fatal:
    raise SystemExit(1)
