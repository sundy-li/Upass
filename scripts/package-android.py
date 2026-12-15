#!/usr/bin/env python3
"""Package NSH's Rust runner plus the biometric Application (NSH 0.5.1 packages just its own dex)."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / 'native/android'


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--abi', default='arm64-v8a', choices=['arm64-v8a', 'armeabi-v7a', 'x86_64'])
    signing = parser.add_mutually_exclusive_group(required=True)
    signing.add_argument('--debug', action='store_true')
    signing.add_argument('--keystore', type=Path)
    parser.add_argument('--key-alias')
    args = parser.parse_args()
    password = os.environ.pop('NSH_KEYSTORE_PASSWORD', None)
    if args.keystore and not (args.key_alias and password):
        parser.error('Release signing requires --key-alias and NSH_KEYSTORE_PASSWORD.')
    sdk = Path(os.getenv('ANDROID_HOME') or os.environ['ANDROID_SDK_ROOT'])
    tools = sdk / 'build-tools' / os.getenv('ANDROID_BUILD_TOOLS', '35.0.0')
    jar = sdk / 'platforms/android-35/android.jar'
    config = json.loads((ROOT / 'nsh.json').read_text())
    version = config['version']
    out = ROOT / 'dist/android'
    out.mkdir(parents=True, exist_ok=True)
    name = f"Upass-{version}-{args.abi}-{'debug' if args.debug else 'release'}.apk"
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        t = Path(tmp)
        run('nsh', 'package', '--target', 'android', '--abi', args.abi, '--out', t / 'nsh')
        base, = (t / 'nsh').glob('*.apk')
        classes, dex, res = t/'classes', t/'dex', t/'res/mipmap-xxxhdpi'
        classes.mkdir(); dex.mkdir(); res.mkdir(parents=True)
        run('javac', '--release', '8', '-classpath', jar, '-d', classes, *sorted(NATIVE.glob('*.java')))
        run(tools/'d8', '--lib', jar, '--min-api', '30', '--output', dex, *sorted(classes.rglob('*.class')))
        shutil.copy(ROOT/config['icon'], res/'ic_launcher.png')
        run(tools/'aapt2', 'compile', res/'ic_launcher.png', NATIVE/'res/xml/autofill.xml', '-o', t)
        unsigned = t/'unsigned.apk'
        run(tools/'aapt2', 'link', '-I', jar, '-o', unsigned, '--manifest', NATIVE/'AndroidManifest.xml',
            '--min-sdk-version', '30', '--target-sdk-version', '35', '--version-code', str(config['build']),
            '--version-name', version, *t.glob('*.flat'))
        with zipfile.ZipFile(base) as host, zipfile.ZipFile(unsigned, 'a') as apk:
            for info in host.infolist():
                if info.filename == 'classes.dex' or info.filename.startswith(('lib/', 'assets/')):
                    apk.writestr(info.filename, host.read(info))
            apk.write(dex/'classes.dex', 'classes2.dex')
        final = t/name
        run(tools/'zipalign', '-P', '16', '-f', '4', unsigned, final)
        subprocess.run([tools/'apksigner', 'sign', '--ks', args.keystore or Path.home()/'.android/debug.keystore',
                        '--ks-key-alias', args.key_alias or 'androiddebugkey', '--ks-pass', 'stdin', final],
                       input=('android' if args.debug else password) + '\n', text=True, check=True)
        run(tools/'apksigner', 'verify', '--verbose', final)
        run(tools/'zipalign', '-c', '-P', '16', '4', final)
        final.replace(out/name)
    print(out/name)


if __name__ == '__main__':
    main()
