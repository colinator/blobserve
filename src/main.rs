use blobserve::{config::Config, create_router, handlers::AppState, storage::StorageEngine};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "blobserve=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Arc::new(Config::from_env()?);
    let storage = StorageEngine::new(config.clone());
    let (rebind_tx, mut rebind_rx) = mpsc::channel::<u16>(16);

    let state = Arc::new(AppState {
        config: config.clone(),
        storage,
        rebind_tx,
    });

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

    let srv_config = config.clone();
    let srv_state = state.clone();

    // Spawn dynamic HTTP server with live rebind capability
    tokio::spawn(async move {
        loop {
            let current_port = srv_config.port();
            let current_host = srv_config.host();
            let addr = format!("{}:{}", current_host, current_port);
            let listener = match tokio::net::TcpListener::bind(&addr).await {
                Ok(l) => l,
                Err(e) => {
                    tracing::error!("Failed to bind to {}: {}", addr, e);
                    break;
                }
            };

            tracing::info!(
                "Blobserve HTTP server listening on http://{}:{}",
                current_host,
                current_port
            );
            tracing::info!("Localhost Web Guide: http://127.0.0.1:{}", current_port);
            if current_host == "0.0.0.0" {
                if let Some(lan_ip) = srv_config.get_lan_ip() {
                    tracing::info!(
                        "Local Network (LAN) URL: http://{}:{}",
                        lan_ip,
                        current_port
                    );
                }
            }

            if srv_config.token().is_some() {
                tracing::info!(
                    "Bearer Token Auth Active (configured in {:?})",
                    srv_config.config_file_path
                );
            } else {
                tracing::warn!("Unauthenticated mode active");
            }

            let app = create_router(srv_state.clone());
            let (server_stop_tx, server_stop_rx) = oneshot::channel::<()>();

            let server_future = axum::serve(listener, app).with_graceful_shutdown(async move {
                let _ = server_stop_rx.await;
            });

            tokio::select! {
                _ = server_future => {
                    break;
                }
                res = &mut shutdown_rx => {
                    if res.is_ok() {
                        tracing::info!("HTTP server shutting down gracefully...");
                        let _ = server_stop_tx.send(());
                        break;
                    }
                }
                Some(new_port) = rebind_rx.recv() => {
                    tracing::info!("Rebinding server listener to port {}...", new_port);
                    let _ = server_stop_tx.send(());
                    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                }
            }
        }
    });

    #[cfg(target_os = "macos")]
    {
        if !config.headless {
            tracing::info!("Starting macOS menu bar icon app...");
            blobserve::tray::macos_tray::run_tray_app(config, shutdown_tx);
            tracing::info!("Blobserve exited.");
            return Ok(());
        }
    }

    tracing::info!("Running in headless mode. Press Ctrl+C to terminate.");
    tokio::signal::ctrl_c().await?;
    let _ = shutdown_tx.send(());
    tracing::info!("Blobserve exited.");

    Ok(())
}
