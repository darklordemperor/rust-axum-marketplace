use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{mpsc, watch};

#[derive(Debug, Clone)]
pub struct LokiLogEntry {
    pub level: &'static str,
    pub timestamp_ns: String,
    pub line: String,
}

/// Non-blocking fire-and-forget log shipper that batches structured JSON log lines
/// and pushes them to Grafana Loki (`/loki/api/v1/push`).
/// Never blocks HTTP request threads even when Loki is offline.
#[derive(Clone, Debug)]
pub struct LokiShipper {
    tx: mpsc::Sender<LokiLogEntry>,
}

impl LokiShipper {
    pub fn spawn(
        loki_base_url: String,
        app_env: String,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> (Self, tokio::task::JoinHandle<()>) {
        let (tx, mut rx) = mpsc::channel::<LokiLogEntry>(512);
        let push_url = format!("{}/loki/api/v1/push", loki_base_url.trim_end_matches('/'));
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap_or_default();

        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            let mut buffer: Vec<LokiLogEntry> = Vec::with_capacity(32);

            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            if !buffer.is_empty() {
                                flush_batch(&client, &push_url, &app_env, &mut buffer).await;
                            }
                            break;
                        }
                    }
                    maybe_entry = rx.recv() => {
                        match maybe_entry {
                            Some(entry) => {
                                buffer.push(entry);
                                if buffer.len() >= 25 {
                                    flush_batch(&client, &push_url, &app_env, &mut buffer).await;
                                }
                            }
                            None => break,
                        }
                    }
                    _ = interval.tick() => {
                        if !buffer.is_empty() {
                            flush_batch(&client, &push_url, &app_env, &mut buffer).await;
                        }
                    }
                }
            }
        });

        (Self { tx }, handle)
    }

    pub fn push(&self, level: &'static str, line: String) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let _ = self.tx.try_send(LokiLogEntry {
            level,
            timestamp_ns: nanos.to_string(),
            line,
        });
    }
}

async fn flush_batch(
    client: &reqwest::Client,
    push_url: &str,
    app_env: &str,
    buffer: &mut Vec<LokiLogEntry>,
) {
    let mut by_level: std::collections::BTreeMap<&'static str, Vec<[String; 2]>> =
        std::collections::BTreeMap::new();
    for entry in buffer.drain(..) {
        by_level
            .entry(entry.level)
            .or_default()
            .push([entry.timestamp_ns, entry.line]);
    }

    let streams: Vec<serde_json::Value> = by_level
        .into_iter()
        .map(|(level, values)| {
            serde_json::json!({
                "stream": {
                    "service": "marketplace-api",
                    "env": app_env,
                    "level": level
                },
                "values": values
            })
        })
        .collect();

    if streams.is_empty() {
        return;
    }

    let _ = client
        .post(push_url)
        .json(&serde_json::json!({ "streams": streams }))
        .send()
        .await;
}
