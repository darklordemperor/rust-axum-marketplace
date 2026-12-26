use std::time::Duration;

use tokio::sync::watch;
use uuid::Uuid;

use crate::state::AppState;

const CONSUMER_GROUP: &str = "marketplace-notifications-consumer";

pub fn spawn_kafka_consumer(
    state: AppState,
    mut shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let topic = state.config.kafka_topic_orders.clone();
        let dlq_topic = format!("{topic}.dlq");

        let mut next_offset: i64 = 0;
        if let Some(kafka) = &state.kafka
            && let Ok(latest) = kafka.latest_offset(&topic).await
        {
            // Start from beginning if small dev topic, or tail from earliest unprocessed
            next_offset = latest.saturating_sub(50).max(0);
        }

        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("kafka consumer stopping cleanly");
                        break;
                    }
                }
                _ = interval.tick() => {}
            }
            let (Some(kafka), Some(pool)) = (&state.kafka, &state.db) else {
                continue;
            };

            let Ok((records, _high_watermark)) = kafka.fetch_from_offset(&topic, next_offset).await
            else {
                continue;
            };

            for rec in records {
                next_offset = rec.offset + 1;
                let raw_bytes = rec.record.value.unwrap_or_default();

                let parsed: Result<serde_json::Value, _> = serde_json::from_slice(&raw_bytes);
                let Ok(payload) = parsed else {
                    let _ = kafka
                        .publish(&dlq_topic, "invalid-json", "DeadLetter", &raw_bytes)
                        .await;
                    continue;
                };

                let event_id = payload
                    .get("event_id")
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .unwrap_or_else(Uuid::now_v7);

                // Idempotent deduplication via processed_events table
                let inserted: Option<Uuid> = sqlx::query_scalar(
                    r#"
                    INSERT INTO processed_events (event_id, topic, consumer_group)
                    VALUES ($1, $2, $3)
                    ON CONFLICT (event_id) DO NOTHING
                    RETURNING event_id
                    "#,
                )
                .bind(event_id)
                .bind(&topic)
                .bind(CONSUMER_GROUP)
                .fetch_optional(pool)
                .await
                .unwrap_or(None);

                if inserted.is_none() {
                    continue;
                }

                if let Some(buyer_id_str) = payload.get("buyer_id").and_then(|v| v.as_str())
                    && let Ok(buyer_id) = Uuid::parse_str(buyer_id_str)
                {
                    let title = payload
                        .get("notification_title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Marketplace Update");
                    let body = payload
                        .get("notification_body")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Order event processed.");

                    let notif_id = Uuid::now_v7();
                    let trace_id = payload
                        .get("trace_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("none");
                    tracing::info!(
                        %event_id,
                        %buyer_id,
                        trace_id,
                        "kafka consumer delivering notification"
                    );

                    let _ = sqlx::query(
                        r#"
                        INSERT INTO notifications (id, user_id, title, body, kind)
                        VALUES ($1, $2, $3, $4, 'order')
                        "#,
                    )
                    .bind(notif_id)
                    .bind(buyer_id)
                    .bind(title)
                    .bind(body)
                    .execute(pool)
                    .await;

                    let sse_payload = serde_json::json!({
                        "id": notif_id,
                        "title": title,
                        "body": body,
                        "kind": "order",
                        "is_read": false,
                        "created_at": chrono::Utc::now(),
                    })
                    .to_string();
                    state.notification_hub.publish(buyer_id, sse_payload);

                    if state.metrics.mailer_cb.allow_request()
                        && let Ok(Some(email)) =
                            sqlx::query_scalar::<_, String>("SELECT email FROM users WHERE id = $1")
                                .bind(buyer_id)
                                .fetch_optional(pool)
                                .await
                    {
                        state.mailer.send_plain(&email, title, body).await;
                        state.metrics.mailer_cb.record_success();
                    }
                }

                state.metrics.inc_kafka_consumed();
            }
        }
    })
}
