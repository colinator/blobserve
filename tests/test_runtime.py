"""Process-level regressions: tests exercise the real listener supervisor and helpers."""
import hashlib
import http.client
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import unittest
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/debug/blobserve"


def port():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


class RuntimeTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.directory = Path(self.temporary.name)
        self.processes = []

    def tearDown(self):
        for process in self.processes:
            if process.poll() is None:
                process.send_signal(signal.SIGINT)
                try:
                    process.wait(timeout=7)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
        self.temporary.cleanup()

    def launch(self, name, address, storage=None):
        config = self.directory / name
        environment = {**os.environ, "BLOBSERVE_CONFIG_DIR": str(config),
                       "BLOBSERVE_DATA_DIR": str(storage or config / "storage"),
                       "BLOBSERVE_HOST": "127.0.0.1", "BLOBSERVE_PORT": str(address),
                       "BLOBSERVE_TOKEN": "test-runtime-only"}
        process = subprocess.Popen([str(BINARY), "--headless"], env=environment,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.processes.append(process)
        return process, environment

    def ready(self, process, address):
        for _ in range(100):
            self.assertIsNone(process.poll(), "server exited before readiness")
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{address}/health", timeout=.2):
                    return
            except OSError:
                time.sleep(.02)
        self.fail("server failed to become ready")

    def test_occupied_startup_port_exits_without_persisting_bad_config(self):
        with socket.socket() as busy:
            busy.bind(("127.0.0.1", 0))
            busy.listen()
            process, _ = self.launch("occupied", busy.getsockname()[1])
            self.assertNotEqual(process.wait(timeout=3), 0)
            self.assertFalse((self.directory / "occupied/config.json").exists())

    def test_second_instance_preserves_active_upload_and_config(self):
        address = port()
        first, _ = self.launch("owner", address)
        self.ready(first, address)
        config = self.directory / "owner/config.json"
        original = config.read_bytes()
        connection = http.client.HTTPConnection("127.0.0.1", address, timeout=3)
        self.addCleanup(connection.close)
        connection.putrequest("POST", "/v1/artifacts")
        connection.putheader("Authorization", "Bearer test-runtime-only")
        connection.putheader("Content-Length", "12")
        connection.endheaders()
        connection.send(b"first-")
        temporary = self.directory / "owner/storage/tmp"
        for _ in range(100):
            if list(temporary.iterdir()):
                break
            time.sleep(.01)
        before = list(temporary.iterdir())
        self.assertEqual(len(before), 1)
        second, _ = self.launch("owner", port())
        self.assertNotEqual(second.wait(timeout=3), 0)
        self.assertEqual(list(temporary.iterdir()), before)
        self.assertEqual(config.read_bytes(), original)
        # A different config directory must not allow the same storage to be shared.
        third, _ = self.launch("other", port(), self.directory / "owner/storage")
        self.assertNotEqual(third.wait(timeout=3), 0)
        self.assertEqual(list(temporary.iterdir()), before)
        fourth, _ = self.launch("owner", port(), self.directory / "different-storage")
        self.assertNotEqual(fourth.wait(timeout=3), 0)
        self.assertEqual(config.read_bytes(), original)
        connection.send(b"second")
        response = connection.getresponse()
        self.assertEqual(response.status, 201)
        self.assertEqual(json.load(response)["sha256"], hashlib.sha256(b"first-second").hexdigest())
        connection.close()
        first.send_signal(signal.SIGINT)
        self.assertEqual(first.wait(timeout=7), 0)
        restarted, _ = self.launch("owner", address)
        self.ready(restarted, address)

    def test_successful_rebind_drains_an_inflight_upload(self):
        address = port()
        process, _ = self.launch("drain", address)
        self.ready(process, address)
        connection = http.client.HTTPConnection("127.0.0.1", address, timeout=3)
        self.addCleanup(connection.close)
        connection.putrequest("POST", "/v1/artifacts")
        connection.putheader("Authorization", "Bearer test-runtime-only")
        connection.putheader("Content-Length", "12")
        connection.endheaders()
        connection.send(b"first-")
        next_address = port()
        request = urllib.request.Request(f"http://127.0.0.1:{address}/v1/config",
            data=json.dumps({"port": next_address}).encode(),
            headers={"Authorization":"Bearer test-runtime-only", "Content-Type":"application/json"})
        with urllib.request.urlopen(request, timeout=3) as response:
            self.assertEqual(json.load(response)["status"], "rebound")
        self.ready(process, next_address)
        connection.send(b"second")
        response = connection.getresponse()
        self.assertEqual(response.status, 201)
        self.assertEqual(json.load(response)["sha256"], hashlib.sha256(b"first-second").hexdigest())

    def test_installed_skill_helpers_roundtrip_unicode_from_unrelated_directory(self):
        address = port()
        process, environment = self.launch("helpers", address)
        self.ready(process, address)
        skill = self.directory / "installed-skill"
        shutil.copytree(ROOT / "skills/blobserve", skill)
        workspace = self.directory / "unrelated"
        workspace.mkdir()
        source = workspace / "cube-🤖.png"
        source.write_bytes(b"opaque test image bytes")
        environment["BLOBSERVE_URL"] = f"http://127.0.0.1:{address}"
        uploaded = subprocess.run([os.sys.executable, str(skill / "scripts/upload.py"), str(source)],
                                  cwd=workspace, env=environment, capture_output=True, check=True)
        handle = json.loads(uploaded.stdout)
        self.assertEqual(handle["filename"], source.name)
        destination = workspace / "download.png"
        subprocess.run([os.sys.executable, str(skill / "scripts/download.py"), handle["artifact_id"], str(destination)],
                       cwd=workspace, env=environment, capture_output=True, check=True)
        self.assertEqual(source.read_bytes(), destination.read_bytes())
