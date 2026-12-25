use crate::{
    auth::authenticate_tenant,
    error::{ApiError, ApiResult},
    middleware::record_audit_log_tx,
    state::AppState,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use calvik_core::crypto::{encrypt_aes256_gcm, generate_api_key, secret_aad};
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CreateKeyReq {
    pub name: String,
    pub scopes: Option<Vec<String>>,
    pub expires_in_days: Option<i64>,
}

#[derive(Deserialize)]
pub struct CreateProviderReq {
    pub provider: String,
    pub channel: String,
    pub display_name: String,
    pub credentials: Value,
}

pub async fn list_keys(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT id, name, key_prefix, scopes, expires_at, last_used_at, revoked_at, created_at FROM api_keys WHERE tenant_id = $1 ORDER BY created_at DESC",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "keys": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "name": r.get::<String, _>("name"),
            "key_prefix": r.get::<String, _>("key_prefix"),
            "scopes": r.get::<Vec<String>, _>("scopes"),
            "expires_at": r.get::<Option<chrono::DateTime<Utc>>, _>("expires_at"),
            "last_used_at": r.get::<Option<chrono::DateTime<Utc>>, _>("last_used_at"),
            "revoked_at": r.get::<Option<chrono::DateTime<Utc>>, _>("revoked_at"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateKeyReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    if req.name.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("key name is required".into())));
    }

    let (raw_secret, prefix, hash) = generate_api_key(&ctx.mode);
    let key_id = new_uuid_v7();
    let scopes = req.scopes.unwrap_or_else(|| {
        vec![
            "messages:write".into(),
            "calls:write".into(),
            "verify:write".into(),
            "webhooks:write".into(),
            "ledger:read".into(),
        ]
    });
    let expires_at = req
        .expires_in_days
        .map(|d| Utc::now() + chrono::Duration::days(d.max(1)));

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        "INSERT INTO api_keys (id, tenant_id, name, key_prefix, key_hash, scopes, expires_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(key_id)
    .bind(ctx.tenant_id)
    .bind(req.name.trim())
    .bind(&prefix)
    .bind(&hash)
    .bind(&scopes)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;

    record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "api_key.create",
        "api_key",
        &key_id.to_string(),
        json!({ "name": req.name.trim(), "prefix": prefix }),
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": key_id,
            "name": req.name.trim(),
            "key_prefix": prefix,
            "secret_key": raw_secret,
            "scopes": scopes,
            "expires_at": expires_at
        })),
    ))
}

pub async fn revoke_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(key_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE api_keys SET revoked_at = now() WHERE id = $1 AND tenant_id = $2 AND revoked_at IS NULL RETURNING id",
    )
    .bind(key_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;

    if updated.is_none() {
        return Err(ApiError(CalvikError::NotFound("API key not found or already revoked".into())));
    }

    record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "api_key.revoke",
        "api_key",
        &key_id.to_string(),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "id": key_id })))
}

pub async fn list_provider_capabilities(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let _ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    Ok(Json(json!({
        "providers": state.adapters.capabilities(),
        "mock_enabled": state.mock_allowed()
    })))
}

pub async fn list_providers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT id, provider, channel, display_name, dek_version, is_active, created_at, updated_at FROM provider_credentials WHERE tenant_id = $1 ORDER BY created_at DESC",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "providers": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "provider": r.get::<String, _>("provider"),
            "channel": r.get::<String, _>("channel"),
            "display_name": r.get::<String, _>("display_name"),
            "dek_version": r.get::<i32, _>("dek_version"),
            "is_active": r.get::<bool, _>("is_active"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at"),
            "updated_at": r.get::<chrono::DateTime<Utc>, _>("updated_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn upsert_provider(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateProviderReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let provider_clean = req.provider.trim();
    if provider_clean.is_empty() || req.channel.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("provider and channel required".into())));
    }
    if (provider_clean.eq_ignore_ascii_case("mock") || provider_clean.eq_ignore_ascii_case("sandbox"))
        && !state.mock_allowed()
    {
        return Err(ApiError(CalvikError::Forbidden(
            "mock/sandbox providers are disabled when CALVIK_ENV=production or CALVIK_ENABLE_MOCK_PROVIDERS=false".into(),
        )));
    }
    let cred_id = new_uuid_v7();
    let plain_bytes = serde_json::to_vec(&req.credentials)
        .map_err(|e| ApiError(CalvikError::Validation(e.to_string())))?;

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let keyring = state.keyring.read().await;
    let (dek_ver, dek) = calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &keyring, ctx.tenant_id).await?;
    drop(keyring);

    let aad = secret_aad(&ctx.tenant_id.to_string(), "provider_credentials", &cred_id.to_string(), dek_ver);
    let (ct, nonce) = encrypt_aes256_gcm(&dek, &plain_bytes, aad.as_bytes())?;

    sqlx::query(
        r#"
        INSERT INTO provider_credentials (id, tenant_id, provider, channel, display_name, dek_version, encrypted_blob, nonce, is_active)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true)
        "#,
    )
    .bind(cred_id)
    .bind(ctx.tenant_id)
    .bind(req.provider.trim())
    .bind(req.channel.trim())
    .bind(req.display_name.trim())
    .bind(dek_ver)
    .bind(&ct)
    .bind(&nonce)
    .execute(&mut *tx)
    .await?;

    record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "provider.create",
        "provider_credentials",
        &cred_id.to_string(),
        json!({ "provider": req.provider, "channel": req.channel, "dek_version": dek_ver }),
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": cred_id,
            "provider": req.provider.trim(),
            "channel": req.channel.trim(),
            "display_name": req.display_name.trim(),
            "dek_version": dek_ver,
            "is_active": true
        })),
    ))
}

pub async fn delete_provider(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cred_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let del = sqlx::query(
        "DELETE FROM provider_credentials WHERE id = $1 AND tenant_id = $2 RETURNING id",
    )
    .bind(cred_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    if del.is_none() {
        return Err(ApiError(CalvikError::NotFound("provider credential not found".into())));
    }
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn rotate_tenant_dek(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let keyring = state.keyring.read().await;
    let (new_ver, count) = calvik_db::vault::rotate_tenant_dek(&state.pool, &keyring, ctx.tenant_id).await?;
    drop(keyring);

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "encryption.dek_rotate",
        "tenant",
        &ctx.tenant_id.to_string(),
        json!({ "new_dek_version": new_ver, "reencrypted_secrets": count }),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "ok": true,
        "new_dek_version": new_ver,
        "reencrypted_secrets": count
    })))
}

pub async fn rotate_keks(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let keyring = state.keyring.read().await;
    let rotated = calvik_db::vault::rotate_tenant_kek(&state.pool, &keyring, ctx.tenant_id).await?;
    let active_kek = keyring.active_kek_id.clone();
    drop(keyring);

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "encryption.kek_rewrap",
        "keyring",
        &active_kek,
        json!({ "rewrapped_deks": rotated }),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "ok": true,
        "active_kek_id": active_kek,
        "rewrapped_deks": rotated
    })))
}
