use crate::{
    auth::authenticate_tenant,
    error::{ApiError, ApiResult},
    middleware::{claim_idempotency_tx, complete_idempotency_tx, IdempotencyDecision},
    state::{ActiveRtpCapture, AppState, CapturedRtpAudio},
};
use calvik_adapters::mock::{decode_rtp_audio_payload, encode_pcm16_wav_8k};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        FromRequest, Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use calvik_adapters::OutboundSipDialRequest;
use calvik_core::crypto::{
    aws_sigv4_headers, issue_livekit_admin_token, issue_livekit_token, issue_temp_recording_token,
    issue_voice_relay_token, verify_temp_recording_token, verify_voice_relay_token,
    TempRecordingClaims, VoiceRelayClaims,
};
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

pub async fn delete_sip_trunk(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(trunk_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let deleted = sqlx::query(
        "DELETE FROM sip_trunks WHERE id = $1 AND tenant_id = $2 RETURNING id",
    )
    .bind(trunk_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    if deleted.is_none() {
        return Err(ApiError(CalvikError::NotFound("SIP trunk not found".into())));
    }
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "id": trunk_id })))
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

#[derive(Deserialize)]
pub struct TestAgentReq {
    pub message: String,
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
    let stt_provider = req.stt_provider
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError(CalvikError::Validation("stt_provider is required (e.g. deepgram or openai)".into())))?;
    let llm_provider = req.llm_provider
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError(CalvikError::Validation("llm_provider is required (e.g. openai)".into())))?;
    let llm_model = req.llm_model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError(CalvikError::Validation("llm_model is required (e.g. gpt-4o-mini)".into())))?;
    let tts_provider = req.tts_provider
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError(CalvikError::Validation("tts_provider is required (e.g. elevenlabs or openai)".into())))?;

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
    .bind(stt_provider)
    .bind(llm_provider)
    .bind(llm_model)
    .bind(tts_provider)
    .bind(req.vad_threshold.unwrap_or(0.5))
    .bind(req.barge_in_enabled.unwrap_or(true))
    .bind(req.tools_json.unwrap_or_else(|| json!([])))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(json!({ "id": id, "name": req.name.trim() }))))
}

/// Runs a live LLM turn for a configured Voice AI Agent using the tenant's encrypted Vault key (or OPENAI_API_KEY env).
pub async fn test_agent_turn(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(agent_id): Path<Uuid>,
    Json(req): Json<TestAgentReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    if req.message.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("message is required".into())));
    }

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let ag = sqlx::query(
        "SELECT name, system_prompt, llm_provider, llm_model FROM voice_agents WHERE id = $1 AND tenant_id = $2",
    )
    .bind(agent_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("voice agent not found".into())))?;

    let llm_provider: String = ag.get("llm_provider");
    let llm_model: String = ag.get("llm_model");
    let system_prompt: String = ag.get("system_prompt");

    if llm_provider == "mock" || llm_provider == "sandbox" {
        tx.commit().await?;
        if !state.mock_allowed() {
            return Err(ApiError(CalvikError::Provider(
                "mock AI agent provider is disabled in production mode".into(),
            )));
        }
        let msg_lower = req.message.trim().to_ascii_lowercase();
        let (reply, tool_called) = if msg_lower.contains("handoff") || msg_lower.contains("human") {
            (
                "Transferring you to a human specialist now. [SIMULATED: NO EXTERNAL AI API USED]".to_string(),
                Some("agent.handoff".to_string()),
            )
        } else if msg_lower.contains("order") || msg_lower.contains("status") {
            (
                "Checked order status via local tool: status is shipped. [SIMULATED: NO EXTERNAL AI API USED]".to_string(),
                Some("lookup_order".to_string()),
            )
        } else {
            (
                format!(
                    "[SIMULATED: NO EXTERNAL AI API USED] ({llm_model}) Acknowledged '{}'. System prompt active.",
                    req.message.trim()
                ),
                None,
            )
        };
        return Ok(Json(json!({
            "agent_id": agent_id,
            "provider": llm_provider,
            "model": llm_model,
            "provider_mode": "simulated",
            "tool_called": tool_called,
            "reply": reply,
            "latency_ms": 4
        })));
    }

    let keyring = state.keyring.read().await;
    let vault_creds = calvik_db::vault::get_active_provider_credentials(&mut tx, &keyring, ctx.tenant_id, Some("ai"), Some(&llm_provider))
        .await?
        .or(calvik_db::vault::get_active_provider_credentials(&mut tx, &keyring, ctx.tenant_id, None, Some(&llm_provider)).await?);
    drop(keyring);
    tx.commit().await?;

    let api_key = vault_creds
        .as_ref()
        .and_then(|(_, v)| v.get("api_key").and_then(|k| k.as_str()).map(str::to_string))
        .or_else(|| std::env::var("OPENAI_API_KEY").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ApiError(CalvikError::Provider(format!(
                "no '{llm_provider}' API key configured in Providers Vault (/providers) or OPENAI_API_KEY environment variable"
            )))
        })?;

    if llm_provider != "openai" {
        return Err(ApiError(CalvikError::Provider(format!(
            "unsupported LLM provider '{llm_provider}'; configure 'openai' in Providers Vault (/providers)"
        ))));
    }

    let t0 = std::time::Instant::now();
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ApiError(CalvikError::Internal(e.to_string())))?;

    let resp = http
        .post("https://api.openai.com/v1/chat/completions")
        .bearer_auth(&api_key)
        .json(&json!({
            "model": llm_model,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": req.message.trim() }
            ]
        }))
        .send()
        .await
        .map_err(|e| ApiError(CalvikError::Provider(format!("OpenAI HTTP failure: {e}"))))?;

    let code = resp.status().as_u16();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if code >= 400 {
        return Err(ApiError(CalvikError::Provider(format!("OpenAI HTTP {code}: {body}"))));
    }
    let reply = body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let ttft_ms = t0.elapsed().as_millis() as i64;

    Ok(Json(json!({
        "agent_id": agent_id,
        "provider": llm_provider,
        "model": llm_model,
        "reply": reply,
        "latency_ms": ttft_ms
    })))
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
    // Load ordered healthy trunks (`health_state != 'open'`) before touching wallet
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

    if trunks.is_empty() {
        return Err(ApiError(CalvikError::Provider(format!(
            "no active healthy SIP trunks in pool '{pool_name}'; configure a SIP trunk on /voice"
        ))));
    }

    // Hold 15,000 micros (~1 minute pre-auth) safely inside tenant transaction
    calvik_db::ledger::reserve_voice_hold(&mut tx, ctx.tenant_id, call_id, 15_000).await?;

    let initial_adapter = trunks[0].get::<String, _>("provider");
    sqlx::query(
        r#"
        INSERT INTO calls (id, tenant_id, idempotency_key, direction, from_addr, to_addr, livekit_room, voice_agent_id, status, adapter_used)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'initiated', $9)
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
    .bind(&initial_adapter)
    .execute(&mut *tx)
    .await?;

    let mut chosen_trunk: Option<Uuid> = None;
    let mut final_status = CallStatus::InProgress;
    let mut last_sip_status: u16 = 502;
    let mut attempt_logs = Vec::new();
    let mut answered = false;
    let mut hard_rejected = false;
    let mut dial_delivery_mode: Option<String> = None;
    let mut local_rtp_port: Option<u16> = None;
    let mut remote_rtp_addr: Option<String> = None;
    let mut rtp_packets_initial = 0usize;
    let mut captured_dial_socket: Option<(std::sync::Arc<tokio::net::UdpSocket>, Vec<i16>)> = None;

    for (idx, tr) in trunks.iter().enumerate() {
        let tid: Uuid = tr.get("id");
        let prov: String = tr.get("provider");
        let uri: String = tr.get("sip_uri");

        let keyring = state.keyring.read().await;
        let creds = calvik_db::vault::get_active_provider_credentials(&mut tx, &keyring, ctx.tenant_id, Some("voice"), Some(&prov))
            .await?
            .map(|(_, v)| v);
        drop(keyring);

        let sip_provider = state.adapters.select_sip(Some(&prov))?;
        let cred_val = if prov == "mock" || prov == "sandbox" {
            creds.unwrap_or_else(|| json!({}))
        } else {
            creds.ok_or_else(|| {
                ApiError(CalvikError::Provider(format!(
                    "missing encrypted voice credentials in Providers Vault (/providers) for SIP provider '{prov}'"
                )))
            })?
        };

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
                Some(&cred_val),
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
            dial_delivery_mode = Some(dial_res.delivery_mode.clone());
            local_rtp_port = dial_res.local_rtp_port;
            remote_rtp_addr = dial_res.remote_rtp_addr.clone();
            rtp_packets_initial = dial_res.rtp_packets_received;
            if let Some(sock) = dial_res.rtp_socket {
                captured_dial_socket = Some((sock, dial_res.initial_pcm_samples));
            }
            sqlx::query("UPDATE calls SET active_trunk_id = $2, sip_call_id = $3, adapter_used = $4 WHERE id = $1")
                .bind(call_id)
                .bind(tid)
                .bind(&dial_res.provider_call_id)
                .bind(&prov)
                .execute(&mut *tx)
                .await?;
            break;
        } else if failover {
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
        final_status = if last_sip_status == 480 {
            CallStatus::NoAnswer
        } else {
            CallStatus::Failed
        };
    }

    calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Dialing, None).await?;
    calvik_db::calls::transition_call_status_tx(&mut tx, call_id, final_status, Some("sip_dial")).await?;

    // Release & settle immediately if call failed/busy during SIP setup
    if final_status.is_terminal() {
        calvik_db::ledger::settle_voice_hold(&mut tx, ctx.tenant_id, call_id, 0, 0, 0).await?;
    }

    let delivery_mode = dial_delivery_mode.unwrap_or_else(|| {
        if initial_adapter == "mock" || initial_adapter == "sandbox" {
            "simulated".into()
        } else {
            "live_carrier".into()
        }
    });

    calvik_db::webhooks::enqueue_matching_webhooks(
        &mut tx,
        ctx.tenant_id,
        if final_status.is_terminal() { "call.failed" } else { "call.answered" },
        &json!({
            "event": if final_status.is_terminal() { "call.failed" } else { "call.answered" },
            "call_id": call_id,
            "status": final_status.as_str(),
            "sip_status": last_sip_status,
            "delivery_mode": delivery_mode,
            "attempts": attempt_logs
        }),
    )
    .await?;

    let livekit_synced = if answered {
        livekit_twirp_call(&state, "CreateRoom", json!({ "name": room, "empty_timeout": 300 }))
            .await
            .is_ok()
    } else {
        false
    };

    let rtp_capture_active = if let (Some((sock, initial_pcm)), Some(port)) = (captured_dial_socket, local_rtp_port) {
        let capture = spawn_rtp_capture(sock, initial_pcm, rtp_packets_initial, port, remote_rtp_addr.clone());
        state.rtp_captures.lock().await.insert(call_id, capture);
        true
    } else {
        false
    };

    let resp = json!({
        "id": call_id,
        "status": final_status.as_str(),
        "livekit_room": room,
        "livekit_synced": livekit_synced,
        "active_trunk_id": chosen_trunk,
        "sip_status": last_sip_status,
        "attempts": attempt_logs,
        "delivery_mode": delivery_mode,
        "local_rtp_port": local_rtp_port,
        "remote_rtp_addr": remote_rtp_addr,
        "rtp_capture_active": rtp_capture_active,
        "rtp_packets_received": rtp_packets_initial,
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
            let target_raw = req.target.ok_or_else(|| {
                ApiError(CalvikError::Validation("target phone number required for transfer".into()))
            })?;
            let target = normalize_e164(&target_raw)?;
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
        "conference" => {
            let conf_name = req.target.unwrap_or_else(|| format!("Call Conference {call_id}"));
            let conf_id = new_uuid_v7();
            let conf_room = format!("calvik_{}_conf_{}", ctx.tenant_id.simple(), conf_id.simple());
            sqlx::query(
                "INSERT INTO conferences (id, tenant_id, friendly_name, livekit_room, status) VALUES ($1, $2, $3, $4, 'active')",
            )
            .bind(conf_id)
            .bind(ctx.tenant_id)
            .bind(&conf_name)
            .bind(&conf_room)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO conference_participants (id, conference_id, tenant_id, identity, phone_number, call_id, status) VALUES ($1, $2, $3, $4, $5, $6, 'joined')",
            )
            .bind(new_uuid_v7())
            .bind(conf_id)
            .bind(ctx.tenant_id)
            .bind(format!("call_{call_id}"))
            .bind(row.get::<String, _>("to_addr"))
            .bind(call_id)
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
                .bind(format!("Call bridged into conference {conf_id} (room {conf_room})"))
                .bind(seq as i32)
                .execute(&mut *tx)
                .await?;
        }
        "hangup" => {
            calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Completed, Some("api_hangup")).await?;
            let dur: i32 = sqlx::query_scalar("SELECT duration_sec FROM calls WHERE id = $1")
                .bind(call_id)
                .fetch_one(&mut *tx)
                .await?;
            let captured = finalize_rtp_capture(&state, call_id).await;
            let (stored_key, captured_bytes, rtp_pkts, rtp_samples) = match captured {
                Some(cap) if cap.packets_received > 0 && !cap.pcm_samples.is_empty() => {
                    let rec_key = format!("tenants/{}/calls/{}.wav", ctx.tenant_id, call_id);
                    let wav_bytes = encode_pcm16_wav_8k(&cap.pcm_samples);
                    let uploaded = s3_put_object(&rec_key, &wav_bytes).await.is_ok();
                    let key = if uploaded { Some(rec_key) } else { None };
                    (key, wav_bytes.len(), cap.packets_received, cap.pcm_samples.len())
                }
                Some(cap) => (None, 0, cap.packets_received, cap.pcm_samples.len()),
                None => (None, 0, 0, 0),
            };
            sqlx::query(
                "UPDATE calls SET recording_s3_key = COALESCE($2, recording_s3_key), summary = COALESCE(summary, $3) WHERE id = $1",
            )
            .bind(call_id)
            .bind(stored_key.as_deref())
            .bind(if stored_key.is_some() {
                format!("Call completed cleanly via API control ({rtp_pkts} RTP packets, {rtp_samples} PCM samples captured).")
            } else {
                "Call completed cleanly via API control (no inbound RTP audio stream captured).".to_string()
            })
            .execute(&mut *tx)
            .await?;
            let carrier_cost = ((dur + 59) / 60).max(1) as i64 * 12000;
            let fee = ((dur + 59) / 60).max(1) as i64 * 3000;
            calvik_db::ledger::settle_voice_hold(&mut tx, ctx.tenant_id, call_id, carrier_cost, fee, dur).await?;
            calvik_db::webhooks::enqueue_matching_webhooks(
                &mut tx,
                ctx.tenant_id,
                "call.completed",
                &json!({ "event": "call.completed", "call_id": call_id, "duration_sec": dur, "recording_s3_key": stored_key, "rtp_packets_captured": rtp_pkts }),
            )
            .await?;
            if let Some(ref rk) = stored_key {
                calvik_db::webhooks::enqueue_matching_webhooks(
                    &mut tx,
                    ctx.tenant_id,
                    "recording.ready",
                    &json!({
                        "event": "recording.ready",
                        "call_id": call_id,
                        "recording_s3_key": rk,
                        "bytes": captured_bytes,
                        "capture_source": "negotiated_rtp_stream",
                        "rtp_packets": rtp_pkts,
                        "pcm_samples": rtp_samples
                    }),
                )
                .await?;
            }
            let room_to_close: String = sqlx::query_scalar("SELECT livekit_room FROM calls WHERE id = $1")
                .bind(call_id)
                .fetch_one(&mut *tx)
                .await?;
            let _ = livekit_twirp_call(&state, "DeleteRoom", json!({ "room": room_to_close })).await;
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
    let exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM calls WHERE id = $1 AND tenant_id = $2",
    )
    .bind(call_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    if exists.is_none() {
        return Err(ApiError(CalvikError::NotFound("call not found".into())));
    }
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
    .bind(req.stt_ms.unwrap_or(0))
    .bind(req.llm_ttft_ms.unwrap_or(0))
    .bind(req.tts_ms.unwrap_or(0))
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

pub(crate) fn resolve_s3_config_with<F>(get_env: F) -> ApiResult<(String, String, String, String, String)>
where
    F: Fn(&str) -> Option<String>,
{
    let env_val = |k: &str| get_env(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let calvik_env = env_val("CALVIK_ENV").unwrap_or_else(|| "development".into());
    let is_prod = calvik_core::security::is_production_env(&calvik_env);

    let endpoint = env_val("S3_ENDPOINT")
        .ok_or_else(|| ApiError(CalvikError::Internal("S3_ENDPOINT is not configured".into())))?;
    let bucket = env_val("S3_BUCKET")
        .ok_or_else(|| ApiError(CalvikError::Internal("S3_BUCKET is not configured".into())))?;
    let access_key = if is_prod {
        let ak = env_val("S3_ACCESS_KEY").ok_or_else(|| {
            ApiError(CalvikError::Internal(
                "S3_ACCESS_KEY is required in production".into(),
            ))
        })?;
        calvik_core::security::validate_production_secret("S3_ACCESS_KEY", &ak, &["calvikadmin"])?;
        ak
    } else {
        env_val("S3_ACCESS_KEY").unwrap_or_else(|| "calvikadmin".into())
    };
    let secret_key = if is_prod {
        let sk = env_val("S3_SECRET_KEY").ok_or_else(|| {
            ApiError(CalvikError::Internal(
                "S3_SECRET_KEY is required in production".into(),
            ))
        })?;
        calvik_core::security::validate_production_secret(
            "S3_SECRET_KEY",
            &sk,
            &["calvikadminsecret"],
        )?;
        sk
    } else {
        env_val("S3_SECRET_KEY").unwrap_or_else(|| "calvikadminsecret".into())
    };
    let region = env_val("S3_REGION").unwrap_or_else(|| "us-east-1".into());
    Ok((
        endpoint.trim_end_matches('/').to_string(),
        bucket.trim_matches('/').to_string(),
        access_key,
        secret_key,
        region,
    ))
}

fn s3_config() -> ApiResult<(String, String, String, String, String)> {
    resolve_s3_config_with(|k| std::env::var(k).ok())
}

async fn s3_signed_request(
    method: reqwest::Method,
    path: &str,
    payload: &[u8],
) -> ApiResult<reqwest::Response> {
    let (endpoint, _, ak, sk, region) = s3_config()?;
    let url = format!("{endpoint}{path}");
    let parsed = url::Url::parse(&url)
        .map_err(|e| ApiError(CalvikError::Internal(format!("invalid S3 URL: {e}"))))?;
    let host = match parsed.port() {
        Some(p) => format!("{}:{}", parsed.host_str().unwrap_or("127.0.0.1"), p),
        None => parsed.host_str().unwrap_or("127.0.0.1").to_string(),
    };
    let sig_hdrs = aws_sigv4_headers(method.as_str(), &host, path, &region, &ak, &sk, payload)?;
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
    let mut builder = http.request(method, &url).body(payload.to_vec());
    for (k, v) in sig_hdrs {
        builder = builder.header(k, v);
    }
    builder.send().await.map_err(|e| {
        tracing::error!(detail = %e, "S3 HTTP request failed");
        ApiError(CalvikError::Provider("S3 storage request failed".into()))
    })
}

async fn s3_put_object(s3_key: &str, bytes: &[u8]) -> ApiResult<()> {
    let (_, bucket, _, _, _) = s3_config()?;
    let obj_path = format!("/{bucket}/{}", s3_key.trim_start_matches('/'));
    let resp = s3_signed_request(reqwest::Method::PUT, &obj_path, bytes).await?;
    if resp.status().as_u16() == 404 {
        let bucket_path = format!("/{bucket}");
        let _ = s3_signed_request(reqwest::Method::PUT, &bucket_path, b"").await;
        let retry = s3_signed_request(reqwest::Method::PUT, &obj_path, bytes).await?;
        if !retry.status().is_success() {
            return Err(ApiError(CalvikError::Provider(format!(
                "S3 upload failed (HTTP {})",
                retry.status().as_u16()
            ))));
        }
        return Ok(());
    }
    if !resp.status().is_success() {
        return Err(ApiError(CalvikError::Provider(format!(
            "S3 upload failed (HTTP {})",
            resp.status().as_u16()
        ))));
    }
    Ok(())
}

async fn s3_get_object(s3_key: &str) -> ApiResult<Vec<u8>> {
    let (_, bucket, _, _, _) = s3_config()?;
    let obj_path = format!("/{bucket}/{}", s3_key.trim_start_matches('/'));
    let resp = s3_signed_request(reqwest::Method::GET, &obj_path, b"").await?;
    if !resp.status().is_success() {
        return Err(ApiError(CalvikError::NotFound(format!(
            "recording object '{s3_key}' not found in S3 (HTTP {})",
            resp.status().as_u16()
        ))));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ApiError(CalvikError::Provider(format!("S3 read error: {e}"))))?;
    Ok(bytes.to_vec())
}

async fn s3_delete_object(s3_key: &str) -> ApiResult<()> {
    let (_, bucket, _, _, _) = s3_config()?;
    let obj_path = format!("/{bucket}/{}", s3_key.trim_start_matches('/'));
    let resp = s3_signed_request(reqwest::Method::DELETE, &obj_path, b"").await?;
    if !resp.status().is_success() && resp.status().as_u16() != 404 {
        return Err(ApiError(CalvikError::Provider(format!(
            "S3 delete failed (HTTP {})",
            resp.status().as_u16()
        ))));
    }
    Ok(())
}

fn spawn_rtp_capture(
    sock: std::sync::Arc<tokio::net::UdpSocket>,
    mut pcm_samples: Vec<i16>,
    mut packets_received: usize,
    local_rtp_port: u16,
    remote_rtp_addr: Option<String>,
) -> ActiveRtpCapture {
    const MAX_CAPTURE_SAMPLES: usize = 8000 * 600; // cap at 10 minutes @ 8kHz
    let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel();
    let join_handle = tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        loop {
            tokio::select! {
                _ = &mut stop_rx => {
                    while let Ok((rn, _)) = sock.try_recv_from(&mut buf) {
                        if pcm_samples.len() < MAX_CAPTURE_SAMPLES && decode_rtp_audio_payload(&buf[..rn], &mut pcm_samples) {
                            packets_received += 1;
                        }
                    }
                    break;
                }
                recv = sock.recv_from(&mut buf) => {
                    match recv {
                        Ok((rn, _)) => {
                            if pcm_samples.len() < MAX_CAPTURE_SAMPLES && decode_rtp_audio_payload(&buf[..rn], &mut pcm_samples) {
                                packets_received += 1;
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        }
        CapturedRtpAudio {
            packets_received,
            pcm_samples,
        }
    });
    ActiveRtpCapture {
        stop_tx: Some(stop_tx),
        join_handle,
        local_rtp_port,
        remote_rtp_addr,
    }
}

async fn finalize_rtp_capture(state: &AppState, call_id: Uuid) -> Option<CapturedRtpAudio> {
    let mut cap = state.rtp_captures.lock().await.remove(&call_id)?;
    if let Some(tx) = cap.stop_tx.take() {
        let _ = tx.send(());
    }
    cap.join_handle.await.ok()
}

async fn livekit_twirp_call(state: &AppState, method: &str, body: Value) -> Result<Value, String> {
    let http_base = state
        .livekit_url
        .replace("ws://", "http://")
        .replace("wss://", "https://");
    let room_name = body.get("room").or_else(|| body.get("name")).and_then(|v| v.as_str());
    let admin_tok = issue_livekit_admin_token(
        &state.livekit_api_key,
        &state.livekit_api_secret,
        room_name,
        120,
        Utc::now().timestamp(),
    )
    .map_err(|e| e.to_string())?;
    let url = format!("{}/twirp/livekit.RoomService/{method}", http_base.trim_end_matches('/'));
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = http
        .post(&url)
        .bearer_auth(admin_tok)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("LiveKit {method} HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

/// Uploads captured WAV recording bytes for a call directly into tenant-isolated S3 storage.
pub async fn upload_recording(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
    raw_audio: axum::body::Bytes,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    if raw_audio.len() < 12 {
        return Err(ApiError(CalvikError::Validation(
            "recording payload is too small".into(),
        )));
    }
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM calls WHERE id = $1 AND tenant_id = $2",
    )
    .bind(call_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    if exists.is_none() {
        return Err(ApiError(CalvikError::NotFound("call not found".into())));
    }
    let rec_key = format!("tenants/{}/calls/{}.wav", ctx.tenant_id, call_id);
    s3_put_object(&rec_key, &raw_audio).await?;
    sqlx::query("UPDATE calls SET recording_s3_key = $2, updated_at = now() WHERE id = $1")
        .bind(call_id)
        .bind(&rec_key)
        .execute(&mut *tx)
        .await?;
    crate::middleware::record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "recording.upload",
        "call",
        &call_id.to_string(),
        json!({ "recording_s3_key": rec_key, "bytes": raw_audio.len() }),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "ok": true, "recording_s3_key": rec_key, "bytes": raw_audio.len() })),
    ))
}

/// Streams the recorded call object directly from configured S3/SeaweedFS storage with audit logging.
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
    let s3_key = rec.ok_or_else(|| ApiError(CalvikError::NotFound("recording not available yet for this call".into())))?;
    let wav = s3_get_object(&s3_key).await?;
    crate::middleware::record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "recording.access",
        "call",
        &call_id.to_string(),
        json!({ "recording_s3_key": s3_key, "bytes": wav.len() }),
    )
    .await?;
    tx.commit().await?;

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
pub struct SignedUrlReq {
    pub ttl_secs: Option<i64>,
}

#[derive(Deserialize)]
pub struct RecordingTokenQuery {
    pub token: String,
}

/// Issues a short-lived temporary signed download URL for a call recording.
pub async fn create_recording_signed_url(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
    body: Option<Json<SignedUrlReq>>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rec: Option<String> = sqlx::query_scalar("SELECT recording_s3_key FROM calls WHERE id = $1 AND tenant_id = $2")
        .bind(call_id)
        .bind(ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
    let s3_key = rec.ok_or_else(|| ApiError(CalvikError::NotFound("recording not available".into())))?;
    let ttl = body.and_then(|b| b.ttl_secs).unwrap_or(300).clamp(30, 3600);
    let exp = Utc::now().timestamp() + ttl;
    let tok = issue_temp_recording_token(
        &TempRecordingClaims {
            tenant_id: ctx.tenant_id.to_string(),
            call_id: call_id.to_string(),
            s3_key: s3_key.clone(),
            exp,
        },
        &state.jwt_secret,
    )?;
    crate::middleware::record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "recording.signed_url",
        "call",
        &call_id.to_string(),
        json!({ "expires_at": exp }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "download_path": format!("/v1/recordings/download?token={tok}"),
        "expires_at": exp
    })))
}

/// Downloads a recording using a temporary signed URL token.
pub async fn download_recording_by_token(
    State(state): State<AppState>,
    Query(q): Query<RecordingTokenQuery>,
) -> ApiResult<impl IntoResponse> {
    let claims = verify_temp_recording_token(&q.token, &state.jwt_secret, Utc::now().timestamp())?;
    let tid = Uuid::parse_str(&claims.tenant_id)
        .map_err(|_| ApiError(CalvikError::Unauthorized("invalid tenant in token".into())))?;
    let cid = Uuid::parse_str(&claims.call_id)
        .map_err(|_| ApiError(CalvikError::Unauthorized("invalid call in token".into())))?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, tid).await?;
    let cur_key: Option<String> = sqlx::query_scalar("SELECT recording_s3_key FROM calls WHERE id = $1 AND tenant_id = $2")
        .bind(cid)
        .bind(tid)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
    if cur_key.as_deref() != Some(claims.s3_key.as_str()) {
        return Err(ApiError(CalvikError::NotFound("recording deleted or unavailable".into())));
    }
    let wav = s3_get_object(&claims.s3_key).await?;
    crate::middleware::record_audit_log_tx(
        &mut tx,
        Some(tid),
        "signed_url",
        &cid.to_string(),
        "recording.signed_download",
        "call",
        &cid.to_string(),
        json!({ "bytes": wav.len() }),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "audio/wav"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"call-recording.wav\""),
        ],
        wav,
    ))
}

/// Deletes a call recording from S3 and clears metadata for retention compliance.
pub async fn delete_recording(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(call_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rec: Option<String> = sqlx::query_scalar("SELECT recording_s3_key FROM calls WHERE id = $1 AND tenant_id = $2 FOR UPDATE")
        .bind(call_id)
        .bind(ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
    let s3_key = rec.ok_or_else(|| ApiError(CalvikError::NotFound("recording not found".into())))?;
    s3_delete_object(&s3_key).await?;
    sqlx::query("UPDATE calls SET recording_s3_key = NULL, updated_at = now() WHERE id = $1")
        .bind(call_id)
        .execute(&mut *tx)
        .await?;
    crate::middleware::record_audit_log_tx(
        &mut tx,
        Some(ctx.tenant_id),
        &ctx.actor_type,
        &ctx.actor_id,
        "recording.delete",
        "call",
        &call_id.to_string(),
        json!({ "deleted_s3_key": s3_key }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "deleted_s3_key": s3_key })))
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

#[derive(Deserialize)]
pub struct RelayTokenReq {
    pub room: String,
    pub call_id: Option<Uuid>,
    pub ttl_secs: Option<i64>,
}

#[derive(Deserialize)]
pub struct RelayWsQuery {
    pub token: Option<String>,
    pub room: Option<String>,
    pub call_id: Option<Uuid>,
}

#[derive(Clone)]
struct RelaySessionCtx {
    tenant_id: Uuid,
    call_id: Option<Uuid>,
    room: String,
}

/// Issues a short-lived, scoped voice relay credential bound to tenant, call, and room.
pub async fn issue_relay_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RelayTokenReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let prefix = format!("calvik_{}", ctx.tenant_id.simple());
    let scoped_room = if req.room.starts_with(&prefix) {
        req.room.clone()
    } else if req.room.starts_with("calvik_") {
        return Err(ApiError(CalvikError::Forbidden(
            "cross-tenant room prefix is not allowed".into(),
        )));
    } else {
        format!("{prefix}_{}", req.room.trim())
    };

    if let Some(cid) = req.call_id {
        let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
        let exists: Option<String> = sqlx::query_scalar(
            "SELECT status FROM calls WHERE id = $1 AND tenant_id = $2",
        )
        .bind(cid)
        .bind(ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let status_str = exists.ok_or_else(|| {
            ApiError(CalvikError::NotFound("call not found for tenant".into()))
        })?;
        if CallStatus::parse(&status_str).map(|s| s.is_terminal()).unwrap_or(false) {
            return Err(ApiError(CalvikError::Conflict(
                "cannot issue relay token for terminal call".into(),
            )));
        }
    }

    let now = Utc::now().timestamp();
    let ttl = req.ttl_secs.unwrap_or(300).clamp(30, 900);
    let claims = VoiceRelayClaims {
        sub: ctx.actor_id,
        tenant_id: ctx.tenant_id.to_string(),
        call_id: req.call_id.map(|c| c.to_string()),
        room: scoped_room.clone(),
        scope: "voice:relay".into(),
        jti: new_uuid_v7().to_string(),
        iat: now,
        exp: now + ttl,
    };
    let tok = issue_voice_relay_token(&claims, &state.jwt_secret)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "relay_token": tok,
            "tenant_id": ctx.tenant_id,
            "call_id": req.call_id,
            "room": scoped_room,
            "expires_at": now + ttl
        })),
    ))
}

/// Authenticated WebSocket Conversation Relay (`GET /v1/voice/relay`)
pub async fn voice_relay_ws(
    State(state): State<AppState>,
    req: axum::extract::Request,
) -> ApiResult<impl IntoResponse> {
    let query = Query::<RelayWsQuery>::try_from_uri(req.uri())
        .map(|q| q.0)
        .unwrap_or(RelayWsQuery {
            token: None,
            room: None,
            call_id: None,
        });
    let headers = req.headers();
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer ").or_else(|| s.strip_prefix("bearer ")))
        .map(str::trim)
        .map(str::to_string);
    let raw_token = query.token.clone().or(bearer);

    let session_ctx = if let Some(api_key) = headers
        .get("x-calvik-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut h = HeaderMap::new();
        h.insert(
            "x-calvik-key",
            axum::http::HeaderValue::from_str(api_key)
                .map_err(|_| ApiError(CalvikError::Unauthorized("invalid API key header".into())))?,
        );
        let ctx = authenticate_tenant(&state, &h, "calls:write").await?;
        let prefix = format!("calvik_{}", ctx.tenant_id.simple());
        let room = match query.room {
            Some(r) if r.starts_with(&prefix) => r,
            Some(r) if r.starts_with("calvik_") => {
                return Err(ApiError(CalvikError::Forbidden(
                    "cross-tenant voice room access denied".into(),
                )));
            }
            Some(r) => format!("{prefix}_{r}"),
            None => format!("{prefix}_default"),
        };
        if let Some(cid) = query.call_id {
            let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
            let ok: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM calls WHERE id = $1 AND tenant_id = $2",
            )
            .bind(cid)
            .bind(ctx.tenant_id)
            .fetch_optional(&mut *tx)
            .await?;
            tx.commit().await?;
            if ok.is_none() {
                return Err(ApiError(CalvikError::Forbidden(
                    "call_id does not belong to tenant".into(),
                )));
            }
        }
        RelaySessionCtx {
            tenant_id: ctx.tenant_id,
            call_id: query.call_id,
            room,
        }
    } else if let Some(tok) = raw_token {
        let claims = verify_voice_relay_token(&tok, &state.jwt_secret, Utc::now().timestamp())?;
        let tenant_id = Uuid::parse_str(&claims.tenant_id)
            .map_err(|_| ApiError(CalvikError::Unauthorized("invalid tenant_id in relay token".into())))?;
        let prefix = format!("calvik_{}", tenant_id.simple());
        if !claims.room.starts_with(&prefix) {
            return Err(ApiError(CalvikError::Forbidden(
                "relay token room is not scoped to tenant".into(),
            )));
        }
        if let Some(ref q_room) = query.room {
            if q_room != &claims.room {
                return Err(ApiError(CalvikError::Forbidden(
                    "requested room does not match relay token scope".into(),
                )));
            }
        }
        let claim_call_id = match claims.call_id {
            Some(ref s) => Some(
                Uuid::parse_str(s)
                    .map_err(|_| ApiError(CalvikError::Unauthorized("invalid call_id in relay token".into())))?,
            ),
            None => None,
        };
        if let (Some(qc), Some(cc)) = (query.call_id, claim_call_id) {
            if qc != cc {
                return Err(ApiError(CalvikError::Forbidden(
                    "requested call_id does not match relay token scope".into(),
                )));
            }
        }
        let mut tx = calvik_db::begin_system_tx(&state.pool).await?;
        let tenant_active: Option<String> =
            sqlx::query_scalar("SELECT status FROM tenants WHERE id = $1")
                .bind(tenant_id)
                .fetch_optional(&mut *tx)
                .await?;
        if tenant_active.as_deref() != Some("active") {
            return Err(ApiError(CalvikError::Forbidden("tenant suspended or missing".into())));
        }
        if let Some(cid) = claim_call_id {
            let call_status: Option<String> = sqlx::query_scalar(
                "SELECT status FROM calls WHERE id = $1 AND tenant_id = $2",
            )
            .bind(cid)
            .bind(tenant_id)
            .fetch_optional(&mut *tx)
            .await?;
            let status_str = call_status.ok_or_else(|| {
                ApiError(CalvikError::Forbidden("call not found for relay token tenant".into()))
            })?;
            if CallStatus::parse(&status_str).map(|s| s.is_terminal()).unwrap_or(false) {
                return Err(ApiError(CalvikError::Unauthorized(
                    "call already terminated; relay credential expired".into(),
                )));
            }
        }
        tx.commit().await?;
        RelaySessionCtx {
            tenant_id,
            call_id: claim_call_id,
            room: claims.room,
        }
    } else {
        return Err(ApiError(CalvikError::Unauthorized(
            "voice relay WebSocket requires relay token (?token= or Authorization: Bearer) or X-Calvik-Key".into(),
        )));
    };

    let ws = WebSocketUpgrade::from_request(req, &state)
        .await
        .map_err(|e| ApiError(CalvikError::Validation(format!("WebSocket upgrade required: {e}"))))?;
    Ok(ws.on_upgrade(move |socket| handle_relay_socket(socket, session_ctx)))
}

async fn handle_relay_socket(mut socket: WebSocket, ctx: RelaySessionCtx) {
    let _ = socket
        .send(Message::Text(
            json!({
                "type": "setup",
                "protocol": "calvik.voice.relay.v1",
                "tenant_id": ctx.tenant_id,
                "call_id": ctx.call_id,
                "room": ctx.room,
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
                    "room": ctx.room,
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

#[derive(Deserialize)]
pub struct CreateConferenceReq {
    pub friendly_name: String,
    pub record_audio: Option<bool>,
}

#[derive(Deserialize)]
pub struct AddConfParticipantReq {
    pub identity: String,
    pub phone_number: Option<String>,
    pub call_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct MuteConfParticipantReq {
    pub muted: bool,
}

pub async fn list_conferences(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT id, friendly_name, livekit_room, status, record_audio, ended_at, created_at FROM conferences WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "conferences": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "friendly_name": r.get::<String, _>("friendly_name"),
            "livekit_room": r.get::<String, _>("livekit_room"),
            "status": r.get::<String, _>("status"),
            "record_audio": r.get::<bool, _>("record_audio"),
            "ended_at": r.get::<Option<chrono::DateTime<Utc>>, _>("ended_at"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_conference(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateConferenceReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    if req.friendly_name.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("friendly_name is required".into())));
    }
    let id = new_uuid_v7();
    let room = format!("calvik_{}_conf_{}", ctx.tenant_id.simple(), id.simple());
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        "INSERT INTO conferences (id, tenant_id, friendly_name, livekit_room, status, record_audio) VALUES ($1, $2, $3, $4, 'active', $5)",
    )
    .bind(id)
    .bind(ctx.tenant_id)
    .bind(req.friendly_name.trim())
    .bind(&room)
    .bind(req.record_audio.unwrap_or(false))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let livekit_synced = livekit_twirp_call(&state, "CreateRoom", json!({ "name": room, "empty_timeout": 300 })).await.is_ok();
    let host_token = issue_livekit_token(
        &state.livekit_api_key,
        &state.livekit_api_secret,
        &room,
        &format!("host_{}", &ctx.actor_id[..8.min(ctx.actor_id.len())]),
        3600,
        Utc::now().timestamp(),
    )?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": id,
            "friendly_name": req.friendly_name.trim(),
            "livekit_room": room,
            "livekit_url": state.livekit_url,
            "livekit_synced": livekit_synced,
            "host_token": host_token,
            "status": "active"
        })),
    ))
}

pub async fn get_conference(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conf_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let c = sqlx::query(
        "SELECT id, friendly_name, livekit_room, status, record_audio, ended_at, created_at FROM conferences WHERE id = $1 AND tenant_id = $2",
    )
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("conference not found".into())))?;
    let parts = sqlx::query(
        "SELECT id, identity, phone_number, call_id, muted, on_hold, status, joined_at, left_at FROM conference_participants WHERE conference_id = $1 AND tenant_id = $2 ORDER BY joined_at ASC",
    )
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({
        "conference": {
            "id": c.get::<Uuid, _>("id"),
            "friendly_name": c.get::<String, _>("friendly_name"),
            "livekit_room": c.get::<String, _>("livekit_room"),
            "status": c.get::<String, _>("status"),
            "record_audio": c.get::<bool, _>("record_audio"),
            "ended_at": c.get::<Option<chrono::DateTime<Utc>>, _>("ended_at"),
            "created_at": c.get::<chrono::DateTime<Utc>, _>("created_at")
        },
        "participants": parts.into_iter().map(|p| json!({
            "id": p.get::<Uuid, _>("id"),
            "identity": p.get::<String, _>("identity"),
            "phone_number": p.get::<Option<String>, _>("phone_number"),
            "call_id": p.get::<Option<Uuid>, _>("call_id"),
            "muted": p.get::<bool, _>("muted"),
            "on_hold": p.get::<bool, _>("on_hold"),
            "status": p.get::<String, _>("status"),
            "joined_at": p.get::<chrono::DateTime<Utc>, _>("joined_at"),
            "left_at": p.get::<Option<chrono::DateTime<Utc>>, _>("left_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn add_conference_participant(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conf_id): Path<Uuid>,
    Json(req): Json<AddConfParticipantReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    if req.identity.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("identity is required".into())));
    }
    let phone = match req.phone_number {
        Some(ref p) if !p.trim().is_empty() => Some(normalize_e164(p)?),
        _ => None,
    };
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let conf = sqlx::query(
        "SELECT livekit_room, status FROM conferences WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("conference not found".into())))?;
    if conf.get::<String, _>("status") != "active" {
        return Err(ApiError(CalvikError::Conflict("conference has ended".into())));
    }
    let room: String = conf.get("livekit_room");
    let pid = new_uuid_v7();
    sqlx::query(
        "INSERT INTO conference_participants (id, conference_id, tenant_id, identity, phone_number, call_id, status) VALUES ($1, $2, $3, $4, $5, $6, 'joined')",
    )
    .bind(pid)
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .bind(req.identity.trim())
    .bind(&phone)
    .bind(req.call_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let join_token = issue_livekit_token(
        &state.livekit_api_key,
        &state.livekit_api_secret,
        &room,
        req.identity.trim(),
        3600,
        Utc::now().timestamp(),
    )?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "participant_id": pid,
            "conference_id": conf_id,
            "identity": req.identity.trim(),
            "livekit_room": room,
            "token": join_token,
            "status": "joined"
        })),
    ))
}

pub async fn mute_conference_participant(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((conf_id, pid)): Path<(Uuid, Uuid)>,
    Json(req): Json<MuteConfParticipantReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE conference_participants SET muted = $3 WHERE id = $1 AND conference_id = $2 AND tenant_id = $4 AND status = 'joined' RETURNING id, muted",
    )
    .bind(pid)
    .bind(conf_id)
    .bind(req.muted)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("active participant not found".into())))?;
    tx.commit().await?;
    Ok(Json(json!({
        "participant_id": updated.get::<Uuid, _>("id"),
        "muted": updated.get::<bool, _>("muted")
    })))
}

pub async fn remove_conference_participant(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((conf_id, pid)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE conference_participants SET status = 'left', left_at = now() WHERE id = $1 AND conference_id = $2 AND tenant_id = $3 AND status = 'joined' RETURNING id",
    )
    .bind(pid)
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("active participant not found".into())))?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "participant_id": updated.get::<Uuid, _>("id"), "status": "left" })))
}

pub async fn end_conference(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conf_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "calls:write").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let updated = sqlx::query(
        "UPDATE conferences SET status = 'ended', ended_at = now() WHERE id = $1 AND tenant_id = $2 RETURNING id, livekit_room",
    )
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(CalvikError::NotFound("conference not found".into())))?;
    let room: String = updated.get("livekit_room");
    sqlx::query(
        "UPDATE conference_participants SET status = 'left', left_at = COALESCE(left_at, now()) WHERE conference_id = $1 AND tenant_id = $2 AND status = 'joined'",
    )
    .bind(conf_id)
    .bind(ctx.tenant_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let _ = livekit_twirp_call(&state, "DeleteRoom", json!({ "room": room })).await;
    Ok(Json(json!({ "ok": true, "id": updated.get::<Uuid, _>("id"), "status": "ended" })))
}
