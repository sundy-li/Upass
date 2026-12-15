"""Smoke-test the final CI artifact, not the intermediate NSH runner."""
import argparse
import json
import os
import platform
import plistlib
import subprocess
from pathlib import Path
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
CONF = json.loads((ROOT / 'nsh.json').read_text(encoding='utf-8'))
VERSION = CONF['version']


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check(archive, target):
    with ZipFile(archive) as z:
        require(z.testzip() is None, 'Archive CRC check failed')
        if target in ('ios', 'macos'):
            prefix = 'Upass.app/' if target == 'ios' else f'Upass-{VERSION}/Upass.app/Contents/'
            info = plistlib.loads(z.read(prefix + 'Info.plist'))
            require(info['CFBundleIdentifier'] == CONF['id'] and
                    info['CFBundleShortVersionString'] == VERSION, 'Wrong Apple app identity')
            exe = prefix + ('' if target == 'ios' else 'MacOS/') + info['CFBundleExecutable']
            require(z.getinfo(exe).file_size > 0, 'Missing Apple executable')
            if target == 'ios':
                require(info.get('NSFaceIDUsageDescription') and 'iPhoneOS' in info['CFBundleSupportedPlatforms'],
                        'Expected a device build with the Face ID usage description')
            else:
                for f in ('upass', 'CLI.md'):
                    require(z.getinfo(f'Upass-{VERSION}/' + f).file_size > 0, 'Missing CLI delivery: ' + f)
                if 'arm64' in archive.name:
                    require(z.getinfo(prefix + 'Resources/mlx.metallib').file_size > 0, 'Missing Metal runtime kernels')
                    require(not any(n.endswith('.upmodel') for n in z.namelist()), 'Optional model unexpectedly bundled in app archive')
                for f in (ROOT / 'extension').rglob('*'):
                    if f.is_file() and f.name != '.DS_Store' and '_metadata' not in f.parts:
                        require(z.read(f'Upass-{VERSION}/' + f.relative_to(ROOT).as_posix()) == f.read_bytes(),
                                f'Extension file missing or different: {f.name}')
        elif target == 'windows':
            info = json.loads(z.read('Upass/nsh/app.json'))
            require(info['id'] == CONF['id'] and info['version'] == VERSION, 'Wrong Windows app identity')
            with z.open('Upass/Upass.exe') as binary:
                require(binary.read(2) == b'MZ', 'Not a Windows executable')
        else:
            require(z.getinfo('lib/arm64-v8a/libnsh.so').file_size > 0 and
                    b'Lapp/upass/BioApp;' in z.read('classes2.dex'), 'Missing Android biometric host')
            tools = Path(os.environ['ANDROID_HOME']) / 'build-tools' / os.getenv('ANDROID_BUILD_TOOLS', '35.0.0')
            manifest = subprocess.check_output([tools / 'aapt2', 'dump', 'badging', archive], text=True)
            for value in (f"name='{CONF['id']}'", f"versionName='{VERSION}'", 'android.permission.USE_BIOMETRIC', 'android.permission.INTERNET'):
                require(value in manifest, f'Missing APK metadata: {value}')
            subprocess.run([tools / 'apksigner', 'verify', archive], check=True)


if __name__ == '__main__':
    defaults = {'macos': f'Upass-{VERSION}-macOS-{platform.machine()}.zip', 'windows': 'windows/Upass.zip',
                'ios': 'ios/Upass-ios-unsigned.zip', 'android': f'android/Upass-{VERSION}-arm64-v8a-debug.apk'}
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('target', choices=defaults)
    p.add_argument('archive', type=Path, nargs='?', help='Override the default dist/ artifact path')
    args = p.parse_args()
    path = args.archive or ROOT / 'dist' / defaults[args.target]
    check(path, args.target)
    print(f'PASS: {path.name}')
