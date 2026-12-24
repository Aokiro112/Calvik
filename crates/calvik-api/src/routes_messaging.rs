use crate::{
    auth::authenticate_tenant,
    error::{ApiError, ApiResult},
    middleware::{claim_idempotency_tx, complete_idempotency_tx, IdempotencyDecision},
    state::AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use calvik_adapters::{providers::LiveCarrierRegistry, OutboundMessageRequest};
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use calvik_core::telecom::{
    calculate_sms_segments, is_opt_in_keyword, is_opt_out_keyword, normalize_e164,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct ListMessagesQuery {
    pub channel: Option<String>,
    pub status: Option<String>,
    pub q: Option<String>,
}

#[derive(Deserialize, serde::Serialize)]
pub struct SendMessageReq {
    pub channel: String,
    pub from: String,
    pub to: String,
    pub body: String,
    pub status_callback_url: Option<String>,
}

#[derive(Deserialize)]
pub struct InboundSimulateReq {
    pub channel: String,
    pub from: String,
    pub to: String,
    pub body: String,
}

pub async fn list_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListMessagesQuery>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, channel, direction, from_addr, to_addr, body, encoding, segments, status,
               adapter_used, delivery_mode, provider_sid, error_code, error_message, created_at
        FROM messages
        WHERE tenant_id = $1
          AND ($2::text IS NULL OR channel = $2)
          AND ($3::text IS NULL OR status = $3)
          AND ($4::text IS NULL OR to_addr ILIKE '%' || $4 || '%' OR body ILIKE '%' || $4 || '%')
        ORDER BY created_at DESC
        LIMIT 100
        "#,
    )
    .bind(ctx.tenant_id)
    .bind(query.channel)
    .bind(query.status)
    .bind(query.q)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "messages": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "channel": r.get::<String, _>("channel"),
            "direction": r.get::<String, _>("direction"),
            "from": r.get::<String, _>("from_addr"),
            "to": r.get::<String, _>("to_addr"),
            "body": r.get::<String, _>("body"),
            "encoding": r.get::<String, _>("encoding"),
            "segments": r.get::<i32, _>("segments"),
            "status": r.get::<String, _>("status"),
            "adapter_used": r.get::<String, _>("adapter_used"),
            "delivery_mode": r.get::<String, _>("delivery_mode"),
            "provider_sid": r.get::<Option<String>, _>("provider_sid"),
            "error_code": r.get::<Option<String>, _>("error_code"),
            "error_message": r.get::<Option<String>, _>("error_message"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn get_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(msg_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let r = sqlx::query(
        r#"
        SELECT id, channel, direction, from_addr, to_addr, body, encoding, segments, status,
               adapter_used, delivery_mode, provider_sid, error_code, error_message, created_at, updated_at
        FROM messages
        WHERE id = $1 AND tenant_id = $2
        "#,
    )
    .bind(msg_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("message not found".into())))?;
    tx.commit().await?;

    Ok(Json(json!({
        "id": r.get::<Uuid, _>("id"),
        "channel": r.get::<String, _>("channel"),
        "direction": r.get::<String, _>("direction"),
        "from": r.get::<String, _>("from_addr"),
        "to": r.get::<String, _>("to_addr"),
        "body": r.get::<String, _>("body"),
        "encoding": r.get::<String, _>("encoding"),
        "segments": r.get::<i32, _>("segments"),
        "status": r.get::<String, _>("status"),
        "adapter_used": r.get::<String, _>("adapter_used"),
        "delivery_mode": r.get::<String, _>("delivery_mode"),
        "provider_sid": r.get::<Option<String>, _>("provider_sid"),
        "error_code": r.get::<Option<String>, _>("error_code"),
        "error_message": r.get::<Option<String>, _>("error_message"),
        "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at"),
        "updated_at": r.get::<chrono::DateTime<Utc>, _>("updated_at")
    })))
}

pub async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SendMessageReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "messages:write").await?;
    let channel = req.channel.trim().to_ascii_lowercase();
    if channel != "sms" && channel != "whatsapp" {
        return Err(ApiError(CalvikError::Validation(
            "channel must be 'sms' or 'whatsapp'".into(),
        )));
    }
    if req.body.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("message body is required".into())));
    }
    let from_e164 = normalize_e164(&req.from)?;
    let to_e164 = normalize_e164(&req.to)?;
    let seg_info = calculate_sms_segments(&req.body);

    let canonical = serde_json::to_value(&req).unwrap_or_else(|_| json!({}));
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let (idem_key, _, decision) =
        claim_idempotency_tx(&mut tx, ctx.tenant_id, "messages.send", &headers, &canonical).await?;
    if let IdempotencyDecision::Replay(status, saved) = decision {
        tx.commit().await?;
        return Ok((status, Json(saved)));
    }

    // Opt-out guard
    let opted_out: Option<String> = sqlx::query_scalar(
        "SELECT reason FROM opt_outs WHERE tenant_id = $1 AND phone_number = $2 AND channel = $3",
    )
    .bind(ctx.tenant_id)
    .bind(&to_e164)
    .bind(&channel)
    .fetch_optional(&mut *tx)
    .await?;

    if opted_out.is_some() {
        return Err(ApiError(CalvikError::Validation(format!(
            "recipient {to_e164} opted out on {channel}"
        ))));
    }

    // Pre-flight balance check + atomic duplicate-proof reservation/deduction readiness
    let est_unit_micros = if channel == "whatsapp" { 5000 } else { 8000 } * (seg_info.segments as i64);
    let bal: i64 = sqlx::query_scalar("SELECT available_micros FROM tenant_balances WHERE tenant_id = $1 FOR UPDATE")
        .bind(ctx.tenant_id)
        .fetch_one(&mut *tx)
        .await?;
    if bal < est_unit_micros {
        return Err(ApiError(CalvikError::InsufficientBalance(format!(
            "insufficient balance ({bal} micros) for {channel} message costing {est_unit_micros} micros"
        ))));
    }

    let msg_id = new_uuid_v7();
    sqlx::query(
        r#"
        INSERT INTO messages (
            id, tenant_id, idempotency_key, channel, direction, from_addr, to_addr, body,
            encoding, segments, status, adapter_used, delivery_mode, status_callback_url
        )
        VALUES ($1, $2, $3, $4, 'outbound', $5, $6, $7, $8, $9, 'queued', 'sandbox', 'simulated', $10)
        "#,
    )
    .bind(msg_id)
    .bind(ctx.tenant_id)
    .bind(&idem_key)
    .bind(&channel)
    .bind(&from_e164)
    .bind(&to_e164)
    .bind(&req.body)
    .bind(seg_info.encoding)
    .bind(seg_info.segments)
    .bind(&req.status_callback_url)
    .execute(&mut *tx)
    .await?;

    calvik_db::outbox::insert_outbox_event(
        &mut tx,
        ctx.tenant_id,
        &format!("calvik.msg.dispatch.{channel}"),
        json!({
            "message_id": msg_id,
            "tenant_id": ctx.tenant_id,
            "channel": channel,
            "from": from_e164,
            "to": to_e164,
            "body": req.body,
            "segments": seg_info.segments
        }),
        None,
    )
    .await?;

    let resp = json!({
        "id": msg_id,
        "channel": channel,
        "from": from_e164,
        "to": to_e164,
        "encoding": seg_info.encoding,
        "segments": seg_info.segments,
        "status": "queued",
        "delivery_mode": "simulated",
        "idempotency_key": idem_key,
        "created_at": Utc::now()
    });

    complete_idempotency_tx(
        &mut tx,
        ctx.tenant_id,
        "messages.send",
        idem_key.as_deref(),
        StatusCode::ACCEPTED,
        &resp,
    )
    .await?;
    tx.commit().await?;

    // Kick NATS notify if connected so workers pick up sub-10ms; DB outbox still guarantees delivery if offline
    if let Some(nc) = state.nats.read().await.as_ref() {
        let _ = nc
            .publish("calvik.outbox.wakeup", msg_id.to_string().into())
            .await;
    }

    Ok((StatusCode::ACCEPTED, Json(resp)))
}

pub async fn simulate_inbound_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<InboundSimulateReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "messages:write").await?;
    let channel = req.channel.trim().to_ascii_lowercase();
    let from_e164 = normalize_e164(&req.from)?;
    let to_e164 = normalize_e164(&req.to)?;
    let seg_info = calculate_sms_segments(&req.body);
    let msg_id = new_uuid_v7();

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO messages (
            id, tenant_id, channel, direction, from_addr, to_addr, body,
            encoding, segments, status, adapter_used, delivery_mode
        )
        VALUES ($1, $2, $3, 'inbound', $4, $5, $6, $7, $8, 'delivered', 'sandbox', 'simulated')
        "#,
    )
    .bind(msg_id)
    .bind(ctx.tenant_id)
    .bind(&channel)
    .bind(&from_e164)
    .bind(&to_e164)
    .bind(&req.body)
    .bind(seg_info.encoding)
    .bind(seg_info.segments)
    .execute(&mut *tx)
    .await?;

    let mut opt_action = "none";
    if is_opt_out_keyword(&req.body) {
        sqlx::query(
            "INSERT INTO opt_outs (tenant_id, phone_number, channel, reason) VALUES ($1, $2, $3, 'STOP') ON CONFLICT DO NOTHING",
        )
        .bind(ctx.tenant_id)
        .bind(&from_e164)
        .bind(&channel)
        .execute(&mut *tx)
        .await?;
        opt_action = "opted_out";
    } else if is_opt_in_keyword(&req.body) {
        sqlx::query(
            "DELETE FROM opt_outs WHERE tenant_id = $1 AND phone_number = $2 AND channel = $3",
        )
        .bind(ctx.tenant_id)
        .bind(&from_e164)
        .bind(&channel)
        .execute(&mut *tx)
        .await?;
        opt_action = "opted_in";
    }

    calvik_db::webhooks::enqueue_matching_webhooks(
        &mut tx,
        ctx.tenant_id,
        "message.received",
        &json!({
            "event": "message.received",
            "message_id": msg_id,
            "channel": channel,
            "from": from_e164,
            "to": to_e164,
            "body": req.body,
            "opt_action": opt_action
        }),
    )
    .await?;

    tx.commit().await?;
    let _ = (OutboundMessageRequest {
        channel: channel.clone(),
        from_addr: from_e164.clone(),
        to_addr: to_e164.clone(),
        body: req.body.clone(),
        segments: seg_info.segments,
    }, LiveCarrierRegistry::new());

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": msg_id,
            "status": "delivered",
            "direction": "inbound",
            "opt_action": opt_action
        })),
    ))
}

pub async fn list_opt_outs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT phone_number, channel, reason, created_at FROM opt_outs WHERE tenant_id = $1 ORDER BY created_at DESC",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "opt_outs": rows.into_iter().map(|r| json!({
            "phone_number": r.get::<String, _>("phone_number"),
            "channel": r.get::<String, _>("channel"),
            "reason": r.get::<String, _>("reason"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn remove_opt_out(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(phone): Path<String>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "messages:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query("DELETE FROM opt_outs WHERE tenant_id = $1 AND phone_number = $2")
        .bind(ctx.tenant_id)
        .bind(&phone)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}
