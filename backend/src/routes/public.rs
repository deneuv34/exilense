use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse};
use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct HealthResponse {
    status: &'static str,
    service: &'static str,
    version: String,
    oauth_configured: bool,
    callback_url: String,
    realm: &'static str,
}

#[derive(Serialize)]
struct ReadyResponse {
    status: &'static str,
    store: &'static str,
    oauth_configured: bool,
}

pub async fn healthz(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "exilense-backend",
        version: state.config.app_version.clone(),
        oauth_configured: state.config.oauth_configured(),
        callback_url: state.config.advertised_callback_url(),
        realm: "poe2",
    })
}

pub async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    match state.store.ping().await {
        Ok(()) => (
            StatusCode::OK,
            Json(ReadyResponse {
                status: "ready",
                store: "ok",
                oauth_configured: state.config.oauth_configured(),
            }),
        ),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ReadyResponse {
                status: "not_ready",
                store: "unavailable",
                oauth_configured: state.config.oauth_configured(),
            }),
        ),
    }
}

pub async fn landing_page(State(state): State<AppState>) -> Html<String> {
    let status_badge = if state.config.oauth_configured() {
        "<span class=\"badge active\">OAuth 2.1 Active</span>"
    } else {
        "<span class=\"badge standby\">Standby &mdash; Awaiting GGG OAuth Credentials</span>"
    };

    let app_name = escape_html(&state.config.app_name);
    let version = escape_html(&state.config.app_version);
    let callback_url = escape_html(&state.config.advertised_callback_url());
    let repo_url = escape_html(&state.config.repository_url);
    let profile_ttl_min = state.config.cache_ttl.profile_secs / 60;
    let char_ttl_min = state.config.cache_ttl.characters_secs / 60;

    Html(format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{app_name} &mdash; Path of Exile 2 Companion Backend</title>
  <style>
    :root {{ color-scheme: dark; }}
    body {{ font-family: system-ui, -apple-system, sans-serif; background: #0f1115; color: #e6e2d8; margin: 0; padding: 2rem 1rem; line-height: 1.6; }}
    main {{ max-width: 760px; margin: 0 auto; background: #171a21; border: 1px solid #2b303b; border-radius: 10px; padding: 2rem; }}
    h1 {{ margin-top: 0; color: #dfbe84; }}
    h2 {{ color: #cbb07d; font-size: 1.1rem; margin-top: 1.5rem; }}
    code {{ background: #0d1016; padding: 0.15rem 0.4rem; border-radius: 4px; color: #f0d7a3; }}
    a {{ color: #8ab4f8; }}
    .badge {{ display: inline-block; padding: 0.25rem 0.65rem; border-radius: 999px; font-size: 0.85rem; font-weight: 600; }}
    .badge.active {{ background: #173b29; color: #7ee2b8; border: 1px solid #286a48; }}
    .badge.standby {{ background: #3b2d17; color: #f6c477; border: 1px solid #755622; }}
    .notice {{ background: #12151c; border-left: 3px solid #dfbe84; padding: 0.75rem 1rem; margin: 1rem 0; font-size: 0.92rem; }}
    ul {{ padding-left: 1.25rem; }}
  </style>
</head>
<body>
  <main>
    <h1>{app_name} API Backend <small style="font-size:0.55em;color:#9aa3b2;">v{version}</small></h1>
    <p>{status_badge}</p>
    <p>Independent, free, and non-commercial backend service for <strong>ExiLense</strong>, a Path of Exile 2 Waystone Risk &amp; Defence Analyzer companion tool.</p>
    <div class="notice">
      <strong>Independence Notice:</strong> {app_name} is not affiliated with, endorsed by, or sponsored by Grinding Gear Games. It does not monetize GGG intellectual property and operates completely separately from the Path of Exile 2 game client.
    </div>
    <h2>Official GGG OAuth 2.1 Integration</h2>
    <ul>
      <li><strong>Callback URI:</strong> <code>{callback_url}</code></li>
      <li><strong>Target Realm:</strong> <code>poe2</code> (<code>https://api.pathofexile.com</code>)</li>
      <li><strong>Caching Policy:</strong> Persistent Valkey cache ({char_ttl_min} min fresh TTL for PoE 2 character snapshots, {profile_ttl_min} min for profile/leagues), singleflight request coalescing, proactive <code>X-Rate-Limit-*</code> backoff, and stale-if-error fallback.</li>
    </ul>
    <h2>Endpoints &amp; Documentation</h2>
    <ul>
      <li><a href="/privacy">Privacy Policy &amp; Data Handling</a></li>
      <li><a href="/healthz">Service Health (<code>/healthz</code>)</a></li>
      <li><a href="/readyz">Store Readiness (<code>/readyz</code>)</a></li>
      <li><a href="{repo_url}" rel="noopener noreferrer">Source Repository</a></li>
    </ul>
  </main>
</body>
</html>"#
    ))
}

pub async fn privacy_page(State(state): State<AppState>) -> Html<String> {
    let app_name = escape_html(&state.config.app_name);
    let repo_url = escape_html(&state.config.repository_url);
    Html(format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Privacy Policy &mdash; {app_name}</title>
  <style>
    :root {{ color-scheme: dark; }}
    body {{ font-family: system-ui, -apple-system, sans-serif; background: #0f1115; color: #e6e2d8; margin: 0; padding: 2rem 1rem; line-height: 1.65; }}
    main {{ max-width: 760px; margin: 0 auto; background: #171a21; border: 1px solid #2b303b; border-radius: 10px; padding: 2rem; }}
    h1 {{ margin-top: 0; color: #dfbe84; }}
    h2 {{ color: #cbb07d; font-size: 1.1rem; margin-top: 1.5rem; }}
    a {{ color: #8ab4f8; }}
    code {{ background: #0d1016; padding: 0.15rem 0.4rem; border-radius: 4px; color: #f0d7a3; }}
  </style>
</head>
<body>
  <main>
    <h1>Privacy Policy &mdash; {app_name}</h1>
    <p>{app_name} is an independent, free, non-commercial Path of Exile 2 companion tool.</p>
    <h2>1. Data Accessed via GGG OAuth 2.1</h2>
    <p>Only after explicit user consent on <code>pathofexile.com</code>, this backend requests minimal read-only scopes (such as <code>account:profile</code> and <code>account:characters</code>) to fetch Path of Exile 2 character and defence metadata for analysis.</p>
    <h2>2. Security &amp; Retention</h2>
    <ul>
      <li>OAuth access and refresh tokens are encrypted at rest using <strong>AES-256-GCM</strong> inside an isolated Valkey store and are never exposed to client browsers or third parties.</li>
      <li>API responses are temporarily cached per-account (15&ndash;30 minutes fresh TTL) strictly to reduce load on Grinding Gear Games servers and respect GGG rate limits.</li>
      <li>No personal data is sold, shared, or used for analytics or advertising.</li>
    </ul>
    <h2>3. Revoking Access &amp; Deletion</h2>
    <p>You can disconnect and delete your session and cached snapshots at any time via <code>POST /api/v1/auth/logout</code>, or revoke authorization directly from your Path of Exile account under <strong>Manage Applications</strong>.</p>
    <p><a href="/">&larr; Back to {app_name} status</a> &middot; <a href="{repo_url}" rel="noopener noreferrer">Source Code</a></p>
  </main>
</body>
</html>"#
    ))
}

pub fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}
