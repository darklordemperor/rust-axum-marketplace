use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub app_env: String,
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub database_read_url: Option<String>,
    pub db_max_connections: u32,
    pub db_min_connections: u32,
    pub db_acquire_timeout_secs: u64,
    pub db_idle_timeout_secs: u64,
    pub request_timeout_secs: u64,
    pub max_inflight_requests: usize,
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
    pub loki_url: String,
    pub otlp_endpoint: String,
}

const DEFAULT_DEV_JWT_SECRET: &str = "dev-only-change-me-at-least-32-chars-secret";
const DEFAULT_DEV_WEBHOOK_SECRET: &str = "dev-payment-webhook-secret-change-me";

impl AppConfig {
    pub fn from_env() -> Self {
        let app_env = env::var("APP_ENV").unwrap_or_else(|_| "development".to_string());
        let host = env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = env::var("APP_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8090);
        let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://marketplace:marketplace_dev_password@localhost:5450/marketplace".to_string()
        });
        let database_read_url = env::var("DATABASE_READ_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let db_max_connections = env::var("DB_MAX_CONNECTIONS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(16)
            .clamp(2, 200);
        let db_min_connections = env::var("DB_MIN_CONNECTIONS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(2)
            .min(db_max_connections);
        let db_acquire_timeout_secs = env::var("DB_ACQUIRE_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(5)
            .clamp(1, 60);
        let db_idle_timeout_secs = env::var("DB_IDLE_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(300)
            .clamp(10, 3600);
        let request_timeout_secs = env::var("REQUEST_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(15)
            .clamp(2, 120);
        let max_inflight_requests = env::var("MAX_INFLIGHT_REQUESTS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(256)
            .clamp(8, 10_000);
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
        let jwt_secret =
            env::var("JWT_SECRET").unwrap_or_else(|_| DEFAULT_DEV_JWT_SECRET.to_string());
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
            .unwrap_or_else(|_| DEFAULT_DEV_WEBHOOK_SECRET.to_string());
        let log_format = env::var("LOG_FORMAT").unwrap_or_else(|_| "text".to_string());
        let loki_url = env::var("LOKI_URL").unwrap_or_else(|_| "http://localhost:3100".to_string());
        let otlp_endpoint =
            env::var("OTLP_ENDPOINT").unwrap_or_else(|_| "http://localhost:4318".to_string());

        Self {
            app_env,
            host,
            port,
            database_url,
            database_read_url,
            db_max_connections,
            db_min_connections,
            db_acquire_timeout_secs,
            db_idle_timeout_secs,
            request_timeout_secs,
            max_inflight_requests,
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
            loki_url,
            otlp_endpoint,
        }
    }

    pub fn is_production(&self) -> bool {
        matches!(
            self.app_env.trim().to_ascii_lowercase().as_str(),
            "prod" | "production"
        )
    }

    /// Fail-fast startup validation for production deployments.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.is_production() {
            if self.jwt_secret == DEFAULT_DEV_JWT_SECRET || self.jwt_secret.len() < 32 {
                errors.push(
                    "JWT_SECRET must be overridden and at least 32 characters in production"
                        .to_string(),
                );
            }
            if self.payment_webhook_secret == DEFAULT_DEV_WEBHOOK_SECRET
                || self.payment_webhook_secret.len() < 24
            {
                errors.push(
                    "PAYMENT_WEBHOOK_SECRET must be overridden and at least 24 characters in production"
                        .to_string(),
                );
            }
            if self.cors_allowed_origins.iter().any(|o| o == "*") {
                errors.push(
                    "CORS_ALLOWED_ORIGINS cannot contain wildcard '*' in production".to_string(),
                );
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
