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
use calvik_core::crypto::sha256_hex;
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use calvik_core::telecom::normalize_e164;
use chrono::Utc;
use rand::Rng;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct LookupReq {
    pub phone_number: String,
}

#[derive(Deserialize)]
pub struct VerifyStartReq {
    pub to: String,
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

pub async fn lookup_number(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LookupReq>,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "verify:write").await?;
    let e164 = normalize_e164(&req.phone_number)?;
    let res = state.adapters.lookup().lookup_number(&e164, None).await?;

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO lookup_cache (e164_number, country_code, carrier_name, line_type, is_valid, risk_level)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (e164_number) DO UPDATE
        SET carrier_name = EXCLUDED.carrier_name, risk_level = EXCLUDED.risk_level, checked_at = now()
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

    Ok(Json(json!(res)))
}

pub async fn verify_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<VerifyStartReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let ctx = authenticate_tenant(&state, &headers, "verify:write").await?;
    let e164 = normalize_e164(&req.to)?;
    let channel = req.channel.unwrap_or_else(|| "sms".into());
    if !matches!(channel.as_str(), "sms" | "whatsapp" | "voice") {
        return Err(ApiError(CalvikError::Validation("channel must be sms, whatsapp, or voice".into())));
    }

    let code_num: u32 = rand::thread_rng().gen_range(100_000..=999_999);
    let code = code_num.to_string();
    let code_hash = sha256_hex(code.as_bytes());
    let vid = new_uuid_v7();
    let expires_at = Utc::now() + chrono::Duration::minutes(10);

    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    sqlx::query(
        "INSERT INTO verifications (id, tenant_id, target_addr, channel, code_hash, expires_at) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(vid)
    .bind(ctx.tenant_id)
    .bind(&e164)
    .bind(&channel)
    .bind(&code_hash)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": vid,
            "to": e164,
            "channel": channel,
            "status": "pending",
            "expires_at": expires_at,
            // Exposed ONLY in sandbox simulation mode so developers can complete OTP tests without carrier SMS
            "sandbox_code": if ctx.mode == "sandbox" { Some(code) } else { None }
        })),
    ))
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
        return Err(ApiError(CalvikError::TooManyRequests_or_Locked("max attempts exceeded")));
    }

    let provided_hash = sha256_hex(req.code.trim().as_bytes());
    if provided_hash != expected_hash {
        sqlx::query("UPDATE verifications SET attempts = attempts + 1 WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Json(json!({ "id": id, "valid": false, "status": "pending" })));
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

trait VerificationErrHelper {
    #[allow(non_snake_case)]
    fn TooManyRequests_or_Locked(m: &str) -> Self;
}
impl VerificationErrHelper for CalvikError {
    fn TooManyRequests_or_Locked(m: &str) -> Self {
        CalvikError::Validation(m.into())
    }
}

pub async fn list_verifications(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        "SELECT id, target_addr, channel, attempts, status, expires_at, created_at FROM verifications WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50",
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
    let idem_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("topup_{}", new_uuid_v7().simple()));
    let bal = calvik_db::ledger::topup_tenant_balance(
        &state.pool,
        ctx.tenant_id,
        &idem_key,
        req.amount_micros,
        req.description.as_deref().unwrap_or("Wallet credit topup"),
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
               description, created_at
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
            "description": r.get::<String, _>("description"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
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
