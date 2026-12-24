use calvik_core::id::new_uuid_v7;
use serde_json::Value;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct OutboxRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub subject: String,
    pub payload_json: Value,
    pub traceparent: Option<String>,
}

pub async fn insert_outbox_event(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    subject: &str,
    payload: Value,
    traceparent: Option<&str>,
) -> sqlx::Result<Uuid> {
    let id = new_uuid_v7();
    sqlx::query(
        r#"
        INSERT INTO outbox_events (id, tenant_id, subject, payload_json, traceparent, status)
        VALUES ($1, $2, $3, $4, $5, 'pending')
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .bind(subject)
    .bind(payload)
    .bind(traceparent)
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

pub async fn claim_pending_outbox_batch(
    tx: &mut Transaction<'_, Postgres>,
    limit: i64,
) -> sqlx::Result<Vec<OutboxRow>> {
    let rows = sqlx::query(
        r#"
        WITH picked AS (
            SELECT id
            FROM outbox_events
            WHERE status = 'pending' AND (locked_until IS NULL OR locked_until < now())
            ORDER BY created_at ASC
            LIMIT $1
            FOR UPDATE SKIP LOCKED
        )
        UPDATE outbox_events o
        SET locked_until = now() + interval '30 seconds',
            attempts = o.attempts + 1
        FROM picked
        WHERE o.id = picked.id
        RETURNING o.id, o.tenant_id, o.subject, o.payload_json, o.traceparent
        "#,
    )
    .bind(limit)
    .fetch_all(&mut **tx)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| OutboxRow {
            id: r.get("id"),
            tenant_id: r.get("tenant_id"),
            subject: r.get("subject"),
            payload_json: r.get("payload_json"),
            traceparent: r.get("traceparent"),
        })
        .collect())
}

pub async fn mark_outbox_published(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox_events SET status = 'published', published_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
