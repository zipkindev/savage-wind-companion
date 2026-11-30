"""Build the companion's Windows extractor independently from pinned public source."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import zipfile

SOURCE = '1d64a83450e025622f3468c28fc4164dad2c5ef6'
root = Path(__file__).resolve().parents[2]
build = Path(os.environ['CODEX_BUILD_DIR']) / 'extractor-source'
out = Path(os.environ['CODEX_OUTPUT_DIR'])
if build.exists():
    raise SystemExit('Choose a fresh scratch build directory.')
subprocess.run(['git', 'clone', '--no-checkout', 'https://github.com/SciresM/hactool.git', str(build)], check=True)
subprocess.run(['git','-C',str(build),'checkout','--detach',SOURCE],check=True)
for name in ('portable.patch','unicode.patch','mbedtls-asm-clobbers.patch'):
    subprocess.run(['git','-C',str(build),'apply',str(root/'patches/extractor'/name)],check=True)
(build/'config.mk').write_text('CC = x86_64-w64-mingw32-gcc\nEXEEXT = .exe\nCFLAGS = -O2 -std=gnu11\nLDFLAGS = -lmbedtls -lmbedx509 -lmbedcrypto -static\n')
subprocess.run(['make','-j4','CC=x86_64-w64-mingw32-gcc','AR=x86_64-w64-mingw32-ar','WINDRES=x86_64-w64-mingw32-windres'],cwd=build,check=True)
archive = out/'extractor-windows-x64.zip'
with zipfile.ZipFile(archive,'x',compression=zipfile.ZIP_DEFLATED) as z:
    z.write(build/'hactool.exe','hactool.exe')
    for path in [build/'LICENSE', *list((build/'mbedtls').glob('*LICENSE*')), *list((build/'mbedtls').glob('*COPYING*'))]:
        if path.is_file(): z.write(path,'licenses/'+path.relative_to(build).as_posix())
    z.write(root/'companion/vendor/TotK-LICENSE','licenses/patches-MIT.txt')
    z.writestr('provenance.json',json.dumps(dict(source='https://github.com/SciresM/hactool',commit=SOURCE,patches={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in (root/'patches/extractor').glob('*.patch')}),indent=2))
print('Extractor bundle:',archive)
print('SHA256:',hashlib.sha256(archive.read_bytes()).hexdigest())
