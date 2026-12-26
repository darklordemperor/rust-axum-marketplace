use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub redis_url: String,
    pub kafka_brokers: String,
    pub kafka_topic_orders: String,
    pub s3_endpoint: String,
    pub s3_bucket: String,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_from: String,
    pub jwt_secret: String,
    pub jwt_access_ttl_seconds: i64,
    pub cors_allowed_origins: Vec<String>,
    pub payment_webhook_secret: String,
    pub log_format: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let host = env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = env::var("APP_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8090);
        let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://marketplace:marketplace_dev_password@localhost:5450/marketplace".to_string()
        });
        let redis_url =
            env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6395".to_string());
        let kafka_brokers =
            env::var("KAFKA_BROKERS").unwrap_or_else(|_| "localhost:9096".to_string());
        let kafka_topic_orders =
            env::var("KAFKA_TOPIC_ORDERS").unwrap_or_else(|_| "marketplace.orders".to_string());
        let s3_endpoint =
            env::var("S3_ENDPOINT").unwrap_or_else(|_| "http://localhost:8340".to_string());
        let s3_bucket = env::var("S3_BUCKET").unwrap_or_else(|_| "product-images".to_string());
        let smtp_host = env::var("SMTP_HOST").unwrap_or_else(|_| "localhost".to_string());
        let smtp_port = env::var("SMTP_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(1035);
        let smtp_from =
            env::var("SMTP_FROM").unwrap_or_else(|_| "no-reply@rust-marketplace.local".to_string());
        let jwt_secret = env::var("JWT_SECRET")
            .unwrap_or_else(|_| "dev-only-change-me-at-least-32-chars-secret".to_string());
        let jwt_access_ttl_seconds = env::var("JWT_ACCESS_TTL_SECONDS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(3600);
        let cors_allowed_origins = env::var("CORS_ALLOWED_ORIGINS")
            .unwrap_or_else(|_| {
                "http://localhost:5173,http://localhost:5174,http://localhost:8081,http://localhost:19006"
                    .to_string()
            })
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let payment_webhook_secret = env::var("PAYMENT_WEBHOOK_SECRET")
            .unwrap_or_else(|_| "dev-payment-webhook-secret-change-me".to_string());
        let log_format = env::var("LOG_FORMAT").unwrap_or_else(|_| "text".to_string());

        Self {
            host,
            port,
            database_url,
            redis_url,
            kafka_brokers,
            kafka_topic_orders,
            s3_endpoint,
            s3_bucket,
            smtp_host,
            smtp_port,
            smtp_from,
            jwt_secret,
            jwt_access_ttl_seconds,
            cors_allowed_origins,
            payment_webhook_secret,
            log_format,
        }
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
