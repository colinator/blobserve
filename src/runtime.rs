//! Own listener changes, storage lifetime and orderly HTTP shutdown in one supervisor.
use crate::{
    config::Config,
    create_router,
    handlers::AppState,
    models::{UpdateConfigRequest, UpdateConfigResponse},
    storage::{StorageEngine, StorageError},
};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::{JoinHandle, JoinSet},
};

pub struct ConfigChange {
    pub payload: UpdateConfigRequest,
    pub reply: oneshot::Sender<Result<UpdateConfigResponse, StorageError>>,
}

pub struct HttpServer {
    pub shutdown: oneshot::Sender<()>,
    pub task: JoinHandle<std::io::Result<()>>,
}

fn spawn_listener(
    servers: &mut JoinSet<std::io::Result<()>>,
    listener: TcpListener,
    state: Arc<AppState>,
) -> oneshot::Sender<()> {
    let (stop, stopped) = oneshot::channel();
    servers.spawn(async move {
        axum::serve(listener, create_router(state))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
    });
    stop
}

async fn bind(host: &str, port: u16) -> std::io::Result<TcpListener> {
    let ip: IpAddr = host
        .parse()
        .map_err(|_| std::io::Error::other("Host must be an IP address"))?;
    if port == 0 {
        return Err(std::io::Error::other("Port must be nonzero"));
    }
    TcpListener::bind(SocketAddr::new(ip, port)).await
}

async fn apply_change(
    config: &Config,
    payload: UpdateConfigRequest,
) -> Result<(UpdateConfigResponse, Option<TcpListener>), StorageError> {
    if payload.token.as_ref().is_some_and(|t| {
        t.trim().is_empty()
            || t.trim() != t
            || !t.is_ascii()
            || t.bytes().any(|b| b.is_ascii_control())
    }) || payload.port == Some(0)
        || payload
            .host
            .as_ref()
            .is_some_and(|h| h.parse::<IpAddr>().is_err())
        || payload
            .data_dir
            .as_ref()
            .is_some_and(|d| std::path::Path::new(d) != config.data_dir())
    {
        return Err(StorageError::InvalidConfig(
            "Invalid token, host or port; change storage directory only at restart",
        ));
    }
    let mut next = config.persistent();
    if let Some(host) = payload.host {
        next.host = host;
    }
    if let Some(port) = payload.port {
        next.port = port;
    }
    if let Some(token) = payload.token {
        next.token = Some(token);
    }
    let rebind = next.host != config.host() || next.port != config.port();
    let replacement = if rebind {
        Some(bind(&next.host, next.port).await.map_err(|_| {
            StorageError::InvalidConfig(
                "Cannot bind requested address; current listener and configuration retained",
            )
        })?)
    } else {
        None
    };
    // Persist a complete update before publishing it in memory.
    config.commit(&next).map_err(StorageError::IoError)?;
    let response = UpdateConfigResponse {
        status: if rebind { "rebound" } else { "updated" }.into(),
        host: next.host,
        port: next.port,
        redirect_url: format!("{}/", config.public_base_url()),
    };
    Ok((response, replacement))
}

impl HttpServer {
    pub async fn start(config: Arc<Config>) -> std::io::Result<Self> {
        // No temporary cleanup without exclusive ownership; no successful startup without a bind.
        let parent = config
            .config_file_path
            .parent()
            .ok_or_else(|| std::io::Error::other("Config has no parent"))?;
        std::fs::create_dir_all(parent)?;
        let config_lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(parent.join(".blobserve-config.lock"))?;
        config_lock.try_lock().map_err(|error| {
            std::io::Error::other(format!("Configuration directory is already owned: {error}"))
        })?;
        let storage = StorageEngine::new(config.clone())?;
        let listener = bind(&config.host(), config.port()).await?;
        config.save_persistent()?;
        let (config_tx, mut config_rx) = mpsc::channel::<ConfigChange>(16);
        let state = Arc::new(AppState {
            config: config.clone(),
            storage,
            config_tx,
        });
        let (shutdown, mut stopped) = oneshot::channel();
        tracing::info!("Blobserve listening at {}", config.public_base_url());
        let task = tokio::spawn(async move {
            let _config_lock = config_lock;
            let mut servers = JoinSet::new();
            let mut current_stop = spawn_listener(&mut servers, listener, state.clone());
            let outcome = loop {
                tokio::select! {
                    _ = &mut stopped => break Ok(()),
                    Some(change) = config_rx.recv() => {
                        let result = match apply_change(&config, change.payload).await {
                            Ok((response, replacement)) => {
                                if let Some(listener) = replacement {
                                    let new_stop = spawn_listener(&mut servers, listener, state.clone());
                                    let old_stop = std::mem::replace(&mut current_stop, new_stop);
                                    let _ = old_stop.send(());
                                }
                                Ok(response)
                            }
                            Err(error) => Err(error),
                        };
                        let _ = change.reply.send(result);
                    }
                    Some(result) = servers.join_next() => {
                        match result {
                            Ok(Ok(())) => {}, // An old listener finished draining.
                            Ok(Err(error)) => break Err(error),
                            Err(error) => break Err(std::io::Error::other(error)),
                        }
                    }
                }
            };
            let _ = current_stop.send(());
            if tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while servers.join_next().await.is_some() {}
            })
            .await
            .is_err()
            {
                servers.abort_all();
                while servers.join_next().await.is_some() {}
            }
            outcome
        });
        Ok(Self { shutdown, task })
    }
}
