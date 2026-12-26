use std::time::Duration;

use serde::Serialize;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use crate::{error::AppError, state::AppState};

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

pub fn spawn_outbox_worker(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            if let Err(err) = process_pending_batch(&state).await {
                tracing::warn!(error = %err, "outbox relay tick failed");
            }
        }
    });
}

pub async fn process_pending_batch(state: &AppState) -> Result<usize, String> {
    let Some(pool) = &state.db else {
        return Ok(0);
    };

    let rows = sqlx::query_as::<_, PendingOutboxRow>(
        r#"
        SELECT id, aggregate_id, topic, event_type, payload, attempts
        FROM outbox_events
        WHERE status = 'pending'
        ORDER BY created_at ASC
        LIMIT 20
        "#,
    )
    .fetch_all(pool)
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
                let _ = sqlx::query(
                    "UPDATE outbox_events SET status = 'published', published_at = NOW() WHERE id = $1",
                )
                .bind(row.id)
                .execute(pool)
                .await;

                state.metrics.inc_outbox_published();
                published += 1;
            }
            Err(err) => {
                let next_status = if row.attempts + 1 >= 5 {
                    "failed"
                } else {
                    "pending"
                };
                let _ = sqlx::query(
                    "UPDATE outbox_events SET attempts = attempts + 1, status = $2, last_error = $3 WHERE id = $1",
                )
                .bind(row.id)
                .bind(next_status)
                .bind(&err)
                .execute(pool)
                .await;
            }
        }
    }

    Ok(published)
}
