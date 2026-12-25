use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use exilense_backend::config::{AppConfig, AppEnv, CacheTtlConfig, OAuthConfig};
use exilense_backend::crypto::pkce_challenge_s256;
use exilense_backend::store::{KeyValueStore, MemoryStore, ValkeyStore};
use exilense_backend::{build_router, AppState};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tower::ServiceExt;
use url::Url;
use wiremock::matchers::{body_string_contains, header as wm_header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TEST_CLIENT_ID: &str = "exilense";
const TEST_CLIENT_SECRET: &str = "super-secret-ggg-client-secret";
const TEST_CONTACT_EMAIL: &str = "dev@exilense.example";
const TEST_REDIRECT_URI: &str = "https://api.exilense.example/api/v1/auth/callback";
const TEST_EXPECTED_UA: &str = "OAuth exilense/0.1.0 (contact: dev@exilense.example)";

fn test_config(mock_uri: &str, oauth: Option<OAuthConfig>, cache_ttl: CacheTtlConfig) -> AppConfig {
    AppConfig {
        app_env: AppEnv::Test,
        app_name: "ExiLense".to_string(),
        app_version: "0.1.0".to_string(),
        bind_addr: "127.0.0.1:0".to_string(),
        public_base_url: Some("https://api.exilense.example".to_string()),
        frontend_redirect_url: None,
        repository_url: "https://github.com/deneuv34/exilense".to_string(),
        poe_auth_base_url: mock_uri.to_string(),
        poe_api_base_url: mock_uri.to_string(),
        oauth,
        valkey_url: "redis://127.0.0.1:6379/0".to_string(),
        session_encryption_secret: "11".repeat(32),
        session_cookie_name: "exilense_session".to_string(),
        session_cookie_secure: true,
        oauth_state_ttl_secs: 600,
        session_ttl_secs: 90 * 24 * 60 * 60,
        upstream_timeout: Duration::from_secs(5),
        cache_ttl,
        cors_allowed_origins: vec![],
    }
}

fn default_oauth() -> OAuthConfig {
    OAuthConfig {
        client_id: TEST_CLIENT_ID.to_string(),
        client_secret: TEST_CLIENT_SECRET.to_string(),
        redirect_uri: TEST_REDIRECT_URI.to_string(),
        scopes: vec![
            "account:profile".to_string(),
            "account:characters".to_string(),
            "account:leagues".to_string(),
            "oauth:revoke".to_string(),
        ],
        contact_email: TEST_CONTACT_EMAIL.to_string(),
        use_pkce: true,
        supports_revoke: true,
    }
}

fn deterministic_ttl() -> CacheTtlConfig {
    CacheTtlConfig {
        profile_secs: 1800,
        leagues_secs: 1800,
        characters_secs: 900,
        character_detail_secs: 900,
        stale_window_secs: 14_400,
        min_refresh_cooldown_secs: 120,
        jitter_pct: 0,
    }
}

async fn read_body_string(body: Body) -> String {
    let bytes = body.collect().await.expect("collect body").to_bytes();
    String::from_utf8(bytes.to_vec()).expect("utf8 body")
}

async fn read_body_json(body: Body) -> Value {
    let s = read_body_string(body).await;
    serde_json::from_str(&s).unwrap_or_else(|e| panic!("invalid JSON body ({e}): {s}"))
}

fn extract_cookie_value(set_cookie_header: &str, name: &str) -> Option<String> {
    let first = set_cookie_header.split(';').next()?;
    let (k, v) = first.split_once('=')?;
    if k.trim() == name {
        Some(v.trim().to_string())
    } else {
        None
    }
}

fn find_set_cookie<'a>(headers: &'a axum::http::HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|raw| {
            raw.split(';')
                .next()
                .and_then(|pair| pair.split_once('='))
                .map(|(k, _)| k.trim() == name)
                .unwrap_or(false)
        })
}

/// Helper: initiates `/api/v1/auth/login?mode=json` and returns `(state, code_challenge, tx_cookie_value)`.
async fn start_oauth_login(app: &axum::Router) -> (String, String, String) {
    let login_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/login?mode=json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_resp.status(), StatusCode::OK);
    let tx_set_cookie = find_set_cookie(login_resp.headers(), "exilense_session_oauth_tx")
        .expect("login must set browser-binding oauth_tx cookie")
        .to_string();
    assert!(tx_set_cookie.contains("HttpOnly"));
    assert!(tx_set_cookie.contains("SameSite=Lax"));
    assert!(tx_set_cookie.contains("Secure"));
    assert!(tx_set_cookie.contains("Path=/api/v1/auth/callback"));
    let tx_nonce = extract_cookie_value(&tx_set_cookie, "exilense_session_oauth_tx")
        .expect("oauth_tx cookie value");

    let login_json = read_body_json(login_resp.into_body()).await;
    let auth_url = Url::parse(login_json["authorize_url"].as_str().unwrap()).unwrap();
    let params: HashMap<_, _> = auth_url.query_pairs().into_owned().collect();
    assert_eq!(
        params.get("client_id").map(String::as_str),
        Some(TEST_CLIENT_ID)
    );
    assert_eq!(
        params.get("response_type").map(String::as_str),
        Some("code")
    );
    assert_eq!(
        params.get("redirect_uri").map(String::as_str),
        Some(TEST_REDIRECT_URI)
    );
    assert_eq!(
        params.get("code_challenge_method").map(String::as_str),
        Some("S256")
    );
    let state = params.get("state").unwrap().clone();
    let code_challenge = params.get("code_challenge").unwrap().clone();
    (state, code_challenge, tx_nonce)
}

/// Helper: runs full OAuth login + callback against mock GGG server and returns the session cookie ID.
async fn authenticate_via_oauth(
    app: &axum::Router,
    mock_server: &MockServer,
    access_token: &str,
    refresh_token: &str,
    expires_in: u64,
) -> String {
    let (state, code_challenge, tx_nonce) = start_oauth_login(app).await;

    let access_token_owned = access_token.to_string();
    let refresh_token_owned = refresh_token.to_string();
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(wm_header("user-agent", TEST_EXPECTED_UA))
        .and(wm_header(
            "content-type",
            "application/x-www-form-urlencoded",
        ))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(body_string_contains("code=ggg_auth_code_123"))
        .and(body_string_contains(format!("client_id={TEST_CLIENT_ID}")))
        .and(body_string_contains(format!(
            "client_secret={TEST_CLIENT_SECRET}"
        )))
        .respond_with(move |req: &wiremock::Request| {
            // Verify PKCE S256 contract: SHA256(code_verifier) == code_challenge
            let form_pairs: HashMap<String, String> = url::form_urlencoded::parse(&req.body)
                .into_owned()
                .collect();
            let verifier = form_pairs
                .get("code_verifier")
                .expect("code_verifier must be sent in token exchange");
            assert_eq!(pkce_challenge_s256(verifier), code_challenge);

            ResponseTemplate::new(200).set_body_json(json!({
                "access_token": access_token_owned,
                "expires_in": expires_in,
                "token_type": "bearer",
                "scope": "account:profile account:characters account:leagues oauth:revoke",
                "username": "ExileTester#4242",
                "sub": "c5b9c286-8d05-47af-be41-67ab10a8c53e",
                "refresh_token": refresh_token_owned
            }))
        })
        .up_to_n_times(1)
        .expect(1)
        .mount(mock_server)
        .await;

    let cb_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/auth/callback?code=ggg_auth_code_123&state={state}"
                ))
                .header(header::ACCEPT, "application/json")
                .header(
                    header::COOKIE,
                    format!("exilense_session_oauth_tx={tx_nonce}"),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(cb_resp.status(), StatusCode::OK);
    let set_cookie = find_set_cookie(cb_resp.headers(), "exilense_session")
        .expect("Set-Cookie header for exilense_session required")
        .to_string();
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Secure"));
    let cleared_tx = find_set_cookie(cb_resp.headers(), "exilense_session_oauth_tx")
        .expect("callback must clear temporary oauth_tx cookie");
    assert!(cleared_tx.contains("Max-Age=0"));
    assert_eq!(
        cb_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );

    let cb_json = read_body_json(cb_resp.into_body()).await;
    assert_eq!(cb_json["authenticated"], true);
    assert_eq!(cb_json["account_name"], "ExileTester#4242");
    assert_eq!(
        cb_json["account_uuid"],
        "c5b9c286-8d05-47af-be41-67ab10a8c53e"
    );

    // Replaying the exact same single-use state (even with the original browser cookie) MUST fail
    let replay_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/auth/callback?code=ggg_auth_code_123&state={state}"
                ))
                .header(header::ACCEPT, "application/json")
                .header(
                    header::COOKIE,
                    format!("exilense_session_oauth_tx={tx_nonce}"),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(replay_resp.status(), StatusCode::BAD_REQUEST);

    extract_cookie_value(&set_cookie, "exilense_session").expect("session cookie value")
}

#[tokio::test]
async fn standby_mode_serves_public_pages_and_health_before_ggg_approval() {
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config("https://www.pathofexile.com", None, deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    let health = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);
    let health_json = read_body_json(health.into_body()).await;
    assert_eq!(health_json["status"], "ok");
    assert_eq!(health_json["oauth_configured"], false);
    assert_eq!(health_json["realm"], "poe2");

    let ready = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ready.status(), StatusCode::OK);

    let landing = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(landing.status(), StatusCode::OK);
    let landing_html = read_body_string(landing.into_body()).await;
    assert!(landing_html.contains("not affiliated with"));
    assert!(landing_html.contains("/api/v1/auth/callback"));

    let privacy = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/privacy")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(privacy.status(), StatusCode::OK);
    let privacy_html = read_body_string(privacy.into_body()).await;
    assert!(privacy_html.contains("AES-256-GCM"));

    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/login")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::SERVICE_UNAVAILABLE);
    let login_json = read_body_json(login.into_body()).await;
    assert_eq!(login_json["error"], "oauth_not_configured");
}

#[tokio::test]
async fn oauth_callback_encrypts_tokens_escapes_errors_and_revokes_on_logout() {
    let mock = MockServer::start().await;
    let store = Arc::new(MemoryStore::new());
    let store_dyn: Arc<dyn KeyValueStore> = store.clone();
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store_dyn).unwrap());

    // 1. OAuth error callback escapes HTML to prevent XSS
    let err_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/callback?error=access_denied&error_description=%3Cscript%3Ealert(1)%3C/script%3E")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(err_resp.status(), StatusCode::BAD_REQUEST);
    let err_html = read_body_string(err_resp.into_body()).await;
    assert!(!err_html.contains("<script>"));
    assert!(err_html.contains("&lt;script&gt;"));

    // 2. Successful OAuth flow stores tokens encrypted at rest
    let raw_access = "ggg_plain_access_token_xyz";
    let raw_refresh = "ggg_plain_refresh_token_abc";
    let sid = authenticate_via_oauth(&app, &mock, raw_access, raw_refresh, 2_419_200).await;

    let raw_stored = store
        .get(&format!("poe2:session:{sid}"))
        .await
        .unwrap()
        .expect("session must be stored");
    assert!(
        !raw_stored.contains(raw_access),
        "access_token must never be stored in plaintext"
    );
    assert!(
        !raw_stored.contains(raw_refresh),
        "refresh_token must never be stored in plaintext"
    );

    // 3. Session info returns non-sensitive metadata
    let sess_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/session")
                .header(header::COOKIE, format!("exilense_session={sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sess_resp.status(), StatusCode::OK);
    let sess_body = read_body_string(sess_resp.into_body()).await;
    assert!(!sess_body.contains(raw_access));
    assert!(sess_body.contains("ExileTester#4242"));

    // 4. Logout calls GGG revoke endpoint and deletes local session
    Mock::given(method("POST"))
        .and(path("/oauth/token/revoke"))
        .and(wm_header("user-agent", TEST_EXPECTED_UA))
        .respond_with(ResponseTemplate::new(200))
        .expect(2)
        .mount(&mock)
        .await;

    let logout_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/logout")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(logout_resp.status(), StatusCode::OK);
    assert!(store
        .get(&format!("poe2:session:{sid}"))
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn poe2_endpoints_match_ggg_contracts_and_enforce_cache_and_refresh_cooldown() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    let token = "poe2_access_token_001";
    let sid = authenticate_via_oauth(&app, &mock, token, "poe2_refresh_001", 2_419_200).await;

    // Contract 1: GET /profile
    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", format!("Bearer {token}")))
        .and(wm_header("user-agent", TEST_EXPECTED_UA))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("X-Rate-Limit-Policy", "profile-request-limit")
                .insert_header("X-Rate-Limit-Rules", "Account")
                .insert_header("X-Rate-Limit-Account", "30:60:60")
                .insert_header("X-Rate-Limit-Account-State", "1:60:0")
                .set_body_json(json!({
                    "uuid": "c5b9c286-8d05-47af-be41-67ab10a8c53e",
                    "name": "ExileTester#4242",
                    "locale": "en_US"
                })),
        )
        .expect(1)
        .mount(&mock)
        .await;

    // Contract 2: GET /character/poe2
    Mock::given(method("GET"))
        .and(path("/character/poe2"))
        .and(wm_header("authorization", format!("Bearer {token}")))
        .and(wm_header("user-agent", TEST_EXPECTED_UA))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "characters": [
                {
                    "id": "char-01",
                    "name": "StormWeaver",
                    "realm": "poe2",
                    "class": "Stormweaver",
                    "league": "Standard",
                    "level": 92,
                    "experience": 2250000000u64,
                    "current": true
                }
            ]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    // Contract 3: GET /character/poe2/{name} (with PoE 2 specific fields & URL-encoded space)
    Mock::given(method("GET"))
        .and(path("/character/poe2/Storm%20Weaver"))
        .and(wm_header("authorization", format!("Bearer {token}")))
        .and(wm_header("user-agent", TEST_EXPECTED_UA))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "character": {
                "name": "Storm Weaver",
                "realm": "poe2",
                "class": "Stormweaver",
                "level": 92,
                "league": "Standard",
                "equipment": [{"name": "Waystone Test Ring", "baseType": "Sapphire Ring"}],
                "passives": {"hashes": [101, 202, 303]},
                "squire": {"enabled": true}
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    // Contract 3b: GET /character/poe2/MissingChar returning { "character": null } -> 404
    Mock::given(method("GET"))
        .and(path("/character/poe2/MissingChar"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "character": null
        })))
        .expect(1)
        .mount(&mock)
        .await;

    // Contract 4: GET /account/leagues/poe2
    Mock::given(method("GET"))
        .and(path("/account/leagues/poe2"))
        .and(wm_header("authorization", format!("Bearer {token}")))
        .and(wm_header("user-agent", TEST_EXPECTED_UA))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "leagues": [
                {
                    "id": "Standard",
                    "realm": "poe2",
                    "name": "Standard",
                    "description": "Default PoE 2 league"
                }
            ]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    // Profile MISS -> HIT -> ?refresh=true blocked by 120s cooldown
    let p1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(p1.status(), StatusCode::OK);
    assert_eq!(p1.headers().get("x-cache").unwrap(), "MISS");
    assert_eq!(
        p1.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    assert_eq!(
        p1.headers().get(header::VARY).and_then(|v| v.to_str().ok()),
        Some("Cookie, Authorization")
    );

    let p2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(p2.status(), StatusCode::OK);
    assert_eq!(p2.headers().get("x-cache").unwrap(), "HIT");

    let p3 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile?refresh=true")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(p3.status(), StatusCode::OK);
    assert_eq!(p3.headers().get("x-cache").unwrap(), "HIT");
    assert!(p3
        .headers()
        .get("x-cache-refresh-cooldown-remaining")
        .is_some());

    // Characters list MISS -> HIT
    let c1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(c1.status(), StatusCode::OK);
    assert_eq!(c1.headers().get("x-cache").unwrap(), "MISS");
    let c1_json = read_body_json(c1.into_body()).await;
    assert_eq!(c1_json["characters"][0]["realm"], "poe2");
    assert_eq!(c1_json["characters"][0]["level"], 92);

    let c2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(c2.headers().get("x-cache").unwrap(), "HIT");

    // Character detail with encoded name
    let d1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters/Storm%20Weaver")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(d1.status(), StatusCode::OK);
    let d1_json = read_body_json(d1.into_body()).await;
    assert_eq!(d1_json["realm"], "poe2");
    assert_eq!(d1_json["character"]["squire"]["enabled"], true);

    // Character detail null -> 404
    let d_missing = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters/MissingChar")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(d_missing.status(), StatusCode::NOT_FOUND);

    // Account leagues MISS -> HIT
    let l1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/leagues")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(l1.status(), StatusCode::OK);
    let l1_json = read_body_json(l1.into_body()).await;
    assert_eq!(l1_json["realm"], "poe2");
    assert_eq!(l1_json["leagues"][0]["id"], "Standard");
}

#[tokio::test]
async fn singleflight_coalesces_concurrent_requests_into_one_ggg_call() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    let token = "singleflight_token";
    let sid = authenticate_via_oauth(&app, &mock, token, "singleflight_refresh", 2_419_200).await;

    Mock::given(method("GET"))
        .and(path("/character/poe2"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(120))
                .set_body_json(json!({
                    "characters": [{"name": "MonkOne", "realm": "poe2", "class": "Invoker", "level": 88}]
                })),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let mut handles = Vec::new();
    for _ in 0..12 {
        let app_clone = app.clone();
        let sid_clone = sid.clone();
        handles.push(tokio::spawn(async move {
            app_clone
                .oneshot(
                    Request::builder()
                        .uri("/api/v1/poe2/characters")
                        .header(header::AUTHORIZATION, format!("Bearer {sid_clone}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap()
        }));
    }

    for handle in handles {
        let resp = handle.await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = read_body_json(resp.into_body()).await;
        assert_eq!(body["characters"][0]["name"], "MonkOne");
    }
}

#[tokio::test]
async fn serves_stale_cache_and_blocks_upstream_calls_when_ggg_rate_limits() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let short_ttl = CacheTtlConfig {
        profile_secs: 1,
        leagues_secs: 1,
        characters_secs: 1,
        character_detail_secs: 1,
        stale_window_secs: 3600,
        min_refresh_cooldown_secs: 0,
        jitter_pct: 0,
    };
    let cfg = test_config(&mock.uri(), Some(default_oauth()), short_ttl);
    let app = build_router(AppState::build(cfg, store).unwrap());

    let token = "rate_limit_token";
    let sid = authenticate_via_oauth(&app, &mock, token, "rate_limit_refresh", 2_419_200).await;

    // Initial call succeeds and populates cache
    Mock::given(method("GET"))
        .and(path("/character/poe2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "characters": [{"name": "RangerCached", "realm": "poe2", "class": "Deadeye", "level": 95}]
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&mock)
        .await;

    // Second call (after 1s fresh TTL expires) receives GGG 429 with rate-limit headers
    Mock::given(method("GET"))
        .and(path("/character/poe2"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("X-Rate-Limit-Policy", "character-request-limit")
                .insert_header("X-Rate-Limit-Rules", "Account")
                .insert_header("X-Rate-Limit-Account", "30:60:60,100:1800:600")
                .insert_header("X-Rate-Limit-Account-State", "1:60:0,103:1800:600")
                .insert_header("Retry-After", "600")
                .set_body_json(json!({
                    "error": {"code": 3, "message": "Rate limit exceeded"}
                })),
        )
        .up_to_n_times(1)
        .expect(1)
        .mount(&mock)
        .await;

    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::OK);
    assert_eq!(r1.headers().get("x-cache").unwrap(), "MISS");

    // Wait for 1s fresh TTL to expire
    tokio::time::sleep(Duration::from_millis(1150)).await;

    // Upstream returns 429 -> backend falls back to STALE cached snapshot and records 600s cooldown
    let r2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::OK);
    assert_eq!(r2.headers().get("x-cache").unwrap(), "STALE");
    assert!(r2.headers().get(header::WARNING).is_some());
    let r2_json = read_body_json(r2.into_body()).await;
    assert_eq!(r2_json["characters"][0]["name"], "RangerCached");

    // Third request MUST be answered from STALE cache without touching GGG (mock expects only 2 calls total)
    let r3 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r3.status(), StatusCode::OK);
    assert_eq!(r3.headers().get("x-cache").unwrap(), "STALE");

    // A cold character detail under the same active policy cooldown must return 429 locally
    // with Retry-After without sending any request to GGG.
    let cold_rl = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters/ColdCharacter")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cold_rl.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(cold_rl.headers().get(header::RETRY_AFTER).is_some());

    // Unauthenticated call must fail with 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn automatically_refreshes_expired_oauth_token_and_retries_upstream() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    // Issue a token that looks valid locally (3600s) but is rejected with 401 by GGG
    let sid =
        authenticate_via_oauth(&app, &mock, "stale_access_tok", "valid_refresh_tok", 3600).await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", "Bearer stale_access_tok"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_token",
            "error_description": "The access token expired"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=valid_refresh_tok"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "fresh_rotated_access_tok",
            "expires_in": 2419200,
            "token_type": "bearer",
            "scope": "account:profile account:characters account:leagues oauth:revoke",
            "refresh_token": "fresh_rotated_refresh_tok"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header(
            "authorization",
            "Bearer fresh_rotated_access_tok",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "uuid": "c5b9c286-8d05-47af-be41-67ab10a8c53e",
            "name": "ExileTester#4242"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_body_json(resp.into_body()).await;
    assert_eq!(body["name"], "ExileTester#4242");
}

#[tokio::test]
async fn callback_blocks_login_csrf_when_browser_binding_cookie_missing_or_mismatched() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    let (attacker_state, _attacker_challenge, _attacker_tx) = start_oauth_login(&app).await;
    let (_victim_state, _victim_challenge, victim_tx) = start_oauth_login(&app).await;

    // Token endpoint MUST NEVER be called when browser binding fails
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&mock)
        .await;

    // 1. Victim visits attacker's callback link with NO browser binding cookie -> 400
    let missing_cookie_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/auth/callback?code=attacker_code&state={attacker_state}"
                ))
                .header(header::ACCEPT, "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing_cookie_resp.status(), StatusCode::BAD_REQUEST);
    assert!(find_set_cookie(missing_cookie_resp.headers(), "exilense_session").is_none());

    // 2. Victim visits attacker's callback link while holding their own (different) oauth_tx cookie -> 400
    let mismatched_cookie_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/auth/callback?code=attacker_code&state={attacker_state}"
                ))
                .header(header::ACCEPT, "application/json")
                .header(
                    header::COOKIE,
                    format!("exilense_session_oauth_tx={victim_tx}"),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mismatched_cookie_resp.status(), StatusCode::BAD_REQUEST);
    assert!(find_set_cookie(mismatched_cookie_resp.headers(), "exilense_session").is_none());
}

#[tokio::test]
async fn callback_rejects_session_when_account_identity_cannot_be_resolved() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    // Case 1: Token omits `sub` and fallback GET /profile fails (503) -> MUST reject callback
    let (state1, _c1, tx1) = start_oauth_login(&app).await;
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("code=code_without_sub"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "tok_no_sub_1",
            "expires_in": 3600,
            "token_type": "bearer",
            "scope": "account:profile account:characters"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", "Bearer tok_no_sub_1"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&mock)
        .await;

    let fail_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/auth/callback?code=code_without_sub&state={state1}"
                ))
                .header(header::ACCEPT, "application/json")
                .header(header::COOKIE, format!("exilense_session_oauth_tx={tx1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(fail_resp.status(), StatusCode::BAD_GATEWAY);
    assert!(find_set_cookie(fail_resp.headers(), "exilense_session").is_none());

    // Case 2: Token omits `sub` but fallback GET /profile succeeds with real UUID -> succeeds
    let (state2, _c2, tx2) = start_oauth_login(&app).await;
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("code=code_fallback_profile"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "tok_no_sub_2",
            "expires_in": 3600,
            "token_type": "bearer",
            "scope": "account:profile account:characters"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", "Bearer tok_no_sub_2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "uuid": "9f1a0000-1111-4222-8333-444455556666",
            "name": "FallbackExile#9999"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let ok_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/auth/callback?code=code_fallback_profile&state={state2}"
                ))
                .header(header::ACCEPT, "application/json")
                .header(header::COOKIE, format!("exilense_session_oauth_tx={tx2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    assert!(find_set_cookie(ok_resp.headers(), "exilense_session").is_some());
    let ok_json = read_body_json(ok_resp.into_body()).await;
    assert_eq!(
        ok_json["account_uuid"],
        "9f1a0000-1111-4222-8333-444455556666"
    );
    assert_eq!(ok_json["account_name"], "FallbackExile#9999");
}

#[tokio::test]
async fn rejected_refresh_grant_invalidates_session_while_transient_errors_preserve_it() {
    let mock = MockServer::start().await;
    let store = Arc::new(MemoryStore::new());
    let store_dyn: Arc<dyn KeyValueStore> = store.clone();
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store_dyn).unwrap());

    // Session A: GGG returns 401 on /profile, then 400 invalid_grant on refresh -> session MUST be deleted
    let sid_revoked =
        authenticate_via_oauth(&app, &mock, "expired_at_a", "revoked_rt_a", 3600).await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", "Bearer expired_at_a"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_token"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=revoked_rt_a"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": "invalid_grant",
            "error_description": "The refresh token is invalid or has been revoked"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let revoked_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile")
                .header(header::AUTHORIZATION, format!("Bearer {sid_revoked}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoked_resp.status(), StatusCode::UNAUTHORIZED);
    assert!(
        store
            .get(&format!("poe2:session:{sid_revoked}"))
            .await
            .unwrap()
            .is_none(),
        "invalid_grant must delete the dead session from store"
    );

    let session_check = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/session")
                .header(header::AUTHORIZATION, format!("Bearer {sid_revoked}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(session_check.status(), StatusCode::UNAUTHORIZED);

    // Session B: GGG returns 401 on /profile, then transient 503 on /oauth/token -> session MUST be preserved
    let sid_transient =
        authenticate_via_oauth(&app, &mock, "expired_at_b", "good_rt_b", 3600).await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", "Bearer expired_at_b"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_token"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=good_rt_b"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&mock)
        .await;

    let transient_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/profile")
                .header(header::AUTHORIZATION, format!("Bearer {sid_transient}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(transient_resp.status(), StatusCode::BAD_GATEWAY);
    assert!(
        store
            .get(&format!("poe2:session:{sid_transient}"))
            .await
            .unwrap()
            .is_some(),
        "transient upstream errors must not wipe an otherwise valid session"
    );
}

#[tokio::test]
async fn concurrent_shorter_proactive_cooldown_never_shortens_longer_rate_limit_lockout() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    let token = "concurrent_rl_token";
    let sid = authenticate_via_oauth(&app, &mock, token, "concurrent_rl_rt", 2_419_200).await;

    // Request 1 returns immediately with 429 and 600s Account lockout
    Mock::given(method("GET"))
        .and(path("/character/poe2/CharLockout"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("X-Rate-Limit-Policy", "character-request-limit")
                .insert_header("X-Rate-Limit-Rules", "Account")
                .insert_header("X-Rate-Limit-Account", "30:60:60,100:1800:600")
                .insert_header("X-Rate-Limit-Account-State", "1:60:0,103:1800:600")
                .insert_header("Retry-After", "600")
                .set_body_json(json!({"error": {"code": 3, "message": "Rate limit exceeded"}})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    // Request 2 (different character, already in flight) returns 80ms later with 200 OK
    // and proactive 2s cushion (29/30 hits in 60s window)
    Mock::given(method("GET"))
        .and(path("/character/poe2/CharProactive"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(80))
                .insert_header("X-Rate-Limit-Policy", "character-request-limit")
                .insert_header("X-Rate-Limit-Rules", "Account")
                .insert_header("X-Rate-Limit-Account", "30:60:60")
                .insert_header("X-Rate-Limit-Account-State", "29:60:0")
                .set_body_json(json!({
                    "character": {"name": "CharProactive", "realm": "poe2", "class": "Ranger", "level": 90}
                })),
        )
        .expect(1)
        .mount(&mock)
        .await;

    // Fire both requests concurrently
    let app1 = app.clone();
    let sid1 = sid.clone();
    let h1 = tokio::spawn(async move {
        app1.oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters/CharLockout")
                .header(header::AUTHORIZATION, format!("Bearer {sid1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
    });

    let app2 = app.clone();
    let sid2 = sid.clone();
    let h2 = tokio::spawn(async move {
        app2.oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters/CharProactive")
                .header(header::AUTHORIZATION, format!("Bearer {sid2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
    });

    let r1 = h1.await.unwrap();
    let r2 = h2.await.unwrap();
    assert_eq!(r1.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r2.status(), StatusCode::OK);

    // Subsequent third character request MUST be blocked locally with Retry-After still near 600s
    // (proving the late 2s proactive cushion did NOT shorten the 600s lockout)
    let r3 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters/CharThird")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r3.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry_after: u64 = r3
        .headers()
        .get(header::RETRY_AFTER)
        .expect("Retry-After header required")
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        retry_after > 500,
        "expected 600s lockout to be preserved, got Retry-After={retry_after}s"
    );
}

#[tokio::test]
async fn logout_during_inflight_refresh_never_recreates_session() {
    let mock = MockServer::start().await;
    let store = Arc::new(MemoryStore::new());
    let store_dyn: Arc<dyn KeyValueStore> = store.clone();
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store_dyn).unwrap());

    // Issue a token that will trigger automatic refresh when /profile returns 401
    let sid = authenticate_via_oauth(&app, &mock, "expiring_at", "inflight_rt", 3600).await;

    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(wm_header("authorization", "Bearer expiring_at"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_token"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    // Delay refresh response so logout executes while refresh is in flight
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=inflight_rt"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(150))
                .set_body_json(json!({
                    "access_token": "recreated_attempt_at",
                    "expires_in": 2419200,
                    "token_type": "bearer",
                    "refresh_token": "recreated_attempt_rt"
                })),
        )
        .expect(1)
        .mount(&mock)
        .await;

    // Allow best-effort revoke calls during logout
    Mock::given(method("POST"))
        .and(path("/oauth/token/revoke"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&mock)
        .await;

    let app_refresh = app.clone();
    let sid_refresh = sid.clone();
    let refresh_handle = tokio::spawn(async move {
        app_refresh
            .oneshot(
                Request::builder()
                    .uri("/api/v1/poe2/profile")
                    .header(header::AUTHORIZATION, format!("Bearer {sid_refresh}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    });

    // Wait briefly so refresh_access_token is in flight, then log out
    tokio::time::sleep(Duration::from_millis(40)).await;
    let logout_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/logout")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(logout_resp.status(), StatusCode::OK);

    let refresh_resp = refresh_handle.await.unwrap();
    assert_eq!(refresh_resp.status(), StatusCode::UNAUTHORIZED);
    assert!(
        store
            .get(&format!("poe2:session:{sid}"))
            .await
            .unwrap()
            .is_none(),
        "in-flight token refresh must never recreate a logged-out session"
    );
}

#[tokio::test]
async fn headerless_429_records_fallback_cooldown_and_blocks_immediate_retries() {
    let mock = MockServer::start().await;
    let store: Arc<dyn KeyValueStore> = Arc::new(MemoryStore::new());
    let cfg = test_config(&mock.uri(), Some(default_oauth()), deterministic_ttl());
    let app = build_router(AppState::build(cfg, store).unwrap());

    let sid = authenticate_via_oauth(&app, &mock, "hdrless_429_at", "hdrless_429_rt", 3600).await;

    // Upstream returns 429 with NO X-Rate-Limit-* headers and NO Retry-After header
    Mock::given(method("GET"))
        .and(path("/character/poe2"))
        .respond_with(ResponseTemplate::new(429))
        .expect(1)
        .mount(&mock)
        .await;

    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        r1.headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()),
        Some("60")
    );

    // Second request must be blocked locally by the persisted 60s fallback cooldown (expect(1) above)
    let r2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/poe2/characters")
                .header(header::AUTHORIZATION, format!("Bearer {sid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(r2.headers().get(header::RETRY_AFTER).is_some());
}

#[tokio::test]
async fn live_valkey_store_integration_when_env_configured() {
    let Ok(valkey_url) = std::env::var("TEST_VALKEY_URL") else {
        return;
    };
    let store = ValkeyStore::connect(&valkey_url)
        .await
        .expect("connect to live Valkey");
    store.ping().await.expect("PING Valkey");

    let prefix = format!(
        "exilense:test:{}:",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let k1 = format!("{prefix}state");
    let k2 = format!("{prefix}cache:a");
    let k3 = format!("{prefix}cache:b");
    let k_rl = format!("{prefix}rl");
    let k_xx = format!("{prefix}session");

    store.set_ex(&k1, "nonce_val", 60).await.unwrap();
    assert!(store.ttl_secs(&k1).await.unwrap().unwrap_or(0) > 0);
    assert_eq!(
        store.get_del(&k1).await.unwrap().as_deref(),
        Some("nonce_val")
    );
    assert_eq!(store.get(&k1).await.unwrap(), None);

    // Verify atomic set_ex_if_exists (SET ... XX) on live Valkey
    assert!(!store.set_ex_if_exists(&k_xx, "v1", 60).await.unwrap());
    store.set_ex(&k_xx, "v1", 60).await.unwrap();
    assert!(store.set_ex_if_exists(&k_xx, "v2", 60).await.unwrap());
    assert_eq!(store.get(&k_xx).await.unwrap().as_deref(), Some("v2"));
    store.del(&k_xx).await.unwrap();
    assert!(!store.set_ex_if_exists(&k_xx, "v3", 60).await.unwrap());
    assert_eq!(store.get(&k_xx).await.unwrap(), None);

    // Verify atomic set_ex_max_ttl on live Valkey: never shortens, only extends
    store.set_ex_max_ttl(&k_rl, "1", 600).await.unwrap();
    store.set_ex_max_ttl(&k_rl, "1", 2).await.unwrap();
    assert!(
        store.ttl_secs(&k_rl).await.unwrap().unwrap_or(0) > 500,
        "shorter TTL must not overwrite longer cooldown in Valkey"
    );
    store.set_ex_max_ttl(&k_rl, "1", 900).await.unwrap();
    assert!(
        store.ttl_secs(&k_rl).await.unwrap().unwrap_or(0) > 700,
        "longer TTL must extend existing cooldown in Valkey"
    );
    store.del(&k_rl).await.unwrap();

    store.set_ex(&k2, "v2", 60).await.unwrap();
    store.set_ex(&k3, "v3", 60).await.unwrap();
    let removed = store.del_prefix(&format!("{prefix}cache:")).await.unwrap();
    assert_eq!(removed, 2);
    assert_eq!(store.get(&k2).await.unwrap(), None);
}
