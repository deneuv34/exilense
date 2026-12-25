use crate::crypto::generate_pkce_s256;
use crate::error::AppError;
use crate::routes::public::escape_html;
use crate::AppState;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LoginJsonResponse {
    pub authorize_url: String,
    pub state: String,
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub error_description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SessionInfoResponse {
    pub authenticated: bool,
    pub account_uuid: String,
    pub account_name: String,
    pub scopes: Vec<String>,
    pub access_token_expires_at: i64,
}

#[derive(Debug, Serialize)]
pub struct LogoutResponse {
    pub logged_out: bool,
}

/// Initiates the official GGG OAuth 2.1 Authorization Code (+ optional PKCE S256) flow.
pub async fn login(
    State(state): State<AppState>,
    Query(query): Query<LoginQuery>,
) -> Result<Response, AppError> {
    let oauth = state
        .config
        .oauth
        .as_ref()
        .ok_or(AppError::OAuthNotConfigured)?;

    let (verifier, challenge) = if oauth.use_pkce {
        let (v, c) = generate_pkce_s256();
        (Some(v), Some(c))
    } else {
        (None, None)
    };

    let csrf_state = state.sessions.create_oauth_state(verifier).await?;
    let authorize_url = state
        .poe
        .build_authorize_url(oauth, &csrf_state, challenge.as_deref())?;

    if query.mode.as_deref() == Some("json") {
        let mut resp = Json(LoginJsonResponse {
            authorize_url,
            state: csrf_state,
            expires_in: state.config.oauth_state_ttl_secs,
        })
        .into_response();
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return Ok(resp);
    }

    let mut resp = Redirect::temporary(&authorize_url).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(resp)
}

/// Official GGG OAuth 2.1 Callback Handler (`GET /api/v1/auth/callback`).
pub async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, AppError> {
    let oauth = state
        .config
        .oauth
        .as_ref()
        .ok_or(AppError::OAuthNotConfigured)?;

    let wants_json = accepts_json(&headers);

    if let Some(err_code) = query.error {
        let desc = query
            .error_description
            .unwrap_or_else(|| "Authorization was denied or failed on Path of Exile.".to_string());
        warn!(oauth_error = %err_code, "GGG OAuth callback returned error");
        if wants_json {
            return Err(AppError::BadRequest(format!("{err_code}: {desc}")));
        }
        return Ok((
            StatusCode::BAD_REQUEST,
            [(header::CACHE_CONTROL, "no-store")],
            Html(render_callback_error_html(
                &state.config.app_name,
                &err_code,
                &desc,
            )),
        )
            .into_response());
    }

    let code = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest("missing required 'code' query parameter".to_string())
        })?;

    let returned_state = query
        .state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest("missing required 'state' query parameter".to_string())
        })?;

    // Single-use CSRF state consumption (prevents replay & CSRF attacks)
    let state_record = state.sessions.consume_oauth_state(returned_state).await?;

    let token = state
        .poe
        .exchange_authorization_code(oauth, code, state_record.code_verifier.as_deref())
        .await?;

    // Resolve account identity from token response (sub/username) or fallback to GET /profile
    let (account_uuid, account_name) = match (token.sub.clone(), token.username.clone()) {
        (Some(sub), Some(name)) if !sub.is_empty() && !name.is_empty() => (sub, name),
        (sub_opt, name_opt) => {
            let profile_call = state.poe.get_profile(oauth, &token.access_token).await;
            match profile_call.result {
                Ok(profile) => (
                    sub_opt.unwrap_or(profile.uuid),
                    name_opt.unwrap_or(profile.name),
                ),
                Err(_) => (
                    sub_opt.unwrap_or_else(|| "unknown-account".to_string()),
                    name_opt.unwrap_or_else(|| "Exile".to_string()),
                ),
            }
        }
    };

    let (session_id, stored) = state
        .sessions
        .create_session(&token, account_uuid, account_name, &oauth.scopes)
        .await?;

    info!(
        account_uuid = %stored.account_uuid,
        scopes = ?stored.scopes,
        "completed GGG OAuth 2.1 callback and created encrypted session"
    );

    let set_cookie = build_session_cookie(
        &state.config.session_cookie_name,
        &session_id,
        state.config.session_ttl_secs,
        state.config.session_cookie_secure,
    )?;

    let mut response = if wants_json {
        Json(SessionInfoResponse {
            authenticated: true,
            account_uuid: stored.account_uuid.clone(),
            account_name: stored.account_name.clone(),
            scopes: stored.scopes.clone(),
            access_token_expires_at: stored.access_token_expires_at,
        })
        .into_response()
    } else if let Some(redirect_url) = &state.config.frontend_redirect_url {
        Redirect::temporary(redirect_url).into_response()
    } else {
        Html(render_callback_success_html(
            &state.config.app_name,
            &stored.account_name,
            &stored.scopes,
        ))
        .into_response()
    };

    response
        .headers_mut()
        .insert(header::SET_COOKIE, set_cookie);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok(response)
}

/// Returns non-sensitive session metadata for the authenticated user.
pub async fn session_info(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SessionInfoResponse>, AppError> {
    let session_id =
        extract_session_id(&headers, &state.config.session_cookie_name).ok_or_else(|| {
            AppError::Unauthorized("missing session cookie or Bearer token".to_string())
        })?;

    let session = state
        .sessions
        .get_session(&session_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("session expired or invalid".to_string()))?;

    Ok(Json(SessionInfoResponse {
        authenticated: true,
        account_uuid: session.account_uuid,
        account_name: session.account_name,
        scopes: session.scopes,
        access_token_expires_at: session.access_token_expires_at,
    }))
}

/// Logs out, revokes upstream token if permitted (`oauth:revoke`), and purges cached user data.
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Some(session_id) = extract_session_id(&headers, &state.config.session_cookie_name) {
        if let Some(session) = state.sessions.get_session(&session_id).await? {
            if let Some(oauth) = &state.config.oauth {
                if oauth.supports_revoke {
                    if let Ok(Some(rt)) = state.sessions.decrypt_refresh_token(&session) {
                        let _ = state.poe.revoke_token(oauth, &rt, "refresh_token").await;
                    }
                    if let Ok(at) = state.sessions.decrypt_access_token(&session) {
                        let _ = state.poe.revoke_token(oauth, &at, "access_token").await;
                    }
                }
            }
            let _ = state
                .cache
                .invalidate_account_cache(&session.account_uuid)
                .await;
            let _ = state.sessions.delete_session(&session_id).await;
        }
    }

    let clear_cookie = build_session_cookie(
        &state.config.session_cookie_name,
        "",
        0,
        state.config.session_cookie_secure,
    )?;

    let mut resp = Json(LogoutResponse { logged_out: true }).into_response();
    resp.headers_mut().insert(header::SET_COOKIE, clear_cookie);
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(resp)
}

/// Extracts session ID from `Authorization: Bearer <sid>` or the configured HttpOnly cookie.
pub fn extract_session_id(headers: &HeaderMap, cookie_name: &str) -> Option<String> {
    if let Some(auth_val) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(token) = auth_val.strip_prefix("Bearer ").map(str::trim) {
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }

    for cookie_hdr in headers.get_all(header::COOKIE) {
        if let Ok(raw) = cookie_hdr.to_str() {
            for pair in raw.split(';') {
                if let Some((k, v)) = pair.trim().split_once('=') {
                    if k.trim() == cookie_name {
                        let val = v.trim();
                        if !val.is_empty() {
                            return Some(val.to_string());
                        }
                    }
                }
            }
        }
    }

    None
}

fn accepts_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|accept| accept.contains("application/json"))
        .unwrap_or(false)
}

fn build_session_cookie(
    name: &str,
    value: &str,
    max_age_secs: u64,
    secure: bool,
) -> Result<HeaderValue, AppError> {
    let mut parts =
        format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}");
    if secure {
        parts.push_str("; Secure");
    }
    HeaderValue::from_str(&parts)
        .map_err(|err| AppError::Internal(format!("invalid session cookie header: {err}")))
}

fn render_callback_success_html(app_name: &str, account_name: &str, scopes: &[String]) -> String {
    let app = escape_html(app_name);
    let user = escape_html(account_name);
    let scope_list = escape_html(&scopes.join(", "));
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Connected &mdash; {app}</title>
  <style>
    :root {{ color-scheme: dark; }}
    body {{ font-family: system-ui, -apple-system, sans-serif; background: #0f1115; color: #e6e2d8; padding: 2rem 1rem; }}
    main {{ max-width: 560px; margin: 2rem auto; background: #171a21; border: 1px solid #286a48; border-radius: 10px; padding: 2rem; }}
    h1 {{ margin-top: 0; color: #7ee2b8; }}
    code {{ background: #0d1016; padding: 0.15rem 0.4rem; border-radius: 4px; color: #f0d7a3; }}
  </style>
</head>
<body>
  <main>
    <h1>Path of Exile Account Connected</h1>
    <p>Signed in as <strong>{user}</strong>.</p>
    <p>Authorized scopes: <code>{scope_list}</code></p>
    <p>Your session cookie is active and tokens are encrypted at rest. You may safely close this tab or continue using {app}.</p>
  </main>
</body>
</html>"#
    )
}

fn render_callback_error_html(app_name: &str, code: &str, desc: &str) -> String {
    let app = escape_html(app_name);
    let err_code = escape_html(code);
    let err_desc = escape_html(desc);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Authorization Failed &mdash; {app}</title>
  <style>
    :root {{ color-scheme: dark; }}
    body {{ font-family: system-ui, -apple-system, sans-serif; background: #0f1115; color: #e6e2d8; padding: 2rem 1rem; }}
    main {{ max-width: 560px; margin: 2rem auto; background: #171a21; border: 1px solid #7c2d2d; border-radius: 10px; padding: 2rem; }}
    h1 {{ margin-top: 0; color: #f28b82; }}
    code {{ background: #0d1016; padding: 0.15rem 0.4rem; border-radius: 4px; }}
    a {{ color: #8ab4f8; }}
  </style>
</head>
<body>
  <main>
    <h1>Authorization Not Completed</h1>
    <p>Error: <code>{err_code}</code></p>
    <p>{err_desc}</p>
    <p><a href="/">Return to {app}</a></p>
  </main>
</body>
</html>"#
    )
}
