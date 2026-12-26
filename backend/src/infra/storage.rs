use reqwest::Client;

#[derive(Clone)]
pub struct ObjectStorage {
    client: Client,
    endpoint: String,
    bucket: String,
}

impl ObjectStorage {
    pub fn new(endpoint: String, bucket: String) -> Self {
        Self {
            client: Client::new(),
            endpoint: endpoint.trim_end_matches('/').to_string(),
            bucket,
        }
    }

    pub async fn ping(&self) -> bool {
        self.client
            .get(&self.endpoint)
            .send()
            .await
            .is_ok()
    }

    pub async fn ensure_bucket(&self) {
        let url = format!("{}/{}", self.endpoint, self.bucket);
        let _ = self.client.put(&url).send().await;
    }

    pub async fn upload_bytes(
        &self,
        object_key: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, String> {
        self.ensure_bucket().await;
        let url = format!("{}/{}/{}", self.endpoint, self.bucket, object_key);
        let resp = self
            .client
            .put(&url)
            .header("Content-Type", content_type)
            .body(bytes)
            .send()
            .await
            .map_err(|e| format!("s3 upload request failed: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("s3 upload returned status {}", resp.status()));
        }

        Ok(url)
    }
}
