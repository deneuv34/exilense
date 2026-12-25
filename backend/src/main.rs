use exilense_backend::config::AppConfig;
use exilense_backend::store::{KeyValueStore, ValkeyStore};
use exilense_backend::{build_router, AppState};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    init_tracing();

    let config = match AppConfig::from_env() {
        Ok(cfg) => cfg,
        Err(err) => {
            error!("configuration error: {err}");
            std::process::exit(1);
        }
    };

    let bind_addr: SocketAddr = match config.bind_addr.parse() {
        Ok(addr) => addr,
        Err(err) => {
            error!("invalid BIND_ADDR '{}': {err}", config.bind_addr);
            std::process::exit(1);
        }
    };

    let store: Arc<dyn KeyValueStore> = match ValkeyStore::connect(&config.valkey_url).await {
        Ok(valkey) => {
            info!("connected to Valkey backing store");
            Arc::new(valkey)
        }
        Err(err) => {
            error!("failed to connect to Valkey store: {err}");
            std::process::exit(1);
        }
    };

    if !config.oauth_configured() {
        warn!(
            callback_url = %config.advertised_callback_url(),
            "starting in standby mode: POE_CLIENT_ID / POE_CLIENT_SECRET are not set yet"
        );
    } else {
        info!(
            callback_url = %config.advertised_callback_url(),
            profile_ttl_secs = config.cache_ttl.profile_secs,
            characters_ttl_secs = config.cache_ttl.characters_secs,
            stale_window_secs = config.cache_ttl.stale_window_secs,
            "GGG Path of Exile 2 OAuth 2.1 backend initialized"
        );
    }

    let state = match AppState::build(config, store) {
        Ok(s) => s,
        Err(err) => {
            error!("failed to initialize application state: {err}");
            std::process::exit(1);
        }
    };

    let app = build_router(state);
    let listener = match TcpListener::bind(bind_addr).await {
        Ok(l) => l,
        Err(err) => {
            error!("failed to bind {bind_addr}: {err}");
            std::process::exit(1);
        }
    };

    info!(%bind_addr, "exilense-backend listening");

    if let Err(err) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        error!("server error: {err}");
        std::process::exit(1);
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("exilense_backend=info,tower_http=info"));

    let json_logs = std::env::var("LOG_FORMAT")
        .map(|v| v.eq_ignore_ascii_case("json"))
        .unwrap_or(true);

    if json_logs {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .json()
            .flatten_event(true)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sigterm.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => info!("received Ctrl+C, shutting down gracefully"),
        _ = terminate => info!("received SIGTERM, shutting down gracefully"),
    }
}
