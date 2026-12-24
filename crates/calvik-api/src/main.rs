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
            "/v1/sip-trunks/{id}/reset",
            post(routes_voice::reset_trunk_circuit),
        )
        .route(
            "/v1/agents",
            get(routes_voice::list_agents).post(routes_voice::create_agent),
        )
        .route("/v1/agents/{id}", delete(routes_voice::delete_agent))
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
            get(routes_voice::download_recording),
        )
        .route("/v1/voice/token", post(routes_voice::issue_voice_token))
        .route("/v1/voice/relay", get(routes_voice::voice_relay_ws))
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
            "/v1/verifications",
            get(routes_verify_billing::list_verifications),
        )
        .route("/v1/billing/wallet", get(routes_verify_billing::wallet))
        .route("/v1/billing/topup", post(routes_verify_billing::topup))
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://calvik:calvik_dev_password_change_me@127.0.0.1:55432/calvik".into());
    let redis_url =
        std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:56379".into());
    let nats_url =
        std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:54222".into());
    let active_kek_id = std::env::var("CALVIK_ACTIVE_KEK_ID").unwrap_or_else(|_| "v1".into());
    let raw_keks = std::env::var("CALVIK_KEKS")
        .unwrap_or_else(|_| "v1:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=".into());
    let jwt_secret = std::env::var("CALVIK_JWT_SECRET")
        .unwrap_or_else(|_| "calvik_local_jwt_secret_change_in_production_64_bytes_minimum".into());
    let bind_addr = std::env::var("CALVIK_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());

    let pool = calvik_db::create_pool(&database_url).await?;
    calvik_db::run_migrations(&pool).await?;

    let redis = AppState::try_connect_redis(&redis_url).await;
    let nats = AppState::try_connect_nats(&nats_url).await;
    let keyring = KekKeyring::from_env_str(active_kek_id, &raw_keks)?;

    let state = AppState {
        pool,
        redis: Arc::new(RwLock::new(redis)),
        redis_url,
        nats: Arc::new(RwLock::new(nats)),
        nats_url,
        keyring: Arc::new(RwLock::new(keyring)),
        jwt_secret,
        livekit_url: std::env::var("LIVEKIT_URL")
            .unwrap_or_else(|_| "ws://127.0.0.1:57880".into()),
        livekit_api_key: std::env::var("LIVEKIT_API_KEY").unwrap_or_else(|_| "devkey".into()),
        livekit_api_secret: std::env::var("LIVEKIT_API_SECRET")
            .unwrap_or_else(|_| "devsecret_calvik_local_only_change_in_prod_32chars".into()),
        allow_private_webhooks: std::env::var("CALVIK_ALLOW_PRIVATE_WEBHOOKS")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false),
        adapters: Arc::new(LiveCarrierRegistry::new()),
    };

    tracing::info!(%bind_addr, "calvik-api listening");
    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    axum::serve(listener, build_router(state)).await?;
    Ok(())
}
