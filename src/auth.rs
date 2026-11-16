use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;
use subtle::ConstantTimeEq;

use crate::{handlers::AppState, models::ErrorResponse};

pub struct AuthGuard;

pub enum AuthError {
    MissingToken,
    InvalidToken,
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let msg = match self {
            AuthError::MissingToken => "Unauthorized: missing Bearer token in Authorization header",
            AuthError::InvalidToken => "Unauthorized: invalid Bearer token",
        };

        (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer realm=\"Blobserve\"")],
            Json(ErrorResponse {
                error: msg.to_string(),
            }),
        )
            .into_response()
    }
}

#[axum::async_trait]
impl FromRequestParts<Arc<AppState>> for AuthGuard {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let expected_token = match state.config.token() {
            Some(t) if !t.is_empty() => t,
            _ => return Err(AuthError::MissingToken), // Fail closed, including library-created configurations
        };

        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok());

        let provided_token = if let Some(header_val) = auth_header {
            if let Some(token) = header_val.strip_prefix("Bearer ") {
                token.trim()
            } else {
                return Err(AuthError::InvalidToken);
            }
        } else {
            return Err(AuthError::MissingToken);
        };

        // Constant-time token comparison to prevent timing attacks
        let expected_bytes = expected_token.as_bytes();
        let provided_bytes = provided_token.as_bytes();

        if expected_bytes.len() != provided_bytes.len() {
            return Err(AuthError::InvalidToken);
        }

        if expected_bytes.ct_eq(provided_bytes).unwrap_u8() == 1 {
            Ok(AuthGuard)
        } else {
            Err(AuthError::InvalidToken)
        }
    }
}
