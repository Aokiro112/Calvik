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
    pub tenant_id: Option<Uuid>,
    pub message_id: Option<Uuid>,
    pub call_id: Option<Uuid>,
    pub status: String,
    pub error_message: Option<String>,
    #[serde(default)]
    pub provider_sid: Option<String>,
    #[serde(default)]
    pub from_addr: Option<String>,
    #[serde(default)]
    pub to_addr: Option<String>,
    #[serde(default)]
    pub inbound_body: Option<String>,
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

#[derive(Deserialize)]
pub struct MetaVerifyQuery {
    #[serde(rename = "hub.mode")]
    pub hub_mode: Option<String>,
    #[serde(rename = "hub.verify_token")]
    pub hub_verify_token: Option<String>,
    #[serde(rename = "hub.challenge")]
    pub hub_challenge: Option<String>,
}

/// Official Meta WhatsApp Cloud API webhook verification (`GET /webhooks/inbound/meta_whatsapp`).
pub async fn verify_meta_webhook_challenge(
    Query(q): Query<MetaVerifyQuery>,
) -> ApiResult<(StatusCode, String)> {
    let expected = std::env::var("CALVIK_META_VERIFY_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ApiError(CalvikError::Unauthorized(
                "CALVIK_META_VERIFY_TOKEN is not configured".into(),
            ))
        })?;
    if q.hub_mode.as_deref() == Some("subscribe")
        && q.hub_verify_token.as_deref() == Some(expected.as_str())
    {
        return Ok((StatusCode::OK, q.hub_challenge.unwrap_or_default()));
    }
    Err(ApiError(CalvikError::Forbidden(
        "invalid Meta webhook verify_token or hub.mode".into(),
    )))
}

pub async fn inbound_meta_whatsapp_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    process_inbound_carrier_webhook(state, "meta_whatsapp".into(), headers, raw_body).await
}

/// Inbound signed carrier webhook receiver with mandatory native signature verification,
/// cross-tenant isolation, deduplication & monotonic FSM reconciliation.
pub async fn inbound_carrier_webhook(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    process_inbound_carrier_webhook(state, provider, headers, raw_body).await
}

fn parse_form_params(raw: &[u8]) -> Vec<(String, String)> {
    url::form_urlencoded::parse(raw)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn parse_native_carrier_payload(
    prov: &str,
    headers: &HeaderMap,
    raw_body: &[u8],
) -> ApiResult<InboundCarrierCallback> {
    let ct = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if prov == "twilio" && (ct.contains("application/x-www-form-urlencoded") || !raw_body.starts_with(b"{")) {
        let params = parse_form_params(raw_body);
        let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.clone());
        let sid = get("MessageSid").or_else(|| get("SmsSid")).or_else(|| get("CallSid")).unwrap_or_default();
        let status_raw = get("MessageStatus")
            .or_else(|| get("SmsStatus"))
            .or_else(|| get("CallStatus"))
            .unwrap_or_else(|| "received".into());
        let norm_status = match status_raw.as_str() {
            "in-progress" => "in_progress".into(),
            "no-answer" => "no_answer".into(),
            other => other.to_string(),
        };
        let event_id = format!("twilio:{sid}:{norm_status}");
        return Ok(InboundCarrierCallback {
            event_id,
            tenant_id: None,
            message_id: None,
            call_id: None,
            status: norm_status,
            error_message: get("ErrorMessage").or_else(|| get("ErrorCode")),
            provider_sid: if sid.is_empty() { None } else { Some(sid) },
            from_addr: get("From"),
            to_addr: get("To"),
            inbound_body: get("Body"),
        });
    }

    let val: Value = serde_json::from_slice(raw_body)
        .map_err(|e| ApiError(CalvikError::Validation(format!("invalid JSON body: {e}"))))?;

    // Normalized Calvik / Mock payload if event_id & status are top-level
    if val.get("event_id").is_some() && val.get("status").is_some() {
        return serde_json::from_value::<InboundCarrierCallback>(val)
            .map_err(|e| ApiError(CalvikError::Validation(format!("invalid callback JSON: {e}"))));
    }

    // Native Telnyx payload (`data.id`, `data.event_type`, `data.payload`)
    if prov == "telnyx" && val.get("data").is_some() {
        let data = &val["data"];
        let ev_id = data["id"].as_str().unwrap_or("telnyx_ev").to_string();
        let ev_type = data["event_type"].as_str().unwrap_or("");
        let p = &data["payload"];
        let psid = p["id"]
            .as_str()
            .or_else(|| p["call_control_id"].as_str())
            .map(str::to_string);
        let status = match ev_type {
            "message.sent" => "sent".into(),
            "message.finalized" => p["to"][0]["status"].as_str().unwrap_or("delivered").to_string(),
            "message.received" => "delivered".into(),
            "call.initiated" => "dialing".into(),
            "call.answered" => "in_progress".into(),
            "call.hangup" => "completed".into(),
            _ => "sent".into(),
        };
        return Ok(InboundCarrierCallback {
            event_id: ev_id,
            tenant_id: None,
            message_id: None,
            call_id: None,
            status,
            error_message: p["errors"][0]["detail"].as_str().map(str::to_string),
            provider_sid: psid,
            from_addr: p["from"]["phone_number"].as_str().map(str::to_string),
            to_addr: p["to"][0]["phone_number"].as_str().map(str::to_string),
            inbound_body: if ev_type == "message.received" {
                p["text"].as_str().map(str::to_string)
            } else {
                None
            },
        });
    }

    // Native Meta WhatsApp payload (`entry[0].changes[0].value`)
    if prov == "meta_whatsapp" && val.get("entry").is_some() {
        let value = &val["entry"][0]["changes"][0]["value"];
        if let Some(st) = value["statuses"].as_array().and_then(|a| a.first()) {
            let wamid = st["id"].as_str().unwrap_or("").to_string();
            let status = st["status"].as_str().unwrap_or("sent").to_string();
            return Ok(InboundCarrierCallback {
                event_id: format!("meta:{wamid}:{status}"),
                tenant_id: None,
                message_id: None,
                call_id: None,
                status,
                error_message: st["errors"][0]["title"].as_str().map(str::to_string),
                provider_sid: if wamid.is_empty() { None } else { Some(wamid) },
                from_addr: None,
                to_addr: st["recipient_id"].as_str().map(str::to_string),
                inbound_body: None,
            });
        }
        if let Some(msg) = value["messages"].as_array().and_then(|a| a.first()) {
            let wamid = msg["id"].as_str().unwrap_or("meta_in").to_string();
            return Ok(InboundCarrierCallback {
                event_id: wamid.clone(),
                tenant_id: None,
                message_id: None,
                call_id: None,
                status: "delivered".into(),
                error_message: None,
                provider_sid: Some(wamid),
                from_addr: msg["from"].as_str().map(|s| format!("+{}", s.trim_start_matches('+'))),
                to_addr: value["metadata"]["display_phone_number"]
                    .as_str()
                    .map(|s| format!("+{}", s.trim_start_matches('+'))),
                inbound_body: msg["text"]["body"].as_str().map(str::to_string),
            });
        }
    }

    Err(ApiError(CalvikError::Validation(
        "unrecognized inbound carrier webhook payload".into(),
    )))
}

async fn process_inbound_carrier_webhook(
    state: AppState,
    provider: String,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    let prov = provider.trim().to_ascii_lowercase();
    let is_mock_provider = prov == "mock" || prov == "sandbox";
    let now_ts = Utc::now().timestamp();

    let calvik_sig = headers
        .get("x-calvik-signature")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let hub_sig = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let twilio_sig = headers
        .get("x-twilio-signature")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let telnyx_sig = headers
        .get("telnyx-signature-ed25519")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let telnyx_ts = headers
        .get("telnyx-timestamp")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if is_mock_provider {
        if !state.mock_allowed() {
            return Err(ApiError(CalvikError::Forbidden(
                "mock inbound carrier callbacks are disabled in production mode".into(),
            )));
        }
        let sig = calvik_sig.ok_or_else(|| {
            ApiError(CalvikError::Unauthorized(
                "missing x-calvik-signature on mock carrier webhook".into(),
            ))
        })?;
        if !verify_webhook_signature(sig, &raw_body, &state.mock_webhook_secret, now_ts, 300) {
            return Err(ApiError(CalvikError::Unauthorized(
                "invalid mock carrier webhook signature".into(),
            )));
        }
    } else if prov == "meta_whatsapp" && hub_sig.is_some() {
        let secret = std::env::var("CALVIK_META_APP_SECRET")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| state.carrier_webhook_secret.clone())
            .ok_or_else(|| {
                ApiError(CalvikError::Unauthorized(
                    "CALVIK_META_APP_SECRET or CALVIK_CARRIER_WEBHOOK_SECRET is not configured".into(),
                ))
            })?;
        let provided_hex = hub_sig
            .unwrap_or_default()
            .strip_prefix("sha256=")
            .ok_or_else(|| {
                ApiError(CalvikError::Unauthorized(
                    "malformed x-hub-signature-256 header".into(),
                ))
            })?;
        if !calvik_core::crypto::verify_sha256_hmac_hex(&secret, &raw_body, provided_hex) {
            return Err(ApiError(CalvikError::Unauthorized(
                "invalid Meta x-hub-signature-256 signature".into(),
            )));
        }
    } else if prov == "twilio" && twilio_sig.is_some() {
        let auth_token = std::env::var("CALVIK_TWILIO_AUTH_TOKEN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| state.carrier_webhook_secret.clone())
            .ok_or_else(|| {
                ApiError(CalvikError::Unauthorized(
                    "CALVIK_TWILIO_AUTH_TOKEN is not configured".into(),
                ))
            })?;
        let full_url = headers
            .get("x-calvik-original-url")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .or_else(|| std::env::var("CALVIK_TWILIO_WEBHOOK_URL").ok().filter(|s| !s.trim().is_empty()))
            .unwrap_or_else(|| {
                let host = headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("localhost");
                format!("https://{host}/webhooks/inbound/twilio")
            });
        let params = parse_form_params(&raw_body);
        if !calvik_core::crypto::verify_twilio_signature(&auth_token, &full_url, &params, twilio_sig.unwrap_or_default()) {
            return Err(ApiError(CalvikError::Unauthorized(
                "invalid X-Twilio-Signature".into(),
            )));
        }
    } else if prov == "telnyx" && telnyx_sig.is_some() {
        let pub_key = std::env::var("CALVIK_TELNYX_PUBLIC_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ApiError(CalvikError::Unauthorized(
                    "CALVIK_TELNYX_PUBLIC_KEY is not configured".into(),
                ))
            })?;
        let ts_str = telnyx_ts.ok_or_else(|| {
            ApiError(CalvikError::Unauthorized(
                "missing telnyx-timestamp header".into(),
            ))
        })?;
        if !calvik_core::crypto::verify_telnyx_ed25519_signature(
            &pub_key,
            ts_str,
            &raw_body,
            telnyx_sig.unwrap_or_default(),
            now_ts,
            300,
        ) {
            return Err(ApiError(CalvikError::Unauthorized(
                "invalid Telnyx Ed25519 webhook signature".into(),
            )));
        }
    } else {
        let secret = state.carrier_webhook_secret.as_deref().ok_or_else(|| {
            ApiError(CalvikError::Unauthorized(
                "CALVIK_CARRIER_WEBHOOK_SECRET is not configured".into(),
            ))
        })?;
        let sig = calvik_sig.ok_or_else(|| {
            ApiError(CalvikError::Unauthorized(
                "missing inbound carrier webhook signature".into(),
            ))
        })?;
        if !verify_webhook_signature(sig, &raw_body, secret, now_ts, 300) {
            return Err(ApiError(CalvikError::Unauthorized(
                "invalid inbound carrier webhook signature".into(),
            )));
        }
    }

    let mut payload = parse_native_carrier_payload(&prov, &headers, &raw_body)?;

    let mut tx = calvik_db::begin_system_tx(&state.pool).await?;

    // Resolve message_id or call_id by provider_sid if native webhook omitted internal UUID
    if payload.message_id.is_none() {
        if let Some(ref psid) = payload.provider_sid {
            payload.message_id = sqlx::query_scalar(
                "SELECT id FROM messages WHERE provider_sid = $1 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(psid)
            .fetch_optional(&mut *tx)
            .await?;
        }
    }
    if payload.call_id.is_none() {
        if let Some(ref psid) = payload.provider_sid {
            payload.call_id = sqlx::query_scalar(
                "SELECT id FROM calls WHERE sip_call_id = $1 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(psid)
            .fetch_optional(&mut *tx)
            .await?;
        }
    }

    // Cross-tenant & provider-origin verification BEFORE persisting dedup or mutating state
    if let Some(msg_id) = payload.message_id {
        if let Some(row) = sqlx::query(
            "SELECT tenant_id, status, adapter_used, delivery_mode FROM messages WHERE id = $1 FOR UPDATE",
        )
        .bind(msg_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            let msg_tenant: Uuid = row.get("tenant_id");
            let adapter_used: String = row.get("adapter_used");
            let delivery_mode: String = row.get("delivery_mode");
            if let Some(req_tid) = payload.tenant_id {
                if req_tid != msg_tenant {
                    return Err(ApiError(CalvikError::Forbidden(
                        "cross-tenant carrier callback rejected".into(),
                    )));
                }
            }
            if is_mock_provider && adapter_used != "mock" && delivery_mode != "simulated" {
                return Err(ApiError(CalvikError::Forbidden(
                    "mock callback cannot mutate a live-carrier message".into(),
                )));
            }
            if !is_mock_provider && delivery_mode == "simulated" {
                return Err(ApiError(CalvikError::Forbidden(
                    "live carrier callback cannot mutate a simulated message".into(),
                )));
            }
        }
    }

    if let Some(call_id) = payload.call_id {
        if let Some(row) = sqlx::query("SELECT tenant_id, adapter_used FROM calls WHERE id = $1 FOR UPDATE")
            .bind(call_id)
            .fetch_optional(&mut *tx)
            .await?
        {
            let call_tenant: Uuid = row.get("tenant_id");
            if let Some(req_tid) = payload.tenant_id {
                if req_tid != call_tenant {
                    return Err(ApiError(CalvikError::Forbidden(
                        "cross-tenant call callback rejected".into(),
                    )));
                }
            }
            let adapter_used: String = row.get("adapter_used");
            if is_mock_provider && adapter_used != "mock" && adapter_used != "sandbox" {
                return Err(ApiError(CalvikError::Forbidden(
                    "mock callback cannot mutate a live-carrier call".into(),
                )));
            }
        }
    }

    let is_fresh =
        calvik_db::webhooks::record_inbound_dedup(&mut tx, &prov, &payload.event_id, payload.tenant_id)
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
                if cur.can_transition_to(next) && !cur.is_terminal() || (cur == MessageStatus::Delivered && next == MessageStatus::Read) {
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

    if let Some(call_id) = payload.call_id {
        if let Some(next_call) = calvik_core::domain::CallStatus::parse(&payload.status) {
            if calvik_db::calls::transition_call_status_tx(&mut tx, call_id, next_call, Some(&format!("webhook:{prov}"))).await? {
                updated_state = true;
            }
        }
    }

    // Native inbound SMS / WhatsApp message persistence if matched to a provisioned DID
    if let (Some(ref body), Some(ref from_addr), Some(ref to_addr)) =
        (&payload.inbound_body, &payload.from_addr, &payload.to_addr)
    {
        if let Some(num_tenant) = sqlx::query_scalar::<_, Uuid>(
            "SELECT tenant_id FROM phone_numbers WHERE e164_number = $1 LIMIT 1",
        )
        .bind(to_addr)
        .fetch_optional(&mut *tx)
        .await?
        {
            let ch = if prov == "meta_whatsapp" { "whatsapp" } else { "sms" };
            let seg = calvik_core::telecom::calculate_sms_segments(body);
            let msg_id = new_uuid_v7();
            sqlx::query(
                "INSERT INTO messages (id, tenant_id, channel, direction, from_addr, to_addr, body, encoding, segments, status, adapter_used, delivery_mode, provider_sid) VALUES ($1, $2, $3, 'inbound', $4, $5, $6, $7, $8, 'delivered', $9, 'live_carrier', $10)",
            )
            .bind(msg_id)
            .bind(num_tenant)
            .bind(ch)
            .bind(from_addr)
            .bind(to_addr)
            .bind(body)
            .bind(seg.encoding)
            .bind(seg.segments)
            .bind(&prov)
            .bind(&payload.provider_sid)
            .execute(&mut *tx)
            .await?;
            updated_state = true;
        }
    }

    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "deduplicated": false, "state_updated": updated_state })))
}
