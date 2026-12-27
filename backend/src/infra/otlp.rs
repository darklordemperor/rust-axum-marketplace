use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{mpsc, watch};

#[derive(Debug, Clone)]
pub struct TraceSpanRecord {
    pub trace_id: String,
    pub span_id: String,
    pub name: String,
    pub start_unix_ns: u128,
    pub end_unix_ns: u128,
    pub method: String,
    pub path: String,
    pub status_code: u16,
    pub request_id: String,
}

/// Lightweight non-blocking OTLP/HTTP JSON trace exporter (`POST /v1/traces`)
/// sending HTTP request spans to the OpenTelemetry Collector -> Grafana Tempo.
#[derive(Clone, Debug)]
pub struct OtlpExporter {
    tx: mpsc::Sender<TraceSpanRecord>,
}

impl OtlpExporter {
    pub fn spawn(
        otlp_base_url: String,
        app_env: String,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> (Self, tokio::task::JoinHandle<()>) {
        let (tx, mut rx) = mpsc::channel::<TraceSpanRecord>(512);
        let traces_url = format!("{}/v1/traces", otlp_base_url.trim_end_matches('/'));
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap_or_default();

        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            let mut buffer: Vec<TraceSpanRecord> = Vec::with_capacity(32);

            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            if !buffer.is_empty() {
                                flush_spans(&client, &traces_url, &app_env, &mut buffer).await;
                            }
                            break;
                        }
                    }
                    maybe_span = rx.recv() => {
                        match maybe_span {
                            Some(span) => {
                                buffer.push(span);
                                if buffer.len() >= 25 {
                                    flush_spans(&client, &traces_url, &app_env, &mut buffer).await;
                                }
                            }
                            None => break,
                        }
                    }
                    _ = interval.tick() => {
                        if !buffer.is_empty() {
                            flush_spans(&client, &traces_url, &app_env, &mut buffer).await;
                        }
                    }
                }
            }
        });

        (Self { tx }, handle)
    }

    pub fn record(&self, span: TraceSpanRecord) {
        let _ = self.tx.try_send(span);
    }
}

pub fn now_unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

async fn flush_spans(
    client: &reqwest::Client,
    traces_url: &str,
    app_env: &str,
    buffer: &mut Vec<TraceSpanRecord>,
) {
    let spans: Vec<serde_json::Value> = buffer
        .drain(..)
        .filter(|s| s.trace_id.len() == 32 && s.span_id.len() == 16)
        .map(|s| {
            let status_code_otel = if s.status_code >= 500 { 2 } else { 1 };
            serde_json::json!({
                "traceId": s.trace_id,
                "spanId": s.span_id,
                "name": s.name,
                "kind": 2,
                "startTimeUnixNano": s.start_unix_ns.to_string(),
                "endTimeUnixNano": s.end_unix_ns.to_string(),
                "attributes": [
                    { "key": "http.request.method", "value": { "stringValue": s.method } },
                    { "key": "url.path", "value": { "stringValue": s.path } },
                    { "key": "http.response.status_code", "value": { "intValue": s.status_code.to_string() } },
                    { "key": "request.id", "value": { "stringValue": s.request_id } }
                ],
                "status": { "code": status_code_otel }
            })
        })
        .collect();

    if spans.is_empty() {
        return;
    }

    let payload = serde_json::json!({
        "resourceSpans": [{
            "resource": {
                "attributes": [
                    { "key": "service.name", "value": { "stringValue": "marketplace-api" } },
                    { "key": "deployment.environment", "value": { "stringValue": app_env } }
                ]
            },
            "scopeSpans": [{
                "scope": { "name": "marketplace-api.http" },
                "spans": spans
            }]
        }]
    });

    let _ = client.post(traces_url).json(&payload).send().await;
}
