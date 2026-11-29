#!/usr/bin/env python3
"""
Blobserve CLI Upload Helper (True Chunked Streaming)
Streams binary files to Blobserve in bounded chunks without reading entire files into RAM.
Supports Bearer token authentication.
Zero external dependencies (uses Python standard library).
"""

import argparse
import json
import mimetypes
import os
import sys
import urllib.request
import urllib.error
from urllib.parse import quote, urlsplit


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None



def upload_file(
    filepath: str,
    server_url: str = "http://127.0.0.1:8790",
    token: str = None,
) -> dict:
    if not os.path.isfile(filepath):
        sys.stderr.write(f"Error: File not found: {filepath}\n")
        sys.exit(1)

    filename = os.path.basename(filepath)
    mime_type, _ = mimetypes.guess_type(filepath)
    if not mime_type:
        mime_type = "application/octet-stream"

    file_size = os.path.getsize(filepath)
    parsed = urlsplit(server_url)
    if parsed.scheme not in {"http", "https"} or not parsed.hostname or parsed.username or parsed.password or parsed.query or parsed.fragment:
        raise ValueError("Invalid Blobserve endpoint")
    upload_url = f"{server_url.rstrip('/')}/v1/artifacts"

    headers = {
        "Content-Type": mime_type,
        "X-Artifact-Filename-Encoded": quote(filename, safe=""),
        "Content-Length": str(file_size),
    }

    if token:
        headers["Authorization"] = f"Bearer {token}"

    # Python's urllib streams file-like objects without loading whole file into memory
    with open(filepath, "rb") as f:
        req = urllib.request.Request(
            upload_url,
            data=f,
            headers=headers,
            method="POST",
        )

        try:
            with urllib.request.build_opener(NoRedirect()).open(req, timeout=30) as resp:
                response_bytes = resp.read(65537)
                if len(response_bytes) > 65536:
                    raise ValueError("Oversized Blobserve response")
                return json.loads(response_bytes.decode("utf-8"))
        except urllib.error.HTTPError as e:
            err_msg = "Check endpoint and credentials"
            sys.stderr.write(f"Upload failed (HTTP {e.code}): {err_msg}\n")
            sys.exit(1)
        except urllib.error.URLError as e:
            sys.stderr.write(f"Error connecting to Blobserve at {server_url}: {e}\n")
            sys.stderr.write("Make sure Blobserve is running (`./target/release/blobserve`).\n")
            sys.exit(1)


def main():
    parser = argparse.ArgumentParser(description="Upload binary file to Blobserve with streaming")
    parser.add_argument("file", help="Path to local file to upload")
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

    result = upload_file(args.file, server_url=args.server, token=args.token)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
