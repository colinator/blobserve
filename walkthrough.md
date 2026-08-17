# Blobserve Hardening & Security Polish Walkthrough

Completed the final security hardening steps and synchronized all documentation.

---

## What Changed

1. **OS CSPRNG Token Generation**:
   - Switched from timestamp/PID hashing to the operating system's Cryptographically Secure Pseudorandom Number Generator (CSPRNG) via `getrandom` (`getentropy` / `/dev/urandom`), generating 256 bits of true cryptographic entropy.

2. **Strict File Permissions (`0600` / `0700`)**:
   - `~/.blobserve` config directory is created with `0700` (`rwx------`).
   - `~/.blobserve/config.json` containing the Bearer token is strictly saved with `0600` (`rw-------`) permissions so other local users on multi-user systems cannot read it.

3. **Zero Token Logging**:
   - Completely eliminated token character previews from startup logs in `src/main.rs`. Logs only indicate that authentication is active and point to the config file path.

4. **Protected `GET /v1/config` & Documentation Sync**:
   - `GET /v1/config` strictly requires `_auth: AuthGuard` (`Authorization: Bearer <token>`).
   - Updated `README.md`, `blobserve.md`, and `skills/blobserve/SKILL.md` to accurately document `Bearer` authentication on `GET /v1/config`.

---

## Verification Results

### Live Permission Verification
```text
drwx------@ 4 colinprepscius  staff  128 Aug 16 21:47 /Users/colinprepscius/.blobserve
-rw-------@ 1 colinprepscius  staff  178 Aug 16 21:50 /Users/colinprepscius/.blobserve/config.json
```

### Integration Test Suite (`cargo test`)
```text
running 9 tests
test test_health_check ... ok
test test_unauthorized_access ... ok
test test_oversized_upload_rejected ... ok
test test_config_endpoint_security ... ok
test test_host_header_poisoning_prevented ... ok
test test_deduplication ... ok
test test_authorized_upload_and_download_roundtrip ... ok
test test_named_symlinks_creation ... ok
test test_http_range_requests ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```
