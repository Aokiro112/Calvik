use calvik_core::crypto::{decrypt_aes256_gcm, encrypt_aes256_gcm, generate_random_32, secret_aad, KekKeyring};
use calvik_core::domain::CallStatus;
use calvik_core::id::new_uuid_v7;
use calvik_db::ledger::{record_idempotent_charge_tx, reserve_voice_hold, settle_voice_hold, ChargeRequest};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

fn db_url() -> String {
    if let Ok(v) = std::env::var("DATABASE_URL") {
        if !v.trim().is_empty() {
            return v;
        }
    }
    if let Ok(dotenv_contents) = std::fs::read_to_string("../../.env") {
        for line in dotenv_contents.lines() {
            if let Some(rest) = line.strip_prefix("DATABASE_URL=") {
                return rest.trim().trim_matches('"').to_string();
            }
        }
    }
    panic!("DATABASE_URL must be set in environment or workspace .env to run db_integration tests");
}

async fn setup_test_tenant(pool: &sqlx::PgPool, name: &str) -> Uuid {
    let user_id = new_uuid_v7();
    let org_id = new_uuid_v7();
    let tenant_id = new_uuid_v7();
    let email = format!("it_{}@calvik.example", user_id.simple());
    let mut tx = calvik_db::begin_system_tx(pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, email, full_name, password_hash) VALUES ($1, $2, 'Test', 'hash')")
        .bind(user_id)
        .bind(&email)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO organizations (id, slug, name, created_by) VALUES ($1, $2, $3, $4)")
        .bind(org_id)
        .bind(format!("org-{}", org_id.simple()))
        .bind(name)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO tenants (id, org_id, slug, name) VALUES ($1, $2, $3, $4)",
    )
    .bind(tenant_id)
    .bind(org_id)
    .bind(format!("t-{}", tenant_id.simple()))
    .bind(name)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("INSERT INTO tenant_balances (tenant_id, available_micros) VALUES ($1, 100000)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    tenant_id
}

#[tokio::test]
async fn duplicate_billing_charge_prevented_concurrently() {
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let tid = setup_test_tenant(&pool, "Billing Isolation Test").await;

    let resource_id = new_uuid_v7().to_string();
    let req = ChargeRequest {
        tenant_id: tid,
        resource_type: "msg".into(),
        resource_id: resource_id.clone(),
        phase: "dispatch".into(),
        unit_index: 1,
        unit_type: "sms.segment".into(),
        units: 1,
        carrier_cost_micros: 8000,
        fee_micros: 2000,
        description: "Test dedup charge".into(),
    };

    // Fire 10 concurrent identical billing charge transactions
    let mut handles = Vec::new();
    for _ in 0..10 {
        let p = pool.clone();
        let r = req.clone();
        handles.push(tokio::spawn(async move {
            let mut tx = calvik_db::begin_tenant_tx(&p, r.tenant_id).await.unwrap();
            let out = record_idempotent_charge_tx(&mut tx, &r).await.unwrap();
            tx.commit().await.unwrap();
            out.inserted
        }));
    }

    let mut inserted_count = 0usize;
    for h in handles {
        if h.await.unwrap() {
            inserted_count += 1;
        }
    }
    assert_eq!(inserted_count, 1, "only ONE charge may insert out of 10 concurrent retries");

    let mut tx = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let bal: i64 = sqlx::query_scalar("SELECT available_micros FROM tenant_balances WHERE tenant_id = $1")
        .bind(tid)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(bal, 90_000, "balance must deduct exactly 10,000 micros once");

    // Verify immutability trigger blocks UPDATE/DELETE on ledger_entries
    let upd_res = sqlx::query("UPDATE ledger_entries SET units = 99 WHERE tenant_id = $1")
        .bind(tid)
        .execute(&mut *tx)
        .await;
    assert!(upd_res.is_err(), "ledger_entries UPDATE must be forbidden by DB trigger");
}

#[tokio::test]
async fn postgres_rls_isolates_cross_tenant_queries() {
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let t_a = setup_test_tenant(&pool, "Tenant Alpha").await;
    let t_b = setup_test_tenant(&pool, "Tenant Beta").await;

    let msg_a = new_uuid_v7();
    let mut tx_a = calvik_db::begin_tenant_tx(&pool, t_a).await.unwrap();
    sqlx::query(
        "INSERT INTO messages (id, tenant_id, channel, direction, from_addr, to_addr, body, status) VALUES ($1, $2, 'sms', 'outbound', '+15550001111', '+15550002222', 'Secret A', 'queued')",
    )
    .bind(msg_a)
    .bind(t_a)
    .execute(&mut *tx_a)
    .await
    .unwrap();
    tx_a.commit().await.unwrap();

    // Even if Tenant B queries by explicit ID of Tenant A's message, FORCE RLS returns 0 rows
    let mut tx_b = calvik_db::begin_tenant_tx(&pool, t_b).await.unwrap();
    let leaked: Option<Uuid> = sqlx::query_scalar("SELECT id FROM messages WHERE id = $1")
        .bind(msg_a)
        .fetch_optional(&mut *tx_b)
        .await
        .unwrap();
    assert!(leaked.is_none(), "PostgreSQL FORCE RLS must hide Tenant A data from Tenant B");

    // Inserting a row with mismatched tenant_id under Tenant B RLS session must fail WITH CHECK
    let cross_insert = sqlx::query(
        "INSERT INTO messages (id, tenant_id, channel, direction, from_addr, to_addr, body, status) VALUES ($1, $2, 'sms', 'outbound', '+15550001111', '+15550002222', 'Spoof', 'queued')",
    )
    .bind(new_uuid_v7())
    .bind(t_a)
    .execute(&mut *tx_b)
    .await;
    assert!(cross_insert.is_err(), "RLS WITH CHECK must block writing into another tenant");
}

#[tokio::test]
async fn kek_and_dek_rotation_preserves_and_reencrypts_secrets() {
    use base64::Engine;
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let tid = setup_test_tenant(&pool, "Rotation Test").await;

    let k1 = base64::engine::general_purpose::STANDARD.encode(generate_random_32());
    let k2 = base64::engine::general_purpose::STANDARD.encode(generate_random_32());
    let kr1 = KekKeyring::from_env_str("v1", &format!("v1:{k1}")).unwrap();

    let cred_id = new_uuid_v7();
    let mut tx = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let (v1_ver, dek1) = calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &kr1, tid).await.unwrap();
    let aad1 = secret_aad(&tid.to_string(), "provider_credentials", &cred_id.to_string(), v1_ver);
    let (ct1, nonce1) = encrypt_aes256_gcm(&dek1, b"{\"api_key\":\"live_carrier_abc\"}", aad1.as_bytes()).unwrap();
    sqlx::query(
        "INSERT INTO provider_credentials (id, tenant_id, provider, channel, display_name, dek_version, encrypted_blob, nonce) VALUES ($1, $2, 'telnyx', 'sms', 'Prod Telnyx', $3, $4, $5)",
    )
    .bind(cred_id)
    .bind(tid)
    .bind(v1_ver)
    .bind(&ct1)
    .bind(&nonce1)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    // Rotate KEK v1 -> v2 for this tenant, then progressive tenant DEK v1 -> v2
    let kr2 = KekKeyring::from_env_str("v2", &format!("v1:{k1},v2:{k2}")).unwrap();
    let rewrapped = calvik_db::vault::rotate_tenant_kek(&pool, &kr2, tid).await.unwrap();
    assert!(rewrapped >= 1);

    let (new_dek_ver, count) = calvik_db::vault::rotate_tenant_dek(&pool, &kr2, tid).await.unwrap();
    assert_eq!(new_dek_ver, 2);
    assert_eq!(count, 1);

    let mut tx2 = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let row = sqlx::query("SELECT dek_version, encrypted_blob, nonce FROM provider_credentials WHERE id = $1")
        .bind(cred_id)
        .fetch_one(&mut *tx2)
        .await
        .unwrap();
    let stored_ver: i32 = row.get("dek_version");
    assert_eq!(stored_ver, 2);
    let dek2 = calvik_db::vault::unwrap_tenant_dek_version(&mut tx2, &kr2, tid, 2).await.unwrap();
    let aad2 = secret_aad(&tid.to_string(), "provider_credentials", &cred_id.to_string(), 2);
    let plain = decrypt_aes256_gcm(&dek2, &row.get::<Vec<u8>, _>("encrypted_blob"), &row.get::<Vec<u8>, _>("nonce"), aad2.as_bytes()).unwrap();
    assert_eq!(plain, b"{\"api_key\":\"live_carrier_abc\"}");

    // Old DEK v1 must now be marked retired
    assert!(calvik_db::vault::unwrap_tenant_dek_version(&mut tx2, &kr2, tid, 1).await.is_err());
}

#[tokio::test]
async fn voice_hold_settlement_and_monotonic_call_fsm() {
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let tid = setup_test_tenant(&pool, "Voice FSM Test").await;
    let call_id = new_uuid_v7();

    let mut tx = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    reserve_voice_hold(&mut tx, tid, call_id, 15_000).await.unwrap();
    sqlx::query(
        "INSERT INTO calls (id, tenant_id, direction, from_addr, to_addr, livekit_room, status) VALUES ($1, $2, 'outbound', '+15550001', '+15550002', 'room_1', 'initiated')",
    )
    .bind(call_id)
    .bind(tid)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert!(calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Dialing, None).await.unwrap());
    assert!(calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::InProgress, None).await.unwrap());
    assert!(calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Completed, Some("reconciler_sweep")).await.unwrap());
    // Regression attempt (Completed -> Ringing) must be ignored atomically
    assert!(!calvik_db::calls::transition_call_status_tx(&mut tx, call_id, CallStatus::Ringing, None).await.unwrap());

    // Settle twice: second call must NOT deduct twice
    let s1 = settle_voice_hold(&mut tx, tid, call_id, 12_000, 3_000, 45).await.unwrap();
    let s2 = settle_voice_hold(&mut tx, tid, call_id, 12_000, 3_000, 45).await.unwrap();
    assert!(s1.inserted);
    assert!(!s2.inserted);

    let bal: i64 = sqlx::query_scalar("SELECT available_micros FROM tenant_balances WHERE tenant_id = $1")
        .bind(tid)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(bal, 85_000);
    let _ = json!({});
}

#[tokio::test]
async fn spend_cap_enforced_and_refund_is_idempotent() {
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let tid = setup_test_tenant(&pool, "Spend Cap & Refund").await;

    // Lower spend cap to 12,000 micros while wallet has 100,000 micros
    let mut tx_cap = calvik_db::begin_system_tx(&pool).await.unwrap();
    sqlx::query("UPDATE tenants SET spend_cap_micros = 12000 WHERE id = $1")
        .bind(tid)
        .execute(&mut *tx_cap)
        .await
        .unwrap();
    tx_cap.commit().await.unwrap();

    // Charge 1: 8,000 micros -> succeeds
    let mut tx1 = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let c1 = record_idempotent_charge_tx(
        &mut tx1,
        &ChargeRequest {
            tenant_id: tid,
            resource_type: "sms".into(),
            resource_id: "msg_cap_1".into(),
            phase: "dispatch".into(),
            unit_index: 1,
            unit_type: "sms.segment".into(),
            units: 1,
            carrier_cost_micros: 6_000,
            fee_micros: 2_000,
            description: "First charge within cap".into(),
        },
    )
    .await
    .unwrap();
    tx1.commit().await.unwrap();
    assert!(c1.inserted);
    let entry_id = c1.ledger_entry_id.unwrap();

    // Charge 2: 8,000 micros -> 16,000 > 12,000 cap -> MUST be rejected even with 92,000 balance
    let mut tx2 = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let over_cap = record_idempotent_charge_tx(
        &mut tx2,
        &ChargeRequest {
            tenant_id: tid,
            resource_type: "sms".into(),
            resource_id: "msg_cap_2".into(),
            phase: "dispatch".into(),
            unit_index: 1,
            unit_type: "sms.segment".into(),
            units: 1,
            carrier_cost_micros: 6_000,
            fee_micros: 2_000,
            description: "Second charge exceeds cap".into(),
        },
    )
    .await;
    assert!(over_cap.is_err(), "spend_cap_micros must block charge exceeding cap");
    drop(tx2);

    // Refund charge 1 twice -> first refunds back to 100,000; second is idempotent no-op
    let r1 = calvik_db::ledger::refund_ledger_entry(&pool, tid, entry_id, "QA refund").await.unwrap();
    let r2 = calvik_db::ledger::refund_ledger_entry(&pool, tid, entry_id, "QA refund retry").await.unwrap();
    assert!(r1.inserted);
    assert!(!r2.inserted);
    assert_eq!(r1.balance_after_micros, 100_000);

    // Zero-cost voice hold release must NOT insert a 1-unit voice.minute ledger entry
    let call_zero = new_uuid_v7();
    let mut tx3 = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    reserve_voice_hold(&mut tx3, tid, call_zero, 10_000).await.unwrap();
    let zero_settle = settle_voice_hold(&mut tx3, tid, call_zero, 0, 0, 0).await.unwrap();
    assert!(!zero_settle.inserted);
    assert_eq!(zero_settle.balance_after_micros, 100_000);
    tx3.commit().await.unwrap();
}

#[tokio::test]
async fn bug003_channel_aware_credential_selection() {
    use base64::Engine;
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let tid = setup_test_tenant(&pool, "Channel Creds Test").await;
    let k1 = base64::engine::general_purpose::STANDARD.encode(generate_random_32());
    let kr = KekKeyring::from_env_str("v1", &format!("v1:{k1}")).unwrap();

    let mut tx = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let (ver, dek) = calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &kr, tid).await.unwrap();

    // Insert voice credential first, then sms credential later (newer updated_at)
    let cid_voice = new_uuid_v7();
    let aad_v = secret_aad(&tid.to_string(), "provider_credentials", &cid_voice.to_string(), ver);
    let (ct_v, n_v) = encrypt_aes256_gcm(&dek, b"{\"api_key\":\"vk\",\"connection_id\":\"conn_123\"}", aad_v.as_bytes()).unwrap();
    sqlx::query("INSERT INTO provider_credentials (id, tenant_id, provider, channel, display_name, dek_version, encrypted_blob, nonce) VALUES ($1, $2, 'telnyx', 'voice', 'Voice', $3, $4, $5)")
        .bind(cid_voice).bind(tid).bind(ver).bind(&ct_v).bind(&n_v).execute(&mut *tx).await.unwrap();

    let cid_sms = new_uuid_v7();
    let aad_s = secret_aad(&tid.to_string(), "provider_credentials", &cid_sms.to_string(), ver);
    let (ct_s, n_s) = encrypt_aes256_gcm(&dek, b"{\"api_key\":\"sk\"}", aad_s.as_bytes()).unwrap();
    sqlx::query("INSERT INTO provider_credentials (id, tenant_id, provider, channel, display_name, dek_version, encrypted_blob, nonce, updated_at) VALUES ($1, $2, 'telnyx', 'sms', 'SMS', $3, $4, $5, now() + interval '5 seconds')")
        .bind(cid_sms).bind(tid).bind(ver).bind(&ct_s).bind(&n_s).execute(&mut *tx).await.unwrap();

    let (_, voice_creds) = calvik_db::vault::get_active_provider_credentials(&mut tx, &kr, tid, Some("voice"), Some("telnyx")).await.unwrap().unwrap();
    assert_eq!(voice_creds["connection_id"], "conn_123");
    let (_, sms_creds) = calvik_db::vault::get_active_provider_credentials(&mut tx, &kr, tid, Some("sms"), Some("telnyx")).await.unwrap().unwrap();
    assert!(sms_creds.get("connection_id").is_none());
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn bug004_dek_rotation_reencrypts_previous_webhook_secret() {
    use base64::Engine;
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let tid = setup_test_tenant(&pool, "Webhook Dual Secret Rotation").await;
    let k1 = base64::engine::general_purpose::STANDARD.encode(generate_random_32());
    let kr = KekKeyring::from_env_str("v1", &format!("v1:{k1}")).unwrap();

    let ep_id = new_uuid_v7();
    let mut tx = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let (ver, dek1) = calvik_db::vault::get_or_init_tenant_active_dek(&mut tx, &kr, tid).await.unwrap();
    let aad1 = secret_aad(&tid.to_string(), "webhook_endpoints", &ep_id.to_string(), ver);
    let (ct, n) = encrypt_aes256_gcm(&dek1, b"whsec_new_primary", aad1.as_bytes()).unwrap();
    let (pct, pn) = encrypt_aes256_gcm(&dek1, b"whsec_old_grace", aad1.as_bytes()).unwrap();

    sqlx::query("INSERT INTO webhook_endpoints (id, tenant_id, url, dek_version, secret_enc, secret_nonce, prev_secret_enc, prev_secret_nonce, prev_secret_expires_at) VALUES ($1, $2, 'https://example.invalid/wh', $3, $4, $5, $6, $7, now() + interval '24 hours')")
        .bind(ep_id).bind(tid).bind(ver).bind(&ct).bind(&n).bind(&pct).bind(&pn).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();

    let (new_ver, count) = calvik_db::vault::rotate_tenant_dek(&pool, &kr, tid).await.unwrap();
    assert_eq!(new_ver, 2);
    assert_eq!(count, 1);

    let mut tx2 = calvik_db::begin_tenant_tx(&pool, tid).await.unwrap();
    let row = sqlx::query("SELECT dek_version, secret_enc, secret_nonce, prev_secret_enc, prev_secret_nonce FROM webhook_endpoints WHERE id = $1")
        .bind(ep_id).fetch_one(&mut *tx2).await.unwrap();
    assert_eq!(row.get::<i32, _>("dek_version"), 2);
    let dek2 = calvik_db::vault::unwrap_tenant_dek_version(&mut tx2, &kr, tid, 2).await.unwrap();
    let aad2 = secret_aad(&tid.to_string(), "webhook_endpoints", &ep_id.to_string(), 2);
    let dec_cur = decrypt_aes256_gcm(&dek2, &row.get::<Vec<u8>, _>("secret_enc"), &row.get::<Vec<u8>, _>("secret_nonce"), aad2.as_bytes()).unwrap();
    let dec_prev = decrypt_aes256_gcm(&dek2, &row.get::<Vec<u8>, _>("prev_secret_enc"), &row.get::<Vec<u8>, _>("prev_secret_nonce"), aad2.as_bytes()).unwrap();
    assert_eq!(dec_cur, b"whsec_new_primary");
    assert_eq!(dec_prev, b"whsec_old_grace");
}

#[tokio::test]
async fn bug009_audit_logs_rls_isolates_tenants() {
    let pool = calvik_db::create_pool(&db_url()).await.unwrap();
    calvik_db::run_migrations(&pool).await.unwrap();
    let t_a = setup_test_tenant(&pool, "Audit Alpha").await;
    let t_b = setup_test_tenant(&pool, "Audit Beta").await;

    let log_a = new_uuid_v7();
    let mut tx_a = calvik_db::begin_tenant_tx(&pool, t_a).await.unwrap();
    sqlx::query("INSERT INTO audit_logs (id, tenant_id, actor_type, actor_id, action, target_type, target_id) VALUES ($1, $2, 'user', 'u1', 'key.create', 'api_key', 'k1')")
        .bind(log_a).bind(t_a).execute(&mut *tx_a).await.unwrap();
    tx_a.commit().await.unwrap();

    let mut tx_b = calvik_db::begin_tenant_tx(&pool, t_b).await.unwrap();
    let leaked: Option<Uuid> = sqlx::query_scalar("SELECT id FROM audit_logs WHERE id = $1")
        .bind(log_a).fetch_optional(&mut *tx_b).await.unwrap();
    assert!(leaked.is_none(), "audit_logs RLS must block cross-tenant reads");
}
