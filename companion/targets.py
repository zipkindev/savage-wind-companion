"""Published upstream targets; game preparation always runs on the target host."""
import platform
from dataclasses import dataclass


@dataclass(frozen=True)
class Target:
    label: str
    system: str
    machine: str
    asset_pattern: str
    executable: str
    library: str
    preparation: bool = True


TARGETS = {
    'windows-x64': Target('Windows x64', 'Windows', 'x86_64',
                          r'SavageWind-[0-9A-Za-z.+-]+-windows\.zip',
                          'savagewind.exe', 'swgame.dll'),
    'linux-x64': Target('Linux x64 / Steam Deck', 'Linux', 'x86_64',
                        r'Savage_Wind-[0-9A-Za-z.+-]+-x86_64\.AppImage',
                        'savagewind.AppImage', 'swgame.so'),
    'linux-arm64': Target('Linux ARM64 (experimental)', 'Linux', 'aarch64',
                          r'Savage_Wind-[0-9A-Za-z.+-]+-aarch64\.AppImage',
                          'savagewind.AppImage', 'swgame.so'),
    'macos-arm64': Target('macOS Apple Silicon', 'Darwin', 'aarch64',
                          r'Savage[. ]Wind-[0-9A-Za-z.+-]+-macOS\.dmg',
                          'Savage Wind.app/Contents/MacOS/savagewind', 'swgame.dylib', False),
}


def get_target(name):
    try:
        return TARGETS[name]
    except (KeyError, TypeError):
        raise ValueError(f'Unknown build target: {name}') from None


def host_target():
    machine = platform.machine().lower()
    machine = {'amd64': 'x86_64', 'arm64': 'aarch64'}.get(machine, machine)
    for name, target in TARGETS.items():
        if (target.system, target.machine) == (platform.system(), machine):
            return name
    raise ValueError('No upstream build supports this operating system and architecture')


def require_native(name):
    target = get_target(name)
    if name != host_target():
        raise ValueError(f'{target.label} preparation must run on that target device; '
                         'use fetch-releases to download packages for transfer')
    if not target.preparation:
        raise ValueError('macOS packages can be downloaded, but managed macOS preparation is not yet reviewed')
    return target
