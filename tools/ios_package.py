"""Bundle the ARM64 iPhoneOS binary without requiring a signing identity."""
import json
from pathlib import Path
import plistlib
import shutil
import stat
import struct
import sys
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED


def check_device_binary(path):
    # arm64 is shared by real devices, Macs and simulators. LC_BUILD_VERSION
    # distinguishes these, even when lipo reports the same architecture.
    with path.open('rb') as binary:
        header = binary.read(32)
        if len(header) != 32:
            raise ValueError('Truncated Mach-O header')
        magic, cpu, _, kind, count, size, _, _ = struct.unpack('<8I', header)
        if (magic, cpu, kind) != (0xfeedfacf, 0x0100000c, 2):
            raise ValueError('Expected a thin arm64 Mach-O executable')
        end = 32 + size
        if end > path.stat().st_size:
            raise ValueError('Truncated Mach-O commands')
        for _ in range(count):
            start = binary.tell()
            if start + 8 > end:
                break
            cmd, length = struct.unpack('<II', binary.read(8))
            if length < 8 or start + length > end:
                raise ValueError('Invalid Mach-O command size')
            if cmd == 0x32 and length >= 24:  # LC_BUILD_VERSION
                platform, = struct.unpack('<I', binary.read(4))
                if platform == 2:  # PLATFORM_IOS, not PLATFORM_IOSSIMULATOR
                    return
                raise ValueError(f'Expected iPhoneOS, got Mach-O platform {platform}')
            binary.seek(start + length)
    raise ValueError('Missing iPhoneOS build version in executable')


def package(binary, output, version, minimum, license_file):
    check_device_binary(binary)
    app = output / 'OpPhilon.app'
    app.mkdir(parents=True, exist_ok=True)
    executable = app / 'OpPhilon'
    shutil.copyfile(binary, executable)
    executable.chmod(0o755)
    shutil.copyfile(license_file, app / license_file.name)
    orientations = ['UIInterfaceOrientationLandscapeLeft', 'UIInterfaceOrientationLandscapeRight']
    info = {
        'CFBundleDisplayName': 'OpPhilon',
        'CFBundleName': 'OpPhilon',
        'CFBundleExecutable': executable.name,
        'CFBundleIdentifier': 'cat.xuegao.opphilon',
        'CFBundleInfoDictionaryVersion': '6.0',
        'CFBundlePackageType': 'APPL',
        'CFBundleShortVersionString': version,
        'CFBundleVersion': '1',
        'CFBundleSupportedPlatforms': ['iPhoneOS'],
        'MinimumOSVersion': minimum,
        'LSRequiresIPhoneOS': True,
        'UIDeviceFamily': [1, 2],
        'UIRequiredDeviceCapabilities': ['arm64'],
        'UISupportedInterfaceOrientations': orientations,
        'UISupportedInterfaceOrientations~ipad': orientations,
        'UIRequiresFullScreen': True,
        'NSLocalNetworkUsageDescription': '连接同一网络的 OpPhilon 多人房间，获取房间谱面并同步对局。',
        'UIStatusBarHidden': True,
        'UILaunchScreen': {},
        'UIFileSharingEnabled': True,
        'LSSupportsOpeningDocumentsInPlace': True,
    }
    plist = app / 'Info.plist'
    plist.write_bytes(plistlib.dumps(info))

    # Only include this build's inputs. Unrelated files and old signatures
    # in the local output directory must never leak into the public artifact.
    ipa = output / 'OpPhilon.ipa'
    temp = ipa.with_suffix('.ipa.tmp')
    with ZipFile(temp, 'w') as archive:
        for path in (executable, plist, app / license_file.name):
            entry = ZipInfo(f'Payload/{app.name}/{path.name}')
            entry.create_system = 3
            mode = 0o755 if path == executable else 0o644
            entry.external_attr = (stat.S_IFREG | mode) << 16
            entry.compress_type = ZIP_DEFLATED
            with path.open('rb') as src, archive.open(entry, 'w') as dst:
                shutil.copyfileobj(src, dst)
    temp.replace(ipa)
    return ipa


if __name__ == '__main__':
    binary, output, minimum = sys.argv[1:]
    metadata = json.load(sys.stdin)
    project = next(p for p in metadata['packages'] if p['name'] == 'opphilon')
    package(Path(binary), Path(output), project['version'], minimum, Path('public/OFL-NotoSansSC.txt'))
