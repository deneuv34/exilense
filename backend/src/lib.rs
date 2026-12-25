pub mod cache;
pub mod config;
pub mod crypto;
pub mod error;
pub mod poe_client;
pub mod rate_limit;
pub mod routes;
pub mod session;
pub mod store;

use crate::cache::CacheEngine;
use crate::config::AppConfig;
use crate::crypto::TokenCipher;
use crate::error::AppError;
use crate::poe_client::PoeClient;
use crate::session::SessionManager;
use crate::store::KeyValueStore;
use axum::http::{header, HeaderValue, Method};
use axum::Router;
use std::sync::Arc;
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub store: Arc<dyn KeyValueStore>,
    pub poe: PoeClient,
    pub cache: CacheEngine,
    pub sessions: SessionManager,
}

impl AppState {
    pub fn build(config: AppConfig, store: Arc<dyn KeyValueStore>) -> Result<Self, AppError> {
        let poe = PoeClient::new(
            config.poe_auth_base_url.clone(),
            config.poe_api_base_url.clone(),
            config.app_version.clone(),
            config.upstream_timeout,
        )?;

        let cipher = TokenCipher::from_secret(&config.session_encryption_secret);
        let cache = CacheEngine::new(Arc::clone(&store), config.cache_ttl.clone());
        let sessions = SessionManager::new(
            Arc::clone(&store),
            cipher,
            config.oauth_state_ttl_secs,
            config.session_ttl_secs,
        );

        Ok(Self {
            config: Arc::new(config),
            store,
            poe,
            cache,
            sessions,
        })
    }
}

pub fn build_router(state: AppState) -> Router {
    let mut router = routes::api_router()
        .with_state(state.clone())
        .layer(CompressionLayer::new())
        .layer(RequestBodyLimitLayer::new(256 * 1024))
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::GATEWAY_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(TraceLayer::new_for_http());

    if !state.config.cors_allowed_origins.is_empty() {
        let origins: Vec<HeaderValue> = state
            .config
            .cors_allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        if !origins.is_empty() {
            let cors = CorsLayer::new()
                .allow_origin(AllowOrigin::list(origins))
                .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
                .allow_credentials(true);
            router = router.layer(cors);
        }
    }

    router
}
