pub mod auth;
pub mod poe2;
pub mod public;

use crate::AppState;
use axum::routing::{get, post};
use axum::Router;

pub fn api_router() -> Router<AppState> {
    Router::new()
        // Public landing, privacy policy, and container probes
        .route("/", get(public::landing_page))
        .route("/privacy", get(public::privacy_page))
        .route("/healthz", get(public::healthz))
        .route("/readyz", get(public::readyz))
        // GGG OAuth 2.1 flow & callback endpoints
        .route("/api/v1/auth/login", get(auth::login))
        .route("/api/v1/auth/callback", get(auth::callback))
        .route("/api/v1/auth/session", get(auth::session_info))
        .route("/api/v1/auth/logout", post(auth::logout))
        // Cached Path of Exile 2 (realm=poe2) endpoints
        .route("/api/v1/poe2/profile", get(poe2::get_profile))
        .route("/api/v1/poe2/characters", get(poe2::list_characters))
        .route("/api/v1/poe2/characters/{name}", get(poe2::get_character))
        .route("/api/v1/poe2/leagues", get(poe2::list_leagues))
}
