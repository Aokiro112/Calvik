use crate::{
    auth::authenticate_tenant,
    error::{ApiError, ApiResult},
    middleware::record_audit_log_tx,
    state::AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use calvik_core::crypto::{
    decrypt_aes256_gcm, encrypt_aes256_gcm, generate_random_32, secret_aad, verify_webhook_signature,
};
use calvik_core::domain::MessageStatus;
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use calvik_core::security::validate_webhook_url;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CreateWebhookReq {
    pub url: String,
    pub description: Option<String>,
    pub events: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct DeliveriesQuery {
    pub dlq: Option<bool>,
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct InboundCarrierCallback {
    pub event_id: String,
    pub message_id: Option<Uuid>,
    pub status: String,
    pub error_message: Option<String>,
}

pub async fn list_endpoints(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, url, description, events, dek_version, circuit_state, consecutive_failures,
               is_active, prev_secret_expires_at, created_at
        FROM webhook_endpoints WHERE tenant_id = $1 ORDER BY created_at DESC
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "endpoints": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "url": r.get::<String, _>("url"),
            "description": r.get::<String, _>("description"),
            "events": r.get::<Vec<String>, _>("events"),
            "dek_version": r.get::<i32, _>("dek_version"),
            "circuit_state": r.get::<String, _>("circuit_state"),
            "consecutive_failures": r.get::<i32, _>("consecutive_failures"),
            "is_active": r.get::<bool, _>("is_active"),
            "dual_signing_until": r.get::<Option<chrono::DateTime<Utc>>, _>("prev_secret_expires_at"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_endpoint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateWebhookReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "webhooks:write").await?;
    let parsed_url = validate_webhook_url(&req.url, state.allow_private_webhooks)?;
    let endpoint_id = new_uuid_v7();
    let raw_secret = format!("whsec_{}", hex::encode(generate_random_32()));
    let events = req.events.unwrap_or_else(|| vec!["*".into()]);

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let keyring = state.keyring.read().await;
    let (dek_ver, dek) =
        calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &keyring, ctx.tenant_id).await?;
    drop(keyring);

    let aad = secret_aad(&ctx.tenant_id.to_string(), "webhook_endpoints", &endpoint_id.to_string(), dek_ver);
    let (ct, nonce) = encrypt_aes256_gcm(&dek, raw_secret.as_bytes(), aad.as_bytes())?;

    sqlx::query(
        r#"
        INSERT INTO webhook_endpoints (id, tenant_id, url, description, events, dek_version, secret_enc, secret_nonce)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
    )
    .bind(endpoint_id)
    .bind(ctx.tenant_id)
    .bind(parsed_url.as_str())
    .bind(req.description.unwrap_or_default())
    .bind(&events)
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
        "webhook.endpoint_create",
        "webhook_endpoint",
        &endpoint_id.to_string(),
        json!({ "url": parsed_url.as_str() }),
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": endpoint_id,
            "url": parsed_url.as_str(),
            "events": events,
            "signing_secret": raw_secret,
            "is_active": true
        })),
    ))
}

pub async fn delete_endpoint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ep_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "webhooks:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query("DELETE FROM webhook_endpoints WHERE id = $1 AND tenant_id = $2")
        .bind(ep_id)
        .bind(ctx.tenant_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn rotate_webhook_secret(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ep_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "webhooks:write").await?;
    let new_secret = format!("whsec_{}", hex::encode(generate_random_32()));
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let row = sqlx::query(
        "SELECT dek_version, secret_enc, secret_nonce FROM webhook_endpoints WHERE id = $1 AND tenant_id = $2",
    )
    .bind(ep_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("webhook endpoint not found".into())))?;

    let old_ver: i32 = row.get("dek_version");
    let old_ct: Vec<u8> = row.get("secret_enc");
    let old_nonce: Vec<u8> = row.get("secret_nonce");
    let keyring = state.keyring.read().await;
    let old_dek = calvik_db::vault::unwrap_tenant_dek_version(&mut tx, &keyring, ctx.tenant_id, old_ver).await?;
    let (active_ver, active_dek) =
        calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &keyring, ctx.tenant_id).await?;
    drop(keyring);

    let old_plain = decrypt_aes256_gcm(
        &old_dek,
        &old_ct,
        &old_nonce,
        secret_aad(&ctx.tenant_id.to_string(), "webhook_endpoints", &ep_id.to_string(), old_ver).as_bytes(),
    )?;
    let new_aad = secret_aad(&ctx.tenant_id.to_string(), "webhook_endpoints", &ep_id.to_string(), active_ver);
    let (new_ct, new_nonce) = encrypt_aes256_gcm(&active_dek, new_secret.as_bytes(), new_aad.as_bytes())?;
    let (prev_ct, prev_nonce) = encrypt_aes256_gcm(&active_dek, &old_plain, new_aad.as_bytes())?;

    let grace_until = Utc::now() + chrono::Duration::hours(24);
    sqlx::query(
        r#"
        UPDATE webhook_endpoints
        SET dek_version = $3, secret_enc = $4, secret_nonce = $5,
            prev_secret_enc = $6, prev_secret_nonce = $7, prev_secret_expires_at = $8
        WHERE id = $1 AND tenant_id = $2
        "#,
    )
    .bind(ep_id)
    .bind(ctx.tenant_id)
    .bind(active_ver)
    .bind(&new_ct)
    .bind(&new_nonce)
    .bind(&prev_ct)
    .bind(&prev_nonce)
    .bind(grace_until)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Json(json!({
        "ok": true,
        "new_signing_secret": new_secret,
        "dual_signing_until": grace_until
    })))
}

pub async fn trigger_test_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ep_id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "webhooks:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM webhook_endpoints WHERE id = $1 AND tenant_id = $2",
    )
    .bind(ep_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    if exists.is_none() {
        return Err(ApiError(CalvikError::NotFound("webhook endpoint not found".into())));
    }
    let delivery_id = new_uuid_v7();
    let event_id = new_uuid_v7();
    let payload = json!({
        "event": "webhook.test",
        "event_id": event_id,
        "tenant_id": ctx.tenant_id,
        "timestamp": Utc::now().to_rfc3339()
    });
    sqlx::query(
        "INSERT INTO webhook_deliveries (id, event_id, endpoint_id, tenant_id, event_type, payload_json, status) VALUES ($1, $2, $3, $4, 'webhook.test', $5, 'pending')",
    )
    .bind(delivery_id)
    .bind(event_id)
    .bind(ep_id)
    .bind(ctx.tenant_id)
    .bind(&payload)
    .execute(&mut *tx)
    .await?;

    calvik_db::outbox::insert_outbox_event(
        &mut tx,
        ctx.tenant_id,
        &format!("calvik.webhook.deliver.{}", ctx.tenant_id),
        json!({ "delivery_id": delivery_id, "tenant_id": ctx.tenant_id }),
        None,
    )
    .await?;
    tx.commit().await?;

    Ok((StatusCode::ACCEPTED, Json(json!({ "delivery_id": delivery_id, "event_id": event_id }))))
}

pub async fn list_deliveries(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DeliveriesQuery>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT d.id, d.event_id, d.endpoint_id, e.url, d.event_type, d.payload_json, d.status,
               d.attempt, d.max_attempts, d.http_status, d.response_excerpt, d.last_error,
               d.next_retry_at, d.in_dlq, d.delivered_at, d.created_at
        FROM webhook_deliveries d
        JOIN webhook_endpoints e ON e.id = d.endpoint_id
        WHERE d.tenant_id = $1
          AND ($2::boolean IS NULL OR d.in_dlq = $2)
          AND ($3::text IS NULL OR d.status = $3)
        ORDER BY d.created_at DESC
        LIMIT 100
        "#,
    )
    .bind(ctx.tenant_id)
    .bind(query.dlq)
    .bind(query.status)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "deliveries": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "event_id": r.get::<Uuid, _>("event_id"),
            "endpoint_id": r.get::<Uuid, _>("endpoint_id"),
            "url": r.get::<String, _>("url"),
            "event_type": r.get::<String, _>("event_type"),
            "payload": r.get::<Value, _>("payload_json"),
            "status": r.get::<String, _>("status"),
            "attempt": r.get::<i32, _>("attempt"),
            "max_attempts": r.get::<i32, _>("max_attempts"),
            "http_status": r.get::<Option<i32>, _>("http_status"),
            "response_excerpt": r.get::<Option<String>, _>("response_excerpt"),
            "last_error": r.get::<Option<String>, _>("last_error"),
            "next_retry_at": r.get::<Option<chrono::DateTime<Utc>>, _>("next_retry_at"),
            "in_dlq": r.get::<bool, _>("in_dlq"),
            "delivered_at": r.get::<Option<chrono::DateTime<Utc>>, _>("delivered_at"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn replay_delivery(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(delivery_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "webhooks:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let row = sqlx::query(
        r#"
        UPDATE webhook_deliveries
        SET status = 'pending',
            in_dlq = false,
            locked_until = NULL,
            next_retry_at = now(),
            attempt = 0,
            last_error = NULL
        WHERE id = $1 AND tenant_id = $2
        RETURNING endpoint_id
        "#,
    )
    .bind(delivery_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("delivery not found".into())))?;

    let ep_id: Uuid = row.get("endpoint_id");
    sqlx::query(
        "UPDATE webhook_endpoints SET circuit_state = 'closed', consecutive_failures = 0, circuit_opened_until = NULL, is_active = true WHERE id = $1",
    )
    .bind(ep_id)
    .execute(&mut *tx)
    .await?;

    calvik_db::outbox::insert_outbox_event(
        &mut tx,
        ctx.tenant_id,
        &format!("calvik.webhook.deliver.{}", ctx.tenant_id),
        json!({ "delivery_id": delivery_id, "tenant_id": ctx.tenant_id }),
        None,
    )
    .await?;

    record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "dlq.replay",
        "webhook_delivery",
        &delivery_id.to_string(),
        json!({}),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({ "ok": true, "requeued": delivery_id })))
}

pub async fn replay_all_dlq(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "webhooks:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        r#"
        UPDATE webhook_deliveries
        SET status = 'pending', in_dlq = false, locked_until = NULL, next_retry_at = now(), attempt = 0
        WHERE tenant_id = $1 AND in_dlq = true
        RETURNING id
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;

    for id in &ids {
        calvik_db::outbox::insert_outbox_event(
            &mut tx,
            ctx.tenant_id,
            &format!("calvik.webhook.deliver.{}", ctx.tenant_id),
            json!({ "delivery_id": id, "tenant_id": ctx.tenant_id }),
            None,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "requeued_count": ids.len() })))
}

/// Inbound signed carrier webhook receiver with deduplication & monotonic FSM reconciliation
pub async fn inbound_carrier_webhook(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    let sig_hdr = headers
        .get("x-calvik-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let carrier_secret = std::env::var("CALVIK_CARRIER_WEBHOOK_SECRET")
        .unwrap_or_else(|_| "calvik_dev_carrier_secret".into());

    if !sig_hdr.is_empty()
        && !verify_webhook_signature(sig_hdr, &raw_body, &carrier_secret, Utc::now().timestamp(), 300)
    {
        return Err(ApiError(CalvikError::Unauthorized(
            "invalid inbound carrier webhook signature".into(),
        )));
    }

    let payload: InboundCarrierCallback = serde_json::from_slice(&raw_body)
        .map_err(|e| ApiError(CalvikError::Validation(format!("invalid JSON body: {e}"))))?;

    let mut tx = calvik_db::begin_system_tx(&state.pool).await?;
    let is_fresh =
        calvik_db::webhooks::record_inbound_dedup(&mut tx, &provider, &payload.event_id, None)
            .await?;

    if !is_fresh {
        tx.commit().await?;
        return Ok(Json(json!({ "ok": true, "deduplicated": true })));
    }

    let mut updated_state = false;
    if let Some(msg_id) = payload.message_id {
        if let Some(row) = sqlx::query("SELECT tenant_id, status FROM messages WHERE id = $1 FOR UPDATE")
            .bind(msg_id)
            .fetch_optional(&mut *tx)
            .await?
        {
            let cur = MessageStatus::parse(&row.get::<String, _>("status")).unwrap_or(MessageStatus::Queued);
            if let Some(next) = MessageStatus::parse(&payload.status) {
                if cur.can_transition_to(next) && !cur.is_terminal() {
                    sqlx::query(
                        "UPDATE messages SET status = $2, error_message = COALESCE($3, error_message), updated_at = now() WHERE id = $1",
                    )
                    .bind(msg_id)
                    .bind(next.as_str())
                    .bind(&payload.error_message)
                    .execute(&mut *tx)
                    .await?;
                    updated_state = true;
                }
            }
        }
    }

    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "deduplicated": false, "state_updated": updated_state })))
}
