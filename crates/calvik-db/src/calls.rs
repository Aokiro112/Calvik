use calvik_core::domain::CallStatus;
use calvik_core::error::{CalvikError, Result};
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

/// Applies a monotonic FSM call state transition, rejecting stale out-of-order updates.
pub async fn transition_call_status_tx(
    tx: &mut Transaction<'_, Postgres>,
    call_id: Uuid,
    next: CallStatus,
    terminal_source: Option<&str>,
) -> Result<bool> {
    let allowed: Vec<&str> = CallStatus::valid_previous_for(next).to_vec();
    if allowed.is_empty() {
        return Ok(false);
    }

    let row = sqlx::query(
        r#"
        UPDATE calls
        SET status = $2,
            answered_at = CASE WHEN $2 = 'in_progress' AND answered_at IS NULL THEN now() ELSE answered_at END,
            ended_at = CASE WHEN $3::boolean THEN COALESCE(ended_at, now()) ELSE ended_at END,
            terminal_source = COALESCE($4, terminal_source),
            duration_sec = CASE
                WHEN $3::boolean AND answered_at IS NOT NULL THEN GREATEST(1, FLOOR(EXTRACT(EPOCH FROM (COALESCE(ended_at, now()) - answered_at)))::int)
                ELSE duration_sec
            END,
            last_heartbeat_at = now(),
            updated_at = now()
        WHERE id = $1 AND status = ANY($5)
        RETURNING id
        "#,
    )
    .bind(call_id)
    .bind(next.as_str())
    .bind(next.is_terminal())
    .bind(terminal_source)
    .bind(&allowed)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| CalvikError::Internal(format!("call status transition error: {e}")))?;

    Ok(row.is_some())
}

pub async fn find_stale_active_calls(
    tx: &mut Transaction<'_, Postgres>,
    stale_after_secs: i64,
) -> sqlx::Result<Vec<(Uuid, Uuid, String, Option<chrono::DateTime<chrono::Utc>>, chrono::DateTime<chrono::Utc>)>> {
    let rows = sqlx::query(
        r#"
        SELECT id, tenant_id, livekit_room, answered_at, last_heartbeat_at
        FROM calls
        WHERE status IN ('initiated', 'dialing', 'ringing', 'early_media', 'in_progress', 'transferring', 'terminating')
          AND (
              last_heartbeat_at < now() - ($1::bigint * interval '1 second')
              OR created_at < now() - (max_duration_sec * interval '1 second')
          )
        LIMIT 50
        "#,
    )
    .bind(stale_after_secs)
    .fetch_all(&mut **tx)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.get("id"),
                r.get("tenant_id"),
                r.get("livekit_room"),
                r.get("answered_at"),
                r.get("last_heartbeat_at"),
            )
        })
        .collect())
}
