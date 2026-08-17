use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactReference {
    #[serde(default = "default_store")]
    pub store: String,
    pub artifact_id: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub mime_type: String,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
}

fn default_store() -> String {
    "local-blobserve".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ConfigResponse {
    pub port: u16,
    pub host: String,
    pub data_dir: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub lan_ip: Option<String>,
    pub lan_url: String,
    pub localhost_url: String,
    pub file_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct UpdateConfigRequest {
    pub port: Option<u16>,
    pub host: Option<String>,
    pub data_dir: Option<String>,
    pub token: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UpdateConfigResponse {
    pub status: String,
    pub host: String,
    pub port: u16,
    pub redirect_url: String,
}
