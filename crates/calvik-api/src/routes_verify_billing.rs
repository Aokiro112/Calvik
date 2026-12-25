use crate::{
    auth::authenticate_tenant,
    error::{ApiError, ApiResult},
    state::AppState,
};
use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use calvik_core::crypto::{constant_time_eq, sha256_hex, verify_webhook_signature};
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use calvik_core::telecom::normalize_e164;
use chrono::Utc;
use rand::Rng;
use redis::AsyncCommands;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct LookupReq {
    pub phone_number: String,
    pub force_refresh: Option<bool>,
    pub ttl_secs: Option<i64>,
}

#[derive(Deserialize)]
pub struct VerifyStartReq {
    pub to: String,
    pub channel: Option<String>,
    pub fallback_channels: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct VerifyFallbackReq {
    pub channel: Option<String>,
}

#[derive(Deserialize)]
pub struct VerifyCheckReq {
    pub verification_id: Option<Uuid>,
    pub to: Option<String>,
    pub code: String,
}

#[derive(Deserialize)]
pub struct TopupReq {
    pub amount_micros: i64,
    pub description: Option<String>,
}

#[derive(Deserialize)]
pub struct PaymentWebhookReq {
    pub payment_id: String,
    pub tenant_id: Uuid,
    pub amount_micros: i64,
    pub description: Option<String>,
}

#[derive(Deserialize)]
pub struct RefundReq {
    pub ledger_entry_id: Uuid,
    pub reason: Option<String>,
}

pub async fn lookup_number(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LookupReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "verify:write").await?;
    let e164 = normalize_e164(&req.phone_number)?;
    let ttl_secs = req
        .ttl_secs
        .or_else(|| {
            std::env::var("CALVIK_LOOKUP_CACHE_TTL_SECS")
                .ok()
                .and_then(|v| v.parse::<i64>().ok())
        })
        .unwrap_or(86_400)
        .max(1);
    let force_refresh = req.force_refresh.unwrap_or(false);

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;

    if !force_refresh {
        let cached = sqlx::query(
            r#"
            SELECT e164_number, country_code, carrier_name, line_type, is_valid, risk_level, checked_at
            FROM lookup_cache
            WHERE e164_number = $1
              AND checked_at > now() - ($2::bigint * interval '1 second')
            "#,
        )
        .bind(&e164)
        .bind(ttl_secs)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(row) = cached {
            tx.commit().await?;
            return Ok(Json(json!({
                "e164_number": row.get::<String, _>("e164_number"),
                "country_code": row.get::<String, _>("country_code"),
                "carrier_name": row.get::<String, _>("carrier_name"),
                "line_type": row.get::<String, _>("line_type"),
                "is_valid": row.get::<bool, _>("is_valid"),
                "risk_level": row.get::<String, _>("risk_level"),
                "source_mode": "cache_hit",
                "cached": true,
                "checked_at": row.get::<chrono::DateTime<Utc>, _>("checked_at")
            })));
        }
    }

    let keyring = state.keyring.read().await;
    let creds = calvik_db::vault::get_active_provider_credentials(&mut tx, &keyring, ctx.tenant_id, Some("lookup"), None)
        .await?
        .or(calvik_db::vault::get_active_provider_credentials(&mut tx, &keyring, ctx.tenant_id, Some("sms"), None).await?)
        .or(calvik_db::vault::get_active_provider_credentials(&mut tx, &keyring, ctx.tenant_id, Some("voice"), None).await?);
    drop(keyring);

    let (prov_name, cred_val) = creds.ok_or_else(|| {
        ApiError(CalvikError::Provider(
            "no Twilio, Telnyx, or Mock credentials configured in Providers Vault (/providers) for number lookup".into(),
        ))
    })?;
    let adapter = state.adapters.select_lookup(Some(&prov_name))?;
    let res = adapter.lookup_number(&e164, Some(&cred_val)).await?;

    sqlx::query(
        r#"
        INSERT INTO lookup_cache (e164_number, country_code, carrier_name, line_type, is_valid, risk_level, checked_at)
        VALUES ($1, $2, $3, $4, $5, $6, now())
        ON CONFLICT (e164_number) DO UPDATE
        SET country_code = EXCLUDED.country_code,
            carrier_name = EXCLUDED.carrier_name,
            line_type = EXCLUDED.line_type,
            is_valid = EXCLUDED.is_valid,
            risk_level = EXCLUDED.risk_level,
            checked_at = now()
        "#,
    )
    .bind(&res.e164_number)
    .bind(&res.country_code)
    .bind(&res.carrier_name)
    .bind(&res.line_type)
    .bind(res.is_valid)
    .bind(&res.risk_level)
    .execute(&mut *tx)
    .await?;

    let charge_id = new_uuid_v7();
    calvik_db::ledger::record_idempotent_charge_tx(
        &mut tx,
        &calvik_db::ledger::ChargeRequest {
            tenant_id: ctx.tenant_id,
            resource_type: "lookup".into(),
            resource_id: charge_id.to_string(),
            phase: "query".into(),
            unit_index: 1,
            unit_type: "lookup.query".into(),
            units: 1,
            carrier_cost_micros: 5000,
            fee_micros: 3000,
            description: format!("Number lookup {e164}"),
        },
    )
    .await?;
    tx.commit().await?;

    let mut out = json!(res);
    out["cached"] = json!(false);
    Ok(Json(out))
}

async fn enforce_otp_velocity(state: &AppState, tenant_id: Uuid, target_e164: &str) -> ApiResult<()> {
    let mut guard = state.redis.write().await;
    if guard.is_none() {
        *guard = AppState::try_connect_redis(&state.redis_url).await;
    }
    let Some(conn) = guard.as_mut() else {
        return Ok(());
    };
    let key = format!("ck:otp:vel:{tenant_id}:{target_e164}");
    let max_per_window: i64 = std::env::var("CALVIK_OTP_MAX_PER_10M")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    if let Ok(count) = conn.incr::<_, _, i64>(&key, 1).await {
        if count == 1 {
            let _: redis::RedisResult<()> = conn.expire(&key, 600).await;
        }
        if count > max_per_window {
            let ttl: i64 = conn.ttl(&key).await.unwrap_or(600);
            return Err(ApiError(CalvikError::RateLimited {
                retry_after_secs: ttl.max(1) as u64,
            }));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_otp_channel(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: Uuid,
    from_num: &str,
    to_e164: &str,
    channel: &str,
    provider_used: &str,
    code: &str,
    allow_mock: bool,
) -> ApiResult<()> {
    if (provider_used == "mock" || provider_used == "sandbox") && !allow_mock {
        return Err(ApiError(CalvikError::Provider(
            "mock provider disabled in production mode".into(),
        )));
    }
    let delivery_mode = if provider_used == "mock" || provider_used == "sandbox" {
        "simulated"
    } else {
        "live_carrier"
    };

    if channel == "sms" || channel == "whatsapp" {
        let msg_id = new_uuid_v7();
        let body = format!("Your verification code is: {code}");
        sqlx::query(
            "INSERT INTO messages (id, tenant_id, channel, direction, from_addr, to_addr, body, encoding, segments, status, adapter_used, delivery_mode) VALUES ($1, $2, $3, 'outbound', $4, $5, $6, 'GSM-7', 1, 'queued', $7, $8)",
        )
        .bind(msg_id)
        .bind(tenant_id)
        .bind(channel)
        .bind(from_num)
        .bind(to_e164)
        .bind(&body)
        .bind(provider_used)
        .bind(delivery_mode)
        .execute(&mut **tx)
        .await?;

        calvik_db::outbox::insert_outbox_event(
            tx,
            tenant_id,
            &format!("calvik.msg.dispatch.{channel}"),
            json!({
                "message_id": msg_id,
                "tenant_id": tenant_id,
                "channel": channel,
                "from": from_num,
                "to": to_e164,
                "body": body,
                "segments": 1
            }),
            None,
        )
        .await?;
    } else if channel == "voice" {
        let call_id = new_uuid_v7();
        let room = format!("calvik_{}_{}", tenant_id.simple(), call_id.simple());
        sqlx::query(
            "INSERT INTO calls (id, tenant_id, direction, from_addr, to_addr, livekit_room, status, adapter_used, summary) VALUES ($1, $2, 'outbound', $3, $4, $5, 'completed', $6, $7)",
        )
        .bind(call_id)
        .bind(tenant_id)
        .bind(from_num)
        .bind(to_e164)
        .bind(&room)
        .bind(provider_used)
        .bind(format!("Voice OTP delivery ({delivery_mode})"))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn verify_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<VerifyStartReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "verify:write").await?;
    let e164 = normalize_e164(&req.to)?;
    let requested_channel = req.channel.unwrap_or_else(|| "sms".into());
    if !matches!(requested_channel.as_str(), "auto" | "sms" | "whatsapp" | "voice") {
        return Err(ApiError(CalvikError::Validation(
            "channel must be auto, whatsapp, sms, or voice".into(),
        )));
    }

    enforce_otp_velocity(&state, ctx.tenant_id, &e164).await?;

    let code_num: u32 = rand::thread_rng().gen_range(100_000..=999_999);
    let code = code_num.to_string();
    let code_hash = sha256_hex(code.as_bytes());
    let vid = new_uuid_v7();
    let expires_at = Utc::now() + chrono::Duration::minutes(10);

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let sender_num: Option<String> = sqlx::query_scalar(
        "SELECT e164_number FROM phone_numbers WHERE tenant_id = $1 ORDER BY created_at ASC LIMIT 1",
    )
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let from_num = sender_num.ok_or_else(|| {
        ApiError(CalvikError::Validation(
            "no sender phone number provisioned; add a DID on /numbers first".into(),
        ))
    })?;

    let candidates: Vec<String> = if requested_channel == "auto" {
        req.fallback_channels
            .unwrap_or_else(|| vec!["whatsapp".into(), "sms".into(), "voice".into()])
    } else {
        let mut list = vec![requested_channel.clone()];
        if let Some(fb) = req.fallback_channels {
            for ch in fb {
                if !list.contains(&ch) {
                    list.push(ch);
                }
            }
        }
        list
    };

    let mut chosen: Option<(String, String)> = None;
    for ch in &candidates {
        if !matches!(ch.as_str(), "whatsapp" | "sms" | "voice") {
            continue;
        }
        let prov: Option<String> = sqlx::query_scalar(
            "SELECT provider FROM provider_credentials WHERE tenant_id = $1 AND channel = $2 AND is_active = true ORDER BY updated_at DESC LIMIT 1",
        )
        .bind(ctx.tenant_id)
        .bind(ch)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(p) = prov {
            chosen = Some((ch.clone(), p));
            break;
        }
    }

    let (channel, provider_used) = chosen.ok_or_else(|| {
        ApiError(CalvikError::Provider(format!(
            "no active carrier credentials configured for channels {:?} in Providers Vault (/providers)",
            candidates
        )))
    })?;

    let attempted = vec![channel.clone()];
    sqlx::query(
        "INSERT INTO verifications (id, tenant_id, target_addr, channel, code_hash, expires_at, attempted_channels) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(vid)
    .bind(ctx.tenant_id)
    .bind(&e164)
    .bind(&channel)
    .bind(&code_hash)
    .bind(expires_at)
    .bind(&attempted)
    .execute(&mut *tx)
    .await?;

    dispatch_otp_channel(
        &mut tx,
        ctx.tenant_id,
        &from_num,
        &e164,
        &channel,
        &provider_used,
        &code,
        state.mock_allowed(),
    )
    .await?;

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": vid,
            "to": e164,
            "channel": channel,
            "attempted_channels": attempted,
            "provider": provider_used,
            "status": "pending",
            "expires_at": expires_at
        })),
    ))
}

/// Triggers WhatsApp -> SMS -> Voice fallback for an existing pending OTP challenge.
pub async fn verify_fallback(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(vid): axum::extract::Path<Uuid>,
    Json(req): Json<VerifyFallbackReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "verify:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let row = sqlx::query(
        "SELECT id, target_addr, channel, status, expires_at, attempted_channels FROM verifications WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(vid)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("verification challenge not found".into())))?;

    let status: String = row.get("status");
    if status != "pending" {
        return Err(ApiError(CalvikError::Conflict(format!("verification already '{status}'"))));
    }
    let expires_at: chrono::DateTime<Utc> = row.get("expires_at");
    if expires_at < Utc::now() {
        return Err(ApiError(CalvikError::Validation("verification code expired".into())));
    }
    let to_e164: String = row.get("target_addr");
    let mut attempted: Vec<String> = row.get("attempted_channels");

    let from_num: String = sqlx::query_scalar(
        "SELECT e164_number FROM phone_numbers WHERE tenant_id = $1 ORDER BY created_at ASC LIMIT 1",
    )
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::Validation("no sender DID provisioned".into())))?;

    let order = ["whatsapp", "sms", "voice"];
    let next_candidates: Vec<String> = if let Some(ref explicit) = req.channel {
        vec![explicit.clone()]
    } else {
        order
            .iter()
            .filter(|c| !attempted.iter().any(|a| a == *c))
            .map(|s| (*s).to_string())
            .collect()
    };

    let mut chosen: Option<(String, String)> = None;
    for ch in &next_candidates {
        if !matches!(ch.as_str(), "whatsapp" | "sms" | "voice") {
            continue;
        }
        let prov: Option<String> = sqlx::query_scalar(
            "SELECT provider FROM provider_credentials WHERE tenant_id = $1 AND channel = $2 AND is_active = true ORDER BY updated_at DESC LIMIT 1",
        )
        .bind(ctx.tenant_id)
        .bind(ch)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(p) = prov {
            chosen = Some((ch.clone(), p));
            break;
        }
    }

    let (next_ch, prov_used) = chosen.ok_or_else(|| {
        ApiError(CalvikError::Conflict(
            "no remaining fallback channels with active credentials available".into(),
        ))
    })?;

    // Rotate fresh OTP code for fallback channel
    let code_num: u32 = rand::thread_rng().gen_range(100_000..=999_999);
    let code = code_num.to_string();
    let code_hash = sha256_hex(code.as_bytes());
    if !attempted.contains(&next_ch) {
        attempted.push(next_ch.clone());
    }

    sqlx::query(
        "UPDATE verifications SET channel = $2, code_hash = $3, attempted_channels = $4 WHERE id = $1",
    )
    .bind(vid)
    .bind(&next_ch)
    .bind(&code_hash)
    .bind(&attempted)
    .execute(&mut *tx)
    .await?;

    dispatch_otp_channel(
        &mut tx,
        ctx.tenant_id,
        &from_num,
        &to_e164,
        &next_ch,
        &prov_used,
        &code,
        state.mock_allowed(),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "id": vid,
        "to": to_e164,
        "channel": next_ch,
        "attempted_channels": attempted,
        "provider": prov_used,
        "status": "pending"
    })))
}

pub async fn verify_check(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<VerifyCheckReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "verify:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;

    let row = if let Some(vid) = req.verification_id {
        sqlx::query(
            "SELECT id, code_hash, attempts, max_attempts, status, expires_at FROM verifications WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
        )
        .bind(vid)
        .bind(ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
    } else if let Some(to_raw) = req.to {
        let e164 = normalize_e164(&to_raw)?;
        sqlx::query(
            "SELECT id, code_hash, attempts, max_attempts, status, expires_at FROM verifications WHERE tenant_id = $1 AND target_addr = $2 AND status = 'pending' ORDER BY created_at DESC LIMIT 1 FOR UPDATE",
        )
        .bind(ctx.tenant_id)
        .bind(&e164)
        .fetch_optional(&mut *tx)
        .await?
    } else {
        return Err(ApiError(CalvikError::Validation("provide verification_id or to".into())));
    }
    .ok_or_else(|| ApiError(CalvikError::NotFound("verification challenge not found".into())))?;

    let id: Uuid = row.get("id");
    let status: String = row.get("status");
    let attempts: i32 = row.get("attempts");
    let max_attempts: i32 = row.get("max_attempts");
    let expires_at: chrono::DateTime<Utc> = row.get("expires_at");
    let expected_hash: String = row.get("code_hash");

    if status != "pending" {
        return Err(ApiError(CalvikError::Conflict(format!("verification already '{status}'"))));
    }
    if expires_at < Utc::now() {
        sqlx::query("UPDATE verifications SET status = 'expired' WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(ApiError(CalvikError::Validation("verification code expired".into())));
    }
    if attempts >= max_attempts {
        sqlx::query("UPDATE verifications SET status = 'failed' WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(ApiError(CalvikError::RateLimited {
            retry_after_secs: 600,
        }));
    }

    let provided_hash = sha256_hex(req.code.trim().as_bytes());
    if provided_hash != expected_hash {
        sqlx::query("UPDATE verifications SET attempts = attempts + 1 WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Json(json!({ "id": id, "valid": false, "status": "pending", "attempts_remaining": (max_attempts - attempts - 1).max(0) })));
    }

    sqlx::query("UPDATE verifications SET status = 'approved', attempts = attempts + 1 WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    calvik_db::ledger::record_idempotent_charge_tx(
        &mut tx,
        &calvik_db::ledger::ChargeRequest {
            tenant_id: ctx.tenant_id,
            resource_type: "verify".into(),
            resource_id: id.to_string(),
            phase: "approved".into(),
            unit_index: 1,
            unit_type: "verify.success".into(),
            units: 1,
            carrier_cost_micros: 10000,
            fee_micros: 40000,
            description: format!("Verified OTP {id}"),
        },
    )
    .await?;

    tx.commit().await?;
    Ok(Json(json!({ "id": id, "valid": true, "status": "approved" })))
}

pub async fn list_verifications(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT id, target_addr, channel, attempted_channels, attempts, status, expires_at, created_at FROM verifications WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "verifications": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "to": r.get::<String, _>("target_addr"),
            "channel": r.get::<String, _>("channel"),
            "attempted_channels": r.get::<Vec<String>, _>("attempted_channels"),
            "attempts": r.get::<i32, _>("attempts"),
            "status": r.get::<String, _>("status"),
            "expires_at": r.get::<chrono::DateTime<Utc>, _>("expires_at"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn wallet(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let row = sqlx::query(
        "SELECT available_micros, reserved_micros, version, updated_at FROM tenant_balances WHERE tenant_id = $1",
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "tenant_id": ctx.tenant_id,
        "available_micros": row.get::<i64, _>("available_micros"),
        "reserved_micros": row.get::<i64, _>("reserved_micros"),
        "version": row.get::<i64, _>("version"),
        "updated_at": row.get::<chrono::DateTime<Utc>, _>("updated_at")
    })))
}

pub async fn topup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<TopupReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let op_hdr = headers
        .get("x-calvik-operator-secret")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let operator_authorized = match (state.operator_secret.as_deref(), op_hdr) {
        (Some(expected), Some(provided)) => constant_time_eq(expected.as_bytes(), provided.as_bytes()),
        _ => false,
    };

    if state.is_production() && !operator_authorized {
        return Err(ApiError(CalvikError::Forbidden(
            "self-service wallet topups are disabled in production; use verified payment webhook or operator authorization".into(),
        )));
    }
    if ctx.mode != "sandbox" && !operator_authorized {
        return Err(ApiError(CalvikError::Forbidden(
            "live tenant wallet credits require verified payment webhook or platform operator authorization".into(),
        )));
    }
    if req.amount_micros > 1_000_000_000 && !operator_authorized {
        return Err(ApiError(CalvikError::Validation(
            "sandbox topup cannot exceed $1,000.00 (1,000,000,000 micros) per request".into(),
        )));
    }

    let idem_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("topup_{}", new_uuid_v7().simple()));
    let desc = if operator_authorized {
        req.description.as_deref().unwrap_or("Operator-authorized wallet credit")
    } else {
        req.description.as_deref().unwrap_or("[SANDBOX] Test wallet credit")
    };
    let bal = calvik_db::ledger::topup_tenant_balance(
        &state.pool,
        ctx.tenant_id,
        &idem_key,
        req.amount_micros,
        desc,
    )
    .await?;
    Ok(Json(json!({
        "ok": true,
        "mode": ctx.mode,
        "idempotency_key": idem_key,
        "available_micros": bal
    })))
}

/// Verified external payment gateway webhook (Stripe/checkout) for live wallet crediting.
pub async fn payment_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    let secret = state.payment_webhook_secret.as_deref().ok_or_else(|| {
        ApiError(CalvikError::Unauthorized(
            "CALVIK_PAYMENT_WEBHOOK_SECRET is not configured".into(),
        ))
    })?;
    let sig = headers
        .get("x-calvik-signature")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError(CalvikError::Unauthorized("missing payment webhook signature".into())))?;

    if !verify_webhook_signature(sig, &raw_body, secret, Utc::now().timestamp(), 300) {
        return Err(ApiError(CalvikError::Unauthorized(
            "invalid payment webhook signature".into(),
        )));
    }

    let req: PaymentWebhookReq = serde_json::from_slice(&raw_body)
        .map_err(|e| ApiError(CalvikError::Validation(format!("invalid payment payload: {e}"))))?;
    if req.payment_id.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("payment_id is required".into())));
    }
    let idem_key = format!("pay:{}", req.payment_id.trim());
    let bal = calvik_db::ledger::topup_tenant_balance(
        &state.pool,
        req.tenant_id,
        &idem_key,
        req.amount_micros,
        req.description.as_deref().unwrap_or("Verified payment credit"),
    )
    .await?;

    Ok(Json(json!({
        "ok": true,
        "idempotency_key": idem_key,
        "available_micros": bal
    })))
}

pub async fn list_ledger(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, idempotency_key, entry_kind, resource_type, resource_id, unit_type, units,
               carrier_cost_micros, fee_micros, amount_signed_micros, balance_after_micros,
               reverses_entry_id, description, created_at
        FROM ledger_entries WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "entries": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "idempotency_key": r.get::<String, _>("idempotency_key"),
            "entry_kind": r.get::<String, _>("entry_kind"),
            "resource_type": r.get::<String, _>("resource_type"),
            "resource_id": r.get::<String, _>("resource_id"),
            "unit_type": r.get::<String, _>("unit_type"),
            "units": r.get::<i32, _>("units"),
            "carrier_cost_micros": r.get::<i64, _>("carrier_cost_micros"),
            "fee_micros": r.get::<i64, _>("fee_micros"),
            "amount_signed_micros": r.get::<i64, _>("amount_signed_micros"),
            "balance_after_micros": r.get::<i64, _>("balance_after_micros"),
            "reverses_entry_id": r.get::<Option<Uuid>, _>("reverses_entry_id"),
            "description": r.get::<String, _>("description"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn refund_entry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RefundReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "admin").await?;
    let outcome = calvik_db::ledger::refund_ledger_entry(
        &state.pool,
        ctx.tenant_id,
        req.ledger_entry_id,
        req.reason.as_deref().unwrap_or("Compensating refund"),
    )
    .await?;

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    crate::middleware::record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "billing.refund",
        "ledger_entry",
        &req.ledger_entry_id.to_string(),
        json!({ "inserted": outcome.inserted, "refund_entry_id": outcome.ledger_entry_id }),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "ok": true,
        "inserted": outcome.inserted,
        "refund_entry_id": outcome.ledger_entry_id,
        "balance_after_micros": outcome.balance_after_micros
    })))
}

pub async fn list_invoices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT id, period_start, period_end, total_units, total_carrier_micros, total_fee_micros, status, created_at FROM invoices WHERE tenant_id = $1 ORDER BY created_at DESC",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "invoices": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "period_start": r.get::<chrono::DateTime<Utc>, _>("period_start"),
            "period_end": r.get::<chrono::DateTime<Utc>, _>("period_end"),
            "total_units": r.get::<i32, _>("total_units"),
            "total_carrier_micros": r.get::<i64, _>("total_carrier_micros"),
            "total_fee_micros": r.get::<i64, _>("total_fee_micros"),
            "status": r.get::<String, _>("status"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn generate_invoice(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let agg = sqlx::query(
        r#"
        SELECT COALESCE(SUM(units), 0)::int AS units,
               COALESCE(SUM(carrier_cost_micros), 0)::bigint AS carrier,
               COALESCE(SUM(fee_micros), 0)::bigint AS fee
        FROM ledger_entries WHERE tenant_id = $1 AND entry_kind = 'charge'
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    let inv_id = new_uuid_v7();
    let units: i32 = agg.get("units");
    let carrier: i64 = agg.get("carrier");
    let fee: i64 = agg.get("fee");
    let end = Utc::now();
    let start = end - chrono::Duration::days(30);

    sqlx::query(
        "INSERT INTO invoices (id, tenant_id, period_start, period_end, total_units, total_carrier_micros, total_fee_micros, status) VALUES ($1, $2, $3, $4, $5, $6, $7, 'issued')",
    )
    .bind(inv_id)
    .bind(ctx.tenant_id)
    .bind(start)
    .bind(end)
    .bind(units)
    .bind(carrier)
    .bind(fee)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": inv_id, "total_units": units, "total_carrier_micros": carrier, "total_fee_micros": fee, "status": "issued" })),
    ))
}

pub async fn export_ledger_csv(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, idempotency_key, entry_kind, resource_type, resource_id, unit_type, units,
               carrier_cost_micros, fee_micros, amount_signed_micros, balance_after_micros, created_at
        FROM ledger_entries WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 1000
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut csv = String::from(
        "id,idempotency_key,entry_kind,resource_type,resource_id,unit_type,units,carrier_cost_micros,fee_micros,amount_signed_micros,balance_after_micros,created_at\n",
    );
    for r in rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{}\n",
            r.get::<Uuid, _>("id"),
            r.get::<String, _>("idempotency_key"),
            r.get::<String, _>("entry_kind"),
            r.get::<String, _>("resource_type"),
            r.get::<String, _>("resource_id"),
            r.get::<String, _>("unit_type"),
            r.get::<i32, _>("units"),
            r.get::<i64, _>("carrier_cost_micros"),
            r.get::<i64, _>("fee_micros"),
            r.get::<i64, _>("amount_signed_micros"),
            r.get::<i64, _>("balance_after_micros"),
            r.get::<chrono::DateTime<Utc>, _>("created_at").to_rfc3339()
        ));
    }

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"calvik-ledger.csv\""),
        ],
        csv,
    ))
}
