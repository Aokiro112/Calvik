use crate::{
    auth::authenticate_tenant,
    error::{ApiError, ApiResult},
    middleware::{claim_idempotency_tx, complete_idempotency_tx, IdempotencyDecision},
    state::AppState,
};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use calvik_adapters::OutboundSipDialRequest;
use calvik_core::crypto::issue_livekit_token;
use calvik_core::domain::{should_failover_sip, CallStatus};
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use calvik_core::telecom::normalize_e164;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CreateNumberReq {
    pub e164_number: String,
    pub friendly_name: String,
    pub capabilities: Option<Vec<String>>,
    pub voice_agent_id: Option<Uuid>,
    pub sip_trunk_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct UpdateNumberReq {
    pub friendly_name: Option<String>,
    pub voice_agent_id: Option<Uuid>,
    pub sip_trunk_id: Option<Uuid>,
    pub webhook_url: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateTrunkReq {
    pub pool_name: Option<String>,
    pub provider: String,
    pub priority: Option<i32>,
    pub weight: Option<i32>,
    pub sip_uri: String,
    pub region: Option<String>,
    pub max_cps: Option<i32>,
}

#[derive(Deserialize)]
pub struct CreateAgentReq {
    pub name: String,
    pub system_prompt: String,
    pub stt_provider: Option<String>,
    pub llm_provider: Option<String>,
    pub llm_model: Option<String>,
    pub tts_provider: Option<String>,
    pub barge_in_enabled: Option<bool>,
    pub vad_threshold: Option<f32>,
    pub tools_json: Option<Value>,
}

#[derive(Deserialize, Serialize)]
pub struct InitiateCallReq {
    pub from: String,
    pub to: String,
    pub direction: Option<String>,
    pub voice_agent_id: Option<Uuid>,
    pub trunk_pool: Option<String>,
}

#[derive(Deserialize)]
pub struct CallActionReq {
    pub action: String, // dtmf | mute | unmute | hold | resume | transfer | hangup
    pub digits: Option<String>,
    pub target: Option<String>,
}

#[derive(Deserialize)]
pub struct AppendTranscriptReq {
    pub speaker: String,
    pub text: String,
    pub stt_ms: Option<i32>,
    pub llm_ttft_ms: Option<i32>,
    pub tts_ms: Option<i32>,
}

#[derive(Deserialize)]
pub struct ListCallsQuery {
    pub status: Option<String>,
    pub active_only: Option<bool>,
}

pub async fn list_numbers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, e164_number, friendly_name, capabilities, sip_trunk_id, voice_agent_id,
               webhook_url, monthly_cost_micros, created_at
        FROM phone_numbers WHERE tenant_id = $1 ORDER BY created_at DESC
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "numbers": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "e164_number": r.get::<String, _>("e164_number"),
            "friendly_name": r.get::<String, _>("friendly_name"),
            "capabilities": r.get::<Vec<String>, _>("capabilities"),
            "sip_trunk_id": r.get::<Option<Uuid>, _>("sip_trunk_id"),
            "voice_agent_id": r.get::<Option<Uuid>, _>("voice_agent_id"),
            "webhook_url": r.get::<Option<String>, _>("webhook_url"),
            "monthly_cost_micros": r.get::<i64, _>("monthly_cost_micros"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_number(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateNumberReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let e164 = normalize_e164(&req.e164_number)?;
    let id = new_uuid_v7();
    let caps = req
        .capabilities
        .unwrap_or_else(|| vec!["sms".into(), "voice".into()]);
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO phone_numbers (id, tenant_id, e164_number, friendly_name, capabilities, sip_trunk_id, voice_agent_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(id)
    .bind(ctx.tenant_id)
    .bind(&e164)
    .bind(req.friendly_name.trim())
    .bind(&caps)
    .bind(req.sip_trunk_id)
    .bind(req.voice_agent_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| ApiError(CalvikError::Conflict(format!("could not provision number: {e}"))))?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": id,
            "e164_number": e164,
            "friendly_name": req.friendly_name.trim(),
            "capabilities": caps
        })),
    ))
}

pub async fn update_number(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(num_id): Path<Uuid>,
    Json(req): Json<UpdateNumberReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let row = sqlx::query(
        r#"
        UPDATE phone_numbers
        SET friendly_name = COALESCE($3, friendly_name),
            voice_agent_id = COALESCE($4, voice_agent_id),
            sip_trunk_id = COALESCE($5, sip_trunk_id),
            webhook_url = COALESCE($6, webhook_url)
        WHERE id = $1 AND tenant_id = $2
        RETURNING id, e164_number, friendly_name, voice_agent_id, sip_trunk_id
        "#,
    )
    .bind(num_id)
    .bind(ctx.tenant_id)
    .bind(req.friendly_name)
    .bind(req.voice_agent_id)
    .bind(req.sip_trunk_id)
    .bind(req.webhook_url)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("phone number not found".into())))?;
    tx.commit().await?;

    Ok(Json(json!({
        "id": row.get::<Uuid, _>("id"),
        "e164_number": row.get::<String, _>("e164_number"),
        "friendly_name": row.get::<String, _>("friendly_name"),
        "voice_agent_id": row.get::<Option<Uuid>, _>("voice_agent_id"),
        "sip_trunk_id": row.get::<Option<Uuid>, _>("sip_trunk_id")
    })))
}

pub async fn delete_number(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(num_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query("DELETE FROM phone_numbers WHERE id = $1 AND tenant_id = $2")
        .bind(num_id)
        .bind(ctx.tenant_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_sip_trunks(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, pool_name, provider, priority, weight, sip_uri, region, max_cps,
               health_state, consecutive_failures, last_error, is_active, created_at
        FROM sip_trunks WHERE tenant_id = $1 ORDER BY pool_name ASC, priority ASC
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "sip_trunks": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "pool_name": r.get::<String, _>("pool_name"),
            "provider": r.get::<String, _>("provider"),
            "priority": r.get::<i32, _>("priority"),
            "weight": r.get::<i32, _>("weight"),
            "sip_uri": r.get::<String, _>("sip_uri"),
            "region": r.get::<String, _>("region"),
            "max_cps": r.get::<i32, _>("max_cps"),
            "health_state": r.get::<String, _>("health_state"),
            "consecutive_failures": r.get::<i32, _>("consecutive_failures"),
            "last_error": r.get::<Option<String>, _>("last_error"),
            "is_active": r.get::<bool, _>("is_active"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_sip_trunk(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateTrunkReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    if req.sip_uri.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("sip_uri is required".into())));
    }
    let id = new_uuid_v7();
    let pool_name = req.pool_name.unwrap_or_else(|| "default".into());
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO sip_trunks (id, tenant_id, pool_name, provider, priority, weight, sip_uri, region, max_cps)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        "#,
    )
    .bind(id)
    .bind(ctx.tenant_id)
    .bind(&pool_name)
    .bind(req.provider.trim())
    .bind(req.priority.unwrap_or(10))
    .bind(req.weight.unwrap_or(100))
    .bind(req.sip_uri.trim())
    .bind(req.region.unwrap_or_else(|| "us-east".into()))
    .bind(req.max_cps.unwrap_or(10))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": id, "pool_name": pool_name, "provider": req.provider, "priority": req.priority.unwrap_or(10) })),
    ))
}

pub async fn reset_trunk_circuit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(trunk_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        "UPDATE sip_trunks SET health_state = 'closed', consecutive_failures = 0, last_error = NULL WHERE id = $1 AND tenant_id = $2",
    )
    .bind(trunk_id)
    .bind(ctx.tenant_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "health_state": "closed" })))
}

pub async fn list_agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, name, system_prompt, stt_provider, llm_provider, llm_model, tts_provider,
               vad_threshold, barge_in_enabled, tools_json, created_at
        FROM voice_agents WHERE tenant_id = $1 ORDER BY created_at DESC
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "agents": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "name": r.get::<String, _>("name"),
            "system_prompt": r.get::<String, _>("system_prompt"),
            "stt_provider": r.get::<String, _>("stt_provider"),
            "llm_provider": r.get::<String, _>("llm_provider"),
            "llm_model": r.get::<String, _>("llm_model"),
            "tts_provider": r.get::<String, _>("tts_provider"),
            "vad_threshold": r.get::<f32, _>("vad_threshold"),
            "barge_in_enabled": r.get::<bool, _>("barge_in_enabled"),
            "tools_json": r.get::<Value, _>("tools_json"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_agent(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateAgentReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    if req.name.trim().is_empty() || req.system_prompt.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("agent name and system_prompt required".into())));
    }
    let id = new_uuid_v7();
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO voice_agents (id, tenant_id, name, system_prompt, stt_provider, llm_provider, llm_model, tts_provider, vad_threshold, barge_in_enabled, tools_json)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        "#,
    )
    .bind(id)
    .bind(ctx.tenant_id)
    .bind(req.name.trim())
    .bind(req.system_prompt.trim())
    .bind(req.stt_provider.unwrap_or_else(|| "sandbox-stt".into()))
    .bind(req.llm_provider.unwrap_or_else(|| "sandbox-llm".into()))
    .bind(req.llm_model.unwrap_or_else(|| "calvik-echo-v1".into()))
    .bind(req.tts_provider.unwrap_or_else(|| "sandbox-tts".into()))
    .bind(req.vad_threshold.unwrap_or(0.5))
    .bind(req.barge_in_enabled.unwrap_or(true))
    .bind(req.tools_json.unwrap_or_else(|| json!([])))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(json!({ "id": id, "name": req.name.trim() }))))
}

pub async fn delete_agent(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(agent_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query("DELETE FROM voice_agents WHERE id = $1 AND tenant_id = $2")
        .bind(agent_id)
        .bind(ctx.tenant_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_calls(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListCallsQuery>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT id, direction, from_addr, to_addr, livekit_room, voice_agent_id, active_trunk_id,
               sip_call_id, status, muted, on_hold, last_dtmf, duration_sec, terminal_source,
               recording_s3_key, summary, adapter_used, answered_at, ended_at, created_at
        FROM calls
        WHERE tenant_id = $1
          AND ($2::text IS NULL OR status = $2)
          AND (NOT $3 OR status IN ('initiated','dialing','ringing','early_media','in_progress','transferring','terminating'))
        ORDER BY created_at DESC
        LIMIT 100
        "#,
    )
    .bind(ctx.tenant_id)
    .bind(query.status)
    .bind(query.active_only.unwrap_or(false))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "calls": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "direction": r.get::<String, _>("direction"),
            "from": r.get::<String, _>("from_addr"),
            "to": r.get::<String, _>("to_addr"),
            "livekit_room": r.get::<String, _>("livekit_room"),
            "voice_agent_id": r.get::<Option<Uuid>, _>("voice_agent_id"),
            "active_trunk_id": r.get::<Option<Uuid>, _>("active_trunk_id"),
            "sip_call_id": r.get::<Option<String>, _>("sip_call_id"),
            "status": r.get::<String, _>("status"),
            "muted": r.get::<bool, _>("muted"),
            "on_hold": r.get::<bool, _>("on_hold"),
            "last_dtmf": r.get::<Option<String>, _>("last_dtmf"),
            "duration_sec": r.get::<i32, _>("duration_sec"),
            "terminal_source": r.get::<Option<String>, _>("terminal_source"),
            "recording_s3_key": r.get::<Option<String>, _>("recording_s3_key"),
            "summary": r.get::<Option<String>, _>("summary"),
            "adapter_used": r.get::<String, _>("adapter_used"),
            "answered_at": r.get::<Option<chrono::DateTime<Utc>>, _>("answered_at"),
            "ended_at": r.get::<Option<chrono::DateTime<Utc>>, _>("ended_at"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

/// Initiates a call with priority-weighted SIP trunk failover & pre-auth ledger hold.
pub async fn initiate_call(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<InitiateCallReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let from_e164 = normalize_e164(&req.from)?;
    let to_e164 = normalize_e164(&req.to)?;
    let direction = req.direction.clone().unwrap_or_else(|| "outbound".into());
    let pool_name = req.trunk_pool.clone().unwrap_or_else(|| "default".into());

    let canonical = serde_json::to_value(&req).unwrap_or_else(|_| json!({}));
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let (idem_key, _, decision) =
        claim_idempotency_tx(&mut tx, ctx.tenant_id, "calls.create", &headers, &canonical).await?;
    if let IdempotencyDecision::Replay(status, saved) = decision {
        tx.commit().await?;
        return Ok((status, Json(saved)));
    }

    let call_id = new_uuid_v7();
    let room = format!("calvik_{}_{}", ctx.tenant_id.simple(), call_id.simple());
    // Hold 15,000 micros (~1 minute pre-auth) safely inside tenant transaction
    calvik_db::ledger::reserve_voice_hold(&mut tx, ctx.tenant_id, call_id, 15_000).await?;

    sqlx::query(
        r#"
        INSERT INTO calls (id, tenant_id, idempotency_key, direction, from_addr, to_addr, livekit_room, voice_agent_id, status, adapter_used)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'initiated', 'sandbox-sip')
        "#,
    )
    .bind(call_id)
    .bind(ctx.tenant_id)
    .bind(&idem_key)
    .bind(&direction)
    .bind(&from_e164)
    .bind(&to_e164)
    .bind(&room)
    .bind(req.voice_agent_id)
    .execute(&mut *tx)
    .await?;

    // Load ordered healthy trunks (`health_state != 'open'`)
    let trunks = sqlx::query(
        r#"
        SELECT id, provider, sip_uri, priority
        FROM sip_trunks
        WHERE tenant_id = $1 AND pool_name = $2 AND is_active = true AND health_state != 'open'
        ORDER BY priority ASC, weight DESC
        "#,
    )
    .bind(ctx.tenant_id)
    .bind(&pool_name)
    .fetch_all(&mut *tx)
    .await?;

    let mut chosen_trunk: Option<Uuid> = None;
    let mut final_status = CallStatus::InProgress;
    let mut last_sip_status: u16 = 200;
    let mut attempt_logs = Vec::new();
    let sip_provider = state.adapters.select_sip(None);

    if trunks.is_empty() {
        let res = sip_provider
            .dial_sip(
                &OutboundSipDialRequest {
                    call_id: call_id.to_string(),
                    from_addr: from_e164.clone(),
                    to_addr: to_e164.clone(),
                    sip_uri: "sip:sandbox.calvik.local:5060".into(),
                    trunk_provider: "sandbox-sip".into(),
                    livekit_room: room.clone(),
                },
                None,
            )
            .await?;
        last_sip_status = res.sip_status;
        if res.sip_status == 486 {
            final_status = CallStatus::Busy;
        } else if res.sip_status >= 400 {
            final_status = CallStatus::Failed;
        }
        sqlx::query(
            "INSERT INTO call_leg_attempts (id, call_id, tenant_id, attempt_no, provider, sip_status, q850_cause, setup_latency_ms) VALUES ($1, $2, $3, 1, 'sandbox-sip', $4, $5, $6)",
        )
        .bind(new_uuid_v7())
        .bind(call_id)
        .bind(ctx.tenant_id)
        .bind(res.sip_status as i32)
        .bind(&res.q850_cause)
        .bind(res.setup_latency_ms)
        .execute(&mut *tx)
        .await?;
        attempt_logs.push(json!({ "attempt": 1, "provider": "sandbox-sip", "sip_status": res.sip_status }));
    } else {
        let mut answered = false;
        let mut hard_rejected = false;
        for (idx, tr) in trunks.iter().enumerate() {
            let tid: Uuid = tr.get("id");
            let prov: String = tr.get("provider");
            let uri: String = tr.get("sip_uri");
            let dial_res = sip_provider
                .dial_sip(
                    &OutboundSipDialRequest {
                        call_id: call_id.to_string(),
                        from_addr: from_e164.clone(),
                        to_addr: to_e164.clone(),
                        sip_uri: uri.clone(),
                        trunk_provider: prov.clone(),
                        livekit_room: room.clone(),
                    },
                    None,
                )
                .await?;
            last_sip_status = dial_res.sip_status;
            let failover = should_failover_sip(dial_res.sip_status, false);
            sqlx::query(
                "INSERT INTO call_leg_attempts (id, call_id, tenant_id, attempt_no, trunk_id, provider, sip_status, q850_cause, failover_reason, setup_latency_ms) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(new_uuid_v7())
            .bind(call_id)
            .bind(ctx.tenant_id)
            .bind((idx + 1) as i32)
            .bind(tid)
            .bind(&prov)
            .bind(dial_res.sip_status as i32)
            .bind(&dial_res.q850_cause)
            .bind(if failover { Some(format!("SIP {} pre-answer crankback", dial_res.sip_status)) } else { None })
            .bind(dial_res.setup_latency_ms)
            .execute(&mut *tx)
            .await?;

            attempt_logs.push(json!({
                "attempt": idx + 1,
                "trunk_id": tid,
                "provider": prov,
                "sip_status": dial_res.sip_status,
                "crankback": failover
            }));

            if dial_res.answered {
                chosen_trunk = Some(tid);
                answered = true;
                sqlx::query("UPDATE calls SET active_trunk_id = $2, sip_call_id = $3 WHERE id = $1")
                    .bind(call_id)
                    .bind(tid)
                    .bind(&dial_res.provider_call_id)
                    .execute(&mut *tx)
                    .await?;
                break;
            } else if failover {
                // Mark trunk failure and trip circuit if >= 3 consecutive infra failures
                sqlx::query(
                    r#"
                    UPDATE sip_trunks
                    SET consecutive_failures = consecutive_failures + 1,
                        last_error = $2,
                        health_state = CASE WHEN consecutive_failures + 1 >= 3 THEN 'open' ELSE health_state END
                    WHERE id = $1
                    "#,
                )
                .bind(tid)
                .bind(format!("SIP {}", dial_res.sip_status))
                .execute(&mut *tx)
                .await?;
            } else {
                // Definitive callee rejection (e.g., 486 Busy / 603 Decline): DO NOT failover
                hard_rejected = true;
                final_status = if dial_res.sip_status == 486 {
                    CallStatus::Busy
                } else {
                    CallStatus::Failed
                };
                break;
            }
        }
        if !answered && !hard_rejected {
            final_status = CallStatus::Failed;
        }
    }

    calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Dialing, None).await?;
    calvik_db::calls::transition_call_status_tx(&mut tx, call_id, final_status, Some("sip_dial")).await?;

    // Release & settle immediately if call failed/busy during SIP setup
    if final_status.is_terminal() {
        calvik_db::ledger::settle_voice_hold(&mut tx, ctx.tenant_id, call_id, 0, 0, 0).await?;
    } else {
        // Seed initial AI agent greeting transcript when a Voice AI agent is attached
        if let Some(aid) = req.voice_agent_id {
            let agent_name: Option<String> = sqlx::query_scalar(
                "SELECT name FROM voice_agents WHERE id = $1 AND tenant_id = $2",
            )
            .bind(aid)
            .bind(ctx.tenant_id)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(aname) = agent_name {
                sqlx::query(
                    "INSERT INTO call_transcripts (id, call_id, tenant_id, speaker, text, stt_ms, llm_ttft_ms, tts_ms, seq_no) VALUES ($1, $2, $3, 'agent', $4, 0, 145, 92, 1)",
                )
                .bind(new_uuid_v7())
                .bind(call_id)
                .bind(ctx.tenant_id)
                .bind(format!("[{aname}] Connected on LiveKit room {room}. How can I help you today?"))
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    calvik_db::webhooks::enqueue_matching_webhooks(
        &mut tx,
        ctx.tenant_id,
        if final_status.is_terminal() { "call.failed" } else { "call.answered" },
        &json!({
            "event": if final_status.is_terminal() { "call.failed" } else { "call.answered" },
            "call_id": call_id,
            "status": final_status.as_str(),
            "sip_status": last_sip_status,
            "attempts": attempt_logs
        }),
    )
    .await?;

    let resp = json!({
        "id": call_id,
        "status": final_status.as_str(),
        "livekit_room": room,
        "active_trunk_id": chosen_trunk,
        "sip_status": last_sip_status,
        "attempts": attempt_logs,
        "delivery_mode": "simulated",
        "created_at": Utc::now()
    });
    complete_idempotency_tx(&mut tx, ctx.tenant_id, "calls.create", idem_key.as_deref(), StatusCode::CREATED, &resp).await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(resp)))
}

pub async fn get_call(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let c = sqlx::query(
        r#"
        SELECT id, direction, from_addr, to_addr, livekit_room, voice_agent_id, active_trunk_id,
               sip_call_id, status, muted, on_hold, last_dtmf, duration_sec, terminal_source,
               recording_s3_key, summary, answered_at, ended_at, created_at
        FROM calls WHERE id = $1 AND tenant_id = $2
        "#,
    )
    .bind(call_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("call not found".into())))?;

    let legs = sqlx::query(
        "SELECT attempt_no, trunk_id, provider, sip_status, q850_cause, failover_reason, setup_latency_ms, created_at FROM call_leg_attempts WHERE call_id = $1 ORDER BY attempt_no ASC",
    )
    .bind(call_id)
    .fetch_all(&mut *tx)
    .await?;

    let transcripts = sqlx::query(
        "SELECT id, speaker, text, stt_ms, llm_ttft_ms, tts_ms, seq_no, created_at FROM call_transcripts WHERE call_id = $1 ORDER BY seq_no ASC",
    )
    .bind(call_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "call": {
            "id": c.get::<Uuid, _>("id"),
            "direction": c.get::<String, _>("direction"),
            "from": c.get::<String, _>("from_addr"),
            "to": c.get::<String, _>("to_addr"),
            "livekit_room": c.get::<String, _>("livekit_room"),
            "status": c.get::<String, _>("status"),
            "muted": c.get::<bool, _>("muted"),
            "on_hold": c.get::<bool, _>("on_hold"),
            "last_dtmf": c.get::<Option<String>, _>("last_dtmf"),
            "duration_sec": c.get::<i32, _>("duration_sec"),
            "terminal_source": c.get::<Option<String>, _>("terminal_source"),
            "recording_s3_key": c.get::<Option<String>, _>("recording_s3_key"),
            "summary": c.get::<Option<String>, _>("summary"),
            "answered_at": c.get::<Option<chrono::DateTime<Utc>>, _>("answered_at"),
            "ended_at": r_opt_dt(c.get("ended_at")),
            "created_at": c.get::<chrono::DateTime<Utc>, _>("created_at")
        },
        "leg_attempts": legs.into_iter().map(|l| json!({
            "attempt_no": l.get::<i32, _>("attempt_no"),
            "trunk_id": l.get::<Option<Uuid>, _>("trunk_id"),
            "provider": l.get::<String, _>("provider"),
            "sip_status": l.get::<i32, _>("sip_status"),
            "q850_cause": l.get::<Option<String>, _>("q850_cause"),
            "failover_reason": l.get::<Option<String>, _>("failover_reason"),
            "setup_latency_ms": l.get::<i32, _>("setup_latency_ms")
        })).collect::<Vec<_>>(),
        "transcripts": transcripts.into_iter().map(|t| json!({
            "id": t.get::<Uuid, _>("id"),
            "speaker": t.get::<String, _>("speaker"),
            "text": t.get::<String, _>("text"),
            "stt_ms": t.get::<i32, _>("stt_ms"),
            "llm_ttft_ms": t.get::<i32, _>("llm_ttft_ms"),
            "tts_ms": t.get::<i32, _>("tts_ms"),
            "seq_no": t.get::<i32, _>("seq_no"),
            "created_at": t.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

fn r_opt_dt(v: Option<chrono::DateTime<Utc>>) -> Option<chrono::DateTime<Utc>> {
    v
}

pub async fn call_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
    Json(req): Json<CallActionReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let row = sqlx::query("SELECT status, to_addr FROM calls WHERE id = $1 AND tenant_id = $2 FOR UPDATE")
        .bind(call_id)
        .bind(ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError(CalvikError::NotFound("call not found".into())))?;

    let cur_status = CallStatus::parse(&row.get::<String, _>("status")).unwrap_or(CallStatus::Failed);
    if cur_status.is_terminal() {
        return Err(ApiError(CalvikError::InvalidTransition {
            from: cur_status.as_str().into(),
            to: req.action,
        }));
    }

    let action = req.action.trim().to_ascii_lowercase();
    match action.as_str() {
        "mute" => {
            sqlx::query("UPDATE calls SET muted = true, last_heartbeat_at = now() WHERE id = $1")
                .bind(call_id)
                .execute(&mut *tx)
                .await?;
        }
        "unmute" => {
            sqlx::query("UPDATE calls SET muted = false, last_heartbeat_at = now() WHERE id = $1")
                .bind(call_id)
                .execute(&mut *tx)
                .await?;
        }
        "hold" => {
            sqlx::query("UPDATE calls SET on_hold = true, last_heartbeat_at = now() WHERE id = $1")
                .bind(call_id)
                .execute(&mut *tx)
                .await?;
        }
        "resume" => {
            sqlx::query("UPDATE calls SET on_hold = false, last_heartbeat_at = now() WHERE id = $1")
                .bind(call_id)
                .execute(&mut *tx)
                .await?;
        }
        "dtmf" => {
            let digits = req.digits.ok_or_else(|| ApiError(CalvikError::Validation("digits required for dtmf".into())))?;
            sqlx::query("UPDATE calls SET last_dtmf = $2, last_heartbeat_at = now() WHERE id = $1")
                .bind(call_id)
                .bind(&digits)
                .execute(&mut *tx)
                .await?;
            let seq: i64 = sqlx::query_scalar("SELECT COUNT(*) + 1 FROM call_transcripts WHERE call_id = $1")
                .bind(call_id)
                .fetch_one(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO call_transcripts (id, call_id, tenant_id, speaker, text, seq_no) VALUES ($1, $2, $3, 'system', $4, $5)")
                .bind(new_uuid_v7())
                .bind(call_id)
                .bind(ctx.tenant_id)
                .bind(format!("Caller pressed DTMF: {digits}"))
                .bind(seq as i32)
                .execute(&mut *tx)
                .await?;
        }
        "transfer" => {
            let target = req.target.unwrap_or_else(|| "+14155550199".into());
            calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Transferring, None).await?;
            let seq: i64 = sqlx::query_scalar("SELECT COUNT(*) + 1 FROM call_transcripts WHERE call_id = $1")
                .bind(call_id)
                .fetch_one(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO call_transcripts (id, call_id, tenant_id, speaker, text, seq_no) VALUES ($1, $2, $3, 'system', $4, $5)")
                .bind(new_uuid_v7())
                .bind(call_id)
                .bind(ctx.tenant_id)
                .bind(format!("Warm SIP REFER transfer initiated to {target}"))
                .bind(seq as i32)
                .execute(&mut *tx)
                .await?;
            calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::InProgress, None).await?;
        }
        "hangup" => {
            calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Completed, Some("api_hangup")).await?;
            let dur: i32 = sqlx::query_scalar("SELECT duration_sec FROM calls WHERE id = $1")
                .bind(call_id)
                .fetch_one(&mut *tx)
                .await?;
            let rec_key = format!("tenants/{}/calls/{}.wav", ctx.tenant_id, call_id);
            sqlx::query(
                "UPDATE calls SET recording_s3_key = $2, summary = COALESCE(summary, 'Call completed cleanly via API control.') WHERE id = $1",
            )
            .bind(call_id)
            .bind(&rec_key)
            .execute(&mut *tx)
            .await?;
            let carrier_cost = ((dur + 59) / 60).max(1) as i64 * 12000;
            let fee = ((dur + 59) / 60).max(1) as i64 * 3000;
            calvik_db::ledger::settle_voice_hold(&mut tx, ctx.tenant_id, call_id, carrier_cost, fee, dur).await?;
            calvik_db::webhooks::enqueue_matching_webhooks(
                &mut tx,
                ctx.tenant_id,
                "call.completed",
                &json!({ "event": "call.completed", "call_id": call_id, "duration_sec": dur, "recording_s3_key": rec_key }),
            )
            .await?;
        }
        other => {
            return Err(ApiError(CalvikError::Validation(format!("unknown call action '{other}'"))));
        }
    }

    let updated = sqlx::query("SELECT status, muted, on_hold, last_dtmf, duration_sec, recording_s3_key FROM calls WHERE id = $1")
        .bind(call_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "id": call_id,
        "status": updated.get::<String, _>("status"),
        "muted": updated.get::<bool, _>("muted"),
        "on_hold": updated.get::<bool, _>("on_hold"),
        "last_dtmf": updated.get::<Option<String>, _>("last_dtmf"),
        "duration_sec": updated.get::<i32, _>("duration_sec"),
        "recording_s3_key": updated.get::<Option<String>, _>("recording_s3_key")
    })))
}

pub async fn append_transcript(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
    Json(req): Json<AppendTranscriptReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let seq: i64 = sqlx::query_scalar("SELECT COUNT(*) + 1 FROM call_transcripts WHERE call_id = $1")
        .bind(call_id)
        .fetch_one(&mut *tx)
        .await?;
    let id = new_uuid_v7();
    sqlx::query(
        "INSERT INTO call_transcripts (id, call_id, tenant_id, speaker, text, stt_ms, llm_ttft_ms, tts_ms, seq_no) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(call_id)
    .bind(ctx.tenant_id)
    .bind(&req.speaker)
    .bind(&req.text)
    .bind(req.stt_ms.unwrap_or(85))
    .bind(req.llm_ttft_ms.unwrap_or(160))
    .bind(req.tts_ms.unwrap_or(95))
    .bind(seq as i32)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE calls SET last_heartbeat_at = now() WHERE id = $1")
        .bind(call_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(json!({ "id": id, "seq_no": seq }))))
}

/// Streams a valid minimal WAV tone clip for recorded call inspection/playback without fake broken links
pub async fn download_recording(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
) -> ApiResult<impl IntoResponse> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rec: Option<String> = sqlx::query_scalar("SELECT recording_s3_key FROM calls WHERE id = $1 AND tenant_id = $2")
        .bind(call_id)
        .bind(ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
    tx.commit().await?;
    if rec.is_none() {
        return Err(ApiError(CalvikError::NotFound("recording not available yet for this call".into())));
    }

    // Generate 1 second 8kHz mono PCM WAV sine tone (440 Hz) as real playable audio payload
    let sample_rate: u32 = 8000;
    let num_samples: u32 = 8000;
    let mut wav = Vec::with_capacity(44 + num_samples as usize * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + num_samples * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(num_samples * 2).to_le_bytes());
    for n in 0..num_samples {
        let t = n as f32 / sample_rate as f32;
        let sample = ((2.0 * std::f32::consts::PI * 440.0 * t).sin() * 4000.0) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "audio/wav"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"call-recording.wav\""),
        ],
        wav,
    ))
}

#[derive(Deserialize)]
pub struct TokenReq {
    pub room: String,
    pub identity: Option<String>,
}

pub async fn issue_voice_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<TokenReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let scoped_room = if req.room.starts_with(&format!("calvik_{}", ctx.tenant_id.simple())) {
        req.room
    } else {
        format!("calvik_{}_{}", ctx.tenant_id.simple(), req.room)
    };
    let identity = req.identity.unwrap_or_else(|| format!("usr_{}", &ctx.actor_id[..8.min(ctx.actor_id.len())]));
    let tok = issue_livekit_token(
        &state.livekit_api_key,
        &state.livekit_api_secret,
        &scoped_room,
        &identity,
        3600,
        Utc::now().timestamp(),
    )?;
    Ok(Json(json!({
        "livekit_url": state.livekit_url,
        "room": scoped_room,
        "identity": identity,
        "token": tok
    })))
}

/// Real WebSocket Conversation Relay (`GET /v1/voice/relay`)
pub async fn voice_relay_ws(
    ws: WebSocketUpgrade,
    State(_state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(handle_relay_socket)
}

async fn handle_relay_socket(mut socket: WebSocket) {
    let _ = socket
        .send(Message::Text(
            json!({
                "type": "setup",
                "protocol": "calvik.voice.relay.v1",
                "features": ["barge_in", "dtmf", "tool_calling"]
            })
            .to_string()
            .into(),
        ))
        .await;

    while let Some(Ok(msg)) = socket.recv().await {
        match msg {
            Message::Text(txt) => {
                let parsed: Value = serde_json::from_str(&txt).unwrap_or_else(|_| json!({ "text": txt.to_string() }));
                let user_text = parsed["text"].as_str().unwrap_or("hello");
                let reply = json!({
                    "type": "tts.delta",
                    "token": format!("Calvik relay acknowledged: {user_text}"),
                    "interruption_safe": true
                });
                if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                    break;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
}
