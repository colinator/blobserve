use axum::body::Body;
use chrono::Utc;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::fs::{self, File};
use tokio::io::AsyncWriteExt;

use crate::config::Config;
use crate::models::ArtifactReference;

pub enum StorageError {
    Unavailable(&'static str),
    InvalidConfig(&'static str),
    PayloadTooLarge,
    NotFound,
    InvalidDigest,
    IoError(std::io::Error),
    JsonError(serde_json::Error),
}

impl From<std::io::Error> for StorageError {
    fn from(err: std::io::Error) -> Self {
        StorageError::IoError(err)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(err: serde_json::Error) -> Self {
        StorageError::JsonError(err)
    }
}

pub struct StorageEngine {
    config: Arc<Config>,
    commit_lock: tokio::sync::Mutex<()>,
    _directory_lock: std::fs::File,
}

impl StorageEngine {
    pub fn new(config: Arc<Config>) -> Result<Self, std::io::Error> {
        config.ensure_directories()?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(config.data_dir().join(".blobserve.lock"))?;
        lock.try_lock().map_err(|error| std::io::Error::other(
            format!("Cannot exclusively lock storage directory (another Blobserve may be running): {error}")))?;
        // Cleanup is safe only while this process owns the directory lock.
        config.cleanup_tmp_dir();
        Ok(Self {
            config,
            commit_lock: tokio::sync::Mutex::new(()),
            _directory_lock: lock,
        })
    }

    pub fn is_valid_digest(digest: &str) -> bool {
        digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit())
    }

    fn object_path(&self, digest: &str) -> PathBuf {
        let prefix = &digest[0..2];
        self.config.objects_dir().join(prefix).join(digest)
    }

    fn metadata_path(&self, digest: &str) -> PathBuf {
        let prefix = &digest[0..2];
        self.config
            .metadata_dir()
            .join(prefix)
            .join(format!("{}.json", digest))
    }

    pub fn format_reference_with_base_url(
        mut meta: ArtifactReference,
        base_url: &str,
    ) -> ArtifactReference {
        let digest = meta
            .sha256
            .clone()
            .unwrap_or_else(|| meta.artifact_id.replace("sha256:", ""));
        meta.url = format!(
            "{}/v1/artifacts/sha256/{}",
            base_url.trim_end_matches('/'),
            digest
        );
        meta
    }

    fn create_named_symlink(&self, digest: &str, filename: Option<&str>, mime_type: &str) {
        let named_dir = self.config.named_dir();
        let _ = std::fs::create_dir_all(&named_dir);

        let prefix = &digest[0..2];
        let target = format!("../objects/{}/{}", prefix, digest);

        let (stem, ext) = if let Some(name) = filename {
            let clean_name = std::path::Path::new(name)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("artifact");

            let path = std::path::Path::new(clean_name);
            let s = path
                .file_stem()
                .and_then(|f| f.to_str())
                .unwrap_or("artifact");
            let e = path.extension().and_then(|f| f.to_str()).unwrap_or("");
            (s.to_string(), e.to_string())
        } else {
            let ext = match mime_type {
                "image/png" => "png",
                "image/jpeg" | "image/jpg" => "jpeg",
                "image/gif" => "gif",
                "image/webp" => "webp",
                "image/svg+xml" => "svg",
                "application/pdf" => "pdf",
                "text/plain" => "txt",
                "application/json" => "json",
                "audio/mpeg" => "mp3",
                "audio/wav" => "wav",
                "video/mp4" => "mp4",
                _ => "bin",
            };
            (digest[0..8].to_string(), ext.to_string())
        };

        let mut candidate = if ext.is_empty() {
            stem.clone()
        } else {
            format!("{}.{}", stem, ext)
        };

        let mut counter = 1;
        let link_path = loop {
            let current_path = named_dir.join(&candidate);
            if !current_path.exists() && current_path.symlink_metadata().is_err() {
                break current_path;
            }

            // If symlink already exists and points to the same target, nothing to do
            if let Ok(existing_target) = std::fs::read_link(&current_path) {
                if existing_target == std::path::Path::new(&target) {
                    return;
                }
            }

            // Name collision: generate stem_1.ext, stem_2.ext, etc.
            candidate = if ext.is_empty() {
                format!("{}_{}", stem, counter)
            } else {
                format!("{}_{}.{}", stem, counter, ext)
            };
            counter += 1;
        };

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let _ = symlink(&target, link_path);
        }
        #[cfg(windows)]
        {
            let target_abs = self.object_path(digest);
            let _ = std::os::windows::fs::symlink_file(target_abs, link_path);
        }
    }

    pub async fn save_artifact(
        &self,
        body: Body,
        mime_type: String,
        filename: Option<String>,
    ) -> Result<(bool, ArtifactReference), StorageError> {
        // RAII cleanup also covers cancelled/disconnected uploads.
        let temporary = tempfile::NamedTempFile::new_in(self.config.tmp_dir())?;
        let tmp_path = temporary.path().to_path_buf();
        let mut file = File::from_std(temporary.reopen()?);
        let mut hasher = Sha256::new();
        let mut total_bytes: u64 = 0;

        let mut body_stream = body.into_data_stream();

        while let Some(chunk_res) = body_stream.next().await {
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    let _ = fs::remove_file(&tmp_path).await;
                    return Err(StorageError::IoError(std::io::Error::other(e)));
                }
            };

            total_bytes += chunk.len() as u64;

            if total_bytes > self.config.max_artifact_bytes {
                let _ = fs::remove_file(&tmp_path).await;
                return Err(StorageError::PayloadTooLarge);
            }

            hasher.update(&chunk);
            if let Err(e) = file.write_all(&chunk).await {
                let _ = fs::remove_file(&tmp_path).await;
                return Err(StorageError::IoError(e));
            }
        }

        if let Err(e) = file.flush().await {
            let _ = fs::remove_file(&tmp_path).await;
            return Err(StorageError::IoError(e));
        }
        drop(file);

        let hash_result = hasher.finalize();
        let digest = hex::encode(hash_result);

        let obj_path = self.object_path(&digest);
        let meta_path = self.metadata_path(&digest);

        let _commit = self.commit_lock.lock().await;

        // Deduplication check
        if obj_path.exists() {
            self.create_named_symlink(&digest, filename.as_deref(), &mime_type);

            if meta_path.exists() {
                if let Ok(content) = fs::read_to_string(&meta_path).await {
                    if let Ok(meta) = serde_json::from_str::<ArtifactReference>(&content) {
                        let _ = fs::remove_file(&tmp_path).await;
                        return Ok((false, meta));
                    }
                }
            }
        }

        // Ensure target directory exists
        if let Some(parent) = obj_path.parent() {
            fs::create_dir_all(parent).await?;
        }
        if let Some(parent) = meta_path.parent() {
            fs::create_dir_all(parent).await?;
        }

        // Atomically move temp file to storage
        if let Err(e) = fs::rename(&tmp_path, &obj_path).await {
            let _ = fs::remove_file(&tmp_path).await;
            return Err(StorageError::IoError(e));
        }

        let artifact_id = format!("sha256:{}", digest);
        // Persist relative portable URL rather than hardcoded localhost IP
        let relative_url = format!("/v1/artifacts/sha256/{}", digest);
        let created_at = Utc::now().to_rfc3339();

        let artifact_ref = ArtifactReference {
            store: "local-blobserve".to_string(),
            artifact_id,
            url: relative_url,
            sha256: Some(digest.clone()),
            mime_type: mime_type.clone(),
            size: total_bytes,
            filename: filename.clone(),
            width: None,
            height: None,
            created_at,
            expires_at: None,
        };

        // Write metadata sidecar JSON
        let json_bytes = serde_json::to_vec_pretty(&artifact_ref)?;
        let meta_temporary = tempfile::NamedTempFile::new_in(meta_path.parent().unwrap())?;
        fs::write(meta_temporary.path(), json_bytes).await?;
        fs::rename(meta_temporary.path(), &meta_path).await?;

        // Create human-readable symlink in named/ folder
        self.create_named_symlink(&digest, filename.as_deref(), &mime_type);

        Ok((true, artifact_ref))
    }

    pub async fn get_metadata(&self, digest: &str) -> Result<ArtifactReference, StorageError> {
        if !Self::is_valid_digest(digest) {
            return Err(StorageError::InvalidDigest);
        }

        let meta_path = self.metadata_path(digest);
        if !meta_path.exists() {
            return Err(StorageError::NotFound);
        }

        let content = fs::read_to_string(&meta_path).await?;
        let meta = serde_json::from_str::<ArtifactReference>(&content)?;
        Ok(meta)
    }

    pub async fn get_object_file(&self, digest: &str) -> Result<(File, u64), StorageError> {
        if !Self::is_valid_digest(digest) {
            return Err(StorageError::InvalidDigest);
        }

        let obj_path = self.object_path(digest);
        if !obj_path.exists() {
            return Err(StorageError::NotFound);
        }

        let file = File::open(&obj_path).await?;
        let metadata = file.metadata().await?;
        Ok((file, metadata.len()))
    }
}
