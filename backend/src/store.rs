use crate::error::AppError;
use async_trait::async_trait;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

#[async_trait]
pub trait KeyValueStore: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<String>, AppError>;
    async fn set_ex(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), AppError>;
    /// Atomically sets `key` with expiration `ttl_secs` ONLY if the key does not exist
    /// or its remaining TTL is shorter than `ttl_secs`. Prevents concurrent shorter
    /// cooldowns from overwriting a longer GGG rate-limit lockout.
    async fn set_ex_max_ttl(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), AppError>;
    /// Atomically updates `key` with expiration `ttl_secs` ONLY if `key` already exists (`SET ... XX`).
    /// Returns `true` if updated, `false` if the key did not exist (e.g. session was logged out).
    async fn set_ex_if_exists(
        &self,
        key: &str,
        value: &str,
        ttl_secs: u64,
    ) -> Result<bool, AppError>;
    /// Atomically fetches and deletes a key (used for single-use OAuth CSRF state).
    async fn get_del(&self, key: &str) -> Result<Option<String>, AppError>;
    async fn del(&self, key: &str) -> Result<(), AppError>;
    /// Deletes all keys matching `prefix*` using non-blocking SCAN.
    async fn del_prefix(&self, prefix: &str) -> Result<u64, AppError>;
    /// Returns remaining TTL in seconds if the key exists and has a positive TTL.
    async fn ttl_secs(&self, key: &str) -> Result<Option<u64>, AppError>;
    async fn ping(&self) -> Result<(), AppError>;
}

/// Valkey / Redis-compatible persistent backing store.
#[derive(Clone)]
pub struct ValkeyStore {
    conn: ConnectionManager,
}

impl ValkeyStore {
    pub async fn connect(url: &str) -> Result<Self, AppError> {
        let client = redis::Client::open(url)
            .map_err(|err| AppError::Store(format!("invalid Valkey URL: {err}")))?;
        let conn = ConnectionManager::new(client)
            .await
            .map_err(|err| AppError::Store(format!("failed to connect to Valkey: {err}")))?;
        Ok(Self { conn })
    }
}

#[async_trait]
impl KeyValueStore for ValkeyStore {
    async fn get(&self, key: &str) -> Result<Option<String>, AppError> {
        let mut conn = self.conn.clone();
        conn.get(key)
            .await
            .map_err(|err| AppError::Store(format!("Valkey GET failed: {err}")))
    }

    async fn set_ex(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), AppError> {
        let mut conn = self.conn.clone();
        let ttl = ttl_secs.max(1);
        conn.set_ex::<_, _, ()>(key, value, ttl)
            .await
            .map_err(|err| AppError::Store(format!("Valkey SETEX failed: {err}")))
    }

    async fn set_ex_max_ttl(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), AppError> {
        const LUA_SET_MAX_TTL: &str = r#"
local cur = redis.call('TTL', KEYS[1])
local requested = tonumber(ARGV[2])
if cur < requested then
    redis.call('SET', KEYS[1], ARGV[1], 'EX', requested)
    return 1
end
return 0
"#;
        let mut conn = self.conn.clone();
        let ttl = ttl_secs.max(1);
        redis::cmd("EVAL")
            .arg(LUA_SET_MAX_TTL)
            .arg(1)
            .arg(key)
            .arg(value)
            .arg(ttl)
            .query_async::<i32>(&mut conn)
            .await
            .map(|_| ())
            .map_err(|err| AppError::Store(format!("Valkey atomic max-TTL script failed: {err}")))
    }

    async fn set_ex_if_exists(
        &self,
        key: &str,
        value: &str,
        ttl_secs: u64,
    ) -> Result<bool, AppError> {
        let mut conn = self.conn.clone();
        let ttl = ttl_secs.max(1);
        let res: Option<String> = redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("EX")
            .arg(ttl)
            .arg("XX")
            .query_async(&mut conn)
            .await
            .map_err(|err| AppError::Store(format!("Valkey SET XX failed: {err}")))?;
        Ok(res.is_some())
    }

    async fn get_del(&self, key: &str) -> Result<Option<String>, AppError> {
        let mut conn = self.conn.clone();
        redis::cmd("GETDEL")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|err| AppError::Store(format!("Valkey GETDEL failed: {err}")))
    }

    async fn del(&self, key: &str) -> Result<(), AppError> {
        let mut conn = self.conn.clone();
        conn.del::<_, ()>(key)
            .await
            .map_err(|err| AppError::Store(format!("Valkey DEL failed: {err}")))
    }

    async fn del_prefix(&self, prefix: &str) -> Result<u64, AppError> {
        let mut conn = self.conn.clone();
        let pattern = format!("{prefix}*");
        let mut cursor: u64 = 0;
        let mut deleted: u64 = 0;

        loop {
            let (next_cursor, keys): (u64, Vec<String>) = redis::cmd("SCAN")
                .arg(cursor)
                .arg("MATCH")
                .arg(&pattern)
                .arg("COUNT")
                .arg(100)
                .query_async(&mut conn)
                .await
                .map_err(|err| AppError::Store(format!("Valkey SCAN failed: {err}")))?;

            if !keys.is_empty() {
                let count: u64 = conn
                    .del(&keys)
                    .await
                    .map_err(|err| AppError::Store(format!("Valkey batch DEL failed: {err}")))?;
                deleted += count;
            }

            cursor = next_cursor;
            if cursor == 0 {
                break;
            }
        }

        Ok(deleted)
    }

    async fn ttl_secs(&self, key: &str) -> Result<Option<u64>, AppError> {
        let mut conn = self.conn.clone();
        let ttl: i64 = conn
            .ttl(key)
            .await
            .map_err(|err| AppError::Store(format!("Valkey TTL failed: {err}")))?;
        if ttl > 0 {
            Ok(Some(ttl as u64))
        } else {
            Ok(None)
        }
    }

    async fn ping(&self) -> Result<(), AppError> {
        let mut conn = self.conn.clone();
        let pong: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(|err| AppError::Store(format!("Valkey PING failed: {err}")))?;
        if pong.eq_ignore_ascii_case("PONG") {
            Ok(())
        } else {
            Err(AppError::Store(format!(
                "unexpected Valkey PING response: {pong}"
            )))
        }
    }
}

/// Deterministic in-memory KeyValueStore used for unit and contract tests.
#[derive(Clone, Default)]
pub struct MemoryStore {
    inner: Arc<RwLock<HashMap<String, (String, Instant)>>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl KeyValueStore for MemoryStore {
    async fn get(&self, key: &str) -> Result<Option<String>, AppError> {
        let mut guard = self.inner.write().await;
        let now = Instant::now();
        if let Some((val, exp)) = guard.get(key) {
            if *exp > now {
                return Ok(Some(val.clone()));
            }
            guard.remove(key);
        }
        Ok(None)
    }

    async fn set_ex(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), AppError> {
        let mut guard = self.inner.write().await;
        let expires_at = Instant::now() + Duration::from_secs(ttl_secs.max(1));
        guard.insert(key.to_string(), (value.to_string(), expires_at));
        Ok(())
    }

    async fn set_ex_max_ttl(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), AppError> {
        let mut guard = self.inner.write().await;
        let now = Instant::now();
        let requested_exp = now + Duration::from_secs(ttl_secs.max(1));
        match guard.get(key) {
            Some((_, existing_exp)) if *existing_exp > now && *existing_exp >= requested_exp => {}
            _ => {
                guard.insert(key.to_string(), (value.to_string(), requested_exp));
            }
        }
        Ok(())
    }

    async fn set_ex_if_exists(
        &self,
        key: &str,
        value: &str,
        ttl_secs: u64,
    ) -> Result<bool, AppError> {
        let mut guard = self.inner.write().await;
        let now = Instant::now();
        match guard.get(key) {
            Some((_, existing_exp)) if *existing_exp > now => {
                let expires_at = now + Duration::from_secs(ttl_secs.max(1));
                guard.insert(key.to_string(), (value.to_string(), expires_at));
                Ok(true)
            }
            Some(_) => {
                guard.remove(key);
                Ok(false)
            }
            None => Ok(false),
        }
    }

    async fn get_del(&self, key: &str) -> Result<Option<String>, AppError> {
        let mut guard = self.inner.write().await;
        let now = Instant::now();
        if let Some((val, exp)) = guard.remove(key) {
            if exp > now {
                return Ok(Some(val));
            }
        }
        Ok(None)
    }

    async fn del(&self, key: &str) -> Result<(), AppError> {
        let mut guard = self.inner.write().await;
        guard.remove(key);
        Ok(())
    }

    async fn del_prefix(&self, prefix: &str) -> Result<u64, AppError> {
        let mut guard = self.inner.write().await;
        let before = guard.len();
        guard.retain(|k, _| !k.starts_with(prefix));
        Ok((before - guard.len()) as u64)
    }

    async fn ttl_secs(&self, key: &str) -> Result<Option<u64>, AppError> {
        let mut guard = self.inner.write().await;
        let now = Instant::now();
        if let Some((_, exp)) = guard.get(key) {
            if *exp > now {
                let rem = exp.saturating_duration_since(now).as_secs().max(1);
                return Ok(Some(rem));
            }
            guard.remove(key);
        }
        Ok(None)
    }

    async fn ping(&self) -> Result<(), AppError> {
        Ok(())
    }
}
