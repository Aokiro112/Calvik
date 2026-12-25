use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};
use axum::http::{HeaderMap, StatusCode};
use calvik_core::crypto::sha256_hex;
use calvik_core::error::CalvikError;
use chrono::Utc;
use redis::AsyncCommands;
use serde_json::Value;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

/// Per-tenant Redis minute-window rate limiter (`ck:t:<tenant>:rl:<minute>`).
/// If Redis is momentarily disconnected, attempts reconnect once; if still unreachable, logs warning cleanly.
pub async fn enforce_rate_limit(
    state: &AppState,
    tenant_id: Uuid,
    limit_rpm: i32,
) -> ApiResult<()> {
    let mut guard = state.redis.write().await;
    if guard.is_none() {
        *guard = AppState::try_connect_redis(&state.redis_url).await;
    }
    let Some(conn) = guard.as_mut() else {
        tracing::warn!(%tenant_id, "redis unavailable during rate-limit check; allowing request with degraded limiter");
        return Ok(());
    };

    let bucket = Utc::now().timestamp() / 60;
    let key = format!("ck:t:{tenant_id}:rl:{bucket}");
    let count_res: redis::RedisResult<i64> = conn.incr(&key, 1).await;
    match count_res {
        Ok(count) => {
            if count == 1 {
                let _: redis::RedisResult<()> = conn.expire(&key, 65).await;
            }
            if count > limit_rpm.max(1) as i64 {
                return Err(ApiError(CalvikError::RateLimited {
                    retry_after_secs: 60 - (Utc::now().timestamp() % 60).max(1) as u64,
                }));
            }
        }
        Err(e) => {
            tracing::warn!(%tenant_id, "redis rate limit error ({e}); marking connection stale");
            *guard = None;
        }
    }
    Ok(())
}

pub enum IdempotencyDecision {
    Execute,
    Replay(StatusCode, Value),
}

pub async fn claim_idempotency_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    scope: &str,
    headers: &HeaderMap,
    canonical_body: &Value,
) -> ApiResult<(Option<String>, String, IdempotencyDecision)> {
    let key_opt = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let Some(client_key) = key_opt else {
        return Ok((None, String::new(), IdempotencyDecision::Execute));
    };

    let body_bytes = serde_json::to_vec(canonical_body).unwrap_or_default();
    let request_hash = sha256_hex(&body_bytes);

    let inserted = sqlx::query(
        r#"
        INSERT INTO idempotency_keys (tenant_id, scope, client_key, request_hash, state)
        VALUES ($1, $2, $3, $4, 'in_progress')
        ON CONFLICT (tenant_id, scope, client_key) DO NOTHING
        RETURNING client_key
        "#,
    )
    .bind(tenant_id)
    .bind(scope)
    .bind(&client_key)
    .bind(&request_hash)
    .fetch_optional(&mut **tx)
    .await?;

    if inserted.is_some() {
        return Ok((Some(client_key), request_hash, IdempotencyDecision::Execute));
    }

    let existing = sqlx::query(
        r#"
        SELECT request_hash, state, http_status, response_json
        FROM idempotency_keys
        WHERE tenant_id = $1 AND scope = $2 AND client_key = $3
        "#,
    )
    .bind(tenant_id)
    .bind(scope)
    .bind(&client_key)
    .fetch_one(&mut **tx)
    .await?;

    let saved_hash: String = existing.get("request_hash");
    if saved_hash != request_hash {
        return Err(ApiError(CalvikError::Conflict(
            "Idempotency-Key reused with a different request payload".into(),
        )));
    }
    let state_str: String = existing.get("state");
    if state_str == "in_progress" {
        return Err(ApiError(CalvikError::Conflict(
            "A request with this Idempotency-Key is currently in progress".into(),
        )));
    }
    let status_code = StatusCode::from_u16(existing.get::<Option<i32>, _>("http_status").unwrap_or(200) as u16)
        .unwrap_or(StatusCode::OK);
    let resp = existing
        .get::<Option<Value>, _>("response_json")
        .unwrap_or_else(|| serde_json::json!({}));

    Ok((
        Some(client_key),
        request_hash,
        IdempotencyDecision::Replay(status_code, resp),
    ))
}

pub async fn complete_idempotency_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    scope: &str,
    client_key: Option<&str>,
    status: StatusCode,
    response_json: &Value,
) -> ApiResult<()> {
    let Some(key) = client_key else {
        return Ok(());
    };
    sqlx::query(
        r#"
        UPDATE idempotency_keys
        SET state = 'completed', http_status = $4, response_json = $5
        WHERE tenant_id = $1 AND scope = $2 AND client_key = $3
        "#,
    )
    .bind(tenant_id)
    .bind(scope)
    .bind(key)
    .bind(status.as_u16() as i32)
    .bind(response_json)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn record_audit_log_tx(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Option<Uuid>,
    actor_type: &str,
    actor_id: &str,
    action: &str,
    target_type: &str,
    target_id: &str,
    diff_json: Value,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO audit_logs (id, tenant_id, actor_type, actor_id, action, target_type, target_id, diff_json)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
    )
    .bind(calvik_core::id::new_uuid_v7())
    .bind(tenant_id)
    .bind(actor_type)
    .bind(actor_id)
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(diff_json)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
