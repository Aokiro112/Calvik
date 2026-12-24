use thiserror::Error;

#[derive(Debug, Error)]
pub enum CalvikError {
    #[error("authentication failed: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("rate limit exceeded (retry after {retry_after_secs}s)")]
    RateLimited { retry_after_secs: u64 },
    #[error("insufficient balance or spend cap reached: {0}")]
    InsufficientBalance(String),
    #[error("ssrf protection blocked URL host: {0}")]
    SsrfBlocked(String),
    #[error("cryptography error: {0}")]
    Crypto(String),
    #[error("invalid state transition from {from} to {to}")]
    InvalidTransition { from: String, to: String },
    #[error("external provider error: {0}")]
    Provider(String),
    #[error("internal error: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, CalvikError>;
