use crate::{
    auth::{authenticate_tenant, authenticate_user},
    error::{ApiError, ApiResult},
    middleware::record_audit_log_tx,
    state::AppState,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use calvik_core::crypto::{generate_random_32, hash_password, issue_jwt, verify_password, SessionClaims};
use calvik_core::error::CalvikError;
use calvik_core::id::new_uuid_v7;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct RegisterReq {
    pub email: String,
    pub password: String,
    pub full_name: String,
    pub organization_name: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginReq {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct CreateOrgReq {
    pub name: String,
}

#[derive(Deserialize)]
pub struct CreateProjectReq {
    pub org_id: Option<Uuid>,
    pub name: String,
    pub mode: Option<String>,
    pub spend_cap_micros: Option<i64>,
    pub rate_limit_rpm: Option<i32>,
}

#[derive(Deserialize)]
pub struct UpdateProjectReq {
    pub name: Option<String>,
    pub mode: Option<String>,
    pub spend_cap_micros: Option<i64>,
    pub rate_limit_rpm: Option<i32>,
}

#[derive(Serialize)]
pub struct HealthResp {
    pub status: &'static str,
    pub service: &'static str,
}

pub async fn healthz() -> Json<HealthResp> {
    Json(HealthResp {
        status: "ok",
        service: "calvik-api",
    })
}

pub async fn readyz(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let pg_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await
        .is_ok();

    let redis_ok = {
        let mut g = state.redis.write().await;
        if g.is_none() {
            *g = AppState::try_connect_redis(&state.redis_url).await;
        }
        if let Some(conn) = g.as_mut() {
            redis::cmd("PING")
                .query_async::<String>(conn)
                .await
                .is_ok()
        } else {
            false
        }
    };

    let nats_ok = {
        let mut g = state.nats.write().await;
        if g.is_none() {
            *g = AppState::try_connect_nats(&state.nats_url).await;
        }
        g.is_some()
    };

    let all_ok = pg_ok && redis_ok && nats_ok;
    let code = if pg_ok {
        if all_ok {
            StatusCode::OK
        } else {
            StatusCode::OK // API operates in degraded durability mode with DB outbox even if broker restarts
        }
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (
        code,
        Json(json!({
            "status": if all_ok { "ready" } else if pg_ok { "degraded" } else { "unavailable" },
            "postgres": pg_ok,
            "redis": redis_ok,
            "nats": nats_ok
        })),
    )
}

pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let email = req.email.trim().to_ascii_lowercase();
    if !email.contains('@') || req.password.len() < 8 || req.full_name.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation(
            "provide valid email, full_name, and password (>= 8 chars)".into(),
        )));
    }
    let pw_hash = hash_password(&req.password)?;
    let user_id = new_uuid_v7();
    let org_id = new_uuid_v7();
    let tenant_id = new_uuid_v7();
    let org_name = req
        .organization_name
        .unwrap_or_else(|| format!("{} Org", req.full_name.trim()));
    let org_slug = format!("org-{}", &org_id.simple().to_string()[20..]);
    let proj_slug = format!("prj-{}", &tenant_id.simple().to_string()[20..]);

    let mut tx = calvik_db::begin_system_tx(&state.pool).await?;

    let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await?;
    if existing.is_some() {
        return Err(ApiError(CalvikError::Conflict(
            "an account with this email already exists".into(),
        )));
    }

    sqlx::query("INSERT INTO users (id, email, full_name, password_hash, role) VALUES ($1, $2, $3, $4, 'owner')")
        .bind(user_id)
        .bind(&email)
        .bind(req.full_name.trim())
        .bind(&pw_hash)
        .execute(&mut *tx)
        .await?;

    sqlx::query("INSERT INTO organizations (id, slug, name, created_by) VALUES ($1, $2, $3, $4)")
        .bind(org_id)
        .bind(&org_slug)
        .bind(&org_name)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("INSERT INTO org_members (org_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(org_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO tenants (id, org_id, slug, name, mode, spend_cap_micros) VALUES ($1, $2, $3, 'Default Project', 'sandbox', 50000000)",
    )
    .bind(tenant_id)
    .bind(org_id)
    .bind(&proj_slug)
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO tenant_balances (tenant_id, available_micros) VALUES ($1, 10000000)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;

    // Initialize tenant DEK v1 & initial sandbox DID + default SIP trunk & sandbox Voice AI agent
    let keyring = state.keyring.read().await;
    calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &keyring, tenant_id).await?;
    drop(keyring);

    let seed_num = format!("+1555{:07}", (tenant_id.as_u128() % 9_000_000 + 1_000_000) as u64);
    sqlx::query(
        "INSERT INTO phone_numbers (id, tenant_id, e164_number, friendly_name, capabilities) VALUES ($1, $2, $3, 'Sandbox Primary DID', ARRAY['sms','whatsapp','voice'])",
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .bind(&seed_num)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO sip_trunks (id, tenant_id, pool_name, provider, priority, weight, sip_uri, region) VALUES ($1, $2, 'default', 'sandbox-sip', 10, 100, 'sip:sandbox.calvik.local:5060', 'us-east')",
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO voice_agents (id, tenant_id, name, system_prompt, stt_provider, llm_provider, tts_provider) VALUES ($1, $2, 'Receptionist Agent', 'You are a helpful Calvik AI voice receptionist. Answer concisely and offer appointment help.', 'sandbox-stt', 'sandbox-llm', 'sandbox-tts')",
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .execute(&mut *tx)
    .await?;

    record_audit_log_tx(
        &mut tx,
        Some(tenant_id),
        "user",
        &user_id.to_string(),
        "auth.register",
        "tenant",
        &tenant_id.to_string(),
        json!({ "email": email }),
    )
    .await?;

    tx.commit().await?;

    let now = Utc::now().timestamp();
    let token = issue_jwt(
        &SessionClaims {
            sub: user_id.to_string(),
            email: email.clone(),
            org_id: Some(org_id.to_string()),
            iat: now,
            exp: (Utc::now() + Duration::days(7)).timestamp(),
        },
        &state.jwt_secret,
    )?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "token": token,
            "user": { "id": user_id, "email": email, "full_name": req.full_name.trim(), "role": "owner" },
            "organization": { "id": org_id, "name": org_name, "slug": org_slug },
            "default_tenant": { "id": tenant_id, "name": "Default Project", "slug": proj_slug, "mode": "sandbox" }
        })),
    ))
}

pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginReq>,
) -> ApiResult<Json<Value>> {
    let email = req.email.trim().to_ascii_lowercase();
    let row = sqlx::query("SELECT id, email, full_name, password_hash, role FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError(CalvikError::Unauthorized("invalid email or password".into())))?;

    let phc: String = row.get("password_hash");
    if !verify_password(&req.password, &phc)? {
        return Err(ApiError(CalvikError::Unauthorized(
            "invalid email or password".into(),
        )));
    }
    let user_id: Uuid = row.get("id");
    let org_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT org_id FROM org_members WHERE user_id = $1 ORDER BY created_at ASC LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?;

    let now = Utc::now().timestamp();
    let token = issue_jwt(
        &SessionClaims {
            sub: user_id.to_string(),
            email: email.clone(),
            org_id: org_id.map(|o| o.to_string()),
            iat: now,
            exp: (Utc::now() + Duration::days(7)).timestamp(),
        },
        &state.jwt_secret,
    )?;

    Ok(Json(json!({
        "token": token,
        "user": {
            "id": user_id,
            "email": email,
            "full_name": row.get::<String, _>("full_name"),
            "role": row.get::<String, _>("role")
        }
    })))
}

pub async fn logout() -> Json<Value> {
    Json(json!({ "ok": true }))
}

pub async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let claims = authenticate_user(&state, &headers).await?;
    let user_id = Uuid::parse_str(&claims.sub)
        .map_err(|_| ApiError(CalvikError::Unauthorized("invalid user id".into())))?;

    let user = sqlx::query("SELECT id, email, full_name, role, mfa_enabled, created_at FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError(CalvikError::Unauthorized("user no longer exists".into())))?;

    let orgs = sqlx::query(
        r#"
        SELECT o.id, o.slug, o.name, m.role, o.created_at
        FROM organizations o
        JOIN org_members m ON m.org_id = o.id
        WHERE m.user_id = $1
        ORDER BY o.created_at ASC
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    let tenants = sqlx::query(
        r#"
        SELECT t.id, t.org_id, t.slug, t.name, t.mode, t.spend_cap_micros, t.rate_limit_rpm, t.active_dek_version, t.status,
               COALESCE(b.available_micros, 0) AS available_micros, COALESCE(b.reserved_micros, 0) AS reserved_micros
        FROM tenants t
        JOIN org_members m ON m.org_id = t.org_id
        LEFT JOIN tenant_balances b ON b.tenant_id = t.id
        WHERE m.user_id = $1
        ORDER BY t.created_at ASC
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(json!({
        "user": {
            "id": user.get::<Uuid, _>("id"),
            "email": user.get::<String, _>("email"),
            "full_name": user.get::<String, _>("full_name"),
            "role": user.get::<String, _>("role"),
            "mfa_enabled": user.get::<bool, _>("mfa_enabled")
        },
        "organizations": orgs.into_iter().map(|o| json!({
            "id": o.get::<Uuid, _>("id"),
            "slug": o.get::<String, _>("slug"),
            "name": o.get::<String, _>("name"),
            "role": o.get::<String, _>("role"),
            "created_at": o.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>(),
        "tenants": tenants.into_iter().map(|t| json!({
            "id": t.get::<Uuid, _>("id"),
            "org_id": t.get::<Uuid, _>("org_id"),
            "slug": t.get::<String, _>("slug"),
            "name": t.get::<String, _>("name"),
            "mode": t.get::<String, _>("mode"),
            "spend_cap_micros": t.get::<i64, _>("spend_cap_micros"),
            "rate_limit_rpm": t.get::<i32, _>("rate_limit_rpm"),
            "active_dek_version": t.get::<i32, _>("active_dek_version"),
            "status": t.get::<String, _>("status"),
            "available_micros": t.get::<i64, _>("available_micros"),
            "reserved_micros": t.get::<i64, _>("reserved_micros")
        })).collect::<Vec<_>>()
    })))
}

pub async fn list_orgs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let claims = authenticate_user(&state, &headers).await?;
    let user_id = Uuid::parse_str(&claims.sub).unwrap();
    let orgs = sqlx::query(
        "SELECT o.id, o.slug, o.name, m.role, o.created_at FROM organizations o JOIN org_members m ON m.org_id = o.id WHERE m.user_id = $1 ORDER BY o.created_at DESC",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(json!({
        "organizations": orgs.into_iter().map(|o| json!({
            "id": o.get::<Uuid, _>("id"),
            "slug": o.get::<String, _>("slug"),
            "name": o.get::<String, _>("name"),
            "role": o.get::<String, _>("role"),
            "created_at": o.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_org(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateOrgReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let claims = authenticate_user(&state, &headers).await?;
    let user_id = Uuid::parse_str(&claims.sub).unwrap();
    if req.name.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("organization name is required".into())));
    }
    let org_id = new_uuid_v7();
    let slug = format!("org-{}", &org_id.simple().to_string()[20..]);
    let mut tx = calvik_db::begin_system_tx(&state.pool).await?;
    sqlx::query("INSERT INTO organizations (id, slug, name, created_by) VALUES ($1, $2, $3, $4)")
        .bind(org_id)
        .bind(&slug)
        .bind(req.name.trim())
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO org_members (org_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(org_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": org_id, "slug": slug, "name": req.name.trim(), "role": "owner" })),
    ))
}

pub async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let claims = authenticate_user(&state, &headers).await?;
    let user_id = Uuid::parse_str(&claims.sub).unwrap();
    let rows = sqlx::query(
        r#"
        SELECT t.id, t.org_id, t.slug, t.name, t.mode, t.spend_cap_micros, t.rate_limit_rpm, t.active_dek_version, t.status, t.created_at,
               COALESCE(b.available_micros, 0) AS available_micros, COALESCE(b.reserved_micros, 0) AS reserved_micros
        FROM tenants t
        JOIN org_members m ON m.org_id = t.org_id
        LEFT JOIN tenant_balances b ON b.tenant_id = t.id
        WHERE m.user_id = $1
        ORDER BY t.created_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(json!({
        "projects": rows.into_iter().map(|t| json!({
            "id": t.get::<Uuid, _>("id"),
            "org_id": t.get::<Uuid, _>("org_id"),
            "slug": t.get::<String, _>("slug"),
            "name": t.get::<String, _>("name"),
            "mode": t.get::<String, _>("mode"),
            "spend_cap_micros": t.get::<i64, _>("spend_cap_micros"),
            "rate_limit_rpm": t.get::<i32, _>("rate_limit_rpm"),
            "active_dek_version": t.get::<i32, _>("active_dek_version"),
            "status": t.get::<String, _>("status"),
            "available_micros": t.get::<i64, _>("available_micros"),
            "reserved_micros": t.get::<i64, _>("reserved_micros"),
            "created_at": t.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateProjectReq>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let claims = authenticate_user(&state, &headers).await?;
    let user_id = Uuid::parse_str(&claims.sub).unwrap();
    if req.name.trim().is_empty() {
        return Err(ApiError(CalvikError::Validation("project name is required".into())));
    }
    let mode = req.mode.unwrap_or_else(|| "sandbox".into());
    if mode != "sandbox" && mode != "live" {
        return Err(ApiError(CalvikError::Validation("mode must be sandbox or live".into())));
    }

    let org_id = match req.org_id {
        Some(oid) => {
            let member: Option<String> = sqlx::query_scalar(
                "SELECT role FROM org_members WHERE org_id = $1 AND user_id = $2",
            )
            .bind(oid)
            .bind(user_id)
            .fetch_optional(&state.pool)
            .await?;
            if member.is_none() {
                return Err(ApiError(CalvikError::Forbidden("not a member of organization".into())));
            }
            oid
        }
        None => sqlx::query_scalar(
            "SELECT org_id FROM org_members WHERE user_id = $1 ORDER BY created_at ASC LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError(CalvikError::NotFound("no organization found".into())))?,
    };

    let tenant_id = new_uuid_v7();
    let slug = format!("prj-{}", &tenant_id.simple().to_string()[20..]);
    let mut tx = calvik_db::begin_system_tx(&state.pool).await?;
    sqlx::query(
        "INSERT INTO tenants (id, org_id, slug, name, mode, spend_cap_micros, rate_limit_rpm) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(tenant_id)
    .bind(org_id)
    .bind(&slug)
    .bind(req.name.trim())
    .bind(&mode)
    .bind(req.spend_cap_micros.unwrap_or(50_000_000))
    .bind(req.rate_limit_rpm.unwrap_or(600))
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO tenant_balances (tenant_id, available_micros) VALUES ($1, 10000000)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;

    let keyring = state.keyring.read().await;
    calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &keyring, tenant_id).await?;
    drop(keyring);

    record_audit_log_tx(
        &mut tx,
        Some(tenant_id),
        "user",
        &user_id.to_string(),
        "project.create",
        "tenant",
        &tenant_id.to_string(),
        json!({ "name": req.name.trim(), "mode": mode }),
    )
    .await?;

    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": tenant_id, "org_id": org_id, "slug": slug, "name": req.name.trim(), "mode": mode })),
    ))
}

pub async fn update_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Json(req): Json<UpdateProjectReq>,
) -> ApiResult<Json<Value>> {
    let claims = authenticate_user(&state, &headers).await?;
    let user_id = Uuid::parse_str(&claims.sub).unwrap();
    let allowed: Option<Uuid> = sqlx::query_scalar(
        "SELECT t.id FROM tenants t JOIN org_members m ON m.org_id = t.org_id WHERE t.id = $1 AND m.user_id = $2",
    )
    .bind(project_id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?;
    if allowed.is_none() {
        return Err(ApiError(CalvikError::Forbidden("access denied to project".into())));
    }
    if let Some(m) = req.mode.as_deref() {
        if m != "sandbox" && m != "live" {
            return Err(ApiError(CalvikError::Validation("mode must be sandbox or live".into())));
        }
    }

    let row = sqlx::query(
        r#"
        UPDATE tenants
        SET name = COALESCE($2, name),
            mode = COALESCE($3, mode),
            spend_cap_micros = COALESCE($4, spend_cap_micros),
            rate_limit_rpm = COALESCE($5, rate_limit_rpm)
        WHERE id = $1
        RETURNING id, name, mode, spend_cap_micros, rate_limit_rpm
        "#,
    )
    .bind(project_id)
    .bind(req.name)
    .bind(req.mode)
    .bind(req.spend_cap_micros)
    .bind(req.rate_limit_rpm)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(json!({
        "id": row.get::<Uuid, _>("id"),
        "name": row.get::<String, _>("name"),
        "mode": row.get::<String, _>("mode"),
        "spend_cap_micros": row.get::<i64, _>("spend_cap_micros"),
        "rate_limit_rpm": row.get::<i32, _>("rate_limit_rpm")
    })))
}

pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;

    let msg_total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages WHERE tenant_id = $1")
        .bind(ctx.tenant_id)
        .fetch_one(&mut *tx)
        .await?;
    let msg_delivered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE tenant_id = $1 AND status = 'delivered'",
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    let call_total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM calls WHERE tenant_id = $1")
        .bind(ctx.tenant_id)
        .fetch_one(&mut *tx)
        .await?;
    let active_calls: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM calls WHERE tenant_id = $1 AND status IN ('initiated','dialing','ringing','early_media','in_progress','transferring')",
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    let dlq_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM webhook_deliveries WHERE tenant_id = $1 AND in_dlq = true",
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    let bal_row = sqlx::query(
        "SELECT available_micros, reserved_micros FROM tenant_balances WHERE tenant_id = $1",
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;

    let tenant_row = sqlx::query(
        "SELECT name, mode, active_dek_version, rate_limit_rpm, spend_cap_micros FROM tenants WHERE id = $1",
    )
    .bind(ctx.tenant_id)
    .fetch_one(&mut *tx)
    .await?;

    let _ = generate_random_32(); // keeps crypto module warm cleanly if needed
    tx.commit().await?;

    Ok(Json(json!({
        "tenant_id": ctx.tenant_id,
        "tenant_name": tenant_row.get::<String, _>("name"),
        "mode": tenant_row.get::<String, _>("mode"),
        "active_dek_version": tenant_row.get::<i32, _>("active_dek_version"),
        "rate_limit_rpm": tenant_row.get::<i32, _>("rate_limit_rpm"),
        "spend_cap_micros": tenant_row.get::<i64, _>("spend_cap_micros"),
        "metrics": {
            "messages_total": msg_total,
            "messages_delivered": msg_delivered,
            "calls_total": call_total,
            "active_calls": active_calls,
            "dlq_count": dlq_count,
            "available_micros": bal_row.get::<i64, _>("available_micros"),
            "reserved_micros": bal_row.get::<i64, _>("reserved_micros")
        }
    })))
}

pub async fn usage_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT unit_type,
               COALESCE(SUM(units), 0)::bigint AS total_units,
               COALESCE(SUM(carrier_cost_micros), 0)::bigint AS total_carrier_micros,
               COALESCE(SUM(fee_micros), 0)::bigint AS total_fee_micros
        FROM ledger_entries
        WHERE tenant_id = $1 AND entry_kind = 'charge'
        GROUP BY unit_type
        ORDER BY unit_type ASC
        "#,
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "breakdown": rows.into_iter().map(|r| json!({
            "unit_type": r.get::<String, _>("unit_type"),
            "total_units": r.get::<i64, _>("total_units"),
            "total_carrier_micros": r.get::<i64, _>("total_carrier_micros"),
            "total_fee_micros": r.get::<i64, _>("total_fee_micros")
        })).collect::<Vec<_>>()
    })))
}

pub async fn list_audit_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let rows = sqlx::query(
        "SELECT id, actor_type, actor_id, action, target_type, target_id, diff_json, created_at FROM audit_logs WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(json!({
        "logs": rows.into_iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"),
            "actor_type": r.get::<String, _>("actor_type"),
            "actor_id": r.get::<String, _>("actor_id"),
            "action": r.get::<String, _>("action"),
            "target_type": r.get::<String, _>("target_type"),
            "target_id": r.get::<String, _>("target_id"),
            "diff": r.get::<Value, _>("diff_json"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at")
        })).collect::<Vec<_>>()
    })))
}

pub async fn security_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let ctx = authenticate_tenant(&state, &headers, "ledger:read").await?;
    let mut tx = calvik_db::begin_tenant_tx(&state.pool, ctx.tenant_id).await?;
    let deks = sqlx::query(
        "SELECT id, dek_version, kek_id, state, created_at, rotated_at FROM tenant_data_keys WHERE tenant_id = $1 ORDER BY dek_version DESC",
    )
    .bind(ctx.tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let keyring = state.keyring.read().await;
    let active_kek = keyring.active_kek_id.clone();
    drop(keyring);

    Ok(Json(json!({
        "rls_enforced": true,
        "ssrf_protection": !state.allow_private_webhooks,
        "active_kek_id": active_kek,
        "data_keys": deks.into_iter().map(|d| json!({
            "id": d.get::<Uuid, _>("id"),
            "dek_version": d.get::<i32, _>("dek_version"),
            "kek_id": d.get::<String, _>("kek_id"),
            "state": d.get::<String, _>("state"),
            "created_at": d.get::<chrono::DateTime<Utc>, _>("created_at"),
            "rotated_at": d.get::<Option<chrono::DateTime<Utc>>, _>("rotated_at")
        })).collect::<Vec<_>>()
    })))
}
