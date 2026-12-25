use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use calvik_core::error::CalvikError;
use serde_json::json;

pub struct ApiError(pub CalvikError);

impl From<CalvikError> for ApiError {
    fn from(e: CalvikError) -> Self {
        Self(e)
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        Self(CalvikError::Internal(format!("database error: {e}")))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut retry_after: Option<u64> = None;
        let (status, code, msg) = match self.0 {
            CalvikError::Unauthorized(m) => (StatusCode::UNAUTHORIZED, "unauthorized", m),
            CalvikError::Forbidden(m) => (StatusCode::FORBIDDEN, "forbidden", m),
            CalvikError::NotFound(m) => (StatusCode::NOT_FOUND, "not_found", m),
            CalvikError::Conflict(m) => (StatusCode::CONFLICT, "conflict", m),
            CalvikError::Validation(m) => (StatusCode::BAD_REQUEST, "validation_error", m),
            CalvikError::RateLimited { retry_after_secs } => {
                retry_after = Some(retry_after_secs);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limit_exceeded",
                    format!("rate limit exceeded; retry after {retry_after_secs}s"),
                )
            }
            CalvikError::InsufficientBalance(m) => {
                (StatusCode::PAYMENT_REQUIRED, "insufficient_balance", m)
            }
            CalvikError::SsrfBlocked(m) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "ssrf_blocked",
                format!("webhook URL blocked by SSRF policy: {m}"),
            ),
            CalvikError::InvalidTransition { from, to } => (
                StatusCode::CONFLICT,
                "invalid_state_transition",
                format!("cannot transition state from {from} to {to}"),
            ),
            CalvikError::Crypto(m) => (StatusCode::INTERNAL_SERVER_ERROR, "crypto_error", m),
            CalvikError::Provider(m) => (StatusCode::BAD_GATEWAY, "provider_error", m),
            CalvikError::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", m),
        };
        let mut resp = (
            status,
            Json(json!({
                "error": {
                    "code": code,
                    "message": msg,
                    "retry_after_secs": retry_after
                }
            })),
        )
            .into_response();
        if let Some(ra) = retry_after {
            if let Ok(val) = axum::http::HeaderValue::from_str(&ra.to_string()) {
                resp.headers_mut().insert(axum::http::header::RETRY_AFTER, val);
            }
        }
        resp
    }
}

pub type ApiResult<T> = std::result::Result<T, ApiError>;
