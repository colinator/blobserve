use blobserve::{config::Config, runtime::HttpServer};
use std::sync::Arc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if blobserve::cli::handle(&std::env::args_os().skip(1).collect::<Vec<_>>())? {
        return Ok(());
    }
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "blobserve=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();
    let config = Arc::new(Config::from_env()?);
    let HttpServer { shutdown, mut task } = HttpServer::start(config.clone()).await?;
    #[cfg(target_os = "macos")]
    if !config.headless {
        blobserve::tray::macos_tray::run_tray_app(config, shutdown);
        task.await??;
        return Ok(());
    }
    tracing::info!("Running in headless mode. Press Ctrl+C to terminate.");
    tokio::select! {
        result = &mut task => { result??; }
        result = tokio::signal::ctrl_c() => {
            result?;
            let _ = shutdown.send(());
            task.await??;
        }
    }
    Ok(())
}
