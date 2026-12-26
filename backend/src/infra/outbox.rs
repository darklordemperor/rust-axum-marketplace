use std::time::Duration;

use serde::Serialize;
use sqlx::{FromRow, Postgres, Transaction};
use tokio::sync::watch;
use uuid::Uuid;

use crate::{error::AppError, infra::resilience::compute_backoff_secs, state::AppState};

#[derive(FromRow)]
struct PendingOutboxRow {
    id: Uuid,
    aggregate_id: Uuid,
    topic: String,
    event_type: String,
    payload: serde_json::Value,
    attempts: i32,
}

pub async fn enqueue_event<T: Serialize>(
    tx: &mut Transaction<'_, Postgres>,
    aggregate_type: &str,
    aggregate_id: Uuid,
    topic: &str,
    event_type: &str,
    payload: &T,
) -> Result<(), AppError> {
    let event_id = Uuid::now_v7();
    let trace_id = event_id.simple().to_string();
    let mut payload_json = serde_json::to_value(payload)
        .map_err(|e| AppError::Internal(format!("outbox payload serialize failed: {e}")))?;

    if let Some(obj) = payload_json.as_object_mut() {
        obj.insert("event_id".to_string(), serde_json::json!(event_id));
        obj.insert("event_type".to_string(), serde_json::json!(event_type));
        obj.insert("trace_id".to_string(), serde_json::json!(trace_id));
    }

    sqlx::query(
        r#"
        INSERT INTO outbox_events (id, aggregate_type, aggregate_id, topic, event_type, payload, trace_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(event_id)
    .bind(aggregate_type)
    .bind(aggregate_id)
    .bind(topic)
    .bind(event_type)
    .bind(payload_json)
    .bind(&trace_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

pub fn spawn_outbox_worker(
    state: AppState,
    mut shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("outbox worker stopping cleanly");
                        break;
                    }
                }
                _ = interval.tick() => {
                    if let Err(err) = process_pending_batch(&state).await {
                        tracing::warn!(error = %err, "outbox relay tick failed");
                    }
                }
            }
        }
    })
}

pub async fn process_pending_batch(state: &AppState) -> Result<usize, String> {
    let Some(pool) = &state.db else {
        return Ok(0);
    };

    if state.kafka.is_some() && !state.metrics.kafka_cb.allow_request() {
        return Ok(0);
    }

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let rows = sqlx::query_as::<_, PendingOutboxRow>(
        r#"
        SELECT id, aggregate_id, topic, event_type, payload, attempts
        FROM outbox_events
        WHERE status = 'pending' AND next_attempt_at <= NOW()
        ORDER BY next_attempt_at ASC, created_at ASC
        LIMIT 20
        FOR UPDATE SKIP LOCKED
        "#,
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;

    let mut published = 0usize;

    for row in rows {
        let bytes = serde_json::to_vec(&row.payload).unwrap_or_default();
        let kafka_res = match &state.kafka {
            Some(publisher) => {
                publisher
                    .publish(
                        &row.topic,
                        &row.aggregate_id.to_string(),
                        &row.event_type,
                        &bytes,
                    )
                    .await
            }
            None => Ok(()),
        };

        match kafka_res {
            Ok(()) => {
                state.metrics.kafka_cb.record_success();
                let _ = sqlx::query(
                    "UPDATE outbox_events SET status = 'published', published_at = NOW(), last_error = NULL WHERE id = $1",
                )
                .bind(row.id)
                .execute(&mut *tx)
                .await;

                state.metrics.inc_outbox_published();
                published += 1;
            }
            Err(err) => {
                state.metrics.kafka_cb.record_failure();
                let next_attempts = row.attempts + 1;
                if next_attempts >= 5 {
                    state.metrics.inc_outbox_dead_letter();
                    let _ = sqlx::query(
                        "UPDATE outbox_events SET attempts = $2, status = 'dead_letter', last_error = $3 WHERE id = $1",
                    )
                    .bind(row.id)
                    .bind(next_attempts)
                    .bind(&err)
                    .execute(&mut *tx)
                    .await;
                } else {
                    state.metrics.inc_outbox_retry();
                    let backoff_secs = compute_backoff_secs(next_attempts);
                    let _ = sqlx::query(
                        "UPDATE outbox_events SET attempts = $2, status = 'pending', last_error = $3, next_attempt_at = NOW() + ($4 || ' seconds')::interval WHERE id = $1",
                    )
                    .bind(row.id)
                    .bind(next_attempts)
                    .bind(&err)
                    .bind(backoff_secs)
                    .execute(&mut *tx)
                    .await;
                }
            }
        }
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(published)
}
