"""Verify argument/output/exit-code forwarding with a synthetic Windows DLL."""
import argparse
import ctypes
import os
import subprocess
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

p = argparse.ArgumentParser()
p.add_argument('--compiler', required=True)
args = p.parse_args()
work = Path(os.environ['CODEX_BUILD_DIR']) / 'proxy folder with spaces'
work.mkdir()
logs = work / 'logs'
logs.mkdir()
proxy = work / 'proxy.exe'
source = Path(__file__).resolve().parent / 'compiler_proxy.c'
subprocess.run([args.compiler, '-O2', '-municode', str(source), '-o', str(proxy)], check=True)
env = dict(os.environ, SWC_REAL_CC=args.compiler, SWC_CC_LOG_DIR=str(logs))
direct = subprocess.run([args.compiler, '--version'], capture_output=True, env=env)
forward = subprocess.run([str(proxy), '--version'], capture_output=True, env=env)
assert direct.returncode == forward.returncode == 0
assert direct.stdout + direct.stderr == forward.stdout + forward.stderr
header = work / 'include path with spaces'
header.mkdir()
(header / 'synthetic.h').write_text('static int value(void) { return 42; }\n')
c = work / 'synthetic source ñ.c'
c.write_text('#include "synthetic.h"\n__declspec(dllexport) int answer(void) { return value(); }\n')
dll = work / 'synthetic.dll'
implib = work / 'synthetic import.a'
subprocess.run([str(proxy), '-shared', '-O1', '-I', str(header), str(c), '-o', str(dll),
                '-Wl,--out-implib,' + str(implib)], env=env, check=True)
assert ctypes.CDLL(str(dll)).answer() == 42
consumer = work / 'consumer.c'
consumer.write_text('__declspec(dllimport) int answer(void); __declspec(dllexport) int imported(void) { return answer(); }\n')
subprocess.run([str(proxy), '-shared', str(consumer), str(implib), '-o', str(work / 'consumer.dll')], env=env, check=True)
# Force Clang to create its own long linker response file. Absolute import-library
# paths must survive its GNU-to-Windows response quoting, including UNC and spaces.
flags = work / 'many-flags.rsp'
flags.write_text('\n'.join('-Wl,--exclude-symbols,synthetic_symbol_' + str(i) for i in range(1500)))
subprocess.run([str(proxy), '-shared', str(consumer), str(implib), '@' + str(flags),
                '-o', str(work / 'large consumer.dll')], env=env, check=True)
bad = work / 'undefined.c'
bad.write_text('extern void intentionally_missing(void); __declspec(dllexport) void entry(void) { intentionally_missing(); }\n')
failed = subprocess.run([str(proxy), '-shared', str(bad), '-o', str(work / 'bad.dll')], env=env, capture_output=True)
assert failed.returncode != 0
saved = '\n'.join(f.read_text(encoding='utf-8', errors='replace') for f in logs.glob('*.log'))
assert 'intentionally_missing' in saved and 'undefined' in saved.lower()
print('Compiler adapter passed Unicode/space paths, large UNC links, DLL ABI and failure diagnostics')
