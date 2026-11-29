pub mod auth;
pub mod cli;
pub mod config;
pub mod filenames;
pub mod handlers;
pub mod models;
pub mod runtime;
pub mod storage;
pub mod tray;

use axum::{
    routing::{get, post},
    Router,
};
use std::sync::Arc;
use tower_http::trace::TraceLayer;

use handlers::AppState;

pub fn create_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(handlers::root_guide_handler))
        .route("/health", get(handlers::health_handler))
        .route("/agent-guide", get(handlers::agent_guide_handler))
        .route(
            "/v1/config",
            get(handlers::get_config_handler).post(handlers::update_config_handler),
        )
        .route("/v1/artifacts", post(handlers::upload_handler))
        .route(
            "/v1/artifacts/sha256/:digest",
            get(handlers::download_handler).head(handlers::inspect_handler),
        )
        .route(
            "/v1/artifacts/sha256/:digest/metadata",
            get(handlers::metadata_handler),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
