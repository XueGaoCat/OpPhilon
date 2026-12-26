"""Exercise IPA layout and target checks without an Apple SDK or a signing key."""
from pathlib import Path
import plistlib
import stat
import struct
import tempfile
import unittest
from zipfile import ZipFile

from tools.ios_package import package


def macho(platform, cpu=0x0100000c, kind=2):
    # Synthetic header only, with one unrelated load command before LC_BUILD_VERSION.
    version = struct.pack('<6I', 0x32, 24, platform, 15 << 16, 26 << 16, 0)
    commands = struct.pack('<II16x', 0x1b, 24) + version
    return struct.pack('<8I', 0xfeedfacf, cpu, 0, kind, 2, len(commands), 0, 0) + commands


class IpaTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.binary = self.root / 'opphilon'
        self.license = self.root / 'OFL-NotoSansSC.txt'
        self.license.write_text('test license', encoding='utf-8')
        self.output = self.root / 'ios'

    def build(self, data):
        self.binary.write_bytes(data)
        return package(self.binary, self.output, '2.3.4', '15.0', self.license)

    def test_fresh_payload_on_rebuild(self):
        first = self.build(macho(2))
        self.assertEqual(first, self.output / 'OpPhilon.ipa')
        (self.output / 'OpPhilon.app' / 'old.mobileprovision').write_bytes(b'old')
        data = macho(2) + b'new executable'
        with ZipFile(self.build(data)) as ipa:
            root = 'Payload/OpPhilon.app/'
            self.assertIsNone(ipa.testzip())
            self.assertCountEqual(ipa.namelist(), [root + name for name in (
                'OpPhilon', 'Info.plist', self.license.name
            )])
            info = plistlib.loads(ipa.read(root + 'Info.plist'))
            self.assertEqual(info['CFBundleIdentifier'], 'cat.xuegao.opphilon')
            self.assertEqual(info['CFBundleShortVersionString'], '2.3.4')
            self.assertEqual(info['MinimumOSVersion'], '15.0')
            self.assertEqual(info['CFBundleSupportedPlatforms'], ['iPhoneOS'])
            executable = root + info['CFBundleExecutable']
            self.assertEqual(ipa.read(executable), data)
            self.assertEqual(stat.S_IMODE(ipa.getinfo(executable).external_attr >> 16), 0o755)

    def test_reject_wrong_platform_architecture_and_corrupt_input(self):
        for data in (macho(1), macho(7), macho(2, cpu=0x01000007), macho(2, kind=6),
                     b'', macho(2)[:-3], macho(2)[:32] + bytes(48)):
            with self.subTest(header=data), self.assertRaises(ValueError):
                self.build(data)
        self.assertFalse((self.output / 'OpPhilon.ipa').exists())
