use crate::cache::{CacheResource, CacheStatus, CachedResponse};
use crate::config::OAuthConfig;
use crate::error::AppError;
use crate::poe_client::UpstreamCall;
use crate::routes::auth::extract_session_id;
use crate::session::StoredSession;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use tracing::{info, warn};

/// Refresh access tokens proactively when within 5 minutes of expiry.
const TOKEN_REFRESH_LEAD_SECS: i64 = 300;

#[derive(Debug, Default, Deserialize)]
pub struct ResourceQuery {
    #[serde(default)]
    pub refresh: bool,
}

/// `GET /api/v1/poe2/profile` -> proxies & caches GGG `GET /profile` (30m default TTL).
pub async fn get_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ResourceQuery>,
) -> Result<Response, AppError> {
    let oauth = require_oauth(&state)?;
    let (session_id, session) = resolve_session(&state, oauth, &headers).await?;
    let resource = CacheResource::Profile;

    let cached = fetch_cached_with_refresh(
        &state,
        oauth,
        &session_id,
        session,
        &resource,
        query.refresh,
        |access_token| {
            let poe = state.poe.clone();
            let oauth = oauth.clone();
            async move {
                let call = poe.get_profile(&oauth, &access_token).await;
                UpstreamCall {
                    result: call.result.and_then(to_json_value),
                    rate_limit: call.rate_limit,
                }
            }
        },
    )
    .await?;

    Ok(build_cached_json_response(cached))
}

/// `GET /api/v1/poe2/characters` -> proxies & caches GGG `GET /character/poe2` (15m default TTL).
pub async fn list_characters(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ResourceQuery>,
) -> Result<Response, AppError> {
    let oauth = require_oauth(&state)?;
    let (session_id, session) = resolve_session(&state, oauth, &headers).await?;
    let resource = CacheResource::Characters;

    let cached = fetch_cached_with_refresh(
        &state,
        oauth,
        &session_id,
        session,
        &resource,
        query.refresh,
        |access_token| {
            let poe = state.poe.clone();
            let oauth = oauth.clone();
            async move {
                let call = poe.list_poe2_characters(&oauth, &access_token).await;
                UpstreamCall {
                    result: call.result.and_then(to_json_value),
                    rate_limit: call.rate_limit,
                }
            }
        },
    )
    .await?;

    Ok(build_cached_json_response(cached))
}

/// `GET /api/v1/poe2/characters/{name}` -> proxies & caches GGG `GET /character/poe2/{name}` (15m default TTL).
pub async fn get_character(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(query): Query<ResourceQuery>,
) -> Result<Response, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::BadRequest(
            "invalid PoE 2 character name".to_string(),
        ));
    }

    let oauth = require_oauth(&state)?;
    let (session_id, session) = resolve_session(&state, oauth, &headers).await?;
    let resource = CacheResource::CharacterDetail(trimmed.to_string());
    let char_name = trimmed.to_string();
    let poe = state.poe.clone();
    let oauth_cloned = oauth.clone();

    let cached = fetch_cached_with_refresh(
        &state,
        oauth,
        &session_id,
        session,
        &resource,
        query.refresh,
        move |access_token| {
            let poe = poe.clone();
            let oauth = oauth_cloned.clone();
            let char_name = char_name.clone();
            async move {
                poe.get_poe2_character(&oauth, &access_token, &char_name)
                    .await
            }
        },
    )
    .await?;

    Ok(build_cached_json_response(cached))
}

/// `GET /api/v1/poe2/leagues` -> proxies & caches GGG `GET /account/leagues/poe2` (30m default TTL).
pub async fn list_leagues(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ResourceQuery>,
) -> Result<Response, AppError> {
    let oauth = require_oauth(&state)?;
    let (session_id, session) = resolve_session(&state, oauth, &headers).await?;
    let resource = CacheResource::Leagues;

    let cached = fetch_cached_with_refresh(
        &state,
        oauth,
        &session_id,
        session,
        &resource,
        query.refresh,
        |access_token| {
            let poe = state.poe.clone();
            let oauth = oauth.clone();
            async move {
                let call = poe.list_poe2_account_leagues(&oauth, &access_token).await;
                UpstreamCall {
                    result: call.result.map(|leagues| {
                        serde_json::json!({
                            "realm": "poe2",
                            "leagues": leagues
                        })
                    }),
                    rate_limit: call.rate_limit,
                }
            }
        },
    )
    .await?;

    Ok(build_cached_json_response(cached))
}

fn require_oauth(state: &AppState) -> Result<&OAuthConfig, AppError> {
    state
        .config
        .oauth
        .as_ref()
        .ok_or(AppError::OAuthNotConfigured)
}

async fn resolve_session(
    state: &AppState,
    oauth: &OAuthConfig,
    headers: &HeaderMap,
) -> Result<(String, StoredSession), AppError> {
    let session_id = extract_session_id(headers, &state.config.session_cookie_name)
        .ok_or_else(|| AppError::Unauthorized("authentication required".to_string()))?;

    let mut session = state
        .sessions
        .get_session(&session_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("session expired or invalid".to_string()))?;

    let now = Utc::now().timestamp();
    if session.access_token_expires_at <= now + TOKEN_REFRESH_LEAD_SECS
        && session.refresh_token_enc.is_some()
    {
        session = refresh_session_locked(state, oauth, &session_id, false).await?;
    }

    Ok((session_id, session))
}

async fn refresh_session_locked(
    state: &AppState,
    oauth: &OAuthConfig,
    session_id: &str,
    force: bool,
) -> Result<StoredSession, AppError> {
    let lock = state.sessions.refresh_lock_for(session_id);
    let _guard = lock.lock().await;

    let current = state
        .sessions
        .get_session(session_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("session expired or invalid".to_string()))?;

    let now = Utc::now().timestamp();
    if !force && current.access_token_expires_at > now + TOKEN_REFRESH_LEAD_SECS {
        return Ok(current);
    }

    let refresh_token = state
        .sessions
        .decrypt_refresh_token(&current)?
        .ok_or_else(|| {
            AppError::Unauthorized(
                "access token expired and no refresh token available".to_string(),
            )
        })?;

    match state.poe.refresh_access_token(oauth, &refresh_token).await {
        Ok(new_tokens) => {
            let updated = state
                .sessions
                .update_session_tokens(session_id, &current, &new_tokens)
                .await?;
            info!(
                account_uuid = %updated.account_uuid,
                "refreshed GGG OAuth 2.1 access token"
            );
            Ok(updated)
        }
        Err(err @ AppError::Unauthorized(_)) | Err(err @ AppError::BadRequest(_)) => {
            warn!("GGG refresh token rejected; revoking local session: {err}");
            let _ = state.sessions.delete_session(session_id).await;
            Err(AppError::Unauthorized(
                "Path of Exile session expired; please sign in again".to_string(),
            ))
        }
        Err(err) => Err(err),
    }
}

async fn fetch_cached_with_refresh<F, Fut>(
    state: &AppState,
    oauth: &OAuthConfig,
    session_id: &str,
    session: StoredSession,
    resource: &CacheResource,
    force_refresh: bool,
    fetch_with_token: F,
) -> Result<CachedResponse, AppError>
where
    F: Fn(String) -> Fut + Clone,
    Fut: std::future::Future<Output = UpstreamCall<serde_json::Value>>,
{
    let account_uuid = session.account_uuid.clone();
    let access_token = state.sessions.decrypt_access_token(&session)?;
    let has_refresh = session.refresh_token_enc.is_some();

    let first_attempt = state
        .cache
        .get_or_fetch(&account_uuid, resource, force_refresh, || {
            let fetch_fn = fetch_with_token.clone();
            async move { fetch_fn(access_token).await }
        })
        .await;

    match first_attempt {
        Ok(resp) => Ok(resp),
        Err(AppError::Unauthorized(_)) if has_refresh => {
            let refreshed_session = refresh_session_locked(state, oauth, session_id, true).await?;
            let refreshed_token = state.sessions.decrypt_access_token(&refreshed_session)?;
            state
                .cache
                .get_or_fetch(&account_uuid, resource, true, || {
                    let fetch_fn = fetch_with_token.clone();
                    async move { fetch_fn(refreshed_token).await }
                })
                .await
        }
        Err(err) => Err(err),
    }
}

fn to_json_value<T: serde::Serialize>(value: T) -> Result<serde_json::Value, AppError> {
    serde_json::to_value(value)
        .map_err(|err| AppError::Internal(format!("JSON serialization failed: {err}")))
}

fn build_cached_json_response(cached: CachedResponse) -> Response {
    let mut resp = Json(cached.payload).into_response();
    let headers = resp.headers_mut();

    headers.insert(
        HeaderName::from_static("x-cache"),
        HeaderValue::from_static(cached.status.as_header_str()),
    );
    if let Ok(val) = HeaderValue::from_str(&cached.age_secs.to_string()) {
        headers.insert(HeaderName::from_static("x-cache-age"), val);
    }
    if let Ok(val) = HeaderValue::from_str(&cached.ttl_remaining_secs.to_string()) {
        headers.insert(HeaderName::from_static("x-cache-ttl-remaining"), val);
    }
    if cached.refresh_cooldown_remaining_secs > 0 {
        if let Ok(val) = HeaderValue::from_str(&cached.refresh_cooldown_remaining_secs.to_string())
        {
            headers.insert(
                HeaderName::from_static("x-cache-refresh-cooldown-remaining"),
                val,
            );
        }
    }
    // Caching is enforced server-side in Valkey per authenticated account.
    // Disable browser/intermediary HTTP caching so switching accounts or logging out
    // in the same browser can never serve another session's cached response.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::VARY,
        HeaderValue::from_static("Cookie, Authorization"),
    );
    if cached.status == CacheStatus::Stale {
        headers.insert(
            header::WARNING,
            HeaderValue::from_static("110 - \"Response is Stale\""),
        );
    }

    resp
}
