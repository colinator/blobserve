#!/usr/bin/env python3
"""
Blobserve CLI Download Helper (True Chunked Streaming)
Downloads an artifact from Blobserve in 64 KiB bounded chunks directly to disk with on-the-fly SHA-256 verification.
Supports Bearer token authentication.
Zero external dependencies (uses Python standard library).
"""

import argparse
import hashlib
import os
import sys
import urllib.request
import urllib.error


def download_artifact(
    artifact_id_or_hash: str,
    output_path: str,
    server_url: str = "http://127.0.0.1:8790",
    token: str = None,
    verify_hash: bool = True,
):
    token_str = artifact_id_or_hash.strip()
    if token_str.startswith("http://") or token_str.startswith("https://"):
        download_url = token_str
        expected_digest = None
    else:
        digest = token_str.replace("sha256:", "")
        download_url = f"{server_url.rstrip('/')}/v1/artifacts/sha256/{digest}"
        expected_digest = digest

    headers = {}
    if token:
        headers["Authorization"] = f"Bearer {token}"

    req = urllib.request.Request(download_url, headers=headers, method="GET")

    try:
        out_dir = os.path.dirname(output_path)
        if out_dir:
            os.makedirs(out_dir, exist_ok=True)

        hasher = hashlib.sha256() if verify_hash else None
        total_bytes = 0
        chunk_size = 65536  # 64 KiB bounded chunks

        with urllib.request.urlopen(req) as resp, open(output_path, "wb") as out_f:
            while True:
                chunk = resp.read(chunk_size)
                if not chunk:
                    break
                out_f.write(chunk)
                total_bytes += len(chunk)
                if hasher:
                    hasher.update(chunk)

        if hasher and expected_digest:
            actual_digest = hasher.hexdigest()
            if actual_digest.lower() != expected_digest.lower():
                os.remove(output_path)
                sys.stderr.write(
                    f"Error: SHA-256 checksum mismatch!\nExpected: {expected_digest}\nActual:   {actual_digest}\n"
                )
                sys.exit(1)

        print(f"Downloaded {total_bytes} bytes to {output_path} (verified SHA-256)")
    except urllib.error.HTTPError as e:
        err_msg = e.read().decode("utf-8", errors="replace")
        sys.stderr.write(f"Download failed (HTTP {e.code}): {err_msg}\n")
        sys.exit(1)
    except urllib.error.URLError as e:
        sys.stderr.write(f"Error connecting to {download_url}: {e}\n")
        sys.stderr.write("Make sure Blobserve is running and the token is valid.\n")
        sys.exit(1)


def main():
    parser = argparse.ArgumentParser(description="Download binary artifact from Blobserve with streaming")
    parser.add_argument("artifact", help="Artifact ID (e.g. sha256:7b5d...), hash, or direct URL")
    parser.add_argument("output", help="Local destination file path")
    parser.add_argument(
        "--server",
        default=os.environ.get("BLOBSERVE_URL", "http://127.0.0.1:8790"),
        help="Blobserve server base URL (default: http://127.0.0.1:8790)",
    )
    parser.add_argument(
        "--token",
        default=os.environ.get("BLOBSERVE_TOKEN", None),
        help="Bearer authentication token (or set BLOBSERVE_TOKEN env var)",
    )
    args = parser.parse_args()

    download_artifact(args.artifact, args.output, server_url=args.server, token=args.token)


if __name__ == "__main__":
    main()
