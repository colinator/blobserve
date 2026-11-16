use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::{
    auth::AuthGuard,
    config::Config,
    models::{
        ArtifactReference, ConfigResponse, ErrorResponse, HealthResponse, UpdateConfigRequest,
        UpdateConfigResponse,
    },
    storage::{StorageEngine, StorageError},
};

pub struct AppState {
    pub config: Arc<Config>,
    pub storage: StorageEngine,
    pub rebind_tx: tokio::sync::mpsc::Sender<u16>,
}

fn resolve_base_url(headers: &HeaderMap, state: &AppState) -> String {
    let configured_public = state.config.public_base_url();
    let port = state.config.port();

    if let Some(host_str) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) {
        let host_clean = host_str.split(':').next().unwrap_or("").trim();
        let lan_ip = state.config.get_lan_ip().unwrap_or_default();

        // Whitelist verified host headers: localhost, 127.0.0.1, or detected LAN IP
        if host_clean == "localhost"
            || host_clean == "127.0.0.1"
            || host_clean == "0.0.0.0"
            || (!lan_ip.is_empty() && host_clean == lan_ip)
        {
            return format!("http://{}:{}", host_clean, port);
        }
    }

    configured_public
}

pub async fn root_guide_handler() -> Html<&'static str> {
    Html(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Blobserve - Out-of-Band Binary Storage for AI Agents</title>
  <style>
    :root {
      --bg: #0f172a;
      --card-bg: #1e293b;
      --text: #f8fafc;
      --text-muted: #94a3b8;
      --primary: #38bdf8;
      --primary-hover: #0ea5e9;
      --accent: #22c55e;
      --border: #334155;
      --code-bg: #0b1120;
      --input-bg: #0f172a;
      --warn: #f59e0b;
    }
    @media (prefers-color-scheme: light) {
      :root {
        --bg: #f8fafc;
        --card-bg: #ffffff;
        --text: #0f172a;
        --text-muted: #64748b;
        --primary: #0284c7;
        --primary-hover: #0369a1;
        --accent: #16a34a;
        --border: #e2e8f0;
        --code-bg: #f1f5f9;
        --input-bg: #f8fafc;
        --warn: #d97706;
      }
    }
    * { box-sizing: border-box; margin: 0; padding: 0; }
    body {
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
      background: var(--bg);
      color: var(--text);
      line-height: 1.65;
      font-size: 18px;
      padding: 2.5rem 1.5rem;
    }
    .container { max-width: 860px; margin: 0 auto; }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      margin-bottom: 2rem;
      padding-bottom: 1.5rem;
      border-bottom: 1px solid var(--border);
    }
    .logo-group { display: flex; align-items: center; gap: 0.75rem; }
    .logo-icon { font-size: 2.4rem; }
    h1 { font-size: 2.2rem; font-weight: 700; }
    .badge {
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;
      font-size: 0.95rem;
      font-weight: 600;
      padding: 0.4rem 0.8rem;
      border-radius: 9999px;
      background: rgba(34, 197, 94, 0.15);
      color: var(--accent);
      border: 1px solid rgba(34, 197, 94, 0.3);
    }
    .card {
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 1.75rem;
      margin-bottom: 1.75rem;
      box-shadow: 0 4px 6px -1px rgba(0, 0, 0, 0.1);
    }
    h2 {
      font-size: 1.4rem;
      font-weight: 600;
      margin-bottom: 1rem;
      display: flex;
      align-items: center;
      gap: 0.5rem;
    }
    p { margin-bottom: 1rem; color: var(--text); }
    ul, ol { margin-left: 1.5rem; margin-bottom: 1rem; }
    li { margin-bottom: 0.5rem; }
    .code-block {
      background: var(--code-bg);
      border: 1px solid var(--border);
      border-radius: 8px;
      padding: 1rem 1.25rem;
      font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
      font-size: 0.95rem;
      overflow-x: auto;
      margin: 1rem 0;
      color: var(--text);
    }
    .btn {
      display: inline-flex;
      align-items: center;
      gap: 0.5rem;
      background: var(--primary);
      color: #ffffff;
      font-size: 1rem;
      font-weight: 600;
      padding: 0.75rem 1.25rem;
      border-radius: 8px;
      border: none;
      cursor: pointer;
      transition: background 0.15s ease;
    }
    .btn:hover { background: var(--primary-hover); }
    .rule-callout {
      background: rgba(56, 189, 248, 0.1);
      border-left: 4px solid var(--primary);
      padding: 1rem 1.25rem;
      border-radius: 0 8px 8px 0;
      margin: 1.25rem 0;
    }
    .form-group { margin-bottom: 1.25rem; }
    label {
      display: block;
      font-weight: 600;
      margin-bottom: 0.5rem;
      font-size: 0.95rem;
    }
    input[type="number"], input[type="text"], input[type="password"], select {
      width: 100%;
      max-width: 440px;
      padding: 0.65rem 0.9rem;
      border-radius: 6px;
      border: 1px solid var(--border);
      background: var(--input-bg);
      color: var(--text);
      font-size: 1rem;
    }
    .network-badge-group {
      display: flex;
      flex-wrap: wrap;
      gap: 1rem;
      margin: 1rem 0;
    }
    .net-box {
      background: var(--code-bg);
      border: 1px solid var(--border);
      border-radius: 8px;
      padding: 0.75rem 1rem;
      flex: 1;
      min-width: 260px;
    }
    .net-title { font-size: 0.85rem; color: var(--text-muted); text-transform: uppercase; font-weight: 700; margin-bottom: 0.25rem; }
    .net-url { font-family: ui-monospace, monospace; font-size: 1.05rem; color: var(--primary); font-weight: 600; }
    .copied-toast {
      display: none;
      color: var(--accent);
      font-weight: 600;
      margin-left: 0.75rem;
    }
  </style>
</head>
<body>
  <div class="container">
    <header>
      <div class="logo-group">
        <span class="logo-icon">📦</span>
        <div>
          <h1>Blobserve</h1>
          <p style="color: var(--text-muted); font-size: 1rem; margin: 0;">Hardened Out-of-Band Binary Artifact Server</p>
        </div>
      </div>
      <span class="badge" id="statusBadge">🔒 Authenticated</span>
    </header>

    <!-- Network & Security Settings Card -->
    <div class="card" id="settings">
      <h2>⚙️ Server & Network Settings</h2>
      <p>Configure network binding and authentication token:</p>

      <div class="rule-callout" style="margin-top: 1.25rem;">
        <strong>Bearer Authentication Active:</strong> Your secret token is stored locally in <code>~/.blobserve/config.json</code> (permissions: <code>0600</code>). You can copy it via the macOS Menu Bar app or pass it via <code>Authorization: Bearer &lt;token&gt;</code>.
      </div>

      <div style="display: flex; flex-wrap: wrap; gap: 1.5rem; margin-top: 1.25rem;">
        <div class="form-group" style="flex: 1; min-width: 240px;">
          <label for="hostSelect">Network Binding:</label>
          <select id="hostSelect">
            <option value="127.0.0.1">127.0.0.1 (This Mac Only - Safe Default)</option>
            <option value="0.0.0.0">0.0.0.0 (Allow LAN / Other Devices)</option>
          </select>
        </div>
        <div class="form-group" style="flex: 1; min-width: 200px;">
          <label for="portInput">Server Port:</label>
          <input type="number" id="portInput" min="1024" max="65535" value="8790">
        </div>
      </div>

      <div class="form-group">
        <label for="authTokenInput">Enter Bearer Token to Save Changes:</label>
        <input type="password" id="authTokenInput" placeholder="Paste token from ~/.blobserve/config.json">
      </div>

      <button class="btn" onclick="saveSettings()">Save & Rebind Server</button>
      <span class="copied-toast" id="rebindToast">Rebinding...</span>
    </div>

    <!-- Vision Pipeline Integration Card -->
    <div class="card">
      <h2>👁️ Model-Vision Integration Modes</h2>
      <p>Blobserve enables two primary vision architectures without polluting LLM prompt tokens:</p>
      
      <div style="margin-bottom: 1.25rem;">
        <strong style="color: var(--primary);">Mode 1: Dual Return (Immediate Vision + Out-of-Band Handle)</strong>
        <p style="font-size: 0.95rem; margin-top: 0.25rem;">
          The camera/producer tool streams raw bytes to Blobserve, and returns <strong>both</strong> native MCP <code>ImageContent</code> (so the vision model sees the frame immediately) and structured <code>artifact</code> metadata (so downstream tools fetch out-of-band).
        </p>
      </div>

      <div>
        <strong style="color: var(--primary);">Mode 2: Vision Adaptor (Single Transfer)</strong>
        <p style="font-size: 0.95rem; margin-top: 0.25rem;">
          Producer returns only <code>{"store": "local-blobserve", "artifact_id": "sha256:..."}</code>. A vision adaptor tool retrieves the artifact only when visual inspection is requested.
        </p>
      </div>
    </div>

    <!-- Agent Skill Card -->
    <div class="card">
      <h2>🤖 Agent Skill & Streaming CLI Helpers</h2>
      <p>Install the auto-discoverable skill for Claude, Antigravity, or Codex:</p>
      <div class="code-block">cp -r ./skills/blobserve ~/.gemini/antigravity/skills/</div>
      <p>Streaming helper scripts (bounded 64 KiB chunks, zero dependencies):</p>
      <div class="code-block">
# Upload with token:
python3 skills/blobserve/scripts/upload.py screenshot.png --token &lt;token&gt;

# Download with token:
python3 skills/blobserve/scripts/download.py sha256:... output.png --token &lt;token&gt;</div>
    </div>

    <div class="card">
      <h2>🔌 HTTP Endpoints Quick Reference</h2>
      <ul>
        <li><code>POST /v1/artifacts</code>: Upload binary body (Header: <code>Authorization: Bearer &lt;token&gt;</code>).</li>
        <li><code>GET /v1/artifacts/sha256/{digest}</code>: Stream raw binary bytes (Header: <code>Authorization: Bearer &lt;token&gt;</code>).</li>
        <li><code>HEAD /v1/artifacts/sha256/{digest}</code>: Inspect metadata headers without body.</li>
        <li><code>GET /v1/artifacts/sha256/{digest}/metadata</code>: Fetch canonical JSON reference.</li>
        <li><code>GET /v1/config</code>: Protected configuration retrieval (Header: <code>Authorization: Bearer &lt;token&gt;</code>).</li>
        <li><code>POST /v1/config</code>: Protected server rebind and config updates.</li>
        <li><code>GET /health</code>: Public health check.</li>
      </ul>
    </div>
  </div>

  <script>
    async function saveSettings() {
      const port = parseInt(document.getElementById('portInput').value, 10);
      const host = document.getElementById('hostSelect').value;
      const token = document.getElementById('authTokenInput').value.trim();
      if (!port || port < 1024 || port > 65535) {
        alert("Please enter a valid port between 1024 and 65535.");
        return;
      }
      if (!token) {
        alert("Please enter your Bearer token to authorize configuration changes.");
        return;
      }
      const toast = document.getElementById('rebindToast');
      toast.style.display = 'inline';
      toast.innerText = 'Rebinding...';

      const headers = {
        'Content-Type': 'application/json',
        'Authorization': 'Bearer ' + token
      };

      try {
        const res = await fetch('/v1/config', {
          method: 'POST',
          headers: headers,
          body: JSON.stringify({ port: port, host: host })
        });
        if (!res.ok) {
          const err = await res.json();
          alert("Error updating config: " + (err.error || res.statusText));
          toast.style.display = 'none';
          return;
        }
        const result = await res.json();
        toast.innerText = 'Rebound! Redirecting...';
        setTimeout(() => {
          window.location.href = result.redirect_url;
        }, 600);
      } catch (e) {
        toast.innerText = 'Rebind initiated. Reconnecting...';
        setTimeout(() => {
          window.location.port = port;
        }, 1000);
      }
    }
  </script>
</body>
</html>"#,
    )
}

pub async fn get_config_handler(
    _auth: AuthGuard,
    State(state): State<Arc<AppState>>,
) -> Json<ConfigResponse> {
    let port = state.config.port();
    let host = state.config.host();
    let data_dir = state.config.data_dir().to_string_lossy().to_string();
    let lan_ip = state.config.get_lan_ip();
    let lan_url = state.config.lan_base_url();
    let localhost_url = format!("http://127.0.0.1:{}", port);
    let file_count = state.config.count_artifacts();

    Json(ConfigResponse {
        port,
        host,
        data_dir,
        token: None, // Never expose secret token over HTTP
        lan_ip,
        lan_url,
        localhost_url,
        file_count,
    })
}

pub async fn update_config_handler(
    _auth: AuthGuard,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateConfigRequest>,
) -> Result<Json<UpdateConfigResponse>, AppError> {
    // Validate the whole request before changing any live configuration.
    if payload
        .token
        .as_ref()
        .is_some_and(|token| token.trim().is_empty())
        || payload.port == Some(0)
        || payload
            .host
            .as_ref()
            .is_some_and(|host| host.parse::<std::net::IpAddr>().is_err())
        || payload
            .data_dir
            .as_ref()
            .is_some_and(|dir| std::path::Path::new(dir) != state.config.data_dir())
    {
        return Err(StorageError::InvalidConfig("Token cannot be blank; host must be an IP; port must be nonzero; change storage directory only at restart").into());
    }
    if let Some(ref new_dir_str) = payload.data_dir {
        let new_dir = PathBuf::from(new_dir_str);
        state
            .config
            .set_data_dir(new_dir)
            .map_err(StorageError::IoError)?;
    }

    if let Some(ref new_token) = payload.token {
        let token_val = if new_token.is_empty() {
            None
        } else {
            Some(new_token.clone())
        };
        state
            .config
            .set_token(token_val)
            .map_err(StorageError::IoError)?;
    }

    let mut rebind_needed = false;
    let target_host = if let Some(ref new_host) = payload.host {
        if new_host != &state.config.host() {
            state
                .config
                .set_host(new_host.clone())
                .map_err(StorageError::IoError)?;
            rebind_needed = true;
        }
        new_host.clone()
    } else {
        state.config.host()
    };

    let target_port = if let Some(new_port) = payload.port {
        if new_port != state.config.port() {
            state
                .config
                .set_port(new_port)
                .map_err(StorageError::IoError)?;
            rebind_needed = true;
        }
        new_port
    } else {
        state.config.port()
    };

    if rebind_needed {
        let _ = state.rebind_tx.send(target_port).await;
    }

    let redirect_url = format!("http://127.0.0.1:{}/", target_port);

    Ok(Json(UpdateConfigResponse {
        status: if rebind_needed {
            "rebound".to_string()
        } else {
            "updated".to_string()
        },
        host: target_host,
        port: target_port,
        redirect_url,
    }))
}

pub async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
    })
}

pub async fn upload_handler(
    _auth: AuthGuard,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, AppError> {
    let mime_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();

    let filename = headers
        .get("X-Artifact-Filename")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    let (is_new, raw_ref) = state
        .storage
        .save_artifact(body, mime_type, filename)
        .await?;

    let base_url = resolve_base_url(&headers, &state);
    let artifact_ref = StorageEngine::format_reference_with_base_url(raw_ref, &base_url);

    let status = if is_new {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };

    Ok((status, Json(artifact_ref)).into_response())
}

pub async fn download_handler(
    _auth: AuthGuard,
    State(state): State<Arc<AppState>>,
    Path(digest): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let meta = state.storage.get_metadata(&digest).await?;

    let etag_value = format!("\"sha256:{}\"", digest);
    if let Some(if_none_match) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|h| h.to_str().ok())
    {
        if if_none_match == etag_value || if_none_match == "*" {
            return Ok((StatusCode::NOT_MODIFIED,).into_response());
        }
    }

    let (mut file, file_size) = state.storage.get_object_file(&digest).await?;

    // Parse HTTP Range header if present
    let range_header = headers.get(header::RANGE).and_then(|h| h.to_str().ok());

    if let Some(range_str) = range_header {
        if let Some((start, end)) = parse_range_header(range_str, file_size) {
            if start <= end && end < file_size {
                let length = end - start + 1;
                file.seek(SeekFrom::Start(start))
                    .await
                    .map_err(StorageError::IoError)?;
                let limited_reader = file.take(length);
                let stream = ReaderStream::new(limited_reader);
                let body = Body::from_stream(stream);

                let mut response_headers = HeaderMap::new();
                response_headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
                response_headers.insert(
                    header::CONTENT_SECURITY_POLICY,
                    "sandbox; default-src 'none'".parse().unwrap(),
                );
                response_headers.insert(
                    header::CONTENT_TYPE,
                    meta.mime_type
                        .parse()
                        .unwrap_or("application/octet-stream".parse().unwrap()),
                );
                response_headers.insert(header::CONTENT_LENGTH, length.into());
                response_headers.insert(
                    header::CONTENT_RANGE,
                    format!("bytes {}-{}/{}", start, end, file_size)
                        .parse()
                        .unwrap(),
                );
                response_headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
                response_headers.insert(header::ETAG, etag_value.parse().unwrap());

                if let Some(ref filename) = meta.filename {
                    let disposition = format!("inline; filename=\"{}\"", filename);
                    if let Ok(val) = disposition.parse() {
                        response_headers.insert(header::CONTENT_DISPOSITION, val);
                    }
                }

                return Ok((StatusCode::PARTIAL_CONTENT, response_headers, body).into_response());
            }
        }

        // Invalid or unsatisfiable range
        let mut err_headers = HeaderMap::new();
        err_headers.insert(
            header::CONTENT_RANGE,
            format!("bytes */{}", file_size).parse().unwrap(),
        );
        return Ok((StatusCode::RANGE_NOT_SATISFIABLE, err_headers).into_response());
    }

    // Full file download
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);

    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    response_headers.insert(
        header::CONTENT_SECURITY_POLICY,
        "sandbox; default-src 'none'".parse().unwrap(),
    );
    response_headers.insert(
        header::CONTENT_TYPE,
        meta.mime_type
            .parse()
            .unwrap_or("application/octet-stream".parse().unwrap()),
    );
    response_headers.insert(header::CONTENT_LENGTH, file_size.into());
    response_headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    response_headers.insert(header::ETAG, etag_value.parse().unwrap());

    if let Some(ref filename) = meta.filename {
        let disposition = format!("inline; filename=\"{}\"", filename);
        if let Ok(val) = disposition.parse() {
            response_headers.insert(header::CONTENT_DISPOSITION, val);
        }
    }

    Ok((StatusCode::OK, response_headers, body).into_response())
}

pub async fn inspect_handler(
    _auth: AuthGuard,
    State(state): State<Arc<AppState>>,
    Path(digest): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let meta = state.storage.get_metadata(&digest).await?;

    let etag_value = format!("\"sha256:{}\"", digest);
    if let Some(if_none_match) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|h| h.to_str().ok())
    {
        if if_none_match == etag_value || if_none_match == "*" {
            return Ok((StatusCode::NOT_MODIFIED,).into_response());
        }
    }

    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    response_headers.insert(
        header::CONTENT_SECURITY_POLICY,
        "sandbox; default-src 'none'".parse().unwrap(),
    );
    response_headers.insert(
        header::CONTENT_TYPE,
        meta.mime_type
            .parse()
            .unwrap_or("application/octet-stream".parse().unwrap()),
    );
    response_headers.insert(header::CONTENT_LENGTH, meta.size.into());
    response_headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    response_headers.insert(header::ETAG, etag_value.parse().unwrap());

    if let Some(ref filename) = meta.filename {
        let disposition = format!("inline; filename=\"{}\"", filename);
        if let Ok(val) = disposition.parse() {
            response_headers.insert(header::CONTENT_DISPOSITION, val);
        }
    }

    Ok((StatusCode::OK, response_headers).into_response())
}

pub async fn metadata_handler(
    _auth: AuthGuard,
    State(state): State<Arc<AppState>>,
    Path(digest): Path<String>,
    headers: HeaderMap,
) -> Result<Json<ArtifactReference>, AppError> {
    let raw_meta = state.storage.get_metadata(&digest).await?;
    let base_url = resolve_base_url(&headers, &state);
    let meta = StorageEngine::format_reference_with_base_url(raw_meta, &base_url);
    Ok(Json(meta))
}

fn parse_range_header(range: &str, file_size: u64) -> Option<(u64, u64)> {
    let range = range.trim();
    if !range.starts_with("bytes=") {
        return None;
    }
    if file_size == 0 {
        return None;
    }
    let spec = &range[6..];
    let parts: Vec<&str> = spec.split('-').collect();
    if parts.len() != 2 {
        return None;
    }

    let start_str = parts[0].trim();
    let end_str = parts[1].trim();

    if start_str.is_empty() {
        // Suffix range: bytes=-500 (last 500 bytes)
        let suffix_len = end_str.parse::<u64>().ok()?;
        if suffix_len == 0 {
            return None;
        }
        let start = file_size.saturating_sub(suffix_len);
        let end = file_size.saturating_sub(1);
        Some((start, end))
    } else if end_str.is_empty() {
        // Range: bytes=500- (from byte 500 to end)
        let start = start_str.parse::<u64>().ok()?;
        if start >= file_size {
            return None;
        }
        Some((start, file_size.saturating_sub(1)))
    } else {
        // Range: bytes=500-999
        let start = start_str.parse::<u64>().ok()?;
        let end = end_str.parse::<u64>().ok()?;
        if start > end || start >= file_size {
            return None;
        }
        let capped_end = std::cmp::min(end, file_size.saturating_sub(1));
        Some((start, capped_end))
    }
}

pub struct AppError(StorageError);

impl From<StorageError> for AppError {
    fn from(err: StorageError) -> Self {
        AppError(err)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, msg) = match self.0 {
            StorageError::InvalidConfig(message) => (StatusCode::BAD_REQUEST, message),
            StorageError::PayloadTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "Payload exceeds maximum allowed size (50 MiB default)",
            ),
            StorageError::NotFound => (StatusCode::NOT_FOUND, "Artifact not found"),
            StorageError::InvalidDigest => {
                (StatusCode::BAD_REQUEST, "Invalid sha256 digest format")
            }
            StorageError::IoError(e) => {
                tracing::error!("I/O Error: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal I/O storage error",
                )
            }
            StorageError::JsonError(e) => {
                tracing::error!("JSON Error: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Metadata serialization error",
                )
            }
        };

        (
            status,
            Json(ErrorResponse {
                error: msg.to_string(),
            }),
        )
            .into_response()
    }
}
