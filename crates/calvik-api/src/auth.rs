use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};
use axum::http::HeaderMap;
use calvik_core::crypto::{sha256_hex, verify_jwt, SessionClaims};
use calvik_core::error::CalvikError;
use chrono::Utc;
use sqlx::Row;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct TenantContext {
    pub tenant_id: Uuid,
    pub org_id: Uuid,
    pub actor_type: String,
    pub actor_id: String,
    pub mode: String,
    pub scopes: Vec<String>,
    pub rate_limit_rpm: i32,
}

impl TenantContext {
    pub fn require_scope(&self, scope: &str) -> ApiResult<()> {
        tracing::trace!(tenant_id = %self.tenant_id, org_id = %self.org_id, required_scope = scope, "authorizing tenant scope");
        if self.actor_type == "console_user" {
            return Ok(());
        }
        if self.scopes.iter().any(|s| s == "*" || s == scope) {
            Ok(())
        } else {
            Err(ApiError(CalvikError::Forbidden(format!(
                "API key missing required scope '{scope}'"
            ))))
        }
    }
}

pub fn extract_bearer_or_key(headers: &HeaderMap) -> Option<String> {
    if let Some(k) = headers.get("x-calvik-key").and_then(|v| v.to_str().ok()) {
        if !k.trim().is_empty() {
            return Some(k.trim().to_string());
        }
    }
    if let Some(auth) = headers.get(axum::http::header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            return Some(tok.trim().to_string());
        }
    }
    if let Some(cookie) = headers.get(axum::http::header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie.split(';').map(str::trim) {
            if let Some(val) = part.strip_prefix("calvik_session=") {
                return Some(val.to_string());
            }
        }
    }
    None
}

pub async fn authenticate_user(
    state: &AppState,
    headers: &HeaderMap,
) -> ApiResult<SessionClaims> {
    let token = extract_bearer_or_key(headers)
        .ok_or_else(|| ApiError(CalvikError::Unauthorized("missing authentication token".into())))?;
    if token.starts_with("ck_") {
        return Err(ApiError(CalvikError::Forbidden(
            "API keys cannot access user session endpoints".into(),
        )));
    }
    verify_jwt(&token, &state.jwt_secret, Utc::now().timestamp()).map_err(ApiError)
}

pub async fn authenticate_tenant(
    state: &AppState,
    headers: &HeaderMap,
    required_scope: &str,
) -> ApiResult<TenantContext> {
    let token = extract_bearer_or_key(headers)
        .ok_or_else(|| ApiError(CalvikError::Unauthorized("missing API key or session".into())))?;

    let ctx = if token.starts_with("ck_") {
        let key_hash = sha256_hex(token.as_bytes());
        let row = sqlx::query(
            r#"
            SELECT k.id AS key_id, k.tenant_id, k.scopes, k.revoked_at, k.expires_at,
                   t.org_id, t.mode, t.rate_limit_rpm, t.status
            FROM api_keys k
            JOIN tenants t ON t.id = k.tenant_id
            WHERE k.key_hash = $1
            "#,
        )
        .bind(&key_hash)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError(CalvikError::Unauthorized("invalid API key".into())))?;

        let revoked: Option<chrono::DateTime<chrono::Utc>> = row.get("revoked_at");
        if revoked.is_some() {
            return Err(ApiError(CalvikError::Unauthorized(
                "API key has been revoked".into(),
            )));
        }
        let expires: Option<chrono::DateTime<chrono::Utc>> = row.get("expires_at");
        if let Some(exp) = expires {
            if exp < Utc::now() {
                return Err(ApiError(CalvikError::Unauthorized(
                    "API key has expired".into(),
                )));
            }
        }
        let status: String = row.get("status");
        if status != "active" {
            return Err(ApiError(CalvikError::Forbidden("tenant is suspended".into())));
        }

        let key_id: Uuid = row.get("key_id");
        let tenant_id: Uuid = row.get("tenant_id");
        let _ = sqlx::query("UPDATE api_keys SET last_used_at = now() WHERE id = $1")
            .bind(key_id)
            .execute(&state.pool)
            .await;

        TenantContext {
            tenant_id,
            org_id: row.get("org_id"),
            actor_type: "api_key".into(),
            actor_id: key_id.to_string(),
            mode: row.get("mode"),
            scopes: row.get("scopes"),
            rate_limit_rpm: row.get("rate_limit_rpm"),
        }
    } else {
        let claims = verify_jwt(&token, &state.jwt_secret, Utc::now().timestamp())
            .map_err(ApiError)?;
        let user_id = Uuid::parse_str(&claims.sub)
            .map_err(|_| ApiError(CalvikError::Unauthorized("invalid user id in token".into())))?;

        let tenant_hdr = headers
            .get("x-tenant-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string());

        let row = if let Some(tid_str) = tenant_hdr {
            let tid = Uuid::parse_str(&tid_str)
                .map_err(|_| ApiError(CalvikError::Validation("invalid X-Tenant-Id UUID".into())))?;
            sqlx::query(
                r#"
                SELECT t.id AS tenant_id, t.org_id, t.mode, t.rate_limit_rpm, t.status
                FROM tenants t
                JOIN org_members m ON m.org_id = t.org_id
                WHERE t.id = $1 AND m.user_id = $2
                "#,
            )
            .bind(tid)
            .bind(user_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| {
                ApiError(CalvikError::Forbidden(
                    "tenant not found or access denied for current user".into(),
                ))
            })?
        } else {
            sqlx::query(
                r#"
                SELECT t.id AS tenant_id, t.org_id, t.mode, t.rate_limit_rpm, t.status
                FROM tenants t
                JOIN org_members m ON m.org_id = t.org_id
                WHERE m.user_id = $1
                ORDER BY t.created_at ASC
                LIMIT 1
                "#,
            )
            .bind(user_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| {
                ApiError(CalvikError::NotFound(
                    "no project/tenant exists yet for this user; create a project first".into(),
                ))
            })?
        };

        let status: String = row.get("status");
        if status != "active" {
            return Err(ApiError(CalvikError::Forbidden("tenant is suspended".into())));
        }

        TenantContext {
            tenant_id: row.get("tenant_id"),
            org_id: row.get("org_id"),
            actor_type: "console_user".into(),
            actor_id: claims.sub,
            mode: row.get("mode"),
            scopes: vec!["*".into()],
            rate_limit_rpm: row.get("rate_limit_rpm"),
        }
    };

    ctx.require_scope(required_scope)?;
    crate::middleware::enforce_rate_limit(state, ctx.tenant_id, ctx.rate_limit_rpm).await?;
    Ok(ctx)
}
