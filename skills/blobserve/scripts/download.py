#!/usr/bin/env python3
"""Bounded, authenticated, atomic Blobserve download with SHA-256 verification."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import tempfile
import urllib.error
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def download_artifact(artifact_id_or_hash, output_path, server_url="http://127.0.0.1:8790",
                      token=None, verify_hash=True, max_bytes=50 * 1024 * 1024, timeout=30):
    base = server_url.rstrip("/")
    endpoint = urllib.parse.urlsplit(base)
    if endpoint.scheme not in {"http", "https"} or not endpoint.hostname or endpoint.username or endpoint.password or endpoint.query or endpoint.fragment:
        raise ValueError("Server must be a configured HTTP(S) endpoint without URL credentials")
    value = artifact_id_or_hash.strip()
    if value.startswith(("http://", "https://")):
        parsed = urllib.parse.urlsplit(value)
        if ((parsed.scheme, parsed.netloc) != (endpoint.scheme, endpoint.netloc)
                or parsed.query or parsed.fragment or parsed.username or parsed.password):
            raise ValueError("Artifact URL must belong to the configured Blobserve server")
        prefix = endpoint.path.rstrip("/") + "/v1/artifacts/sha256/"
        if not parsed.path.startswith(prefix):
            raise ValueError("Invalid artifact URL path")
        digest = parsed.path[len(prefix):]
    else:
        digest = value.removeprefix("sha256:")
    if not re.fullmatch(r"[a-f0-9]{64}", digest):
        raise ValueError("Expected a lowercase SHA-256 artifact ID")
    request = urllib.request.Request(base + "/v1/artifacts/sha256/" + digest,
                                    headers={"Authorization": "Bearer " + token} if token else {})
    target = Path(output_path)
    target.parent.mkdir(parents=True, exist_ok=True)
    temp_path = None
    try:
        with tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as output:
            temp_path = Path(output.name)
            hasher = hashlib.sha256()
            size = 0
            with urllib.request.build_opener(NoRedirect()).open(request, timeout=timeout) as response:
                while chunk := response.read(65536):
                    size += len(chunk)
                    if size > max_bytes:
                        raise ValueError("Artifact exceeds configured download limit")
                    hasher.update(chunk)
                    output.write(chunk)
            if verify_hash and hasher.hexdigest() != digest:
                raise ValueError("Artifact SHA-256 verification failed")
            output.flush()
            os.fsync(output.fileno())
        os.replace(temp_path, target)
        temp_path = None
        return {"path": str(target), "size": size, "verified": bool(verify_hash)}
    finally:
        if temp_path is not None:
            temp_path.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifact", help="sha256:ID, hash, or same-server artifact URL")
    parser.add_argument("output")
    parser.add_argument("--server", default=os.getenv("BLOBSERVE_URL", "http://127.0.0.1:8790"))
    parser.add_argument("--token", default=os.getenv("BLOBSERVE_TOKEN"))
    parser.add_argument("--max-bytes", type=int, default=50 * 1024 * 1024)
    args = parser.parse_args()
    try:
        result = download_artifact(args.artifact, args.output, args.server, args.token,
                                   max_bytes=args.max_bytes)
    except (ValueError, OSError, urllib.error.URLError) as exc:
        # Do not print server response bodies or request headers containing credentials.
        parser.exit(1, f"Download failed: {type(exc).__name__}\n")
    print(f"Downloaded {result['size']} bytes (SHA-256 verified)")


if __name__ == "__main__":
    main()
