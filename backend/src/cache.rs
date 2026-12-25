use crate::config::CacheTtlConfig;
use crate::crypto::short_sha256_hex;
use crate::error::AppError;
use crate::poe_client::UpstreamCall;
use crate::rate_limit::GggRateLimitSnapshot;
use crate::store::KeyValueStore;
use axum::http::StatusCode;
use chrono::Utc;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tracing::{debug, warn};

#[derive(Debug, Clone)]
pub enum CacheResource {
    Profile,
    Leagues,
    Characters,
    CharacterDetail(String),
}

impl CacheResource {
    pub fn fresh_ttl_secs(&self, cfg: &CacheTtlConfig) -> u64 {
        match self {
            Self::Profile => cfg.profile_secs,
            Self::Leagues => cfg.leagues_secs,
            Self::Characters => cfg.characters_secs,
            Self::CharacterDetail(_) => cfg.character_detail_secs,
        }
    }

    pub fn policy_hint(&self) -> &'static str {
        match self {
            Self::Profile => "profile-request-limit",
            Self::Leagues => "account-leagues-request-limit",
            Self::Characters | Self::CharacterDetail(_) => "character-request-limit",
        }
    }

    pub fn resource_key(&self) -> String {
        match self {
            Self::Profile => "poe2:profile".to_string(),
            Self::Leagues => "poe2:leagues".to_string(),
            Self::Characters => "poe2:characters".to_string(),
            Self::CharacterDetail(name) => {
                format!("poe2:character:{}", short_sha256_hex(&name.to_lowercase()))
            }
        }
    }

    pub fn source_endpoint(&self) -> String {
        match self {
            Self::Profile => "/profile".to_string(),
            Self::Leagues => "/account/leagues/poe2".to_string(),
            Self::Characters => "/character/poe2".to_string(),
            Self::CharacterDetail(name) => format!("/character/poe2/{name}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CacheStatus {
    Hit,
    Miss,
    Refreshed,
    Stale,
}

impl CacheStatus {
    pub fn as_header_str(self) -> &'static str {
        match self {
            Self::Hit => "HIT",
            Self::Miss => "MISS",
            Self::Refreshed => "REFRESHED",
            Self::Stale => "STALE",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedEnvelope {
    pub payload: serde_json::Value,
    pub fetched_at: i64,
    pub fresh_until: i64,
    pub stale_until: i64,
    pub source_endpoint: String,
}

#[derive(Debug, Clone)]
pub struct CachedResponse {
    pub payload: serde_json::Value,
    pub status: CacheStatus,
    pub age_secs: u64,
    pub ttl_remaining_secs: u64,
    pub refresh_cooldown_remaining_secs: u64,
    pub fetched_at: i64,
}

#[derive(Debug, Clone)]
enum SharedFetchError {
    RateLimited {
        retry_after_secs: u64,
        message: String,
    },
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Upstream {
        status: u16,
        message: String,
    },
    Store(String),
    Internal(String),
}

impl From<&AppError> for SharedFetchError {
    fn from(err: &AppError) -> Self {
        match err {
            AppError::RateLimited {
                retry_after_secs,
                message,
            } => Self::RateLimited {
                retry_after_secs: *retry_after_secs,
                message: message.clone(),
            },
            AppError::Unauthorized(m) => Self::Unauthorized(m.clone()),
            AppError::Forbidden(m) => Self::Forbidden(m.clone()),
            AppError::NotFound(m) => Self::NotFound(m.clone()),
            AppError::UpstreamError { status, message } => Self::Upstream {
                status: status.as_u16(),
                message: message.clone(),
            },
            AppError::Store(m) => Self::Store(m.clone()),
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<SharedFetchError> for AppError {
    fn from(err: SharedFetchError) -> Self {
        match err {
            SharedFetchError::RateLimited {
                retry_after_secs,
                message,
            } => Self::RateLimited {
                retry_after_secs,
                message,
            },
            SharedFetchError::Unauthorized(m) => Self::Unauthorized(m),
            SharedFetchError::Forbidden(m) => Self::Forbidden(m),
            SharedFetchError::NotFound(m) => Self::NotFound(m),
            SharedFetchError::Upstream { status, message } => Self::UpstreamError {
                status: StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY),
                message,
            },
            SharedFetchError::Store(m) => Self::Store(m),
            SharedFetchError::Internal(m) => Self::Internal(m),
        }
    }
}

type InflightMap =
    Arc<Mutex<HashMap<String, broadcast::Sender<Result<CachedResponse, SharedFetchError>>>>>;

struct InflightGuard {
    key: String,
    map: InflightMap,
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.map.lock() {
            guard.remove(&self.key);
        }
    }
}

/// 4-layer GGG-friendly caching engine backed by Valkey:
/// 1. Tiered resource TTLs (15-30m fresh + 4h stale-if-error window + ±jitter)
/// 2. Force-refresh cooldown guard (prevents client bypass spam)
/// 3. Shared Valkey rate-limit gate (proactive backoff + 429 lockout honoring)
/// 4. In-process singleflight coalescing (concurrent cold requests share 1 upstream call)
#[derive(Clone)]
pub struct CacheEngine {
    store: Arc<dyn KeyValueStore>,
    ttl: CacheTtlConfig,
    inflight: InflightMap,
}

impl CacheEngine {
    pub fn new(store: Arc<dyn KeyValueStore>, ttl: CacheTtlConfig) -> Self {
        Self {
            store,
            ttl,
            inflight: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn account_cache_prefix(account_uuid: &str) -> String {
        format!("poe2:cache:v1:{}:", short_sha256_hex(account_uuid))
    }

    fn cache_key(account_uuid: &str, resource: &CacheResource) -> String {
        format!(
            "{}{}",
            Self::account_cache_prefix(account_uuid),
            resource.resource_key()
        )
    }

    fn global_rl_key(policy: &str) -> String {
        format!("poe2:rl:global:{policy}")
    }

    fn account_rl_key(policy: &str, account_uuid: &str) -> String {
        format!(
            "poe2:rl:account:{policy}:{}",
            short_sha256_hex(account_uuid)
        )
    }

    pub async fn invalidate_account_cache(&self, account_uuid: &str) -> Result<u64, AppError> {
        self.store
            .del_prefix(&Self::account_cache_prefix(account_uuid))
            .await
    }

    pub async fn get_or_fetch<F, Fut>(
        &self,
        account_uuid: &str,
        resource: &CacheResource,
        force_refresh: bool,
        fetcher: F,
    ) -> Result<CachedResponse, AppError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = UpstreamCall<serde_json::Value>>,
    {
        let key = Self::cache_key(account_uuid, resource);
        let now = Utc::now().timestamp();

        // Layer 1: Read cached envelope from Valkey
        let existing = match self.store.get(&key).await {
            Ok(Some(raw)) => serde_json::from_str::<CachedEnvelope>(&raw).ok(),
            Ok(None) => None,
            Err(err) => {
                warn!("Valkey read error on cache lookup (continuing upstream): {err}");
                None
            }
        };

        if let Some(env) = &existing {
            let age_secs = now.saturating_sub(env.fetched_at).max(0) as u64;
            if now < env.fresh_until {
                if !force_refresh {
                    return Ok(CachedResponse {
                        payload: env.payload.clone(),
                        status: CacheStatus::Hit,
                        age_secs,
                        ttl_remaining_secs: env.fresh_until.saturating_sub(now) as u64,
                        refresh_cooldown_remaining_secs: 0,
                        fetched_at: env.fetched_at,
                    });
                }

                // Layer 2: Force-refresh cooldown guard to prevent bypassing TTL rapidly
                if age_secs < self.ttl.min_refresh_cooldown_secs {
                    let cooldown_rem = self.ttl.min_refresh_cooldown_secs - age_secs;
                    debug!(
                        key = %key,
                        cooldown_rem,
                        "blocking force refresh due to minimum cooldown"
                    );
                    return Ok(CachedResponse {
                        payload: env.payload.clone(),
                        status: CacheStatus::Hit,
                        age_secs,
                        ttl_remaining_secs: env.fresh_until.saturating_sub(now) as u64,
                        refresh_cooldown_remaining_secs: cooldown_rem,
                        fetched_at: env.fetched_at,
                    });
                }
            }
        }

        // Layer 3: Check shared Valkey rate-limit gate before making any upstream call
        if let Some(retry_after) = self
            .active_rate_limit_cooldown(resource.policy_hint(), account_uuid)
            .await
        {
            if let Some(env) = &existing {
                if now < env.stale_until {
                    return Ok(stale_response(env, now));
                }
            }
            return Err(AppError::RateLimited {
                retry_after_secs: retry_after,
                message: format!(
                    "Protected by local GGG rate-limit cooldown; retry after {retry_after}s"
                ),
            });
        }

        // Layer 4: In-process singleflight coalescing
        let (leader_tx, mut follower_rx) = {
            let mut guard = self
                .inflight
                .lock()
                .map_err(|_| AppError::Internal("singleflight lock poisoned".to_string()))?;

            if let Some(existing_tx) = guard.get(&key) {
                (None, Some(existing_tx.subscribe()))
            } else {
                let (tx, _rx) = broadcast::channel(1);
                guard.insert(key.clone(), tx.clone());
                (Some(tx), None)
            }
        };

        if let Some(rx) = &mut follower_rx {
            return match rx.recv().await {
                Ok(Ok(resp)) => Ok(resp),
                Ok(Err(shared_err)) => Err(shared_err.into()),
                Err(_) => {
                    if let Some(env) = &existing {
                        if now < env.stale_until {
                            return Ok(stale_response(env, now));
                        }
                    }
                    Err(AppError::Internal(
                        "in-flight upstream fetch was cancelled".to_string(),
                    ))
                }
            };
        }

        let tx = leader_tx.expect("leader sender must exist");
        let _guard = InflightGuard {
            key: key.clone(),
            map: Arc::clone(&self.inflight),
        };

        let upstream = fetcher().await;
        if let Some(rl) = &upstream.rate_limit {
            let is_429 = matches!(upstream.result, Err(AppError::RateLimited { .. }));
            self.record_rate_limit(rl, resource.policy_hint(), account_uuid, is_429)
                .await;
        } else if let Err(AppError::RateLimited {
            retry_after_secs, ..
        }) = &upstream.result
        {
            // Headerless 429 (e.g. edge/proxy throttling without X-Rate-Limit-* or Retry-After):
            // persist a conservative fallback cooldown so subsequent requests back off locally.
            let fallback_secs = (*retry_after_secs).max(1);
            let _ = self
                .store
                .set_ex_max_ttl(
                    &Self::global_rl_key(resource.policy_hint()),
                    "1",
                    fallback_secs,
                )
                .await;
        }

        let final_result = match upstream.result {
            Ok(payload) => {
                let fetched_at = Utc::now().timestamp();
                let base_fresh = resource.fresh_ttl_secs(&self.ttl);
                let jittered_fresh = apply_jitter(base_fresh, self.ttl.jitter_pct);
                let total_ttl = jittered_fresh.saturating_add(self.ttl.stale_window_secs);

                let envelope = CachedEnvelope {
                    payload: payload.clone(),
                    fetched_at,
                    fresh_until: fetched_at + jittered_fresh as i64,
                    stale_until: fetched_at + total_ttl as i64,
                    source_endpoint: resource.source_endpoint(),
                };

                if let Ok(serialized) = serde_json::to_string(&envelope) {
                    if let Err(err) = self.store.set_ex(&key, &serialized, total_ttl).await {
                        warn!("failed to persist cache entry to Valkey: {err}");
                    }
                }

                let status = if existing.is_some() {
                    CacheStatus::Refreshed
                } else {
                    CacheStatus::Miss
                };

                Ok(CachedResponse {
                    payload,
                    status,
                    age_secs: 0,
                    ttl_remaining_secs: jittered_fresh,
                    refresh_cooldown_remaining_secs: 0,
                    fetched_at,
                })
            }
            Err(err) => {
                if err.is_stale_fallback_eligible() {
                    if let Some(env) = &existing {
                        let now_after = Utc::now().timestamp();
                        if now_after < env.stale_until {
                            warn!(
                                key = %key,
                                upstream_err = %err,
                                "serving stale Valkey cache due to upstream rate-limit/degradation"
                            );
                            Ok(stale_response(env, now_after))
                        } else {
                            Err(err)
                        }
                    } else {
                        Err(err)
                    }
                } else {
                    Err(err)
                }
            }
        };

        let broadcast_payload = match &final_result {
            Ok(resp) => Ok(resp.clone()),
            Err(err) => Err(SharedFetchError::from(err)),
        };
        let _ = tx.send(broadcast_payload);

        final_result
    }

    async fn active_rate_limit_cooldown(&self, policy: &str, account_uuid: &str) -> Option<u64> {
        let global_ttl = self
            .store
            .ttl_secs(&Self::global_rl_key(policy))
            .await
            .ok()
            .flatten()
            .unwrap_or(0);
        let account_ttl = self
            .store
            .ttl_secs(&Self::account_rl_key(policy, account_uuid))
            .await
            .ok()
            .flatten()
            .unwrap_or(0);

        let max_ttl = global_ttl.max(account_ttl);
        if max_ttl > 0 {
            Some(max_ttl)
        } else {
            None
        }
    }

    async fn record_rate_limit(
        &self,
        snapshot: &GggRateLimitSnapshot,
        fallback_policy: &str,
        account_uuid: &str,
        is_rate_limited_status: bool,
    ) {
        let decision = snapshot.compute_cooldown(is_rate_limited_status);
        if decision.max_secs() == 0 {
            return;
        }

        // Record under both GGG's reported policy header and our endpoint fallback policy
        // so pre-flight checks catch cooldowns even if GGG uses custom policy names.
        let mut policies = vec![snapshot.policy.as_str()];
        if snapshot.policy != fallback_policy {
            policies.push(fallback_policy);
        }

        for policy in policies {
            if decision.global_cooldown_secs > 0 {
                let _ = self
                    .store
                    .set_ex_max_ttl(
                        &Self::global_rl_key(policy),
                        "1",
                        decision.global_cooldown_secs,
                    )
                    .await;
            }
            if decision.account_cooldown_secs > 0 {
                let _ = self
                    .store
                    .set_ex_max_ttl(
                        &Self::account_rl_key(policy, account_uuid),
                        "1",
                        decision.account_cooldown_secs,
                    )
                    .await;
            }
        }
    }
}

fn stale_response(env: &CachedEnvelope, now: i64) -> CachedResponse {
    CachedResponse {
        payload: env.payload.clone(),
        status: CacheStatus::Stale,
        age_secs: now.saturating_sub(env.fetched_at).max(0) as u64,
        ttl_remaining_secs: 0,
        refresh_cooldown_remaining_secs: 0,
        fetched_at: env.fetched_at,
    }
}

fn apply_jitter(base_secs: u64, jitter_pct: u8) -> u64 {
    if jitter_pct == 0 || base_secs < 10 {
        return base_secs.max(1);
    }
    let span = (base_secs * u64::from(jitter_pct)) / 100;
    if span == 0 {
        return base_secs;
    }
    let mut rng = rand::thread_rng();
    let low = base_secs.saturating_sub(span).max(1);
    let high = base_secs.saturating_add(span);
    rng.gen_range(low..=high)
}
