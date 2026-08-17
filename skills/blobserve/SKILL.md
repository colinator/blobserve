---
name: blobserve
description: Hardened out-of-band binary artifact storage protocol for AI agents. Use whenever generating, processing, or retrieving images, videos, audio, PDFs, or large binary files to keep raw bytes and base64 strings out of LLM prompt contexts.
---

# Blobserve Skill

Blobserve provides out-of-band binary artifact storage for AI agent toolchains.

## The Core Rule

> **Binary data and base64 strings must NEVER be emitted into model text fields, prompt contexts, or tool call text arguments.**

When tools produce binary data (e.g. camera frames, generated charts, audio recordings, downloaded PDFs), they must upload the payload to Blobserve and return only a compact, content-addressed JSON reference handle to the LLM.

---

## 👁️ Model-Vision Integration Modes

When working with vision models (e.g. Claude 3.5 Sonnet, Gemini 1.5 Pro, GPT-4o), choose one of these two integration modes:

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
* **Why:** The vision model inspects the image immediately, while downstream tools receive only the compact `artifact` reference (zero context pollution).

### Mode 2: Vision Adaptor (Two-Step on Demand)
The producer returns only `{"store": "local-blobserve", "artifact_id": "sha256:..."}`. A separate vision-inspection tool fetches and inspects the artifact only when needed.

---

## 🚀 Streaming CLI Helper Usage

The skill includes standalone streaming helper scripts (bounded 64 KiB chunks, zero external dependencies):

### 1. Uploading a binary file (Producer)

```bash
python3 <skill-dir>/scripts/upload.py /path/to/image.png --token $BLOBSERVE_TOKEN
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
python3 <skill-dir>/scripts/download.py sha256:7b5d8a9f2c1e4d3b... /path/to/destination.png --token $BLOBSERVE_TOKEN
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
4. **Hash Verification:** Compute SHA-256 on the fly to guarantee data integrity.
