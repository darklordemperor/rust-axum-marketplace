use redis::{AsyncCommands, aio::ConnectionManager};
use serde::{Serialize, de::DeserializeOwned};

#[derive(Clone)]
pub struct RedisCache {
    conn: ConnectionManager,
}

impl RedisCache {
    pub async fn connect(url: &str) -> Result<Self, redis::RedisError> {
        let client = redis::Client::open(url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn })
    }

    pub async fn ping(&self) -> bool {
        let mut conn = self.conn.clone();
        redis::cmd("PING")
            .query_async::<String>(&mut conn)
            .await
            .is_ok()
    }

    pub async fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let mut conn = self.conn.clone();
        let raw: Option<String> = conn.get(key).await.ok()?;
        raw.and_then(|s| serde_json::from_str(&s).ok())
    }

    pub async fn set_json_ex<T: Serialize>(&self, key: &str, value: &T, ttl_secs: u64) {
        if let Ok(raw) = serde_json::to_string(value) {
            let mut conn = self.conn.clone();
            let _: Result<(), _> = conn.set_ex(key, raw, ttl_secs).await;
        }
    }

    pub async fn invalidate_prefix(&self, key: &str) {
        let mut conn = self.conn.clone();
        let _: Result<(), _> = conn.del(key).await;
    }

    pub async fn incr_with_ttl(&self, key: &str, ttl_secs: i64) -> Option<i64> {
        let mut conn = self.conn.clone();
        let count: i64 = conn.incr(key, 1).await.ok()?;
        if count == 1 {
            let _: Result<(), _> = conn.expire(key, ttl_secs).await;
        }
        Some(count)
    }

    pub async fn get_i64(&self, key: &str) -> Option<i64> {
        let mut conn = self.conn.clone();
        conn.get(key).await.ok()
    }

    /// Atomic `SET key value NX EX ttl_secs`. Returns `true` if key was newly set, `false` if already exists.
    pub async fn set_nx_ex(&self, key: &str, value: &str, ttl_secs: u64) -> bool {
        let mut conn = self.conn.clone();
        let res: Result<Option<String>, _> = redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("NX")
            .arg("EX")
            .arg(ttl_secs)
            .query_async(&mut conn)
            .await;
        matches!(res, Ok(Some(_)))
    }

    pub async fn revoke_jti(&self, jti: &str, ttl_secs: u64) {
        let mut conn = self.conn.clone();
        let key = format!("revoked:jti:{jti}");
        let _: Result<(), _> = conn.set_ex(key, "1", ttl_secs.max(60)).await;
    }

    pub async fn is_jti_revoked(&self, jti: &str) -> bool {
        let mut conn = self.conn.clone();
        let key = format!("revoked:jti:{jti}");
        conn.exists::<_, bool>(key).await.unwrap_or(false)
    }
}
