import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import io

spec = importlib.util.spec_from_file_location("download", Path(__file__).parents[1] / "skills/blobserve/scripts/download.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class DownloadTests(unittest.TestCase):
    def test_untrusted_url_rejected_before_network(self):
        with self.assertRaises(ValueError):
            module.download_artifact("https://evil.test/v1/artifacts/sha256/" + "a"*64,
                                     "/tmp/unused", token="secret")

    def test_corruption_preserves_existing_file_and_cleans_temporary(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "existing.png"
            output.write_bytes(b"keep me")
            with patch.object(module.urllib.request.OpenerDirector, "open", return_value=io.BytesIO(b"corrupt")):
                with self.assertRaises(ValueError):
                    module.download_artifact("a"*64, output, token="secret")
            self.assertEqual(output.read_bytes(), b"keep me")
            self.assertEqual(list(Path(directory).iterdir()), [output])

    def test_valid_download_and_size_limit(self):
        payload = b"verified"
        digest = hashlib.sha256(payload).hexdigest()
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "artifact"
            with patch.object(module.urllib.request.OpenerDirector, "open", return_value=io.BytesIO(payload)):
                result = module.download_artifact(digest, output)
            self.assertTrue(result["verified"])
            self.assertEqual(output.read_bytes(), payload)
            with patch.object(module.urllib.request.OpenerDirector, "open", return_value=io.BytesIO(payload)):
                with self.assertRaises(ValueError):
                    module.download_artifact(digest, output, max_bytes=2)
            self.assertEqual(output.read_bytes(), payload)


if __name__ == "__main__":
    unittest.main()
