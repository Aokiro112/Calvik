use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use calvik_core::error::CalvikError;
use serde_json::json;

#[derive(Debug)]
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
            CalvikError::Crypto(m) => {
                tracing::error!(error_code = "crypto_error", detail = %m, "cryptographic failure");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "crypto_error",
                    "cryptographic operation failed".into(),
                )
            }
            CalvikError::Provider(m) => (StatusCode::BAD_GATEWAY, "provider_error", m),
            CalvikError::Internal(m) => {
                tracing::error!(error_code = "internal_error", detail = %m, "internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    "internal server error".into(),
                )
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn internal_and_sqlx_errors_are_sanitized_in_http_response() {
        let cases = vec![
            (
                ApiError::from(sqlx::Error::ColumnNotFound("secret_internal_col".into())),
                "internal_error",
                "internal server error",
                "secret_internal_col",
            ),
            (
                ApiError(CalvikError::Internal("postgres://user:pw@db/calvik failed".into())),
                "internal_error",
                "internal server error",
                "postgres://",
            ),
            (
                ApiError(CalvikError::Crypto("KEK v1 mismatch on tenant xyz".into())),
                "crypto_error",
                "cryptographic operation failed",
                "KEK v1",
            ),
        ];

        for (err, expected_code, expected_msg, forbidden_substr) in cases {
            let resp = err.into_response();
            assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
            let body = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
            let text = String::from_utf8(body.to_vec()).unwrap();
            let json: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(json["error"]["code"], expected_code);
            assert_eq!(json["error"]["message"], expected_msg);
            assert!(!text.contains(forbidden_substr), "leaked detail in response: {text}");
        }
    }

    #[tokio::test]
    async fn client_validation_errors_preserve_useful_messages() {
        let resp = ApiError(CalvikError::Validation("invalid E.164 phone number".into())).into_response();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "validation_error");
        assert_eq!(json["error"]["message"], "invalid E.164 phone number");
    }
}
