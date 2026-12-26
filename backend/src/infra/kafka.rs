use std::collections::BTreeMap;

use chrono::Utc;
use rskafka::{
    client::{
        Client, ClientBuilder,
        partition::{Compression, OffsetAt, UnknownTopicHandling},
    },
    record::{Record, RecordAndOffset},
};

pub struct KafkaPublisher {
    client: Client,
}

impl KafkaPublisher {
    pub async fn connect(brokers: &str, default_topic: &str) -> Result<Self, String> {
        let broker_list: Vec<String> = brokers
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let client = ClientBuilder::new(broker_list)
            .build()
            .await
            .map_err(|e| format!("kafka connect failed: {e}"))?;

        if let Ok(controller) = client.controller_client() {
            let _ = controller.create_topic(default_topic, 1, 1, 5_000).await;
            let dlq = format!("{default_topic}.dlq");
            let _ = controller.create_topic(&dlq, 1, 1, 5_000).await;
        }

        Ok(Self { client })
    }

    pub async fn ping(&self) -> bool {
        self.client.list_topics().await.is_ok()
    }

    pub async fn publish(
        &self,
        topic: &str,
        key: &str,
        event_type: &str,
        payload_json: &[u8],
    ) -> Result<(), String> {
        let partition_client = self
            .client
            .partition_client(topic, 0, UnknownTopicHandling::Retry)
            .await
            .map_err(|e| format!("kafka partition client failed: {e}"))?;

        let mut headers = BTreeMap::new();
        headers.insert("event_type".to_string(), event_type.as_bytes().to_vec());

        let record = Record {
            key: Some(key.as_bytes().to_vec()),
            value: Some(payload_json.to_vec()),
            headers,
            timestamp: Utc::now(),
        };

        partition_client
            .produce(vec![record], Compression::NoCompression)
            .await
            .map_err(|e| format!("kafka produce failed: {e}"))?;

        Ok(())
    }

    pub async fn latest_offset(&self, topic: &str) -> Result<i64, String> {
        let partition_client = self
            .client
            .partition_client(topic, 0, UnknownTopicHandling::Retry)
            .await
            .map_err(|e| format!("kafka partition client failed: {e}"))?;

        partition_client
            .get_offset(OffsetAt::Latest)
            .await
            .map_err(|e| format!("kafka get_offset failed: {e}"))
    }

    pub async fn fetch_from_offset(
        &self,
        topic: &str,
        offset: i64,
    ) -> Result<(Vec<RecordAndOffset>, i64), String> {
        let partition_client = self
            .client
            .partition_client(topic, 0, UnknownTopicHandling::Retry)
            .await
            .map_err(|e| format!("kafka partition client failed: {e}"))?;

        partition_client
            .fetch_records(offset, 1..1_048_576, 500)
            .await
            .map_err(|e| format!("kafka fetch_records failed: {e}"))
    }
}
