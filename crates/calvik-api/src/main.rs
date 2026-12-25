mod auth;
mod error;
mod middleware;
mod routes_console;
mod routes_keys_providers;
mod routes_messaging;
mod routes_verify_billing;
mod routes_voice;
mod routes_webhooks;
mod state;

use axum::{
    routing::{delete, get, patch, post},
    Router,
};
use calvik_adapters::providers::LiveCarrierRegistry;
use calvik_core::crypto::KekKeyring;
use state::AppState;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(routes_console::healthz))
        .route("/readyz", get(routes_console::readyz))
        // Auth & Console org/project management
        .route("/auth/register", post(routes_console::register))
        .route("/auth/login", post(routes_console::login))
        .route("/auth/logout", post(routes_console::logout))
        .route("/auth/me", get(routes_console::me))
        .route(
            "/console/orgs",
            get(routes_console::list_orgs).post(routes_console::create_org),
        )
        .route(
            "/console/projects",
            get(routes_console::list_projects).post(routes_console::create_project),
        )
        .route(
            "/console/projects/{id}",
            patch(routes_console::update_project),
        )
        .route("/v1/overview", get(routes_console::overview))
        .route("/v1/usage/summary", get(routes_console::usage_summary))
        .route("/v1/audit-logs", get(routes_console::list_audit_logs))
        .route("/v1/security/status", get(routes_console::security_status))
        // API Keys, Provider Vault & Key Rotation
        .route(
            "/v1/keys",
            get(routes_keys_providers::list_keys).post(routes_keys_providers::create_key),
        )
        .route("/v1/keys/{id}", delete(routes_keys_providers::revoke_key))
        .route(
            "/v1/keys/rotate-dek",
            post(routes_keys_providers::rotate_tenant_dek),
        )
        .route(
            "/v1/keys/rotate-kek",
            post(routes_keys_providers::rotate_keks),
        )
        .route(
            "/v1/providers",
            get(routes_keys_providers::list_providers)
                .post(routes_keys_providers::upsert_provider),
        )
        .route(
            "/v1/providers/capabilities",
            get(routes_keys_providers::list_provider_capabilities),
        )
        .route(
            "/v1/providers/{id}",
            delete(routes_keys_providers::delete_provider),
        )
        // Messaging & Opt-outs
        .route(
            "/v1/messages",
            get(routes_messaging::list_messages).post(routes_messaging::send_message),
        )
        .route("/v1/messages/{id}", get(routes_messaging::get_message))
        .route(
            "/v1/messages/inbound",
            post(routes_messaging::simulate_inbound_message),
        )
        .route("/v1/opt-outs", get(routes_messaging::list_opt_outs))
        .route(
            "/v1/opt-outs/{phone}",
            delete(routes_messaging::remove_opt_out),
        )
        // Voice, Numbers, SIP Trunks & AI Agents
        .route(
            "/v1/numbers",
            get(routes_voice::list_numbers).post(routes_voice::create_number),
        )
        .route(
            "/v1/numbers/{id}",
            patch(routes_voice::update_number).delete(routes_voice::delete_number),
        )
        .route(
            "/v1/sip-trunks",
            get(routes_voice::list_sip_trunks).post(routes_voice::create_sip_trunk),
        )
        .route(
            "/v1/sip-trunks/{id}",
            delete(routes_voice::delete_sip_trunk),
        )
        .route(
            "/v1/sip-trunks/{id}/reset",
            post(routes_voice::reset_trunk_circuit),
        )
        .route(
            "/v1/agents",
            get(routes_voice::list_agents).post(routes_voice::create_agent),
        )
        .route("/v1/agents/{id}", delete(routes_voice::delete_agent))
        .route("/v1/agents/{id}/test", post(routes_voice::test_agent_turn))
        .route(
            "/v1/calls",
            get(routes_voice::list_calls).post(routes_voice::initiate_call),
        )
        .route("/v1/calls/{id}", get(routes_voice::get_call))
        .route("/v1/calls/{id}/actions", post(routes_voice::call_action))
        .route(
            "/v1/calls/{id}/transcripts",
            post(routes_voice::append_transcript),
        )
        .route(
            "/v1/calls/{id}/recording",
            get(routes_voice::download_recording).delete(routes_voice::delete_recording),
        )
        .route(
            "/v1/calls/{id}/recording/upload",
            post(routes_voice::upload_recording),
        )
        .route(
            "/v1/calls/{id}/recording/signed-url",
            post(routes_voice::create_recording_signed_url),
        )
        .route(
            "/v1/recordings/download",
            get(routes_voice::download_recording_by_token),
        )
        .route("/v1/voice/token", post(routes_voice::issue_voice_token))
        .route("/v1/voice/relay-token", post(routes_voice::issue_relay_token))
        .route("/v1/voice/relay", get(routes_voice::voice_relay_ws))
        .route(
            "/v1/conferences",
            get(routes_voice::list_conferences).post(routes_voice::create_conference),
        )
        .route("/v1/conferences/{id}", get(routes_voice::get_conference))
        .route(
            "/v1/conferences/{id}/participants",
            post(routes_voice::add_conference_participant),
        )
        .route(
            "/v1/conferences/{id}/participants/{pid}/mute",
            post(routes_voice::mute_conference_participant),
        )
        .route(
            "/v1/conferences/{id}/participants/{pid}",
            delete(routes_voice::remove_conference_participant),
        )
        .route("/v1/conferences/{id}/end", post(routes_voice::end_conference))
        // Webhooks & DLQ
        .route(
            "/v1/webhooks/endpoints",
            get(routes_webhooks::list_endpoints).post(routes_webhooks::create_endpoint),
        )
        .route(
            "/v1/webhooks/endpoints/{id}",
            delete(routes_webhooks::delete_endpoint),
        )
        .route(
            "/v1/webhooks/endpoints/{id}/rotate-secret",
            post(routes_webhooks::rotate_webhook_secret),
        )
        .route(
            "/v1/webhooks/endpoints/{id}/test",
            post(routes_webhooks::trigger_test_webhook),
        )
        .route(
            "/v1/webhooks/deliveries",
            get(routes_webhooks::list_deliveries),
        )
        .route(
            "/v1/webhooks/deliveries/{id}/replay",
            post(routes_webhooks::replay_delivery),
        )
        .route(
            "/v1/webhooks/dlq/replay-all",
            post(routes_webhooks::replay_all_dlq),
        )
        .route(
            "/webhooks/inbound/meta_whatsapp",
            get(routes_webhooks::verify_meta_webhook_challenge)
                .post(routes_webhooks::inbound_meta_whatsapp_webhook),
        )
        .route(
            "/webhooks/inbound/{provider}",
            post(routes_webhooks::inbound_carrier_webhook),
        )
        // Lookup, Verify & Billing Ledger
        .route("/v1/lookup", post(routes_verify_billing::lookup_number))
        .route(
            "/v1/verify/start",
            post(routes_verify_billing::verify_start),
        )
        .route(
            "/v1/verify/check",
            post(routes_verify_billing::verify_check),
        )
        .route(
            "/v1/verify/{id}/fallback",
            post(routes_verify_billing::verify_fallback),
        )
        .route(
            "/v1/verifications",
            get(routes_verify_billing::list_verifications),
        )
        .route("/v1/billing/wallet", get(routes_verify_billing::wallet))
        .route("/v1/billing/topup", post(routes_verify_billing::topup))
        .route(
            "/v1/billing/payment-webhook",
            post(routes_verify_billing::payment_webhook),
        )
        .route("/v1/billing/refund", post(routes_verify_billing::refund_entry))
        .route("/v1/billing/ledger", get(routes_verify_billing::list_ledger))
        .route(
            "/v1/billing/invoices",
            get(routes_verify_billing::list_invoices)
                .post(routes_verify_billing::generate_invoice),
        )
        .route(
            "/v1/billing/export.csv",
            get(routes_verify_billing::export_ledger_csv),
        )
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn require_env(name: &str) -> anyhow::Result<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("missing required environment variable '{name}'; run `calvik init` or configure .env"))
}

fn validate_production_api_env<F>(get_env: F) -> anyhow::Result<()>
where
    F: Fn(&str) -> Option<String>,
{
    let calvik_env = get_env("CALVIK_ENV").unwrap_or_else(|| "development".into());
    if !calvik_core::security::is_production_env(&calvik_env) {
        return Ok(());
    }
    let req = |name: &str| -> anyhow::Result<String> {
        get_env(name)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("production configuration error: missing required '{name}'"))
    };
    let db_url = req("DATABASE_URL")?;
    calvik_core::security::validate_production_secret(
        "DATABASE_URL",
        &db_url,
        &["calvik_dev_password_change_me"],
    )?;
    let keks = req("CALVIK_KEKS")?;
    calvik_core::security::validate_production_secret("CALVIK_KEKS", &keks, &[])?;
    let jwt = req("CALVIK_JWT_SECRET")?;
    calvik_core::security::validate_production_secret(
        "CALVIK_JWT_SECRET",
        &jwt,
        &["calvik_local_jwt_secret_change_in_production_64_bytes_minimum"],
    )?;
    let lk_key = req("LIVEKIT_API_KEY")?;
    calvik_core::security::validate_production_secret("LIVEKIT_API_KEY", &lk_key, &["devkey"])?;
    let lk_sec = req("LIVEKIT_API_SECRET")?;
    calvik_core::security::validate_production_secret(
        "LIVEKIT_API_SECRET",
        &lk_sec,
        &["devsecret_calvik_local_only_change_in_prod_32chars"],
    )?;
    let _ = req("S3_ENDPOINT")?;
    let _ = req("S3_BUCKET")?;
    let s3_ak = req("S3_ACCESS_KEY")?;
    calvik_core::security::validate_production_secret("S3_ACCESS_KEY", &s3_ak, &["calvikadmin"])?;
    let s3_sk = req("S3_SECRET_KEY")?;
    calvik_core::security::validate_production_secret(
        "S3_SECRET_KEY",
        &s3_sk,
        &["calvikadminsecret"],
    )?;
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    validate_production_api_env(|k| std::env::var(k).ok())?;

    let database_url = require_env("DATABASE_URL")?;
    let redis_url = require_env("REDIS_URL")?;
    let nats_url = require_env("NATS_URL")?;
    let active_kek_id = require_env("CALVIK_ACTIVE_KEK_ID")?;
    let raw_keks = require_env("CALVIK_KEKS")?;
    let jwt_secret = require_env("CALVIK_JWT_SECRET")?;
    let bind_addr = std::env::var("CALVIK_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());

    let pool = calvik_db::create_pool(&database_url).await?;
    calvik_db::run_migrations(&pool).await?;

    let redis = AppState::try_connect_redis(&redis_url).await;
    let nats = AppState::try_connect_nats(&nats_url).await;
    let keyring = KekKeyring::from_env_str(active_kek_id, &raw_keks)?;

    let calvik_env = std::env::var("CALVIK_ENV").unwrap_or_else(|_| "development".into());
    let enable_mock_providers = !calvik_core::security::is_production_env(&calvik_env)
        && std::env::var("CALVIK_ENABLE_MOCK_PROVIDERS")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false);
    let opt_env = |name: &str| {
        std::env::var(name)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let mock_webhook_secret = opt_env("CALVIK_MOCK_WEBHOOK_SECRET")
        .unwrap_or_else(|| "calvik_mock_webhook_secret_dev".into());

    let state = AppState {
        pool,
        redis: Arc::new(RwLock::new(redis)),
        redis_url,
        nats: Arc::new(RwLock::new(nats)),
        nats_url,
        keyring: Arc::new(RwLock::new(keyring)),
        jwt_secret,
        livekit_url: require_env("LIVEKIT_URL")?,
        livekit_api_key: require_env("LIVEKIT_API_KEY")?,
        livekit_api_secret: require_env("LIVEKIT_API_SECRET")?,
        allow_private_webhooks: std::env::var("CALVIK_ALLOW_PRIVATE_WEBHOOKS")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false),
        calvik_env,
        enable_mock_providers,
        operator_secret: opt_env("CALVIK_OPERATOR_SECRET"),
        payment_webhook_secret: opt_env("CALVIK_PAYMENT_WEBHOOK_SECRET"),
        carrier_webhook_secret: opt_env("CALVIK_CARRIER_WEBHOOK_SECRET"),
        mock_webhook_secret,
        adapters: Arc::new(LiveCarrierRegistry::with_mock_enabled(enable_mock_providers)),
        rtp_captures: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
    };

    tracing::info!(%bind_addr, "calvik-api listening");
    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    axum::serve(listener, build_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("calvik-api graceful shutdown complete");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("calvik-api received shutdown signal, draining connections");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Method, Request, StatusCode},
    };
    use calvik_core::crypto::sign_webhook_payload;
    use chrono::Utc;
    use serde_json::json;
    use tower::ServiceExt;

    async fn test_app_state() -> AppState {
        let _ = dotenvy::dotenv();
        let db_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://calvik:calvik_dev_password_change_me@127.0.0.1:55432/calvik".into());
        let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:56379".into());
        let nats_url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:54222".into());
        let active_kek = std::env::var("CALVIK_ACTIVE_KEK_ID").unwrap_or_else(|_| "v1".into());
        let raw_keks = std::env::var("CALVIK_KEKS")
            .unwrap_or_else(|_| "v1:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=".into());
        let jwt_secret = std::env::var("CALVIK_JWT_SECRET")
            .unwrap_or_else(|_| "calvik_local_jwt_secret_change_in_production_64_bytes_minimum".into());

        let pool = calvik_db::create_pool(&db_url).await.unwrap();
        calvik_db::run_migrations(&pool).await.unwrap();
        let redis = AppState::try_connect_redis(&redis_url).await;
        let nats = AppState::try_connect_nats(&nats_url).await;
        let keyring = KekKeyring::from_env_str(active_kek, &raw_keks).unwrap();

        AppState {
            pool,
            redis: Arc::new(RwLock::new(redis)),
            redis_url,
            nats: Arc::new(RwLock::new(nats)),
            nats_url,
            keyring: Arc::new(RwLock::new(keyring)),
            jwt_secret,
            livekit_url: "ws://127.0.0.1:57880".into(),
            livekit_api_key: "devkey".into(),
            livekit_api_secret: "devsecret_calvik_local_only_change_in_prod_32chars".into(),
            allow_private_webhooks: false,
            calvik_env: "development".into(),
            enable_mock_providers: true,
            operator_secret: Some("op_secret_test".into()),
            payment_webhook_secret: Some("pay_secret_test".into()),
            carrier_webhook_secret: Some("carrier_secret_test".into()),
            mock_webhook_secret: "mock_secret_test".into(),
            adapters: Arc::new(LiveCarrierRegistry::with_mock_enabled(true)),
            rtp_captures: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }

    async fn json_req(
        app: &Router,
        method: Method,
        uri: &str,
        headers: &[(&str, &str)],
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        let req_body = match body {
            Some(v) => {
                builder = builder.header("content-type", "application/json");
                Body::from(serde_json::to_vec(&v).unwrap())
            }
            None => Body::empty(),
        };
        let resp = app.clone().oneshot(builder.body(req_body).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let val = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
        (status, val)
    }

    #[tokio::test]
    async fn api_regression_security_billing_lookup_and_otp() {
        let state = test_app_state().await;
        let app = build_router(state);
        let uid = uuid::Uuid::new_v4().simple().to_string();

        // Register user & get token + live default tenant
        let (st, reg) = json_req(
            &app,
            Method::POST,
            "/auth/register",
            &[],
            Some(json!({
                "email": format!("reg_{uid}@example.com"),
                "password": "Password123!",
                "full_name": "Reg Tester"
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let tok = reg["token"].as_str().unwrap().to_string();
        let live_tid = reg["default_tenant"]["id"].as_str().unwrap().to_string();
        let auth_live = format!("Bearer {tok}");

        // BUG-007: Live self-service topup blocked (403); operator secret or payment webhook allowed
        let (st_top_fail, _) = json_req(
            &app,
            Method::POST,
            "/v1/billing/topup",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"amount_micros": 100000})),
        )
        .await;
        assert_eq!(st_top_fail, StatusCode::FORBIDDEN);

        let pay_body = serde_json::to_vec(&json!({
            "payment_id": format!("pay_{uid}"),
            "tenant_id": live_tid,
            "amount_micros": 500000
        }))
        .unwrap();
        let pay_sig = sign_webhook_payload(Utc::now().timestamp(), &pay_body, "pay_secret_test", None).unwrap();
        let pay_req = Request::builder()
            .method(Method::POST)
            .uri("/v1/billing/payment-webhook")
            .header("content-type", "application/json")
            .header("x-calvik-signature", &pay_sig)
            .body(Body::from(pay_body.clone()))
            .unwrap();
        let pay_resp = app.clone().oneshot(pay_req).await.unwrap();
        assert_eq!(pay_resp.status(), StatusCode::OK);

        // BUG-001: Unsigned inbound carrier webhook rejected (401)
        let (st_wh_unauth, _) = json_req(
            &app,
            Method::POST,
            "/webhooks/inbound/telnyx",
            &[],
            Some(json!({"event_id": format!("ev_{uid}"), "status": "delivered"})),
        )
        .await;
        assert_eq!(st_wh_unauth, StatusCode::UNAUTHORIZED);

        // BUG-002: Unauthenticated /v1/voice/relay rejected (401)
        let (st_ws_unauth, _) = json_req(&app, Method::GET, "/v1/voice/relay", &[], None).await;
        assert_eq!(st_ws_unauth, StatusCode::UNAUTHORIZED);

        // BUG-005: Mock lookup caches result and second lookup hits cache without billing
        let (st_prov, _) = json_req(
            &app,
            Method::POST,
            "/v1/providers",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"provider":"mock","channel":"lookup","display_name":"Mock LK","credentials":{"scenario":"success"}})),
        )
        .await;
        assert_eq!(st_prov, StatusCode::CREATED);

        let lk_num = format!("+1415555{}", uid[..4].replace(|c: char| !c.is_ascii_digit(), "1"));
        let (st_lk1, v_lk1) = json_req(
            &app,
            Method::POST,
            "/v1/lookup",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"phone_number": lk_num})),
        )
        .await;
        assert_eq!(st_lk1, StatusCode::OK);
        assert_eq!(v_lk1["cached"], false);

        let (st_lk2, v_lk2) = json_req(
            &app,
            Method::POST,
            "/v1/lookup",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"phone_number": lk_num})),
        )
        .await;
        assert_eq!(st_lk2, StatusCode::OK);
        assert_eq!(v_lk2["cached"], true);
        assert_eq!(v_lk2["source_mode"], "cache_hit");

        // BUG-008: OTP lockout returns 429 TOO_MANY_REQUESTS
        let _ = json_req(
            &app,
            Method::POST,
            "/v1/numbers",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"e164_number": format!("+1415888{}", uid[..4].replace(|c: char| !c.is_ascii_digit(), "2")), "friendly_name": "DID"})),
        )
        .await;
        let _ = json_req(
            &app,
            Method::POST,
            "/v1/providers",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"provider":"mock","channel":"sms","display_name":"Mock SMS","credentials":{"scenario":"success"}})),
        )
        .await;
        let (st_vs, v_vs) = json_req(
            &app,
            Method::POST,
            "/v1/verify/start",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"to": "+14155550999", "channel": "sms"})),
        )
        .await;
        assert_eq!(st_vs, StatusCode::CREATED);
        let vid = v_vs["id"].as_str().unwrap();
        for _ in 0..5 {
            let (s, _) = json_req(
                &app,
                Method::POST,
                "/v1/verify/check",
                &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
                Some(json!({"verification_id": vid, "code": "000000"})),
            )
            .await;
            assert_eq!(s, StatusCode::OK);
        }
        let (st_lock, _) = json_req(
            &app,
            Method::POST,
            "/v1/verify/check",
            &[("authorization", &auth_live), ("x-tenant-id", &live_tid)],
            Some(json!({"verification_id": vid, "code": "000000"})),
        )
        .await;
        assert_eq!(st_lock, StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn api_regression_real_rtp_stream_capture_and_empty_stream_no_synthetic_wav() {
        use tokio::net::UdpSocket;

        unsafe {
            std::env::set_var("S3_ENDPOINT", std::env::var("S3_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:59000".into()));
            std::env::set_var("S3_BUCKET", std::env::var("S3_BUCKET").unwrap_or_else(|_| "calvik-recordings".into()));
            std::env::set_var("S3_ACCESS_KEY", std::env::var("S3_ACCESS_KEY").unwrap_or_else(|_| "calvikadmin".into()));
            std::env::set_var("S3_SECRET_KEY", std::env::var("S3_SECRET_KEY").unwrap_or_else(|_| "calvikadminsecret".into()));
        }

        let state = test_app_state().await;
        let app = build_router(state);
        let uid = uuid::Uuid::new_v4().simple().to_string();

        let (st, reg) = json_req(
            &app,
            Method::POST,
            "/auth/register",
            &[],
            Some(json!({
                "email": format!("rtp_{uid}@example.com"),
                "password": "Password123!",
                "full_name": "RTP Tester"
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let tok = reg["token"].as_str().unwrap().to_string();
        let tid = reg["default_tenant"]["id"].as_str().unwrap().to_string();
        let auth = format!("Bearer {tok}");

        // Fund tenant via signed payment webhook
        let pay_body = serde_json::to_vec(&json!({
            "payment_id": format!("pay_rtp_{uid}"),
            "tenant_id": tid,
            "amount_micros": 10_000_000
        }))
        .unwrap();
        let pay_sig = sign_webhook_payload(Utc::now().timestamp(), &pay_body, "pay_secret_test", None).unwrap();
        let pay_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/billing/payment-webhook")
                    .header("content-type", "application/json")
                    .header("x-calvik-signature", &pay_sig)
                    .body(Body::from(pay_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pay_resp.status(), StatusCode::OK);

        let did = format!("+1415777{}", uid[..4].replace(|c: char| !c.is_ascii_digit(), "3"));
        let _ = json_req(
            &app,
            Method::POST,
            "/v1/numbers",
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({"e164_number": did, "friendly_name": "RTP DID"})),
        )
        .await;

        // 1) Real UDP SIP + RTP responder streaming 1000Hz PCMU packets AFTER call setup
        let uas = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sip_port = uas.local_addr().unwrap().port();
        let peer_rtp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let peer_rtp_port = peer_rtp.local_addr().unwrap().port();

        let (port_tx, port_rx) = tokio::sync::oneshot::channel::<u16>();
        let server_task = tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            let (n, peer) = uas.recv_from(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let caller_rtp_port = req
                .lines()
                .find_map(|l| l.trim().strip_prefix("m=audio "))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap();
            let sdp = format!(
                "v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=RTPCapUAS\r\nc=IN IP4 127.0.0.1\r\nt=0 0\r\nm=audio {peer_rtp_port} RTP/AVP 0\r\na=rtpmap:0 PCMU/8000\r\n"
            );
            let ok = format!("SIP/2.0 200 OK\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{}", sdp.len(), sdp);
            uas.send_to(ok.as_bytes(), peer).await.unwrap();
            let _ = uas.recv_from(&mut buf).await.unwrap(); // ACK

            // Send 3 packets immediately during setup
            for seq in 0u16..3 {
                let mut pkt = vec![0x80u8, 0x00u8];
                pkt.extend_from_slice(&seq.to_be_bytes());
                pkt.extend_from_slice(&(seq as u32 * 160).to_be_bytes());
                pkt.extend_from_slice(&0xABCD1234u32.to_be_bytes());
                for i in 0..160 {
                    let s = (((seq as usize * 160 + i) as f32) * 2.0 * std::f32::consts::PI * 1000.0 / 8000.0).sin();
                    pkt.push(calvik_adapters::mock::pcm16_to_ulaw((s * 12000.0) as i16));
                }
                peer_rtp.send_to(&pkt, format!("127.0.0.1:{caller_rtp_port}")).await.unwrap();
            }
            let _ = port_tx.send(caller_rtp_port);
            (peer_rtp, caller_rtp_port)
        });

        let (st_tr, _) = json_req(
            &app,
            Method::POST,
            "/v1/sip-trunks",
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({
                "pool_name": "rtp_pool",
                "provider": "mock",
                "priority": 1,
                "sip_uri": format!("sip:127.0.0.1:{sip_port}")
            })),
        )
        .await;
        assert_eq!(st_tr, StatusCode::CREATED);

        let (st_call, call_res) = json_req(
            &app,
            Method::POST,
            "/v1/calls",
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({
                "from": did,
                "to": "+14155550123",
                "trunk_pool": "rtp_pool"
            })),
        )
        .await;
        assert_eq!(st_call, StatusCode::CREATED);
        let call_id = call_res["id"].as_str().unwrap().to_string();
        assert_eq!(call_res["rtp_capture_active"], true);

        let (peer_rtp, caller_rtp_port) = server_task.await.unwrap();
        let _ = port_rx.await.unwrap();

        // Stream 5 MORE RTP packets while the call is active (post-setup!)
        for seq in 3u16..8 {
            let mut pkt = vec![0x80u8, 0x00u8];
            pkt.extend_from_slice(&seq.to_be_bytes());
            pkt.extend_from_slice(&(seq as u32 * 160).to_be_bytes());
            pkt.extend_from_slice(&0xABCD1234u32.to_be_bytes());
            for i in 0..160 {
                let s = (((seq as usize * 160 + i) as f32) * 2.0 * std::f32::consts::PI * 1000.0 / 8000.0).sin();
                pkt.push(calvik_adapters::mock::pcm16_to_ulaw((s * 12000.0) as i16));
            }
            peer_rtp.send_to(&pkt, format!("127.0.0.1:{caller_rtp_port}")).await.unwrap();
        }
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;

        let (st_hangup, hangup_res) = json_req(
            &app,
            Method::POST,
            &format!("/v1/calls/{call_id}/actions"),
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({"action": "hangup"})),
        )
        .await;
        assert_eq!(st_hangup, StatusCode::OK);
        assert!(hangup_res["recording_s3_key"].as_str().is_some(), "expected real RTP recording key");

        // Download recording and verify exact WAV length matches 8 * 160 = 1280 PCM16 samples!
        let rec_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/v1/calls/{call_id}/recording"))
                    .header("authorization", &auth)
                    .header("x-tenant-id", &tid)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rec_resp.status(), StatusCode::OK);
        let wav_bytes = axum::body::to_bytes(rec_resp.into_body(), usize::MAX).await.unwrap();
        assert!(wav_bytes.starts_with(b"RIFF"));
        assert_eq!(wav_bytes.len(), 44 + 8 * 160 * 2);

        // 2) Call with NO RTP media must NOT generate a synthetic WAV recording
        let (st_tr2, _) = json_req(
            &app,
            Method::POST,
            "/v1/sip-trunks",
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({
                "pool_name": "no_rtp_pool",
                "provider": "mock",
                "priority": 1,
                "sip_uri": "sip:no-media.mock.local:5060"
            })),
        )
        .await;
        assert_eq!(st_tr2, StatusCode::CREATED);

        let (st_c2, c2_res) = json_req(
            &app,
            Method::POST,
            "/v1/calls",
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({
                "from": did,
                "to": "+14155550124",
                "trunk_pool": "no_rtp_pool"
            })),
        )
        .await;
        assert_eq!(st_c2, StatusCode::CREATED);
        let c2_id = c2_res["id"].as_str().unwrap().to_string();

        let (st_h2, h2_res) = json_req(
            &app,
            Method::POST,
            &format!("/v1/calls/{c2_id}/actions"),
            &[("authorization", &auth), ("x-tenant-id", &tid)],
            Some(json!({"action": "hangup"})),
        )
        .await;
        assert_eq!(st_h2, StatusCode::OK);
        assert!(h2_res["recording_s3_key"].is_null(), "empty RTP stream must NOT produce synthetic WAV");
    }

    #[test]
    fn production_rejects_missing_or_dev_s3_and_livekit_credentials() {
        use std::collections::HashMap;
        let mut prod_env: HashMap<&str, &str> = HashMap::from([
            ("CALVIK_ENV", "production"),
            ("DATABASE_URL", "postgres://calvik_app:strong_prod_pw@postgres:5432/calvik"),
            ("CALVIK_KEKS", "v1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
            ("CALVIK_JWT_SECRET", "prod_jwt_secret_64_chars_random_hex_0123456789abcdef0123456789"),
            ("LIVEKIT_API_KEY", "lk_prod_key_12345"),
            ("LIVEKIT_API_SECRET", "lk_prod_secret_at_least_32_characters_long"),
            ("S3_ENDPOINT", "https://s3.us-east-1.amazonaws.com"),
            ("S3_BUCKET", "calvik-prod-recordings"),
            ("S3_ACCESS_KEY", "AKIA_PROD_EXAMPLE"),
            ("S3_SECRET_KEY", "prod_s3_secret_key_value"),
        ]);
        assert!(validate_production_api_env(|k| prod_env.get(k).map(|v| (*v).to_string())).is_ok());
        assert!(routes_voice::resolve_s3_config_with(|k| prod_env.get(k).map(|v| (*v).to_string())).is_ok());

        // Missing or dev S3 credentials must fail in production
        prod_env.insert("S3_ACCESS_KEY", "calvikadmin");
        assert!(validate_production_api_env(|k| prod_env.get(k).map(|v| (*v).to_string())).is_err());
        assert!(routes_voice::resolve_s3_config_with(|k| prod_env.get(k).map(|v| (*v).to_string())).is_err());
        prod_env.remove("S3_ACCESS_KEY");
        assert!(routes_voice::resolve_s3_config_with(|k| prod_env.get(k).map(|v| (*v).to_string())).is_err());
        prod_env.insert("S3_ACCESS_KEY", "AKIA_PROD_EXAMPLE");

        // Dev LiveKit credentials must fail in production
        prod_env.insert("LIVEKIT_API_KEY", "devkey");
        assert!(validate_production_api_env(|k| prod_env.get(k).map(|v| (*v).to_string())).is_err());
        prod_env.insert("LIVEKIT_API_KEY", "lk_prod_key_12345");
        prod_env.insert("LIVEKIT_API_SECRET", "devsecret_calvik_local_only_change_in_prod_32chars");
        assert!(validate_production_api_env(|k| prod_env.get(k).map(|v| (*v).to_string())).is_err());

        // Development keeps convenient S3 local fallbacks
        let dev_env: HashMap<&str, &str> = HashMap::from([
            ("CALVIK_ENV", "development"),
            ("S3_ENDPOINT", "http://127.0.0.1:59000"),
            ("S3_BUCKET", "calvik-recordings"),
        ]);
        let (_, _, ak, sk, _) =
            routes_voice::resolve_s3_config_with(|k| dev_env.get(k).map(|v| (*v).to_string())).unwrap();
        assert_eq!(ak, "calvikadmin");
        assert_eq!(sk, "calvikadminsecret");
    }
}
