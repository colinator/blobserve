---
name: blobserve
description: Use configured Blobserve storage for out-of-band binary handoff between trusted agent tools, with verified downloads and optional native image inspection.
---

# Blobserve

Blobserve is an authenticated HTTP artifact store, not an MCP server or a vision
adapter. Producer/consumer code transfers bytes; the agent passes compact handles.
Use existing direct file publishers when they already meet the task's needs.

## Connect

Use the configured `BLOBSERVE_URL` (default `http://127.0.0.1:8790`) and inject
`BLOBSERVE_TOKEN` into producer/consumer environments. Helpers read both variables.
Never put credentials in prompts, printed tool output, command-line arguments or
commits. If the service is not configured, report the missing endpoint/credential;
do not guess tokens, silently change the binding or launch a duplicate instance.

`GET /health` is public liveness; a successful authenticated transfer verifies
access. All `/v1/` endpoints require `Authorization: Bearer <token>`. The token
grants access to all artifacts and configuration. Use a trusted single-owner
machine/network and encrypted transport across untrusted networks.

Installed binaries include this guide and both helpers. `blobserve skill show` prints
this guide; `blobserve skill export DIRECTORY` writes a standalone skill folder to a
new directory. Choose the directory supported by your agent host. Existing directories
are never overwritten; export elsewhere and review changes when updating a skill.
These commands do not initialize server configuration or open a listener.

When running from a source checkout, build with `cargo build --release --locked`
(Rust 1.91+) and start `target/release/blobserve --headless`. If only this skill
folder is installed, it does not include the server: use an existing configured
service or obtain the server separately. This skill includes the helpers below;
resolve their paths relative to this SKILL.md, not the current working directory.

Source startup defaults: config `~/.blobserve/config.json`, storage
`~/.blobserve/storage`, listening at `127.0.0.1:8790`. A token is generated on first
startup. Trusted local code may read it from the config and inject it into its own
environment without printing the file. `BLOBSERVE_CONFIG_DIR`, `BLOBSERVE_DATA_DIR`,
`BLOBSERVE_HOST`, `BLOBSERVE_PORT`, and `BLOBSERVE_TOKEN` override saved settings.
Storage has one running owner; changing its directory requires restart. Existing
artifacts are not migrated. Saved LAN binding persists across restarts.

## Transfer files

Run helpers through Python 3.9+ (standard library only):

```sh
python3 <skill-dir>/scripts/upload.py /absolute/path/image.png
python3 <skill-dir>/scripts/download.py sha256:<64-lowercase-hex-digest> /absolute/path/image.png
```

The upload prints metadata, never file bytes. A handle contains:

```json
{"store":"local-blobserve","artifact_id":"sha256:<64-lowercase-hex-digest>","mime_type":"image/png","size":123456}
```

Other fields can include `sha256`, `url`, `filename` and `created_at`. Map `store`
to your configured endpoint/credentials. Do not use arbitrary handle URLs as fetch
targets. The download helper accepts a digest, artifact ID, or artifact URL on that
configured server. It refuses redirects, verifies SHA-256, and atomically replaces
the destination only after success. Reads are bounded to 64 KiB chunks and 50 MiB
by default (`--max-bytes` changes the download ceiling). Failures preserve an
existing destination. Uploads also refuse redirects; the server defaults to a
50 MiB upload limit (`BLOBSERVE_MAX_ARTIFACT_BYTES` at startup).

For direct integrations: `POST /v1/artifacts` streams the raw body with Content-Type;
optional `X-Artifact-Filename-Encoded` carries a UTF-8 percent-encoded filename.
Legacy ASCII `X-Artifact-Filename` remains accepted. `GET`/`HEAD`
`/v1/artifacts/sha256/<digest>` retrieve bytes/headers; append `/metadata` for JSON.
Duplicate bytes retain the first stored MIME/filename metadata, even if the new
upload supplied different metadata. Hash verification proves byte identity, not
content safety, physical accuracy or calibration.

## Inspect images and publish results

Keep binary/base64 out of model text and textual tool arguments. Native MCP
`ImageContent` is a separate, permitted vision channel. A handle alone is not
vision: fetch to a file and use an available image-inspection tool, or have producer
code return native image content alongside the handle. If the client cannot
inspect pixels, state that limit; do not claim to have seen the image.

Ariel's `ARIEL_IMAGE_RETURN_MODE=inline+artifact` provides both; `artifact` requires
a separate inspection path. Showwork does not automatically resolve Blobserve
handles: trusted code downloads/verifies the bytes and publishes them through
Showwork's Python/CLI client. These are optional integrations, not prerequisites.

## Recover

- Connection refused: check the configured address and service logs. A localhost
  address on the agent host cannot reach a service on another machine.
- HTTP 401: check credential injection privately; do not print the token.
- HTTP 413/download limit: reduce the payload or deliberately configure the relevant
  limit. Do not retry unchanged indefinitely.
- Hash mismatch: reject the bytes and preserve the old destination; investigate.
- Storage lock/bind failure: an instance may already own the directory or address.
  Inspect it before starting another; do not delete the lock file to bypass it.

Blobserve stores opaque files durably, with no expiry, garbage collection or
aggregate disk quota. A live camera should not upload every frame indefinitely;
store selected observations and use an ephemeral feed for live display.
