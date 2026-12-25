use crate::crypto::{random_urlsafe_token, TokenCipher};
use crate::error::AppError;
use crate::poe_client::OAuthTokenResponse;
use crate::store::KeyValueStore;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthStateRecord {
    pub code_verifier: Option<String>,
    /// Hex-encoded SHA-256 of the browser-binding `oauth_tx` cookie nonce (prevents Login CSRF).
    pub browser_nonce_hash: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub account_uuid: String,
    pub account_name: String,
    pub scopes: Vec<String>,
    pub access_token_enc: String,
    pub refresh_token_enc: Option<String>,
    pub access_token_expires_at: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone)]
pub struct SessionManager {
    store: Arc<dyn KeyValueStore>,
    cipher: TokenCipher,
    state_ttl_secs: u64,
    session_ttl_secs: u64,
    refresh_locks: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
}

impl SessionManager {
    pub fn new(
        store: Arc<dyn KeyValueStore>,
        cipher: TokenCipher,
        state_ttl_secs: u64,
        session_ttl_secs: u64,
    ) -> Self {
        Self {
            store,
            cipher,
            state_ttl_secs,
            session_ttl_secs,
            refresh_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn state_key(state: &str) -> String {
        format!("poe2:oauth:state:{state}")
    }

    fn session_key(session_id: &str) -> String {
        format!("poe2:session:{session_id}")
    }

    /// Creates a single-use OAuth CSRF `state` bound to a fresh browser nonce.
    /// Returns `(state, browser_nonce)` where `browser_nonce` must be set in an
    /// `HttpOnly` cookie on the initiating browser and verified on callback.
    pub async fn create_oauth_state(
        &self,
        code_verifier: Option<String>,
    ) -> Result<(String, String), AppError> {
        let state = random_urlsafe_token(32);
        let browser_nonce = random_urlsafe_token(32);
        let record = OAuthStateRecord {
            code_verifier,
            browser_nonce_hash: hash_nonce(&browser_nonce),
            created_at: Utc::now().timestamp(),
        };
        let encoded = serde_json::to_string(&record)
            .map_err(|err| AppError::Internal(format!("failed to encode OAuth state: {err}")))?;

        self.store
            .set_ex(&Self::state_key(&state), &encoded, self.state_ttl_secs)
            .await?;

        Ok((state, browser_nonce))
    }

    /// Verifies the browser-binding cookie nonce against the stored state record before
    /// atomically consuming (`GETDEL`) the single-use OAuth CSRF state.
    pub async fn consume_oauth_state(
        &self,
        state: &str,
        browser_nonce: &str,
    ) -> Result<OAuthStateRecord, AppError> {
        if state.trim().is_empty() || state.len() > 256 {
            return Err(AppError::BadRequest("invalid OAuth state".to_string()));
        }
        if browser_nonce.trim().is_empty() || browser_nonce.len() > 256 {
            return Err(AppError::BadRequest(
                "missing or invalid OAuth browser binding cookie".to_string(),
            ));
        }

        let key = Self::state_key(state);
        let expected_hash = hash_nonce(browser_nonce);

        // Verify browser binding before consuming state so a CSRF attempt from another
        // browser cannot proceed (and cannot even silently consume a victim's pending state).
        let peek_raw = self.store.get(&key).await?.ok_or_else(|| {
            AppError::BadRequest("OAuth state is invalid, expired, or already used".to_string())
        })?;
        let peek_record = serde_json::from_str::<OAuthStateRecord>(&peek_raw)
            .map_err(|_| AppError::BadRequest("corrupted OAuth state record".to_string()))?;

        if !constant_time_eq(
            peek_record.browser_nonce_hash.as_bytes(),
            expected_hash.as_bytes(),
        ) {
            return Err(AppError::BadRequest(
                "OAuth state does not match the browser that initiated login".to_string(),
            ));
        }

        // Atomic single-use consumption prevents concurrent/replay code exchange.
        let consumed_raw = self.store.get_del(&key).await?.ok_or_else(|| {
            AppError::BadRequest("OAuth state is invalid, expired, or already used".to_string())
        })?;
        let consumed_record = serde_json::from_str::<OAuthStateRecord>(&consumed_raw)
            .map_err(|_| AppError::BadRequest("corrupted OAuth state record".to_string()))?;

        if !constant_time_eq(
            consumed_record.browser_nonce_hash.as_bytes(),
            expected_hash.as_bytes(),
        ) {
            return Err(AppError::BadRequest(
                "OAuth state does not match the browser that initiated login".to_string(),
            ));
        }

        Ok(consumed_record)
    }

    pub async fn create_session(
        &self,
        token: &OAuthTokenResponse,
        account_uuid: String,
        account_name: String,
        fallback_scopes: &[String],
    ) -> Result<(String, StoredSession), AppError> {
        let now = Utc::now().timestamp();
        let access_token_enc = self
            .cipher
            .encrypt(&token.access_token)
            .map_err(|_| AppError::Internal("failed to encrypt access token".to_string()))?;
        let refresh_token_enc =
            match &token.refresh_token {
                Some(rt) => Some(self.cipher.encrypt(rt).map_err(|_| {
                    AppError::Internal("failed to encrypt refresh token".to_string())
                })?),
                None => None,
            };

        let scopes = token
            .scope
            .as_deref()
            .map(|s| {
                s.split_whitespace()
                    .map(ToOwned::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| fallback_scopes.to_vec());

        let session = StoredSession {
            account_uuid,
            account_name,
            scopes,
            access_token_enc,
            refresh_token_enc,
            access_token_expires_at: now + token.expires_in as i64,
            created_at: now,
            updated_at: now,
        };

        let session_id = random_urlsafe_token(32);
        self.save_session(&session_id, &session).await?;
        Ok((session_id, session))
    }

    pub async fn update_session_tokens(
        &self,
        session_id: &str,
        existing: &StoredSession,
        token: &OAuthTokenResponse,
    ) -> Result<StoredSession, AppError> {
        let now = Utc::now().timestamp();
        let access_token_enc = self.cipher.encrypt(&token.access_token).map_err(|_| {
            AppError::Internal("failed to encrypt refreshed access token".to_string())
        })?;

        let refresh_token_enc = match &token.refresh_token {
            Some(rt) => Some(self.cipher.encrypt(rt).map_err(|_| {
                AppError::Internal("failed to encrypt refreshed refresh token".to_string())
            })?),
            None => existing.refresh_token_enc.clone(),
        };

        let scopes = token
            .scope
            .as_deref()
            .map(|s| {
                s.split_whitespace()
                    .map(ToOwned::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| existing.scopes.clone());

        let updated = StoredSession {
            account_uuid: token
                .sub
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| existing.account_uuid.clone()),
            account_name: token
                .username
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| existing.account_name.clone()),
            scopes,
            access_token_enc,
            refresh_token_enc,
            access_token_expires_at: now + token.expires_in as i64,
            created_at: existing.created_at,
            updated_at: now,
        };

        let encoded = serde_json::to_string(&updated)
            .map_err(|err| AppError::Internal(format!("failed to encode session: {err}")))?;
        let still_active = self
            .store
            .set_ex_if_exists(
                &Self::session_key(session_id),
                &encoded,
                self.session_ttl_secs,
            )
            .await?;
        if !still_active {
            return Err(AppError::Unauthorized(
                "session was logged out or expired during token refresh".to_string(),
            ));
        }
        Ok(updated)
    }

    async fn save_session(
        &self,
        session_id: &str,
        session: &StoredSession,
    ) -> Result<(), AppError> {
        let encoded = serde_json::to_string(session)
            .map_err(|err| AppError::Internal(format!("failed to encode session: {err}")))?;
        self.store
            .set_ex(
                &Self::session_key(session_id),
                &encoded,
                self.session_ttl_secs,
            )
            .await
    }

    pub async fn get_session(&self, session_id: &str) -> Result<Option<StoredSession>, AppError> {
        if session_id.trim().is_empty() || session_id.len() > 256 {
            return Ok(None);
        }
        let Some(raw) = self.store.get(&Self::session_key(session_id)).await? else {
            return Ok(None);
        };
        let parsed = serde_json::from_str::<StoredSession>(&raw)
            .map_err(|_| AppError::Unauthorized("session data is corrupted".to_string()))?;
        Ok(Some(parsed))
    }

    pub async fn delete_session(&self, session_id: &str) -> Result<(), AppError> {
        self.store.del(&Self::session_key(session_id)).await?;
        if let Ok(mut locks) = self.refresh_locks.lock() {
            locks.remove(session_id);
        }
        Ok(())
    }

    pub fn decrypt_access_token(&self, session: &StoredSession) -> Result<String, AppError> {
        self.cipher
            .decrypt(&session.access_token_enc)
            .map_err(|_| AppError::Unauthorized("unable to decrypt session token".to_string()))
    }

    pub fn decrypt_refresh_token(
        &self,
        session: &StoredSession,
    ) -> Result<Option<String>, AppError> {
        match &session.refresh_token_enc {
            Some(enc) => {
                self.cipher.decrypt(enc).map(Some).map_err(|_| {
                    AppError::Unauthorized("unable to decrypt refresh token".to_string())
                })
            }
            None => Ok(None),
        }
    }

    pub fn refresh_lock_for(&self, session_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut guard = self
            .refresh_locks
            .lock()
            .expect("session refresh lock map poisoned");
        Arc::clone(
            guard
                .entry(session_id.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        )
    }
}

fn hash_nonce(nonce: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"exilense-oauth-tx-v1:");
    hasher.update(nonce.as_bytes());
    hex::encode(hasher.finalize())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
