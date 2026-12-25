use calvik_core::crypto::{
    decrypt_aes256_gcm, encrypt_aes256_gcm, generate_random_32, secret_aad, KekKeyring,
};
use calvik_core::error::{CalvikError, Result};
use calvik_core::id::new_uuid_v7;
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

pub async fn get_or_init_tenant_active_dek(
    tx: &mut Transaction<'_, Postgres>,
    keyring: &KekKeyring,
    tenant_id: Uuid,
) -> Result<(i32, [u8; 32])> {
    let existing = sqlx::query(
        r#"
        SELECT dek_version, kek_id, wrapped_dek, nonce
        FROM tenant_data_keys
        WHERE tenant_id = $1 AND state = 'active'
        ORDER BY dek_version DESC
        LIMIT 1
        "#,
    )
    .bind(tenant_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    if let Some(row) = existing {
        let dek_version: i32 = row.get("dek_version");
        let kek_id: String = row.get("kek_id");
        let wrapped: Vec<u8> = row.get("wrapped_dek");
        let nonce: Vec<u8> = row.get("nonce");
        let dek = keyring.unwrap_dek(&kek_id, &wrapped, &nonce, &tenant_id.to_string(), dek_version)?;
        return Ok((dek_version, dek));
    }

    let dek_version = 1;
    let dek = generate_random_32();
    let (kek_id, wrapped, nonce) = keyring.wrap_dek(&dek, &tenant_id.to_string(), dek_version)?;

    sqlx::query(
        r#"
        INSERT INTO tenant_data_keys (id, tenant_id, dek_version, kek_id, wrapped_dek, nonce, state)
        VALUES ($1, $2, $3, $4, $5, $6, 'active')
        "#,
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .bind(dek_version)
    .bind(&kek_id)
    .bind(&wrapped)
    .bind(&nonce)
    .execute(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    Ok((dek_version, dek))
}

pub async fn unwrap_tenant_dek_version(
    tx: &mut Transaction<'_, Postgres>,
    keyring: &KekKeyring,
    tenant_id: Uuid,
    dek_version: i32,
) -> Result<[u8; 32]> {
    let row = sqlx::query(
        r#"
        SELECT kek_id, wrapped_dek, nonce, state
        FROM tenant_data_keys
        WHERE tenant_id = $1 AND dek_version = $2
        "#,
    )
    .bind(tenant_id)
    .bind(dek_version)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?
    .ok_or_else(|| CalvikError::Crypto(format!("DEK v{dek_version} missing for tenant")))?;

    let state: String = row.get("state");
    if state == "retired" {
        return Err(CalvikError::Crypto(format!(
            "DEK v{dek_version} has been retired and cannot decrypt"
        )));
    }
    let kek_id: String = row.get("kek_id");
    let wrapped: Vec<u8> = row.get("wrapped_dek");
    let nonce: Vec<u8> = row.get("nonce");
    keyring.unwrap_dek(&kek_id, &wrapped, &nonce, &tenant_id.to_string(), dek_version)
}

/// Zero-downtime online KEK rotation scoped to one tenant (safe on multi-tenant shared clusters)
pub async fn rotate_tenant_kek(pool: &PgPool, keyring: &KekKeyring, tenant_id: Uuid) -> Result<usize> {
    let mut tx = crate::begin_tenant_tx(pool, tenant_id)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let rows = sqlx::query(
        "SELECT id, dek_version, kek_id, wrapped_dek, nonce FROM tenant_data_keys WHERE tenant_id = $1 AND kek_id != $2 AND state != 'retired'",
    )
    .bind(tenant_id)
    .bind(&keyring.active_kek_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let mut rotated = 0usize;
    for r in rows {
        let id: Uuid = r.get("id");
        let dek_version: i32 = r.get("dek_version");
        let old_kek: String = r.get("kek_id");
        let wrapped: Vec<u8> = r.get("wrapped_dek");
        let nonce: Vec<u8> = r.get("nonce");

        let plain_dek = keyring.unwrap_dek(&old_kek, &wrapped, &nonce, &tenant_id.to_string(), dek_version)?;
        let (new_kek_id, new_wrapped, new_nonce) =
            keyring.wrap_dek(&plain_dek, &tenant_id.to_string(), dek_version)?;

        sqlx::query(
            "UPDATE tenant_data_keys SET kek_id = $2, wrapped_dek = $3, nonce = $4, rotated_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(&new_kek_id)
        .bind(&new_wrapped)
        .bind(&new_nonce)
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
        rotated += 1;
    }

    tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
    Ok(rotated)
}

/// Zero-downtime online KEK rotation across all `tenant_data_keys` rows
pub async fn rotate_all_keks(pool: &PgPool, keyring: &KekKeyring) -> Result<usize> {
    let mut tx = crate::begin_system_tx(pool)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let rows = sqlx::query(
        "SELECT id, tenant_id, dek_version, kek_id, wrapped_dek, nonce FROM tenant_data_keys WHERE kek_id != $1 AND state != 'retired'",
    )
    .bind(&keyring.active_kek_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let mut rotated = 0usize;
    for r in rows {
        let id: Uuid = r.get("id");
        let tenant_id: Uuid = r.get("tenant_id");
        let dek_version: i32 = r.get("dek_version");
        let old_kek: String = r.get("kek_id");
        let wrapped: Vec<u8> = r.get("wrapped_dek");
        let nonce: Vec<u8> = r.get("nonce");

        let plain_dek = keyring.unwrap_dek(&old_kek, &wrapped, &nonce, &tenant_id.to_string(), dek_version)?;
        let (new_kek_id, new_wrapped, new_nonce) =
            keyring.wrap_dek(&plain_dek, &tenant_id.to_string(), dek_version)?;

        sqlx::query(
            "UPDATE tenant_data_keys SET kek_id = $2, wrapped_dek = $3, nonce = $4, rotated_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(&new_kek_id)
        .bind(&new_wrapped)
        .bind(&new_nonce)
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
        rotated += 1;
    }

    tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
    Ok(rotated)
}

/// Progressive zero-downtime Tenant DEK rotation: creates version N+1, re-encrypts secrets & webhook secrets, retires old version.
pub async fn rotate_tenant_dek(
    pool: &PgPool,
    keyring: &KekKeyring,
    tenant_id: Uuid,
) -> Result<(i32, usize)> {
    let mut tx = crate::begin_system_tx(pool)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let max_ver: Option<i32> = sqlx::query_scalar(
        "SELECT MAX(dek_version) FROM tenant_data_keys WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let next_ver = max_ver.unwrap_or(0) + 1;
    let new_dek = generate_random_32();
    let (kek_id, wrapped, nonce) = keyring.wrap_dek(&new_dek, &tenant_id.to_string(), next_ver)?;

    sqlx::query(
        "UPDATE tenant_data_keys SET state = 'decrypt_only' WHERE tenant_id = $1 AND state = 'active'",
    )
    .bind(tenant_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO tenant_data_keys (id, tenant_id, dek_version, kek_id, wrapped_dek, nonce, state)
        VALUES ($1, $2, $3, $4, $5, $6, 'active')
        "#,
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .bind(next_ver)
    .bind(&kek_id)
    .bind(&wrapped)
    .bind(&nonce)
    .execute(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let mut reencrypted = 0usize;

    // 1. Re-encrypt provider_credentials
    let creds = sqlx::query(
        "SELECT id, dek_version, encrypted_blob, nonce FROM provider_credentials WHERE tenant_id = $1 AND dek_version != $2",
    )
    .bind(tenant_id)
    .bind(next_ver)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    for c in creds {
        let id: Uuid = c.get("id");
        let old_ver: i32 = c.get("dek_version");
        let blob: Vec<u8> = c.get("encrypted_blob");
        let cnonce: Vec<u8> = c.get("nonce");
        let old_dek = unwrap_tenant_dek_version(&mut tx, keyring, tenant_id, old_ver).await?;
        let old_aad = secret_aad(&tenant_id.to_string(), "provider_credentials", &id.to_string(), old_ver);
        let plain = decrypt_aes256_gcm(&old_dek, &blob, &cnonce, old_aad.as_bytes())?;
        let new_aad = secret_aad(&tenant_id.to_string(), "provider_credentials", &id.to_string(), next_ver);
        let (new_blob, new_nonce) = encrypt_aes256_gcm(&new_dek, &plain, new_aad.as_bytes())?;
        sqlx::query(
            "UPDATE provider_credentials SET dek_version = $2, encrypted_blob = $3, nonce = $4, updated_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(next_ver)
        .bind(&new_blob)
        .bind(&new_nonce)
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
        reencrypted += 1;
    }

    // 2. Re-encrypt webhook_endpoints active and dual-signing previous secrets
    let hooks = sqlx::query(
        "SELECT id, dek_version, secret_enc, secret_nonce, prev_secret_enc, prev_secret_nonce FROM webhook_endpoints WHERE tenant_id = $1 AND dek_version != $2",
    )
    .bind(tenant_id)
    .bind(next_ver)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    for h in hooks {
        let id: Uuid = h.get("id");
        let old_ver: i32 = h.get("dek_version");
        let blob: Vec<u8> = h.get("secret_enc");
        let hnonce: Vec<u8> = h.get("secret_nonce");
        let prev_blob: Option<Vec<u8>> = h.get("prev_secret_enc");
        let prev_nonce: Option<Vec<u8>> = h.get("prev_secret_nonce");

        let old_dek = unwrap_tenant_dek_version(&mut tx, keyring, tenant_id, old_ver).await?;
        let old_aad = secret_aad(&tenant_id.to_string(), "webhook_endpoints", &id.to_string(), old_ver);
        let plain = decrypt_aes256_gcm(&old_dek, &blob, &hnonce, old_aad.as_bytes())?;
        let new_aad = secret_aad(&tenant_id.to_string(), "webhook_endpoints", &id.to_string(), next_ver);
        let (new_blob, new_nonce) = encrypt_aes256_gcm(&new_dek, &plain, new_aad.as_bytes())?;

        let (new_prev_blob, new_prev_nonce) = match (prev_blob, prev_nonce) {
            (Some(pb), Some(pn)) => {
                let prev_plain = decrypt_aes256_gcm(&old_dek, &pb, &pn, old_aad.as_bytes())?;
                let (enc_pb, enc_pn) = encrypt_aes256_gcm(&new_dek, &prev_plain, new_aad.as_bytes())?;
                (Some(enc_pb), Some(enc_pn))
            }
            _ => (None, None),
        };

        sqlx::query(
            "UPDATE webhook_endpoints SET dek_version = $2, secret_enc = $3, secret_nonce = $4, prev_secret_enc = $5, prev_secret_nonce = $6 WHERE id = $1",
        )
        .bind(id)
        .bind(next_ver)
        .bind(&new_blob)
        .bind(&new_nonce)
        .bind(new_prev_blob.as_deref())
        .bind(new_prev_nonce.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
        reencrypted += 1;
    }

    sqlx::query("UPDATE tenants SET active_dek_version = $2 WHERE id = $1")
        .bind(tenant_id)
        .bind(next_ver)
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;

    sqlx::query(
        "UPDATE tenant_data_keys SET state = 'retired', rotated_at = now() WHERE tenant_id = $1 AND dek_version < $2 AND state = 'decrypt_only'",
    )
    .bind(tenant_id)
    .bind(next_ver)
    .execute(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
    Ok((next_ver, reencrypted))
}

/// Fetches and decrypts the active credential JSON for a tenant's provider and/or channel.
pub async fn get_active_provider_credentials(
    tx: &mut Transaction<'_, Postgres>,
    keyring: &KekKeyring,
    tenant_id: Uuid,
    channel: Option<&str>,
    provider: Option<&str>,
) -> Result<Option<(String, serde_json::Value)>> {
    if channel.is_none() && provider.is_none() {
        return Ok(None);
    }
    let row = sqlx::query(
        r#"
        SELECT id, provider, dek_version, encrypted_blob, nonce
        FROM provider_credentials
        WHERE tenant_id = $1
          AND ($2::text IS NULL OR channel = $2)
          AND ($3::text IS NULL OR provider = $3)
          AND is_active = true
        ORDER BY updated_at DESC
        LIMIT 1
        "#,
    )
    .bind(tenant_id)
    .bind(channel)
    .bind(provider)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let Some(r) = row else {
        return Ok(None);
    };

    let cred_id: Uuid = r.get("id");
    let prov: String = r.get("provider");
    let dek_ver: i32 = r.get("dek_version");
    let blob: Vec<u8> = r.get("encrypted_blob");
    let nonce: Vec<u8> = r.get("nonce");

    let dek = unwrap_tenant_dek_version(tx, keyring, tenant_id, dek_ver).await?;
    let aad = secret_aad(&tenant_id.to_string(), "provider_credentials", &cred_id.to_string(), dek_ver);
    let plain = decrypt_aes256_gcm(&dek, &blob, &nonce, aad.as_bytes())?;
    let val: serde_json::Value = serde_json::from_slice(&plain)
        .map_err(|e| CalvikError::Crypto(format!("corrupt credential JSON: {e}")))?;
    Ok(Some((prov, val)))
}
