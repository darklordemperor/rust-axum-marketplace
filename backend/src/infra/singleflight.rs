use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
};

use tokio::sync::broadcast;

type InflightMap<V> = HashMap<String, broadcast::Sender<Result<V, String>>>;

/// In-process Singleflight coalescer to prevent cache stampedes (thundering herd).
/// When multiple concurrent callers miss the cache for the same `key`, only the leader
/// executes `work()`; followers await the leader's result without hitting PostgreSQL.
#[derive(Clone, Debug)]
pub struct Singleflight<V: Clone + Send + 'static> {
    inflight: Arc<Mutex<InflightMap<V>>>,
}

impl<V: Clone + Send + 'static> Default for Singleflight<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: Clone + Send + 'static> Singleflight<V> {
    pub fn new() -> Self {
        Self {
            inflight: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Executes `work` once per active `key`, returning `(value, was_coalesced)`.
    pub async fn run<F, Fut>(&self, key: &str, work: F) -> Result<(V, bool), String>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, String>>,
    {
        let maybe_rx = {
            let mut map = self.inflight.lock().expect("singleflight lock poisoned");
            if let Some(tx) = map.get(key) {
                Some(tx.subscribe())
            } else {
                let (tx, _) = broadcast::channel(1);
                map.insert(key.to_string(), tx);
                None
            }
        };

        if let Some(mut rx) = maybe_rx {
            return match rx.recv().await {
                Ok(Ok(val)) => Ok((val, true)),
                Ok(Err(e)) => Err(e),
                Err(_) => Err("singleflight leader dropped".to_string()),
            };
        }

        let result = work().await;
        let tx = {
            let mut map = self.inflight.lock().expect("singleflight lock poisoned");
            map.remove(key)
        };
        if let Some(sender) = tx {
            let _ = sender.send(result.clone());
        }
        result.map(|v| (v, false))
    }
}
