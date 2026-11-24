---
name: blobserve
description: Use configured Blobserve storage for out-of-band binary handoff between trusted agent tools, with verified artifact downloads and optional native image inspection.
---

# Blobserve Skill

Blobserve provides out-of-band binary artifact storage for AI agent toolchains.

## Setup and discovery

Read the repository README to build/start the service. This repository-local skill
must be explicitly supplied to the agent or installed in its host's skill directory;
its presence here alone does not configure a client. Helpers live under this skill's
`scripts/` directory. Set `BLOBSERVE_URL` and inject `BLOBSERVE_TOKEN` in the
publisher/consumer environment. Helpers read both variables; avoid command-line tokens
and never print credentials into tool output, prompts, or commits. Use a trusted
single-owner/local-network deployment; this is not a public multi-tenant service.

A handle alone is not vision. Verify that your client can inspect native image blocks
or provide an explicit fetch-and-inspect tool; never claim to have seen a handle.
For Ariel, `ARIEL_IMAGE_RETURN_MODE=inline+artifact` returns both; `artifact` alone
requires a separate inspection path. Showwork stores its own uploaded evidence and
does not automatically resolve Blobserve references.

## The Core Rule

> **Binary data and base64 strings must NEVER be emitted into model text fields, prompt contexts, or tool call text arguments.**

When a workflow uses Blobserve for binary handoff, producer code uploads bytes directly
and returns a compact content-addressed handle. Existing direct file publishers (such
as Showwork Python uploads) can transfer bytes without a Blobserve detour. Native MCP
image content is permitted for vision; never substitute base64 in text fields.

---

## 👁️ Model-Vision Integration Modes

When working with a vision-capable client, choose one of these two integration modes:

### Mode 1: Dual Return (Immediate Vision + Out-of-Band Handle)
The tool streams raw bytes to Blobserve, and returns **both** native MCP `ImageContent` and the structured `artifact` handle:
```json
{
  "content": [
    {
      "type": "image",
      "data": "<base64_only_inside_mcp_image_block>",
      "mimeType": "image/jpeg"
    },
    {
      "type": "text",
      "text": "Captured frame saved to Blobserve."
    }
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
* **Why:** The vision model inspects the image immediately, while downstream tools receive only the compact `artifact` reference (without repeating binary text).

### Mode 2: Vision Adaptor (Two-Step on Demand)
The producer returns only `{"store": "local-blobserve", "artifact_id": "sha256:..."}`. A separate vision-inspection tool fetches and inspects the artifact only when needed.

---

## 🚀 Streaming CLI Helper Usage

The skill includes standalone streaming helper scripts (bounded 64 KiB chunks, zero external dependencies):

### 1. Uploading a binary file (Producer)

```bash
python3 <skill-dir>/scripts/upload.py /path/to/image.png
```

**Output:**
```json
{
  "store": "local-blobserve",
  "artifact_id": "sha256:7b5d8a9f2c1e4d3b...",
  "url": "http://127.0.0.1:8790/v1/artifacts/sha256/7b5d8a9f2c1e4d3b...",
  "sha256": "7b5d8a9f2c1e4d3b...",
  "mime_type": "image/png",
  "size": 492048,
  "filename": "image.png",
  "created_at": "2026-08-16T21:00:00Z"
}
```

### 2. Downloading an artifact (Consumer)

Downloads directly to disk in bounded 64 KiB chunks with on-the-fly SHA-256 verification:

```bash
python3 <skill-dir>/scripts/download.py sha256:7b5d8a9f2c1e4d3b... /path/to/destination.png
```

---

## 🔌 HTTP API Endpoints

Blobserve runs locally on `http://127.0.0.1:8790` (and `http://<lan-ip>:8790` when LAN is enabled):

* `POST /v1/artifacts` — Stream binary body (Header: `Authorization: Bearer <token>`, `Content-Type`, `X-Artifact-Filename`).
* `GET /v1/artifacts/sha256/{digest}` — Download binary bytes (Supports `Range: bytes=start-end` and `If-None-Match`).
* `HEAD /v1/artifacts/sha256/{digest}` — Inspect metadata headers without body.
* `GET /v1/artifacts/sha256/{digest}/metadata` — Fetch JSON metadata handle.
* `GET /v1/config` — Protected retrieval of configuration & network URLs (Header: `Authorization: Bearer <token>`).
* `POST /v1/config` — Protected live rebind and configuration update.
* `GET /health` — Health check (`{"status": "ok"}`).

---

## 🛡️ Consumer Security Contract

1. **Configured Store Mapping:** Consumers map `store: "local-blobserve"` to their pre-configured local endpoint and Bearer token.
2. **Never Fetch Arbitrary Model URLs:** Consumers must NOT blindly fetch untrusted external URLs output by model text.
3. **Bounded Streaming:** Always stream responses in bounded chunks.
4. **Hash Verification:** Verify SHA-256 before accepting a download. The helper refuses redirects,
   validates same-server artifact URLs, enforces `--max-bytes` (default 50 MiB), and
   replaces the destination atomically only after verification. Do not follow a handle's
   arbitrary URL or log credentials. Hash equality verifies bytes, not scene accuracy.
