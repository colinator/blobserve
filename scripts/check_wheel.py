#!/usr/bin/env python3
"""Install a wheel offline into a clean environment and exercise its bundled executable."""
import argparse
import email
import hashlib
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import subprocess
import tempfile
import time
import urllib.request
import venv
import zipfile


def run(args, **kwargs):
    return subprocess.run([str(a) for a in args], check=True, capture_output=True, text=True, **kwargs)


def check(wheel):
    with zipfile.ZipFile(wheel) as archive:
        metadata_path, = [n for n in archive.namelist() if n.endswith('.dist-info/METADATA')]
        metadata = email.message_from_bytes(archive.read(metadata_path))
        assert metadata['Name'] == 'blobserve'
        assert not metadata.get_all('Requires-Dist'), 'Executable wheel must have no runtime dependencies'
        wheel_metadata = archive.read(metadata_path.replace('METADATA', 'WHEEL')).decode()
        assert 'Tag: py3-none-' in wheel_metadata, wheel_metadata
        assert any(n.endswith('.data/scripts/blobserve') for n in archive.namelist())
    with tempfile.TemporaryDirectory(prefix='blobserve-wheel-') as temporary:
        root = Path(temporary)
        environment = root / 'environment'
        venv.EnvBuilder(with_pip=True).create(environment)
        python = environment / 'bin/python'
        binary = environment / 'bin/blobserve'
        run([python, '-m', 'pip', 'install', '--no-index', '--no-deps', wheel], cwd=root)
        env = {k: v for k, v in os.environ.items() if not k.startswith(('BLOBSERVE_', 'PYTHON', 'RUST', 'CARGO'))}
        env.update(PATH=str(environment / 'bin') + os.pathsep + os.defpath,
                   BLOBSERVE_CONFIG_DIR=str(root / 'configuration'),
                   BLOBSERVE_DATA_DIR=str(root / 'storage'),
                   BLOBSERVE_TOKEN=secrets.token_hex(32),
                   BLOBSERVE_HOST='127.0.0.1')
        assert run(['blobserve', '--version'], env=env, cwd=root).stdout.strip() == 'blobserve ' + metadata['Version']
        assert 'Usage:' in run(['blobserve', '--help'], env=env, cwd=root).stdout
        guide = run(['blobserve', 'skill', 'show'], env=env, cwd=root).stdout
        skill = root / 'exported skill'
        run(['blobserve', 'skill', 'export', skill], env=env, cwd=root)
        assert (skill / 'SKILL.md').read_text() == guide
        existing = (skill / 'scripts/upload.py').read_bytes()
        rejected = subprocess.run([str(binary), 'skill', 'export', str(skill)], env=env, cwd=root,
                                  capture_output=True, text=True)
        assert rejected.returncode != 0
        assert (skill / 'scripts/upload.py').read_bytes() == existing
        assert not (root / 'configuration').exists(), 'Informational commands must not configure the server'
        with socket.socket() as reservation:
            reservation.bind(('127.0.0.1', 0))
            env['BLOBSERVE_PORT'] = str(reservation.getsockname()[1])
        url = 'http://127.0.0.1:' + env['BLOBSERVE_PORT']
        env['BLOBSERVE_URL'] = url
        log = root / 'server.log'
        with log.open('w') as output:
            process = subprocess.Popen([str(binary), '--headless'], env=env, cwd=root,
                                       stdout=output, stderr=subprocess.STDOUT)
            try:
                for _ in range(100):
                    if process.poll() is not None:
                        raise RuntimeError('Installed server exited before readiness')
                    try:
                        with urllib.request.urlopen(url + '/health', timeout=.2):
                            break
                    except OSError:
                        time.sleep(.05)
                else:
                    raise RuntimeError('Installed server did not become ready')
                source = root / 'cube-🤖.png'
                source.write_bytes(b'wheel smoke test: opaque bytes')
                handle = json.loads(run([python, skill / 'scripts/upload.py', source], env=env, cwd=root).stdout)
                assert handle['filename'] == source.name
                assert handle['sha256'] == hashlib.sha256(source.read_bytes()).hexdigest()
                destination = root / 'downloaded.png'
                run([python, skill / 'scripts/download.py', handle['artifact_id'], destination], env=env, cwd=root)
                assert source.read_bytes() == destination.read_bytes()
                with urllib.request.urlopen(url + '/agent-guide', timeout=2) as response:
                    assert response.read().decode() == guide
            finally:
                if process.poll() is None:
                    process.send_signal(signal.SIGINT)
                    try:
                        process.wait(timeout=8)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()
                assert process.returncode == 0, 'Installed server failed during shutdown'
    print('Wheel passed clean-install, CLI, skill export and authenticated Unicode transfer checks:', wheel.name)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('wheel', type=Path, nargs='+')
    for wheel in parser.parse_args().wheel:
        check(wheel.resolve())
