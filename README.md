# 📦 Blobserve

> **Authenticated, out-of-band binary artifact storage for trusted agent tools.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org/)
[![macOS Menu Bar](https://img.shields.io/badge/macOS-Menu%20Bar%20App-green.svg)]()
[![Agent Skill](https://img.shields.io/badge/Agent%20Skill-Claude%20%7C%20Antigravity%20%7C%20Codex-purple.svg)](skills/blobserve/SKILL.md)

Blobserve eliminates context pollution in LLM toolchains by transferring heavy binary payloads (images, video streams, audio, PDFs, archives, and base64 strings) out-of-band.

Producers upload raw bytes directly to Blobserve, returning only a compact, content-addressed JSON reference handle (`{"store": "local-blobserve", "artifact_id": "sha256:..."}`). Downstream consumer tools fetch the binary payload out-of-band using the reference.

---

## 🎯 The Golden Rule

```text
Binary data may exist in tool buffers and vision streams, 
but MUST NEVER be placed in model text fields or tool call text arguments.
```

---

## 🔒 Security Baseline

* **Localhost-by-Default:** Listens strictly on `127.0.0.1:8790` by default. Exposure to the local network (`0.0.0.0`) requires explicit configuration or `--listen-all`.
* **Constant-Time Bearer Token Authentication:** Auto-generates a secure 32-byte hex token on first run (saved in `config.json`), and enforces constant-time Bearer token verification on all upload, download, metadata, and config endpoints.
* **Bounded Uploads & Startup Hygiene:** 50 MiB default payload ceiling (configurable via `BLOBSERVE_MAX_ARTIFACT_BYTES`), with automatic startup purging of orphaned `.tmp` files.
* **HTTP Range Support:** Full `Range: bytes=start-end` support for seekable audio/video streaming.

---

## 👁️ Model-Vision Integration Modes

When passing visual artifacts through vision-capable models (e.g. Claude 3.5 Sonnet, Gemini 1.5 Pro, GPT-4o), Blobserve supports two canonical integration modes:

### Mode 1: Dual Return (Immediate Vision + Out-of-Band Handle)
The producer streams raw bytes to Blobserve, and returns **both** native MCP `ImageContent` and the structured `artifact` handle:
```json
{
  "content": [
    { "type": "image", "data": "<base64_in_mcp_image_block>", "mimeType": "image/jpeg" },
    { "type": "text", "text": "Image captured." }
  ],
  "structuredContent": {
    "artifact": {
      "store": "local-blobserve",
      "artifact_id": "sha256:7b5d8a9f2c1e4d3b...",
      "mime_type": "image/jpeg",
      "size": 123456
    }
  }
}
```
* **Benefit:** The vision model inspects the image immediately, while downstream consumer tools receive only the compact `artifact` reference (zero context pollution in subsequent tool calls).

### Mode 2: Vision Adaptor (Single Transfer on Demand)
The producer returns only `{"store": "local-blobserve", "artifact_id": "sha256:..."}`. A separate vision-inspection adapter retrieves and provides `ImageContent` only when inspection is required.

---

## 📁 Human-Readable Save Folder (`named/`)

Blobserve pairs content-addressed storage (CAS) with human-friendly browsing:

```text
.blobserve/
├── objects/ab/7b5d...      (Immutable, deduplicated binary payloads)
├── metadata/ab/7b5d...json (JSON sidecar descriptors)
└── named/                  (Human-readable symlinks with live macOS Finder thumbnails)
    ├── screenshot1.jpeg  ──► objects/ab/7b5d...
    ├── receipt.pdf       ──► objects/cd/1a2b...
    └── webcam_frame.png  ──► objects/ef/5e6f...
```

* **Preserves Original Names:** If an upload provides `screenshot1.jpeg`, Blobserve maintains a symlink in `named/screenshot1.jpeg`.
* **Zero Wasted Disk Space:** Symlinks take zero duplicate storage.
* **Collision-Safe:** If two distinct files share the same name, Blobserve creates `screenshot1_1.jpeg`.
* **Instant Thumbnails in Finder:** Clicking **`📁 Show Save Folder`** opens the `named/` folder directly in Finder so you can browse, preview, and double-click files.

---

## 🤖 Agent Skill & Streaming CLI Helpers

Blobserve includes a repository-local **Agent Skill** in [`skills/blobserve/`](skills/blobserve/SKILL.md) with streaming CLI scripts (64 KiB bounded chunks, zero third-party dependencies).
Supply that guide to the agent or install it in the host's skill directory; a source
checkout alone does not configure client discovery. Helpers read `BLOBSERVE_URL` and
`BLOBSERVE_TOKEN` from their environment. Inject credentials locally without printing
them or placing them in command arguments:


```bash
# Upload a file:
python3 skills/blobserve/scripts/upload.py screenshot.png

# Download an artifact:
python3 skills/blobserve/scripts/download.py sha256:7b5d...e3f1 output.png
```

---

## 🚀 Quickstart

### 1. Build and Run

```bash
cargo build --release
./target/release/blobserve
```

On macOS, Blobserve attaches a native **`📦`** status bar item to your top menu bar.

### 2. Headless / Server Mode

```bash
./target/release/blobserve --headless
# or
BLOBSERVE_HEADLESS=1 ./target/release/blobserve
```

---

## 🔌 HTTP API Reference

| Method | Path | Auth | Description |
|---|---|---|---|
| `GET` | `/` | None | Web documentation & security settings UI |
| `GET` | `/health` | None | Public health check (`{"status": "ok"}`) |
| `GET` | `/v1/config` | Bearer | Protected view of configuration & network URLs |
| `POST` | `/v1/config` | Bearer | Protected dynamic port rebind and config updates |
| `POST` | `/v1/artifacts` | Bearer | Upload raw binary stream (returns 201 Created or 200 OK) |
| `GET` | `/v1/artifacts/sha256/:digest` | Bearer | Stream binary bytes (supports `Range` and `If-None-Match`) |
| `HEAD` | `/v1/artifacts/sha256/:digest` | Bearer | Inspect headers (`Content-Type`, `Content-Length`, `ETag`) |
| `GET` | `/v1/artifacts/sha256/:digest/metadata` | Bearer | Retrieve canonical JSON metadata descriptor |

---

## 🛡️ Consumer Security Contract

1. **Store Name Mapping:** Consumers map `store: "local-blobserve"` to their pre-configured local endpoint and credentials.
2. **No Arbitrary Model URL Fetching:** Consumers must NOT blindly fetch untrusted external URLs provided in model text.
3. **Bounded Streaming & Hash Verification:** Consumers stream downloads in bounded chunks and verify SHA-256 integrity on the fly.

---

## 📄 License

This project is licensed under the [MIT License](LICENSE).

## Development and release checks

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 -m unittest discover -s tests -p 'test_*.py'
cargo package --locked --allow-dirty
```

The service is intended for one owner on a trusted machine/private network.
It is not a public multi-tenant artifact host. Bearer tokens grant access to all
artifacts and configuration; use encrypted transport if credentials cross an
untrusted network. The service does not provide quotas, artifact expiry/GC,
per-user permissions, malware scanning, or a managed TLS endpoint. Stored bytes
are opaque; server MIME metadata does not certify their contents.

Authentication fails closed when no token is configured. HTTP token updates
cannot disable authentication. Change the storage directory through environment
configuration and restart, rather than while uploads may be active. Protected
artifact responses use nosniff and a restrictive sandbox policy.

The download helper accepts hashes or artifact URLs on the configured server;
it never follows redirects with credentials. Downloads are bounded, hash-checked,
and atomically installed, preserving an existing destination on failure. Uploads
also refuse redirects. Production callers should supply credentials via the
environment rather than command-line flags/history.

No packages are published by the checks above. Review source, supported targets,
and deployment configuration before an actual release.
