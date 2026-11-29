"""Release gate regressions: incomplete artifacts and a wrong production ref fail closed."""
import io
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / 'Cargo.toml').read_text())['package']['version']


class ReleaseTests(unittest.TestCase):
    def artifacts(self, directory):
        content = f'Metadata-Version: 2.4\nName: blobserve\nVersion: {VERSION}\n\n'.encode()
        for platform in ('macosx_11_0_arm64', 'macosx_11_0_x86_64',
                         'manylinux_2_28_aarch64', 'manylinux_2_28_x86_64'):
            path = directory / f'blobserve-{VERSION}-py3-none-{platform}.whl'
            with zipfile.ZipFile(path, 'w') as archive:
                archive.writestr(f'blobserve-{VERSION}.dist-info/METADATA', content)
        with tarfile.open(directory / f'blobserve-{VERSION}.tar.gz', 'w:gz') as archive:
            entry = tarfile.TarInfo(f'blobserve-{VERSION}/PKG-INFO')
            entry.size = len(content)
            archive.addfile(entry, io.BytesIO(content))

    def check(self, directory, ref):
        environment = {**os.environ, 'RELEASE_DESTINATION': 'pypi', 'GITHUB_REF': ref}
        return subprocess.run([sys.executable, str(ROOT / 'scripts/check_release.py'), str(directory)],
                              env=environment, capture_output=True)

    def test_production_requires_full_platform_set_and_matching_tag(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.artifacts(directory)
            self.assertEqual(self.check(directory, 'refs/tags/v' + VERSION).returncode, 0)
            self.assertNotEqual(self.check(directory, 'refs/heads/main').returncode, 0)
            next(directory.glob('*aarch64.whl')).unlink()
            self.assertNotEqual(self.check(directory, 'refs/tags/v' + VERSION).returncode, 0)

    def test_mismatched_wheel_version_cannot_be_published(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.artifacts(directory)
            wheel = next(directory.glob('*.whl'))
            with zipfile.ZipFile(wheel, 'w') as archive:
                archive.writestr('blobserve.dist-info/METADATA', 'Name: blobserve\nVersion: 99.0.0\n')
            self.assertNotEqual(self.check(directory, 'refs/tags/v' + VERSION).returncode, 0)
