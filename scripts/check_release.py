#!/usr/bin/env python3
"""Validate the artifact set before allowing either registry publication."""
import argparse
import email
import os
from pathlib import Path
import tarfile
import tomllib
import zipfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    directory = parser.parse_args().directory
    root = Path(__file__).resolve().parents[1]
    version = tomllib.loads((root / 'Cargo.toml').read_text())['package']['version']
    wheels = list(directory.glob('*.whl'))
    assert len(wheels) == 4, 'Expected exactly four platform wheels'
    expected = {('macosx', 'arm64'), ('macosx', 'x86_64'),
                ('manylinux', 'aarch64'), ('manylinux', 'x86_64')}
    found = set()
    for wheel in wheels:
        with zipfile.ZipFile(wheel) as archive:
            path, = [p for p in archive.namelist() if p.endswith('.dist-info/METADATA')]
            metadata = email.message_from_bytes(archive.read(path))
            assert metadata['Name'] == 'blobserve' and metadata['Version'] == version
        platform = 'macosx' if 'macosx_' in wheel.name else 'manylinux'
        arch = next((a for a in ('aarch64', 'arm64', 'x86_64') if wheel.name.endswith(a + '.whl')), None)
        assert platform != 'manylinux' or 'manylinux_2_28_' in wheel.name, wheel.name
        assert 'py3-none-' in wheel.name, wheel.name
        found.add((platform, arch))
    assert found == expected, found
    source, = directory.glob('*.tar.gz')
    with tarfile.open(source) as archive:
        packages = [m for m in archive.getmembers() if m.name.endswith('/PKG-INFO')]
        metadata = email.message_from_bytes(archive.extractfile(packages[0]).read())
        assert metadata['Name'] == 'blobserve' and metadata['Version'] == version
    if os.environ.get('RELEASE_DESTINATION') == 'pypi':
        assert os.environ.get('GITHUB_REF') == 'refs/tags/v' + version, 'PyPI publication requires the matching vVERSION tag'
    print('Release artifacts validated for', version)


if __name__ == '__main__':
    main()
