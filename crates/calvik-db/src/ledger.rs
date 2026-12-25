use calvik_core::error::{CalvikError, Result};
use calvik_core::id::{canonical_billing_key, new_uuid_v7};
use chrono::{Duration, Utc};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ChargeRequest {
    pub tenant_id: Uuid,
    pub resource_type: String,
    pub resource_id: String,
    pub phase: String,
    pub unit_index: i64,
    pub unit_type: String,
    pub units: i32,
    pub carrier_cost_micros: i64,
    pub fee_micros: i64,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct ChargeOutcome {
    pub inserted: bool,
    pub ledger_entry_id: Option<Uuid>,
    pub balance_after_micros: i64,
}

/// Duplicate-proof single-transaction charge:
/// Uses `UNIQUE (tenant_id, idempotency_key)` on `ledger_entries`.
/// Only deducts `tenant_balances` if a new ledger row was actually inserted.
pub async fn record_idempotent_charge_tx(
    tx: &mut Transaction<'_, Postgres>,
    req: &ChargeRequest,
) -> Result<ChargeOutcome> {
    let total_charge = req.carrier_cost_micros + req.fee_micros;
    let idempotency_key = canonical_billing_key(
        &req.resource_type,
        &req.resource_id,
        &req.phase,
        req.unit_index,
    );
    let entry_id = new_uuid_v7();

    let bal_row = sqlx::query(
        "SELECT tb.available_micros, tb.reserved_micros, t.spend_cap_micros FROM tenant_balances tb JOIN tenants t ON t.id = tb.tenant_id WHERE tb.tenant_id = $1 FOR UPDATE OF tb",
    )
    .bind(req.tenant_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(format!("balance lock query failed: {e}")))?
    .ok_or_else(|| CalvikError::NotFound("tenant balance account not found".into()))?;

    let available: i64 = bal_row.get("available_micros");
    let spend_cap: i64 = bal_row.get("spend_cap_micros");

    // Check first whether charge already exists before enforcing balance check on replay
    if let Some(existing) = sqlx::query(
        "SELECT id, balance_after_micros FROM ledger_entries WHERE tenant_id = $1 AND idempotency_key = $2",
    )
    .bind(req.tenant_id)
    .bind(&idempotency_key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(format!("ledger dedup lookup failed: {e}")))?
    {
        return Ok(ChargeOutcome {
            inserted: false,
            ledger_entry_id: Some(existing.get("id")),
            balance_after_micros: existing.get("balance_after_micros"),
        });
    }

    if total_charge > 0 {
        let net_spent: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE WHEN entry_kind = 'charge' THEN -amount_signed_micros WHEN entry_kind = 'adjustment' AND reverses_entry_id IS NOT NULL THEN -amount_signed_micros ELSE 0 END), 0)::bigint FROM ledger_entries WHERE tenant_id = $1",
        )
        .bind(req.tenant_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CalvikError::Internal(format!("spend cap lookup failed: {e}")))?;

        if net_spent + total_charge > spend_cap {
            return Err(CalvikError::InsufficientBalance(format!(
                "tenant spend cap exceeded (net spent {} + {} > cap {} micros)",
                net_spent, total_charge, spend_cap
            )));
        }
    }

    if available < total_charge {
        return Err(CalvikError::InsufficientBalance(format!(
            "available {} micros < required {} micros",
            available, total_charge
        )));
    }

    let next_balance = available - total_charge;

    let inserted_row = sqlx::query(
        r#"
        INSERT INTO ledger_entries (
            id, tenant_id, idempotency_key, entry_kind, resource_type, resource_id,
            unit_type, units, carrier_cost_micros, fee_micros, amount_signed_micros,
            balance_after_micros, description
        )
        VALUES ($1, $2, $3, 'charge', $4, $5, $6, $7, $8, $9, $10, $11, $12)
        ON CONFLICT (tenant_id, idempotency_key) DO NOTHING
        RETURNING id, balance_after_micros
        "#,
    )
    .bind(entry_id)
    .bind(req.tenant_id)
    .bind(&idempotency_key)
    .bind(&req.resource_type)
    .bind(&req.resource_id)
    .bind(&req.unit_type)
    .bind(req.units)
    .bind(req.carrier_cost_micros)
    .bind(req.fee_micros)
    .bind(-total_charge)
    .bind(next_balance)
    .bind(&req.description)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(format!("ledger insert failed: {e}")))?;

    if let Some(row) = inserted_row {
        sqlx::query(
            r#"
            UPDATE tenant_balances
            SET available_micros = available_micros - $2,
                version = version + 1,
                updated_at = now()
            WHERE tenant_id = $1 AND available_micros >= $2
            "#,
        )
        .bind(req.tenant_id)
        .bind(total_charge)
        .execute(&mut **tx)
        .await
        .map_err(|e| CalvikError::Internal(format!("balance update failed: {e}")))?;

        Ok(ChargeOutcome {
            inserted: true,
            ledger_entry_id: Some(row.get("id")),
            balance_after_micros: row.get("balance_after_micros"),
        })
    } else {
        Ok(ChargeOutcome {
            inserted: false,
            ledger_entry_id: None,
            balance_after_micros: available,
        })
    }
}

pub async fn topup_tenant_balance(
    pool: &PgPool,
    tenant_id: Uuid,
    idempotency_key: &str,
    amount_micros: i64,
    description: &str,
) -> Result<i64> {
    if amount_micros <= 0 {
        return Err(CalvikError::Validation("topup amount must be positive".into()));
    }
    let mut tx = crate::begin_tenant_tx(pool, tenant_id)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let row = sqlx::query(
        "SELECT available_micros FROM tenant_balances WHERE tenant_id = $1 FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;
    let current: i64 = row.get("available_micros");
    let next_balance = current + amount_micros;

    let inserted = sqlx::query(
        r#"
        INSERT INTO ledger_entries (
            id, tenant_id, idempotency_key, entry_kind, resource_type, resource_id,
            unit_type, units, carrier_cost_micros, fee_micros, amount_signed_micros,
            balance_after_micros, description
        )
        VALUES ($1, $2, $3, 'credit', 'wallet', $3, 'credit', 1, 0, 0, $4, $5, $6)
        ON CONFLICT (tenant_id, idempotency_key) DO NOTHING
        RETURNING balance_after_micros
        "#,
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .bind(idempotency_key)
    .bind(amount_micros)
    .bind(next_balance)
    .bind(description)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    if let Some(ins) = inserted {
        sqlx::query(
            "UPDATE tenant_balances SET available_micros = available_micros + $2, version = version + 1, updated_at = now() WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .bind(amount_micros)
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
        tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
        Ok(ins.get("balance_after_micros"))
    } else {
        tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
        Ok(current)
    }
}

/// Duplicate-proof compensating refund: reverses a `'charge'` row at most once via `reverses_entry_id UNIQUE`.
pub async fn refund_ledger_entry(
    pool: &PgPool,
    tenant_id: Uuid,
    original_entry_id: Uuid,
    reason: &str,
) -> Result<ChargeOutcome> {
    let mut tx = crate::begin_tenant_tx(pool, tenant_id)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;

    let orig = sqlx::query(
        "SELECT id, entry_kind, resource_type, resource_id, unit_type, units, carrier_cost_micros, fee_micros, amount_signed_micros FROM ledger_entries WHERE id = $1 AND tenant_id = $2",
    )
    .bind(original_entry_id)
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?
    .ok_or_else(|| CalvikError::NotFound("ledger entry not found".into()))?;

    let kind: String = orig.get("entry_kind");
    if kind != "charge" {
        return Err(CalvikError::Validation("only 'charge' entries can be refunded".into()));
    }
    let refund_amount: i64 = -orig.get::<i64, _>("amount_signed_micros");

    let bal_row = sqlx::query(
        "SELECT available_micros FROM tenant_balances WHERE tenant_id = $1 FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;
    let current: i64 = bal_row.get("available_micros");

    if let Some(existing) = sqlx::query(
        "SELECT id, balance_after_micros FROM ledger_entries WHERE tenant_id = $1 AND reverses_entry_id = $2",
    )
    .bind(tenant_id)
    .bind(original_entry_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?
    {
        tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
        return Ok(ChargeOutcome {
            inserted: false,
            ledger_entry_id: Some(existing.get("id")),
            balance_after_micros: existing.get("balance_after_micros"),
        });
    }

    let next_balance = current + refund_amount;
    let refund_id = new_uuid_v7();
    let idem_key = format!("refund:{original_entry_id}");
    let inserted = sqlx::query(
        r#"
        INSERT INTO ledger_entries (
            id, tenant_id, idempotency_key, entry_kind, resource_type, resource_id,
            unit_type, units, carrier_cost_micros, fee_micros, amount_signed_micros,
            balance_after_micros, reverses_entry_id, description
        )
        VALUES ($1, $2, $3, 'adjustment', $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
        ON CONFLICT DO NOTHING
        RETURNING id, balance_after_micros
        "#,
    )
    .bind(refund_id)
    .bind(tenant_id)
    .bind(&idem_key)
    .bind(orig.get::<String, _>("resource_type"))
    .bind(orig.get::<String, _>("resource_id"))
    .bind(orig.get::<String, _>("unit_type"))
    .bind(-orig.get::<i32, _>("units"))
    .bind(-orig.get::<i64, _>("carrier_cost_micros"))
    .bind(-orig.get::<i64, _>("fee_micros"))
    .bind(refund_amount)
    .bind(next_balance)
    .bind(original_entry_id)
    .bind(reason)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| CalvikError::Internal(format!("refund insert failed: {e}")))?;

    if let Some(ins) = inserted {
        sqlx::query(
            "UPDATE tenant_balances SET available_micros = available_micros + $2, version = version + 1, updated_at = now() WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .bind(refund_amount)
        .execute(&mut *tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
        tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
        Ok(ChargeOutcome {
            inserted: true,
            ledger_entry_id: Some(ins.get("id")),
            balance_after_micros: ins.get("balance_after_micros"),
        })
    } else {
        tx.commit().await.map_err(|e| CalvikError::Internal(e.to_string()))?;
        Ok(ChargeOutcome {
            inserted: false,
            ledger_entry_id: None,
            balance_after_micros: current,
        })
    }
}

pub async fn reserve_voice_hold(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    call_id: Uuid,
    hold_micros: i64,
) -> Result<()> {
    let cap_row = sqlx::query("SELECT spend_cap_micros FROM tenants WHERE id = $1")
        .bind(tenant_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CalvikError::Internal(e.to_string()))?;
    let spend_cap: i64 = cap_row.get("spend_cap_micros");
    let net_spent: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE WHEN entry_kind = 'charge' THEN -amount_signed_micros WHEN entry_kind = 'adjustment' AND reverses_entry_id IS NOT NULL THEN -amount_signed_micros ELSE 0 END), 0)::bigint FROM ledger_entries WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;
    if net_spent + hold_micros > spend_cap {
        return Err(CalvikError::InsufficientBalance(format!(
            "tenant spend cap exceeded for voice hold (spent {} + {} > cap {} micros)",
            net_spent, hold_micros, spend_cap
        )));
    }
    let updated = sqlx::query(
        r#"
        UPDATE tenant_balances
        SET available_micros = available_micros - $2,
            reserved_micros = reserved_micros + $2,
            version = version + 1,
            updated_at = now()
        WHERE tenant_id = $1 AND available_micros >= $2
        RETURNING available_micros
        "#,
    )
    .bind(tenant_id)
    .bind(hold_micros)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    if updated.is_none() {
        return Err(CalvikError::InsufficientBalance(
            "insufficient available balance for call pre-authorization hold".into(),
        ));
    }

    sqlx::query(
        r#"
        INSERT INTO ledger_holds (id, tenant_id, resource_type, resource_id, held_micros, state, expires_at)
        VALUES ($1, $2, 'call', $3, $4, 'active', $5)
        ON CONFLICT (tenant_id, resource_type, resource_id) DO NOTHING
        "#,
    )
    .bind(new_uuid_v7())
    .bind(tenant_id)
    .bind(call_id.to_string())
    .bind(hold_micros)
    .bind(Utc::now() + Duration::minutes(90))
    .execute(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    Ok(())
}

pub async fn settle_voice_hold(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    call_id: Uuid,
    carrier_cost_micros: i64,
    fee_micros: i64,
    duration_sec: i32,
) -> Result<ChargeOutcome> {
    let call_key = call_id.to_string();
    let hold_row = sqlx::query(
        "SELECT id, held_micros, state FROM ledger_holds WHERE tenant_id = $1 AND resource_type = 'call' AND resource_id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(&call_key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(e.to_string()))?;

    if let Some(h) = hold_row {
        let state: String = h.get("state");
        let held_micros: i64 = h.get("held_micros");
        if state == "active" {
            // Release reservation back into available balance atomically before final canonical charge
            sqlx::query(
                r#"
                UPDATE tenant_balances
                SET available_micros = available_micros + $2,
                    reserved_micros = GREATEST(0, reserved_micros - $2),
                    version = version + 1,
                    updated_at = now()
                WHERE tenant_id = $1
                "#,
            )
            .bind(tenant_id)
            .bind(held_micros)
            .execute(&mut **tx)
            .await
            .map_err(|e| CalvikError::Internal(e.to_string()))?;

            sqlx::query(
                "UPDATE ledger_holds SET state = 'settled', settled_at = now() WHERE id = $1",
            )
            .bind(h.get::<Uuid, _>("id"))
            .execute(&mut **tx)
            .await
            .map_err(|e| CalvikError::Internal(e.to_string()))?;
        }
    }

    if duration_sec <= 0 && carrier_cost_micros == 0 && fee_micros == 0 {
        let bal_after: i64 = sqlx::query_scalar("SELECT available_micros FROM tenant_balances WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(|e| CalvikError::Internal(e.to_string()))?;
        return Ok(ChargeOutcome {
            inserted: false,
            ledger_entry_id: None,
            balance_after_micros: bal_after,
        });
    }

    let units = ((duration_sec + 59) / 60).max(1);
    record_idempotent_charge_tx(
        tx,
        &ChargeRequest {
            tenant_id,
            resource_type: "call".into(),
            resource_id: call_key,
            phase: "settlement".into(),
            unit_index: 1,
            unit_type: "voice.minute".into(),
            units,
            carrier_cost_micros,
            fee_micros,
            description: format!("Voice call settlement ({duration_sec}s / {units} billed min)"),
        },
    )
    .await
}
