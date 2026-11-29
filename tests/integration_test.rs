use blobserve::{config::Config, models::ArtifactReference, runtime::HttpServer};
use reqwest::{Client, StatusCode};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tempfile::TempDir;
use tokio::net::TcpListener;

async fn spawn_test_server(token: Option<String>, max_bytes: u64) -> (String, TempDir, HttpServer) {
    let temp_dir = TempDir::new().unwrap();
    let data_dir: PathBuf = temp_dir.path().join("storage");
    let config_file_path = temp_dir.path().join("config.json");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://{}", addr);

    let config = Arc::new(Config {
        host: Arc::new(RwLock::new("127.0.0.1".to_string())),
        port: Arc::new(RwLock::new(addr.port())),
        token: Arc::new(RwLock::new(token)),
        data_dir: Arc::new(RwLock::new(data_dir.clone())),
        config_file_path,
        max_artifact_bytes: max_bytes,
        headless: true,
    });

    drop(listener);
    let server = HttpServer::start(config).await.unwrap();
    (base_url, temp_dir, server)
}

#[tokio::test]
async fn test_health_check() {
    let (base_url, _dir, _rx) = spawn_test_server(Some("secret".to_string()), 1024 * 1024).await;
    let client = Client::new();

    let res = client
        .get(format!("{}/health", base_url))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn test_unauthorized_access() {
    let token = "test-secure-token-12345";
    let (base_url, _dir, _rx) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    // 1. Upload without token -> 401
    let res1 = client
        .post(format!("{}/v1/artifacts", base_url))
        .body(b"test data".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res1.status(), StatusCode::UNAUTHORIZED);

    // 2. Upload with invalid token -> 401
    let res2 = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", "Bearer invalid-token")
        .body(b"test data".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res2.status(), StatusCode::UNAUTHORIZED);

    // 3. Query string token MUST be rejected -> 401
    let res3 = client
        .post(format!("{}/v1/artifacts?token={}", base_url, token))
        .body(b"test data".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res3.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_config_endpoint_security() {
    let token = "super-secret-token-xyz";
    let (base_url, _dir, _server) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    // 1. GET /v1/config without token MUST be rejected with 401
    let res1 = client
        .get(format!("{}/v1/config", base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(res1.status(), StatusCode::UNAUTHORIZED);

    // 2. GET /v1/config with Bearer token -> 200 (and token field remains None)
    let res2 = client
        .get(format!("{}/v1/config", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .send()
        .await
        .unwrap();
    assert_eq!(res2.status(), StatusCode::OK);
    let body2: serde_json::Value = res2.json().await.unwrap();
    assert!(body2.get("token").is_none() || body2["token"].is_null());

    // 3. POST /v1/config without token -> 401
    let res3 = client
        .post(format!("{}/v1/config", base_url))
        .json(&serde_json::json!({ "port": 9999 }))
        .send()
        .await
        .unwrap();
    assert_eq!(res3.status(), StatusCode::UNAUTHORIZED);

    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let next_port = reservation.local_addr().unwrap().port();
    drop(reservation);

    // 4. POST /v1/config with valid Bearer token -> 200
    let res4 = client
        .post(format!("{}/v1/config", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .json(&serde_json::json!({ "port": next_port }))
        .send()
        .await
        .unwrap();
    assert_eq!(res4.status(), StatusCode::OK);
    let update_body: serde_json::Value = res4.json().await.unwrap();
    assert_eq!(update_body["status"], "rebound");
    assert_eq!(update_body["port"], next_port);
    assert_eq!(
        client
            .get(format!("http://127.0.0.1:{next_port}/health"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn test_host_header_poisoning_prevented() {
    let token = "test-token-poisoning";
    let (base_url, _dir, _rx) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    let payload = b"Testing prevention of Host header poisoning";
    let mut hasher = Sha256::new();
    hasher.update(payload);
    let digest = hex::encode(hasher.finalize());

    // Upload with spoofed Host: evil.attacker.com
    let res = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .header("Host", "evil.attacker.com")
        .body(payload.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let artifact_ref: ArtifactReference = res.json().await.unwrap();

    // Verify URL does NOT contain the untrusted attacker domain
    assert!(!artifact_ref.url.contains("evil.attacker.com"));
    assert!(
        artifact_ref.url.starts_with("http://127.0.0.1:")
            || artifact_ref.url.starts_with("http://localhost:")
    );
    assert!(artifact_ref.url.contains(&digest));
}

#[tokio::test]
async fn test_authorized_upload_and_download_roundtrip() {
    let token = "test-token-roundtrip";
    let (base_url, _dir, _rx) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    let payload = b"Hello, Blobserve! Testing authenticated roundtrip.";
    let mut hasher = Sha256::new();
    hasher.update(payload);
    let expected_digest = hex::encode(hasher.finalize());

    // 1. Upload with Bearer token
    let upload_res = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "text/plain")
        .header("X-Artifact-Filename", "hello.txt")
        .body(payload.to_vec())
        .send()
        .await
        .unwrap();

    assert_eq!(upload_res.status(), StatusCode::CREATED);
    let artifact_ref: ArtifactReference = upload_res.json().await.unwrap();

    assert_eq!(artifact_ref.store, "local-blobserve");
    assert_eq!(
        artifact_ref.artifact_id,
        format!("sha256:{}", expected_digest)
    );
    assert_eq!(artifact_ref.sha256, Some(expected_digest.clone()));
    assert_eq!(artifact_ref.size, payload.len() as u64);
    assert_eq!(artifact_ref.filename, Some("hello.txt".to_string()));
    assert!(artifact_ref.url.contains(&expected_digest));

    // 2. Download GET with Bearer token
    let download_res = client
        .get(format!(
            "{}/v1/artifacts/sha256/{}",
            base_url, expected_digest
        ))
        .header("Authorization", format!("Bearer {}", token))
        .send()
        .await
        .unwrap();

    assert_eq!(download_res.status(), StatusCode::OK);
    assert_eq!(
        download_res.headers().get("content-type").unwrap(),
        "text/plain"
    );
    assert_eq!(
        download_res.headers().get("etag").unwrap(),
        format!("\"sha256:{}\"", expected_digest).as_str()
    );
    assert_eq!(
        download_res.headers().get("accept-ranges").unwrap(),
        "bytes"
    );
    let downloaded_bytes = download_res.bytes().await.unwrap();
    assert_eq!(downloaded_bytes.as_ref(), payload);

    // 3. Conditional GET (If-None-Match)
    let cond_res = client
        .get(format!(
            "{}/v1/artifacts/sha256/{}",
            base_url, expected_digest
        ))
        .header("Authorization", format!("Bearer {}", token))
        .header("If-None-Match", format!("\"sha256:{}\"", expected_digest))
        .send()
        .await
        .unwrap();

    assert_eq!(cond_res.status(), StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn test_http_range_requests() {
    let token = "test-token-range";
    let (base_url, _dir, _rx) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    let full_payload = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut hasher = Sha256::new();
    hasher.update(full_payload);
    let digest = hex::encode(hasher.finalize());

    // Upload
    let upload_res = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "application/octet-stream")
        .body(full_payload.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(upload_res.status(), StatusCode::CREATED);

    // 1. Range: bytes=0-9 (First 10 bytes)
    let range1_res = client
        .get(format!("{}/v1/artifacts/sha256/{}", base_url, digest))
        .header("Authorization", format!("Bearer {}", token))
        .header("Range", "bytes=0-9")
        .send()
        .await
        .unwrap();
    assert_eq!(range1_res.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        range1_res.headers().get("content-range").unwrap(),
        format!("bytes 0-9/{}", full_payload.len()).as_str()
    );
    let bytes1 = range1_res.bytes().await.unwrap();
    assert_eq!(bytes1.as_ref(), b"0123456789");

    // 2. Range: bytes=10- (From byte 10 to end)
    let range2_res = client
        .get(format!("{}/v1/artifacts/sha256/{}", base_url, digest))
        .header("Authorization", format!("Bearer {}", token))
        .header("Range", "bytes=10-")
        .send()
        .await
        .unwrap();
    assert_eq!(range2_res.status(), StatusCode::PARTIAL_CONTENT);
    let bytes2 = range2_res.bytes().await.unwrap();
    assert_eq!(bytes2.as_ref(), b"ABCDEFGHIJKLMNOPQRSTUVWXYZ");

    // 3. Range: bytes=-6 (Last 6 bytes)
    let range3_res = client
        .get(format!("{}/v1/artifacts/sha256/{}", base_url, digest))
        .header("Authorization", format!("Bearer {}", token))
        .header("Range", "bytes=-6")
        .send()
        .await
        .unwrap();
    assert_eq!(range3_res.status(), StatusCode::PARTIAL_CONTENT);
    let bytes3 = range3_res.bytes().await.unwrap();
    assert_eq!(bytes3.as_ref(), b"UVWXYZ");

    // 4. Invalid range -> 416 Range Not Satisfiable
    let range4_res = client
        .get(format!("{}/v1/artifacts/sha256/{}", base_url, digest))
        .header("Authorization", format!("Bearer {}", token))
        .header("Range", "bytes=500-600")
        .send()
        .await
        .unwrap();
    assert_eq!(range4_res.status(), StatusCode::RANGE_NOT_SATISFIABLE);
}

#[tokio::test]
async fn test_named_symlinks_creation() {
    let token = "test-token-symlink";
    let (base_url, dir, _rx) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    let named_dir = dir.path().join("storage").join("named");

    // 1. Upload first file with filename "screenshot1.jpeg"
    let res1 = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "image/jpeg")
        .header("X-Artifact-Filename", "screenshot1.jpeg")
        .body(b"image bytes 1".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res1.status(), StatusCode::CREATED);

    let link1 = named_dir.join("screenshot1.jpeg");
    assert!(link1.exists());
    let read_bytes1 = std::fs::read(&link1).unwrap();
    assert_eq!(read_bytes1, b"image bytes 1");

    // 2. Upload different file with same filename "screenshot1.jpeg" (collision)
    let res2 = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "image/jpeg")
        .header("X-Artifact-Filename", "screenshot1.jpeg")
        .body(b"different image bytes 2".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res2.status(), StatusCode::CREATED);

    let link2 = named_dir.join("screenshot1_1.jpeg");
    assert!(link2.exists());
    let read_bytes2 = std::fs::read(&link2).unwrap();
    assert_eq!(read_bytes2, b"different image bytes 2");
}

#[tokio::test]
async fn test_deduplication() {
    let token = "test-token-dedup";
    let (base_url, _dir, _rx) = spawn_test_server(Some(token.to_string()), 1024 * 1024).await;
    let client = Client::new();

    let payload = b"Identical content for deduplication test.";

    // First upload
    let res1 = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .body(payload.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(res1.status(), StatusCode::CREATED);
    let ref1: ArtifactReference = res1.json().await.unwrap();

    // Second upload identical bytes
    let res2 = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .body(payload.to_vec())
        .send()
        .await
        .unwrap();
    assert!(res2.status() == StatusCode::OK || res2.status() == StatusCode::CREATED);
    let ref2: ArtifactReference = res2.json().await.unwrap();

    assert_eq!(ref1.artifact_id, ref2.artifact_id);
}

#[tokio::test]
async fn test_oversized_upload_rejected() {
    let token = "test-token-oversized";
    let (base_url, dir, _rx) = spawn_test_server(Some(token.to_string()), 100).await;
    let client = Client::new();

    let payload = vec![0u8; 200]; // 200 bytes > 100 byte limit

    let res = client
        .post(format!("{}/v1/artifacts", base_url))
        .header("Authorization", format!("Bearer {}", token))
        .body(payload)
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Verify temporary files directory is clean
    let tmp_entries = std::fs::read_dir(dir.path().join("storage").join("tmp")).unwrap();
    assert_eq!(tmp_entries.count(), 0);
}

#[tokio::test]
async fn test_missing_server_token_fails_closed() {
    let (base, _dir, _rx) = spawn_test_server(None, 1024).await;
    assert_eq!(
        Client::new()
            .post(format!("{}/v1/artifacts", base))
            .body("x")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn test_invalid_config_request_preserves_authentication() {
    let (base, _dir, _rx) = spawn_test_server(Some("secret".into()), 1024).await;
    let client = Client::new();
    for change in [
        serde_json::json!({"token": ""}),
        serde_json::json!({"port": 0, "token": "other"}),
        serde_json::json!({"data_dir": "/tmp/different-storage"}),
    ] {
        let result = client
            .post(format!("{}/v1/config", base))
            .bearer_auth("secret")
            .json(&change)
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            client
                .get(format!("{}/v1/config", base))
                .bearer_auth("secret")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn test_empty_artifact_ranges_and_untrusted_content_headers() {
    let (base, _dir, _rx) = spawn_test_server(Some("secret".into()), 1024).await;
    let client = Client::new();
    let reference: ArtifactReference = client
        .post(format!("{}/v1/artifacts", base))
        .bearer_auth("secret")
        .header("Content-Type", "text/html")
        .body("")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let response = client
        .get(&reference.url)
        .bearer_auth("secret")
        .header("Range", "bytes=-1")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    let response = client
        .get(&reference.url)
        .bearer_auth("secret")
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    assert!(response.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .contains("sandbox"));
}

#[tokio::test]
async fn test_duplicate_upload_repairs_missing_metadata() {
    let (base, dir, _rx) = spawn_test_server(Some("secret".into()), 1024).await;
    let client = Client::new();
    let reference: ArtifactReference = client
        .post(format!("{}/v1/artifacts", base))
        .bearer_auth("secret")
        .body("repair me")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let digest = reference.sha256.unwrap();
    std::fs::remove_file(
        dir.path()
            .join("storage/metadata")
            .join(&digest[..2])
            .join(format!("{}.json", digest)),
    )
    .unwrap();
    let response = client
        .post(format!("{}/v1/artifacts", base))
        .bearer_auth("secret")
        .body("repair me")
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert!(client
        .get(reference.url)
        .bearer_auth("secret")
        .send()
        .await
        .unwrap()
        .status()
        .is_success());
}

#[tokio::test]
async fn test_failed_rebind_keeps_listener_token_and_saved_configuration() {
    let (base, directory, _server) = spawn_test_server(Some("original".into()), 1024).await;
    let busy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let original = std::fs::read(directory.path().join("config.json")).unwrap();
    let client = Client::new();
    let result = client
        .post(format!("{base}/v1/config"))
        .bearer_auth("original")
        .json(&serde_json::json!({"port":busy.local_addr().unwrap().port(),"token":"replacement"}))
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        std::fs::read(directory.path().join("config.json")).unwrap(),
        original
    );
    assert_eq!(
        client
            .get(format!("{base}/v1/config"))
            .bearer_auth("original")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        client
            .get(format!("{base}/v1/config"))
            .bearer_auth("replacement")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn test_unicode_filename_roundtrip_and_malformed_header() {
    let (base, _directory, _server) = spawn_test_server(Some("secret".into()), 1024).await;
    let client = Client::new();
    let result = client
        .post(format!("{base}/v1/artifacts"))
        .bearer_auth("secret")
        .header("X-Artifact-Filename-Encoded", "cube-%F0%9F%A4%96.png")
        .body("unicode")
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::CREATED);
    let meta: ArtifactReference = result.json().await.unwrap();
    assert_eq!(meta.filename.as_deref(), Some("cube-🤖.png"));
    let response = client
        .get(meta.url)
        .bearer_auth("secret")
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.headers()["Content-Disposition"],
        "inline; filename*=UTF-8''cube-%F0%9F%A4%96.png"
    );
    assert_eq!(response.bytes().await.unwrap(), "unicode");
    for value in ["%FF", "%0A", "%", ""] {
        let result = client
            .post(format!("{base}/v1/artifacts"))
            .bearer_auth("secret")
            .header("X-Artifact-Filename-Encoded", value)
            .body("bad")
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn test_persist_failure_preserves_live_token_and_listener() {
    let (base, directory, _server) = spawn_test_server(Some("original".into()), 1024).await;
    let path = directory.path().join("config.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let next_port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let client = Client::new();
    let result = client
        .post(format!("{base}/v1/config"))
        .bearer_auth("original")
        .json(&serde_json::json!({"port":next_port,"token":"replacement"}))
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        client
            .get(format!("{base}/v1/config"))
            .bearer_auth("original")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        client
            .get(format!("{base}/v1/config"))
            .bearer_auth("replacement")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    // Replacement listener must have been released when persistence failed.
    let _available = TcpListener::bind(("127.0.0.1", next_port)).await.unwrap();
}

#[tokio::test]
async fn test_public_agent_guide_is_the_packaged_skill() {
    let (base, _directory, _server) = spawn_test_server(Some("secret".into()), 1024).await;
    let response = Client::new()
        .get(format!("{base}/agent-guide"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["Content-Type"],
        "text/markdown; charset=utf-8"
    );
    assert_eq!(
        response.text().await.unwrap(),
        include_str!("../skills/blobserve/SKILL.md")
    );
}
