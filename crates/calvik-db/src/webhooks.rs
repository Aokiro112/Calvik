use calvik_core::id::new_uuid_v7;
use chrono::{Duration, Utc};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ClaimedDelivery {
    pub id: Uuid,
    pub event_id: Uuid,
    pub endpoint_id: Uuid,
    pub tenant_id: Uuid,
    pub event_type: String,
    pub payload_json: Value,
    pub attempt: i32,
    pub max_attempts: i32,
}

pub async fn record_inbound_dedup(
    tx: &mut Transaction<'_, Postgres>,
    provider: &str,
    provider_event_id: &str,
    tenant_id: Option<Uuid>,
) -> sqlx::Result<bool> {
    let row = sqlx::query(
        r#"
        INSERT INTO inbound_webhook_dedup (provider, provider_event_id, tenant_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (provider, provider_event_id) DO NOTHING
        RETURNING provider_event_id
        "#,
    )
    .bind(provider)
    .bind(provider_event_id)
    .bind(tenant_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.is_some())
}

pub async fn enqueue_matching_webhooks(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    event_type: &str,
    payload: &Value,
) -> sqlx::Result<Vec<Uuid>> {
    let endpoints = sqlx::query(
        r#"
        SELECT id, events
        FROM webhook_endpoints
        WHERE tenant_id = $1 AND is_active = true
          AND (circuit_state != 'open' OR circuit_opened_until IS NULL OR circuit_opened_until < now())
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut delivery_ids = Vec::new();
    for ep in endpoints {
        let ep_id: Uuid = ep.get("id");
        let events: Vec<String> = ep.get("events");
        let subscribed = events.iter().any(|e| e == "*" || e == event_type);
        if !subscribed {
            continue;
        }
        let delivery_id = new_uuid_v7();
        let event_id = new_uuid_v7();
        sqlx::query(
            r#"
            INSERT INTO webhook_deliveries (id, event_id, endpoint_id, tenant_id, event_type, payload_json, status)
            VALUES ($1, $2, $3, $4, $5, $6, 'pending')
            "#,
        )
        .bind(delivery_id)
        .bind(event_id)
        .bind(ep_id)
        .bind(tenant_id)
        .bind(event_type)
        .bind(payload)
        .execute(&mut **tx)
        .await?;

        crate::outbox::insert_outbox_event(
            tx,
            tenant_id,
            &format!("calvik.webhook.deliver.{tenant_id}"),
            serde_json::json!({ "delivery_id": delivery_id, "tenant_id": tenant_id }),
            None,
        )
        .await?;
        delivery_ids.push(delivery_id);
    }

    Ok(delivery_ids)
}

/// Fenced claim lease: guarantees only ONE worker fires HTTP POST per retry window.
pub async fn claim_delivery_lease(
    pool: &PgPool,
    delivery_id: Uuid,
    lease_owner: &str,
) -> sqlx::Result<Option<ClaimedDelivery>> {
    let mut tx = crate::begin_system_tx(pool).await?;
    let row = sqlx::query(
        r#"
        UPDATE webhook_deliveries
        SET locked_until = now() + interval '30 seconds',
            lease_owner = $2
        WHERE id = $1
          AND status IN ('pending', 'retry_scheduled')
          AND (locked_until IS NULL OR locked_until < now())
          AND (next_retry_at IS NULL OR next_retry_at <= now())
        RETURNING id, event_id, endpoint_id, tenant_id, event_type, payload_json, attempt, max_attempts
        "#,
    )
    .bind(delivery_id)
    .bind(lease_owner)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(row.map(|r| ClaimedDelivery {
        id: r.get("id"),
        event_id: r.get("event_id"),
        endpoint_id: r.get("endpoint_id"),
        tenant_id: r.get("tenant_id"),
        event_type: r.get("event_type"),
        payload_json: r.get("payload_json"),
        attempt: r.get("attempt"),
        max_attempts: r.get("max_attempts"),
    }))
}

pub fn backoff_seconds_with_jitter(attempt: i32) -> i64 {
    let base: i64 = match attempt {
        0 | 1 => 2,
        2 => 10,
        3 => 30,
        4 => 120,
        5 => 600,
        6 => 1800,
        _ => 7200,
    };
    let jitter = ((Utc::now().timestamp_subsec_nanos() % 41) as i64) - 20; // +/- 20%
    (base + (base * jitter) / 100).max(1)
}

#[allow(clippy::too_many_arguments)]
pub async fn mark_delivery_result(
    pool: &PgPool,
    delivery_id: Uuid,
    endpoint_id: Uuid,
    success: bool,
    disable_endpoint: bool,
    http_status: Option<i32>,
    excerpt: &str,
    err: Option<&str>,
    attempt: i32,
    max_attempts: i32,
) -> sqlx::Result<()> {
    let mut tx = crate::begin_system_tx(pool).await?;

    if success {
        sqlx::query(
            r#"
            UPDATE webhook_deliveries
            SET status = 'delivered',
                attempt = $2,
                http_status = $3,
                response_excerpt = $4,
                last_error = NULL,
                locked_until = NULL,
                in_dlq = false,
                delivered_at = now()
            WHERE id = $1
            "#,
        )
        .bind(delivery_id)
        .bind(attempt)
        .bind(http_status)
        .bind(excerpt)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE webhook_endpoints SET circuit_state = 'closed', consecutive_failures = 0, circuit_opened_until = NULL WHERE id = $1",
        )
        .bind(endpoint_id)
        .execute(&mut *tx)
        .await?;
    } else if disable_endpoint {
        sqlx::query(
            "UPDATE webhook_endpoints SET is_active = false WHERE id = $1",
        )
        .bind(endpoint_id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            UPDATE webhook_deliveries
            SET status = 'dead_lettered',
                attempt = $2,
                http_status = $3,
                last_error = $4,
                locked_until = NULL,
                in_dlq = true
            WHERE id = $1
            "#,
        )
        .bind(delivery_id)
        .bind(attempt)
        .bind(http_status)
        .bind(err.unwrap_or("410 Gone disabled endpoint"))
        .execute(&mut *tx)
        .await?;
    } else if attempt >= max_attempts {
        sqlx::query(
            r#"
            UPDATE webhook_deliveries
            SET status = 'dead_lettered',
                attempt = $2,
                http_status = $3,
                response_excerpt = $4,
                last_error = $5,
                locked_until = NULL,
                in_dlq = true
            WHERE id = $1
            "#,
        )
        .bind(delivery_id)
        .bind(attempt)
        .bind(http_status)
        .bind(excerpt)
        .bind(err.unwrap_or("max delivery attempts exhausted"))
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            UPDATE webhook_endpoints
            SET consecutive_failures = consecutive_failures + 1,
                circuit_state = CASE WHEN consecutive_failures + 1 >= 5 THEN 'open' ELSE circuit_state END,
                circuit_opened_until = CASE WHEN consecutive_failures + 1 >= 5 THEN now() + interval '5 minutes' ELSE circuit_opened_until END
            WHERE id = $1
            "#,
        )
        .bind(endpoint_id)
        .execute(&mut *tx)
        .await?;
    } else {
        let next_at = Utc::now() + Duration::seconds(backoff_seconds_with_jitter(attempt));
        sqlx::query(
            r#"
            UPDATE webhook_deliveries
            SET status = 'retry_scheduled',
                attempt = $2,
                http_status = $3,
                response_excerpt = $4,
                last_error = $5,
                locked_until = NULL,
                next_retry_at = $6
            WHERE id = $1
            "#,
        )
        .bind(delivery_id)
        .bind(attempt)
        .bind(http_status)
        .bind(excerpt)
        .bind(err.unwrap_or("delivery failed"))
        .bind(next_at)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}
