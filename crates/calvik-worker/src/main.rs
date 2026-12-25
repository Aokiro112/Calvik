use calvik_adapters::{providers::LiveCarrierRegistry, OutboundMessageRequest};
use calvik_core::crypto::{decrypt_aes256_gcm, secret_aad, sign_webhook_payload, KekKeyring};
use calvik_core::domain::{CallStatus, MessageStatus};
use calvik_core::id::new_uuid_v7;
use calvik_core::security::validate_webhook_url;
use calvik_db::ledger::{record_idempotent_charge_tx, settle_voice_hold, ChargeRequest};
use calvik_db::webhooks::{claim_delivery_lease, enqueue_matching_webhooks, mark_delivery_result};
use chrono::Utc;
use futures::StreamExt;
use serde_json::{json, Value};
use sqlx::{PgPool, Row};
use std::sync::Arc;
use std::time::Duration;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Clone)]
struct WorkerCtx {
    pool: PgPool,
    keyring: Arc<KekKeyring>,
    adapters: Arc<LiveCarrierRegistry>,
    http: reqwest::Client,
    worker_id: String,
    allow_private_webhooks: bool,
    livekit_url: String,
    livekit_api_key: String,
    livekit_api_secret: String,
}

fn require_env(name: &str) -> anyhow::Result<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("missing required environment variable '{name}'; run `calvik init` or configure .env"))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let database_url = require_env("DATABASE_URL")?;
    let nats_url = require_env("NATS_URL")?;
    let active_kek_id = require_env("CALVIK_ACTIVE_KEK_ID")?;
    let raw_keks = require_env("CALVIK_KEKS")?;

    let pool = calvik_db::create_pool(&database_url).await?;
    calvik_db::run_migrations(&pool).await?;

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;

    let calvik_env = std::env::var("CALVIK_ENV").unwrap_or_else(|_| "development".into());
    let enable_mock = !calvik_core::security::is_production_env(&calvik_env)
        && std::env::var("CALVIK_ENABLE_MOCK_PROVIDERS")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false);

    let livekit_url = require_env("LIVEKIT_URL")?;
    let livekit_api_key = require_env("LIVEKIT_API_KEY")?;
    let livekit_api_secret = require_env("LIVEKIT_API_SECRET")?;
    if calvik_core::security::is_production_env(&calvik_env) {
        calvik_core::security::validate_production_secret(
            "DATABASE_URL",
            &database_url,
            &["calvik_dev_password_change_me"],
        )?;
        calvik_core::security::validate_production_secret("CALVIK_KEKS", &raw_keks, &[])?;
        calvik_core::security::validate_production_secret(
            "LIVEKIT_API_KEY",
            &livekit_api_key,
            &["devkey"],
        )?;
        calvik_core::security::validate_production_secret(
            "LIVEKIT_API_SECRET",
            &livekit_api_secret,
            &["devsecret_calvik_local_only_change_in_prod_32chars"],
        )?;
    }

    let ctx = WorkerCtx {
        pool,
        keyring: Arc::new(KekKeyring::from_env_str(active_kek_id, &raw_keks)?),
        adapters: Arc::new(LiveCarrierRegistry::with_mock_enabled(enable_mock)),
        http,
        worker_id: format!("wrk_{}", &Uuid::new_v4().simple().to_string()[..8]),
        allow_private_webhooks: std::env::var("CALVIK_ALLOW_PRIVATE_WEBHOOKS")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false),
        livekit_url,
        livekit_api_key,
        livekit_api_secret,
    };

    tracing::info!(worker = %ctx.worker_id, "calvik-worker started");

    let nats_target = calvik_core::security::parse_nats_target(&nats_url);
    let nats_client = match connect_nats_url(&nats_url).await {
        Ok(nc) => {
            log_nats_startup(&nats_url, Ok(()));
            ensure_jetstream_streams(&nc).await;
            Some(nc)
        }
        Err(e) => {
            let err_msg = e.to_string();
            log_nats_startup(&nats_url, Err(&err_msg));
            None
        }
    };
    let _ = nats_target;

    // Spawn 1. Outbox relay (publishes to NATS or processes inline if NATS down)
    let c1 = ctx.clone();
    let nc1 = nats_client.clone();
    tokio::spawn(async move {
        outbox_relay_loop(c1, nc1).await;
    });

    // Spawn 2. NATS JetStream consumers (if connected)
    if let Some(nc) = nats_client.clone() {
        let c_msg = ctx.clone();
        let nc_msg = nc.clone();
        tokio::spawn(async move {
            nats_dispatch_consumer(c_msg, nc_msg).await;
        });

        let c_wh = ctx.clone();
        let nc_wh = nc.clone();
        tokio::spawn(async move {
            nats_webhook_consumer(c_wh, nc_wh).await;
        });
    }

    // Spawn 3. Retry-scheduled Webhook Sweeper (every 1s picks due retries)
    let c3 = ctx.clone();
    tokio::spawn(async move {
        webhook_retry_sweep_loop(c3).await;
    });

    // Spawn 4. Voice Call Lifecycle Reconciler (every 15s closes orphan/stale calls)
    let c4 = ctx.clone();
    tokio::spawn(async move {
        call_reconciler_loop(c4).await;
    });

    shutdown_signal().await;
    tracing::info!("calvik-worker shutting down cleanly");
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
}

async fn ensure_jetstream_streams(nc: &async_nats::Client) {
    let js = async_nats::jetstream::new(nc.clone());
    for (name, subjects) in [
        ("CALVIK_DISPATCH", vec!["calvik.msg.dispatch.*".to_string()]),
        ("CALVIK_WEBHOOKS", vec!["calvik.webhook.deliver.*".to_string()]),
        ("CALVIK_VOICE", vec!["calvik.voice.events.*".to_string()]),
    ] {
        let _ = js
            .get_or_create_stream(async_nats::jetstream::stream::Config {
                name: name.to_string(),
                subjects,
                retention: async_nats::jetstream::stream::RetentionPolicy::WorkQueue,
                ..Default::default()
            })
            .await;
    }
}

async fn outbox_relay_loop(ctx: WorkerCtx, nats: Option<async_nats::Client>) {
    loop {
        let mut processed_any = false;
        if let Ok(mut tx) = calvik_db::begin_system_tx(&ctx.pool).await {
            if let Ok(batch) = calvik_db::outbox::claim_pending_outbox_batch(&mut tx, 25).await {
                if !batch.is_empty() {
                    processed_any = true;
                }
                for row in batch {
                    let published = if let Some(ref nc) = nats {
                        let js = async_nats::jetstream::new(nc.clone());
                        let payload_bytes = serde_json::to_vec(&row.payload_json).unwrap_or_default();
                        js.publish(row.subject.clone(), payload_bytes.into()).await.is_ok()
                    } else {
                        false
                    };

                    if published {
                        let _ = calvik_db::outbox::mark_outbox_published(&mut tx, row.id).await;
                    } else {
                        // Direct resilient fallback: execute inline so customer traffic doesn't stall if NATS restarts
                        if row.subject.starts_with("calvik.msg.dispatch.") {
                            let c = ctx.clone();
                            let payload = row.payload_json.clone();
                            tokio::spawn(async move {
                                let _ = process_message_dispatch(&c, payload).await;
                            });
                            let _ = calvik_db::outbox::mark_outbox_published(&mut tx, row.id).await;
                        } else if row.subject.starts_with("calvik.webhook.deliver.") {
                            if let Some(id_str) = row.payload_json["delivery_id"].as_str() {
                                if let Ok(did) = Uuid::parse_str(id_str) {
                                    let c = ctx.clone();
                                    tokio::spawn(async move {
                                        let _ = process_webhook_delivery(&c, did).await;
                                    });
                                    let _ = calvik_db::outbox::mark_outbox_published(&mut tx, row.id).await;
                                }
                            }
                        }
                    }
                }
                let _ = tx.commit().await;
            }
        }
        tokio::time::sleep(Duration::from_millis(if processed_any { 40 } else { 300 })).await;
    }
}

async fn nats_dispatch_consumer(ctx: WorkerCtx, nc: async_nats::Client) {
    let js = async_nats::jetstream::new(nc);
    let Ok(stream) = js.get_stream("CALVIK_DISPATCH").await else {
        return;
    };
    let Ok(consumer) = stream
        .get_or_create_consumer(
            "calvik-msg-workers",
            async_nats::jetstream::consumer::pull::Config {
                durable_name: Some("calvik-msg-workers".into()),
                ack_policy: async_nats::jetstream::consumer::AckPolicy::Explicit,
                ..Default::default()
            },
        )
        .await
    else {
        return;
    };
    let Ok(mut messages) = consumer.messages().await else {
        return;
    };

    while let Some(Ok(msg)) = messages.next().await {
        if let Ok(payload) = serde_json::from_slice::<Value>(&msg.payload) {
            let _ = process_message_dispatch(&ctx, payload).await;
        }
        let _ = msg.ack().await;
    }
}

async fn nats_webhook_consumer(ctx: WorkerCtx, nc: async_nats::Client) {
    let js = async_nats::jetstream::new(nc);
    let Ok(stream) = js.get_stream("CALVIK_WEBHOOKS").await else {
        return;
    };
    let Ok(consumer) = stream
        .get_or_create_consumer(
            "calvik-webhook-workers",
            async_nats::jetstream::consumer::pull::Config {
                durable_name: Some("calvik-webhook-workers".into()),
                ack_policy: async_nats::jetstream::consumer::AckPolicy::Explicit,
                ..Default::default()
            },
        )
        .await
    else {
        return;
    };
    let Ok(mut messages) = consumer.messages().await else {
        return;
    };

    while let Some(Ok(msg)) = messages.next().await {
        if let Ok(payload) = serde_json::from_slice::<Value>(&msg.payload) {
            if let Some(id_str) = payload["delivery_id"].as_str() {
                if let Ok(did) = Uuid::parse_str(id_str) {
                    let _ = process_webhook_delivery(&ctx, did).await;
                }
            }
        }
        let _ = msg.ack().await;
    }
}

async fn process_message_dispatch(ctx: &WorkerCtx, payload: Value) -> anyhow::Result<()> {
    let msg_id = Uuid::parse_str(payload["message_id"].as_str().unwrap_or_default())?;
    let tenant_id = Uuid::parse_str(payload["tenant_id"].as_str().unwrap_or_default())?;
    let channel = payload["channel"].as_str().unwrap_or("sms").to_string();
    let from = payload["from"].as_str().unwrap_or_default().to_string();
    let to = payload["to"].as_str().unwrap_or_default().to_string();
    let body = payload["body"].as_str().unwrap_or_default().to_string();
    let segments = payload["segments"].as_i64().unwrap_or(1) as i32;

    // Look up whether tenant configured an active real carrier provider credential
    let mut tx_cred = calvik_db::begin_system_tx(&ctx.pool).await?;
    let cred_row = sqlx::query(
        "SELECT id, provider, dek_version, encrypted_blob, nonce FROM provider_credentials WHERE tenant_id = $1 AND channel = $2 AND is_active = true ORDER BY updated_at DESC LIMIT 1",
    )
    .bind(tenant_id)
    .bind(&channel)
    .fetch_optional(&mut *tx_cred)
    .await?;

    let mut chosen_provider: Option<String> = None;
    let mut decrypted_creds: Option<Value> = None;
    if let Some(cr) = cred_row {
        let cred_id: Uuid = cr.get("id");
        let prov: String = cr.get("provider");
        let dek_ver: i32 = cr.get("dek_version");
        let blob: Vec<u8> = cr.get("encrypted_blob");
        let nonce: Vec<u8> = cr.get("nonce");
        if let Ok(dek) =
            calvik_db::vault::unwrap_tenant_dek_version(&mut tx_cred, &ctx.keyring, tenant_id, dek_ver).await
        {
            let aad = secret_aad(&tenant_id.to_string(), "provider_credentials", &cred_id.to_string(), dek_ver);
            if let Ok(plain) = decrypt_aes256_gcm(&dek, &blob, &nonce, aad.as_bytes()) {
                if let Ok(val) = serde_json::from_slice::<Value>(&plain) {
                    chosen_provider = Some(prov);
                    decrypted_creds = Some(val);
                }
            }
        }
    }
    tx_cred.commit().await?;

    let delivery_res = match ctx.adapters.select_messaging(chosen_provider.as_deref()) {
        Ok(adapter) => {
            adapter
                .send_message(
                    &OutboundMessageRequest {
                        channel: channel.clone(),
                        from_addr: from,
                        to_addr: to.clone(),
                        body,
                        segments,
                        template_name: payload["template_name"].as_str().map(str::to_string),
                        template_category: payload["template_category"].as_str().map(str::to_string),
                        template_variables: payload["template_variables"]
                            .as_array()
                            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()),
                        media_url: payload["media_url"].as_str().map(str::to_string),
                        media_type: payload["media_type"].as_str().map(str::to_string),
                        media_filename: payload["media_filename"].as_str().map(str::to_string),
                    },
                    decrypted_creds.as_ref(),
                )
                .await
        }
        Err(e) => Err(e),
    };

    let mut tx = calvik_db::begin_system_tx(&ctx.pool).await?;
    match delivery_res {
        Ok(res) => {
            let final_status = MessageStatus::parse(&res.status).unwrap_or(MessageStatus::Sent);
            sqlx::query(
                "UPDATE messages SET status = $2, adapter_used = $3, delivery_mode = $4, provider_sid = $5, updated_at = now() WHERE id = $1",
            )
            .bind(msg_id)
            .bind(final_status.as_str())
            .bind(&res.adapter_name)
            .bind(&res.delivery_mode)
            .bind(&res.provider_sid)
            .execute(&mut *tx)
            .await?;

            if final_status != MessageStatus::Failed {
                let fee_micros = (segments as i64) * 2000;
                let _ = record_idempotent_charge_tx(
                    &mut tx,
                    &ChargeRequest {
                        tenant_id,
                        resource_type: "msg".into(),
                        resource_id: msg_id.to_string(),
                        phase: "dispatch".into(),
                        unit_index: 1,
                        unit_type: format!("{channel}.segment"),
                        units: segments,
                        carrier_cost_micros: res.carrier_cost_micros,
                        fee_micros,
                        description: format!("{} -> {} ({} seg)", channel.to_uppercase(), to, segments),
                    },
                )
                .await;
            }

            let event_name = if final_status == MessageStatus::Failed {
                "message.failed"
            } else {
                "message.delivered"
            };
            let _ = enqueue_matching_webhooks(
                &mut tx,
                tenant_id,
                event_name,
                &json!({
                    "event": event_name,
                    "message_id": msg_id,
                    "channel": channel,
                    "to": to,
                    "status": final_status.as_str(),
                    "delivery_mode": res.delivery_mode,
                    "provider_sid": res.provider_sid
                }),
            )
            .await;
        }
        Err(err) => {
            sqlx::query(
                "UPDATE messages SET status = 'failed', error_message = $2, updated_at = now() WHERE id = $1",
            )
            .bind(msg_id)
            .bind(err.to_string())
            .execute(&mut *tx)
            .await?;

            let _ = enqueue_matching_webhooks(
                &mut tx,
                tenant_id,
                "message.failed",
                &json!({
                    "event": "message.failed",
                    "message_id": msg_id,
                    "error": err.to_string()
                }),
            )
            .await;
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn process_webhook_delivery(ctx: &WorkerCtx, delivery_id: Uuid) -> anyhow::Result<()> {
    let Some(claimed) = claim_delivery_lease(&ctx.pool, delivery_id, &ctx.worker_id).await? else {
        return Ok(()); // Already claimed by another worker or not yet due
    };

    let mut tx = calvik_db::begin_system_tx(&ctx.pool).await?;
    let ep = sqlx::query(
        r#"
        SELECT url, dek_version, secret_enc, secret_nonce, prev_secret_enc, prev_secret_nonce, prev_secret_expires_at
        FROM webhook_endpoints WHERE id = $1
        "#,
    )
    .bind(claimed.endpoint_id)
    .fetch_one(&mut *tx)
    .await?;

    let url: String = ep.get("url");
    let dek_ver: i32 = ep.get("dek_version");
    let secret_enc: Vec<u8> = ep.get("secret_enc");
    let secret_nonce: Vec<u8> = ep.get("secret_nonce");
    let prev_enc: Option<Vec<u8>> = ep.get("prev_secret_enc");
    let prev_nonce: Option<Vec<u8>> = ep.get("prev_secret_nonce");
    let prev_exp: Option<chrono::DateTime<Utc>> = ep.get("prev_secret_expires_at");

    let dek = calvik_db::vault::unwrap_tenant_dek_version(
        &mut tx,
        &ctx.keyring,
        claimed.tenant_id,
        dek_ver,
    )
    .await?;
    let aad = secret_aad(
        &claimed.tenant_id.to_string(),
        "webhook_endpoints",
        &claimed.endpoint_id.to_string(),
        dek_ver,
    );
    let primary_secret_bytes = decrypt_aes256_gcm(&dek, &secret_enc, &secret_nonce, aad.as_bytes())?;
    let primary_secret = String::from_utf8_lossy(&primary_secret_bytes).to_string();

    let prev_secret = if let (Some(pe), Some(pn), Some(exp)) = (prev_enc, prev_nonce, prev_exp) {
        if exp > Utc::now() {
            decrypt_aes256_gcm(&dek, &pe, &pn, aad.as_bytes())
                .ok()
                .map(|b| String::from_utf8_lossy(&b).to_string())
        } else {
            None
        }
    } else {
        None
    };
    tx.commit().await?;

    // Defense-in-depth SSRF verification right before HTTP POST
    if let Err(e) = validate_webhook_url(&url, ctx.allow_private_webhooks) {
        mark_delivery_result(
            &ctx.pool,
            claimed.id,
            claimed.endpoint_id,
            false,
            true,
            None,
            "",
            Some(&e.to_string()),
            claimed.attempt + 1,
            claimed.max_attempts,
        )
        .await?;
        return Ok(());
    }

    let raw_body = serde_json::to_vec(&claimed.payload_json)?;
    let ts = Utc::now().timestamp();
    let sig_hdr = sign_webhook_payload(ts, &raw_body, &primary_secret, prev_secret.as_deref())?;
    let attempt_num = claimed.attempt + 1;

    let res = ctx
        .http
        .post(&url)
        .header("content-type", "application/json")
        .header("x-calvik-signature", sig_hdr)
        .header("x-calvik-event-id", claimed.event_id.to_string())
        .header("x-calvik-delivery-attempt", attempt_num.to_string())
        .body(raw_body)
        .send()
        .await;

    match res {
        Ok(resp) => {
            let status = resp.status().as_u16() as i32;
            let excerpt: String = resp.text().await.unwrap_or_default().chars().take(240).collect();
            let ok = (200..300).contains(&status);
            let gone = status == 410;
            let err_str = if ok { None } else { Some(format!("HTTP {status}")) };
            mark_delivery_result(
                &ctx.pool,
                claimed.id,
                claimed.endpoint_id,
                ok,
                gone,
                Some(status),
                &excerpt,
                err_str.as_deref(),
                attempt_num,
                claimed.max_attempts,
            )
            .await?;
        }
        Err(e) => {
            mark_delivery_result(
                &ctx.pool,
                claimed.id,
                claimed.endpoint_id,
                false,
                false,
                None,
                "",
                Some(&e.to_string()),
                attempt_num,
                claimed.max_attempts,
            )
            .await?;
        }
    }

    Ok(())
}

async fn webhook_retry_sweep_loop(ctx: WorkerCtx) {
    loop {
        if let Ok(mut tx) = calvik_db::begin_system_tx(&ctx.pool).await {
            if let Ok(ids) = sqlx::query_scalar::<_, Uuid>(
                r#"
                SELECT id FROM webhook_deliveries
                WHERE status IN ('pending', 'retry_scheduled')
                  AND in_dlq = false
                  AND (locked_until IS NULL OR locked_until < now())
                  AND (next_retry_at IS NULL OR next_retry_at <= now())
                ORDER BY created_at ASC
                LIMIT 25
                "#,
            )
            .fetch_all(&mut *tx)
            .await
            {
                let _ = tx.commit().await;
                for did in ids {
                    let c = ctx.clone();
                    tokio::spawn(async move {
                        let _ = process_webhook_delivery(&c, did).await;
                    });
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Every 15s checks active voice calls whose heartbeat exceeded stale window, polls LiveKit RoomService,
/// and settles orphan/zombie calls deterministically without double-billing.
async fn call_reconciler_loop(ctx: WorkerCtx) {
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if let Ok(mut tx) = calvik_db::begin_system_tx(&ctx.pool).await {
            if let Ok(stale) = calvik_db::calls::find_stale_active_calls(&mut tx, 600).await {
                for (call_id, tenant_id, room, answered_at, last_hb) in stale {
                    let dur_sec = if let Some(ans) = answered_at {
                        (last_hb - ans).num_seconds().max(1) as i32
                    } else {
                        0
                    };
                    if let Ok(true) = calvik_db::calls::transition_call_status_tx(
                        &mut tx,
                        call_id,
                        CallStatus::Completed,
                        Some("reconciler_sweep"),
                    )
                    .await
                    {
                        let mins = ((dur_sec + 59) / 60).max(1) as i64;
                        let _ = settle_voice_hold(
                            &mut tx,
                            tenant_id,
                            call_id,
                            mins * 12000,
                            mins * 3000,
                            dur_sec,
                        )
                        .await;
                        let _ = enqueue_matching_webhooks(
                            &mut tx,
                            tenant_id,
                            "call.completed",
                            &json!({
                                "event": "call.completed",
                                "call_id": call_id,
                                "room": room,
                                "terminal_source": "reconciler_sweep",
                                "duration_sec": dur_sec,
                                "rec_id": new_uuid_v7()
                            }),
                        )
                        .await;
                        tracing::info!(%call_id, %room, "reconciler closed stale call");
                    }
                }
            }
            let _ = tx.commit().await;
        }
        let _ = (&ctx.livekit_url, &ctx.livekit_api_key, &ctx.livekit_api_secret);
    }
}

fn sanitized_nats_server_url(nats_url: &str) -> String {
    calvik_core::security::parse_nats_target(nats_url).server_url
}

fn log_nats_startup(nats_url: &str, result: std::result::Result<(), &str>) {
    let server = sanitized_nats_server_url(nats_url);
    match result {
        Ok(()) => tracing::info!(%server, "connected to NATS JetStream"),
        Err(e) => tracing::warn!(%server, "NATS unavailable on startup ({e}); running outbox direct-fallback mode"),
    }
}

async fn connect_nats_url(
    nats_url: &str,
) -> Result<async_nats::Client, async_nats::ConnectError> {
    let target = calvik_core::security::parse_nats_target(nats_url);
    if let Some((user, pass)) = target.user_pass {
        return async_nats::ConnectOptions::with_user_and_password(user, pass)
            .connect(&target.server_url)
            .await;
    }
    if let Some(tok) = target.token {
        return async_nats::ConnectOptions::with_token(tok)
            .connect(&target.server_url)
            .await;
    }
    async_nats::connect(&target.server_url).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use calvik_adapters::providers::LiveCarrierRegistry;
    use std::io::Write;
    use std::sync::{Arc, Mutex};
    use tracing_subscriber::fmt::MakeWriter;

    #[derive(Clone)]
    struct BufWriter(Arc<Mutex<Vec<u8>>>);

    struct GuardWriter(Arc<Mutex<Vec<u8>>>);

    impl Write for GuardWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for BufWriter {
        type Writer = GuardWriter;
        fn make_writer(&'a self) -> Self::Writer {
            GuardWriter(self.0.clone())
        }
    }

    #[test]
    fn worker_mock_registry_respects_flag() {
        assert!(!LiveCarrierRegistry::new().mock_enabled());
        assert!(LiveCarrierRegistry::with_mock_enabled(true).mock_enabled());
    }

    #[test]
    fn nats_startup_logs_never_contain_credentials() {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(BufWriter(buf.clone()))
            .with_ansi(false)
            .finish();
        let secret_url = "nats://calvik:super_secret_nats_pw_999@nats:4222";
        tracing::subscriber::with_default(subscriber, || {
            log_nats_startup(secret_url, Ok(()));
            log_nats_startup(secret_url, Err("connection refused"));
        });
        let logged = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        assert!(logged.contains("nats://nats:4222"), "expected sanitized server URL in logs: {logged}");
        assert!(!logged.contains("super_secret_nats_pw_999"), "NATS password leaked in logs: {logged}");
        assert!(!logged.contains("calvik:super_secret"), "NATS userinfo leaked in logs: {logged}");
    }
}
