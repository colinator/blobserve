use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentConfig {
    pub host: String,
    pub port: u16,
    pub token: Option<String>,
    pub data_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub host: Arc<RwLock<String>>,
    pub port: Arc<RwLock<u16>>,
    pub token: Arc<RwLock<Option<String>>>,
    pub data_dir: Arc<RwLock<PathBuf>>,
    pub config_file_path: PathBuf,
    pub max_artifact_bytes: u64,
    pub headless: bool,
}

impl Config {
    pub fn get_config_dir() -> PathBuf {
        if let Ok(dir) = env::var("BLOBSERVE_CONFIG_DIR") {
            PathBuf::from(dir)
        } else if let Ok(home) = env::var("HOME") {
            PathBuf::from(home).join(".blobserve")
        } else {
            PathBuf::from(".blobserve")
        }
    }

    pub fn from_env() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let args: Vec<String> = env::args().collect();
        let mut headless = env::var("BLOBSERVE_HEADLESS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if args.iter().any(|arg| arg == "--headless") {
            headless = true;
        }

        // Security baseline: Default to 127.0.0.1 (Localhost only)
        let mut default_host =
            env::var("BLOBSERVE_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        if args
            .iter()
            .any(|arg| arg == "--listen-all" || arg == "--lan")
        {
            default_host = "0.0.0.0".to_string();
        }

        let config_dir = Self::get_config_dir();
        fs::create_dir_all(&config_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&config_dir, fs::Permissions::from_mode(0o700));
        }

        let config_file_path = config_dir.join("config.json");

        let mut default_data_dir = PathBuf::from(
            env::var("BLOBSERVE_DATA_DIR")
                .unwrap_or_else(|_| config_dir.join("storage").to_string_lossy().to_string()),
        );
        let mut default_port: u16 = 8790;
        let mut default_token: Option<String> =
            env::var("BLOBSERVE_TOKEN").ok().filter(|t| !t.is_empty());

        // Read fixed bootstrap config file
        if config_file_path.exists() {
            if let Ok(content) = fs::read_to_string(&config_file_path) {
                if let Ok(saved) = serde_json::from_str::<PersistentConfig>(&content) {
                    if env::var("BLOBSERVE_HOST").is_err()
                        && !args.iter().any(|a| a == "--listen-all" || a == "--lan")
                    {
                        default_host = saved.host;
                    }
                    if env::var("BLOBSERVE_PORT").is_err() {
                        default_port = saved.port;
                    }
                    if default_token.is_none() {
                        default_token = saved.token.filter(|token| !token.trim().is_empty());
                    }
                    if env::var("BLOBSERVE_DATA_DIR").is_err() {
                        default_data_dir = saved.data_dir;
                    }
                }
            }
        }

        if let Ok(port_str) = env::var("BLOBSERVE_PORT") {
            if let Ok(p) = port_str.parse::<u16>() {
                default_port = p;
            }
        }

        // Auto-generate CSPRNG secure 32-byte hex token if none configured
        if default_token.is_none() {
            default_token = Some(generate_secure_token());
        }

        let max_artifact_bytes = env::var("BLOBSERVE_MAX_ARTIFACT_BYTES")
            .ok()
            .and_then(|m| m.parse().ok())
            .unwrap_or(52_428_800); // 50 MiB default limit

        let host = Arc::new(RwLock::new(default_host));
        let port = Arc::new(RwLock::new(default_port));
        let token = Arc::new(RwLock::new(default_token));
        let data_dir = Arc::new(RwLock::new(default_data_dir));

        let config = Config {
            host,
            port,
            token,
            data_dir,
            config_file_path,
            max_artifact_bytes,
            headless,
        };

        config.ensure_directories()?;
        config.cleanup_tmp_dir();
        config.save_persistent()?;

        Ok(config)
    }

    pub fn host(&self) -> String {
        self.host.read().unwrap().clone()
    }

    pub fn set_host(&self, new_host: String) -> Result<(), std::io::Error> {
        {
            let mut guard = self.host.write().unwrap();
            *guard = new_host;
        }
        self.save_persistent()
    }

    pub fn port(&self) -> u16 {
        *self.port.read().unwrap()
    }

    pub fn set_port(&self, new_port: u16) -> Result<(), std::io::Error> {
        {
            let mut guard = self.port.write().unwrap();
            *guard = new_port;
        }
        self.save_persistent()
    }

    pub fn token(&self) -> Option<String> {
        self.token.read().unwrap().clone()
    }

    pub fn set_token(&self, new_token: Option<String>) -> Result<(), std::io::Error> {
        {
            let mut guard = self.token.write().unwrap();
            *guard = new_token;
        }
        self.save_persistent()
    }

    pub fn data_dir(&self) -> PathBuf {
        self.data_dir.read().unwrap().clone()
    }

    pub fn set_data_dir(&self, new_dir: PathBuf) -> Result<(), std::io::Error> {
        {
            let mut guard = self.data_dir.write().unwrap();
            *guard = new_dir;
        }
        self.ensure_directories()?;
        self.save_persistent()
    }

    pub fn public_base_url(&self) -> String {
        let host = self.host();
        let effective_host = if host == "0.0.0.0" {
            "127.0.0.1"
        } else {
            &host
        };
        format!("http://{}:{}", effective_host, self.port())
    }

    pub fn lan_base_url(&self) -> String {
        let ip = self.get_lan_ip().unwrap_or_else(|| "127.0.0.1".to_string());
        format!("http://{}:{}", ip, self.port())
    }

    pub fn get_lan_ip(&self) -> Option<String> {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("8.8.8.8:80").ok()?;
        socket.local_addr().ok().map(|addr| addr.ip().to_string())
    }

    pub fn save_persistent(&self) -> Result<(), std::io::Error> {
        let persistent = PersistentConfig {
            host: self.host(),
            port: self.port(),
            token: self.token(),
            data_dir: self.data_dir(),
        };
        let json = serde_json::to_string_pretty(&persistent).map_err(std::io::Error::other)?;

        if let Some(parent) = self.config_file_path.parent() {
            fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
        }

        // Write and sync a private temporary file, then replace atomically.
        // A crash must not truncate the only persisted authentication token.
        let parent = self.config_file_path.parent().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "Config has no parent")
        })?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        use std::io::Write;
        temporary.write_all(json.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.config_file_path)
            .map_err(|error| error.error)?;

        Ok(())
    }

    pub fn ensure_directories(&self) -> Result<(), std::io::Error> {
        let base = self.data_dir();
        fs::create_dir_all(base.join("objects"))?;
        fs::create_dir_all(base.join("metadata"))?;
        fs::create_dir_all(base.join("named"))?;
        fs::create_dir_all(base.join("tmp"))?;
        Ok(())
    }

    pub fn cleanup_tmp_dir(&self) {
        let tmp = self.tmp_dir();
        if let Ok(entries) = fs::read_dir(tmp) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }

    pub fn objects_dir(&self) -> PathBuf {
        self.data_dir().join("objects")
    }

    pub fn metadata_dir(&self) -> PathBuf {
        self.data_dir().join("metadata")
    }

    pub fn named_dir(&self) -> PathBuf {
        self.data_dir().join("named")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.data_dir().join("tmp")
    }

    pub fn count_artifacts(&self) -> usize {
        let objects = self.objects_dir();
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(objects) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Ok(sub_entries) = fs::read_dir(entry.path()) {
                        for sub in sub_entries.flatten() {
                            if sub.path().is_file() {
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
        count
    }
}

fn generate_secure_token() -> String {
    let mut buf = [0u8; 32];
    if let Err(e) = getrandom::getrandom(&mut buf) {
        panic!(
            "Failed to generate secure random token from OS CSPRNG: {}",
            e
        );
    }
    hex::encode(buf)
}
