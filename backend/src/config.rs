use std::env;
use std::net::IpAddr;
use std::time::Duration;
use thiserror::Error;
use url::Url;

pub const DEFAULT_POE_AUTH_BASE_URL: &str = "https://www.pathofexile.com";
pub const DEFAULT_POE_API_BASE_URL: &str = "https://api.pathofexile.com";
pub const DEFAULT_POE_SCOPES: &str = "account:profile account:characters";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Production,
    Test,
}

impl AppEnv {
    pub fn is_production(self) -> bool {
        matches!(self, Self::Production)
    }
}

#[derive(Debug, Clone)]
pub struct OAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    pub contact_email: String,
    pub use_pkce: bool,
    pub supports_revoke: bool,
}

impl OAuthConfig {
    /// Strict GGG Developer Docs User-Agent format:
    /// `OAuth {client_id}/{version} (contact: {contact_email})`
    pub fn user_agent(&self, app_version: &str) -> String {
        format!(
            "OAuth {}/{} (contact: {})",
            self.client_id, app_version, self.contact_email
        )
    }

    pub fn scope_string(&self) -> String {
        self.scopes.join(" ")
    }
}

#[derive(Debug, Clone)]
pub struct CacheTtlConfig {
    pub profile_secs: u64,
    pub leagues_secs: u64,
    pub characters_secs: u64,
    pub character_detail_secs: u64,
    pub stale_window_secs: u64,
    pub min_refresh_cooldown_secs: u64,
    pub jitter_pct: u8,
}

impl Default for CacheTtlConfig {
    fn default() -> Self {
        Self {
            // 30 minutes fresh for low-churn account metadata
            profile_secs: 1800,
            leagues_secs: 1800,
            // 15 minutes fresh for PoE 2 character snapshots
            characters_secs: 900,
            character_detail_secs: 900,
            // Serve stale fallback for up to 4 hours if GGG is rate-limited or degraded
            stale_window_secs: 14_400,
            // Guard against client force-refresh spam (at most once per 2 minutes per resource)
            min_refresh_cooldown_secs: 120,
            // ±10% jitter to avoid synchronized expiry storms
            jitter_pct: 10,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_env: AppEnv,
    pub app_name: String,
    pub app_version: String,
    pub bind_addr: String,
    pub public_base_url: Option<String>,
    pub frontend_redirect_url: Option<String>,
    pub repository_url: String,
    pub poe_auth_base_url: String,
    pub poe_api_base_url: String,
    pub oauth: Option<OAuthConfig>,
    pub valkey_url: String,
    pub session_encryption_secret: String,
    pub session_cookie_name: String,
    pub session_cookie_secure: bool,
    pub oauth_state_ttl_secs: u64,
    pub session_ttl_secs: u64,
    pub upstream_timeout: Duration,
    pub cache_ttl: CacheTtlConfig,
    pub cors_allowed_origins: Vec<String>,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid configuration for {key}: {message}")]
    Invalid { key: &'static str, message: String },
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let app_env = match env_opt("APP_ENV")
            .unwrap_or_else(|| "production".to_string())
            .to_lowercase()
            .as_str()
        {
            "development" | "dev" => AppEnv::Development,
            "test" => AppEnv::Test,
            "production" | "prod" => AppEnv::Production,
            other => {
                return Err(ConfigError::Invalid {
                    key: "APP_ENV",
                    message: format!("expected production, development, or test; got '{other}'"),
                });
            }
        };

        let app_name = env_opt("APP_NAME").unwrap_or_else(|| "ExiLense".to_string());
        let app_version =
            env_opt("APP_VERSION").unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
        let bind_addr = env_opt("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".to_string());
        let public_base_url = env_opt("PUBLIC_BASE_URL");
        let frontend_redirect_url = env_opt("FRONTEND_REDIRECT_URL");
        let repository_url = env_opt("REPOSITORY_URL")
            .unwrap_or_else(|| "https://github.com/deneuv34/exilense".to_string());

        let poe_auth_base_url = normalize_base_url(
            "POE_AUTH_BASE_URL",
            &env_opt("POE_AUTH_BASE_URL").unwrap_or_else(|| DEFAULT_POE_AUTH_BASE_URL.to_string()),
        )?;
        let poe_api_base_url = normalize_base_url(
            "POE_API_BASE_URL",
            &env_opt("POE_API_BASE_URL").unwrap_or_else(|| DEFAULT_POE_API_BASE_URL.to_string()),
        )?;

        let valkey_url = env_opt("VALKEY_URL")
            .or_else(|| env_opt("REDIS_URL"))
            .unwrap_or_else(|| "redis://127.0.0.1:6379/0".to_string());

        let session_encryption_secret = match env_opt("SESSION_ENCRYPTION_KEY") {
            Some(secret) => {
                if secret.len() < 32 {
                    return Err(ConfigError::Invalid {
                        key: "SESSION_ENCRYPTION_KEY",
                        message: "must be at least 32 characters (64-char hex recommended)"
                            .to_string(),
                    });
                }
                secret
            }
            None if app_env.is_production() => {
                return Err(ConfigError::Invalid {
                    key: "SESSION_ENCRYPTION_KEY",
                    message: "is required in production (generate with: openssl rand -hex 32)"
                        .to_string(),
                });
            }
            None => "dev-only-insecure-session-key-change-before-production!!".to_string(),
        };

        let session_cookie_name =
            env_opt("SESSION_COOKIE_NAME").unwrap_or_else(|| "exilense_session".to_string());
        let session_cookie_secure = env_bool("SESSION_COOKIE_SECURE", app_env.is_production())?;

        let oauth_state_ttl_secs = env_u64("OAUTH_STATE_TTL_SECS", 600)?;
        // Default 90 days to align with GGG Confidential Client refresh token lifetime
        let session_ttl_secs = env_u64("SESSION_TTL_SECS", 90 * 24 * 60 * 60)?;
        let upstream_timeout = Duration::from_secs(env_u64("UPSTREAM_TIMEOUT_SECS", 15)?);

        let default_ttl = CacheTtlConfig::default();
        let cache_ttl = CacheTtlConfig {
            profile_secs: env_u64("CACHE_TTL_PROFILE_SECS", default_ttl.profile_secs)?,
            leagues_secs: env_u64("CACHE_TTL_LEAGUES_SECS", default_ttl.leagues_secs)?,
            characters_secs: env_u64("CACHE_TTL_CHARACTERS_SECS", default_ttl.characters_secs)?,
            character_detail_secs: env_u64(
                "CACHE_TTL_CHARACTER_DETAIL_SECS",
                default_ttl.character_detail_secs,
            )?,
            stale_window_secs: env_u64("CACHE_STALE_WINDOW_SECS", default_ttl.stale_window_secs)?,
            min_refresh_cooldown_secs: env_u64(
                "CACHE_MIN_REFRESH_COOLDOWN_SECS",
                default_ttl.min_refresh_cooldown_secs,
            )?,
            jitter_pct: env_u8("CACHE_JITTER_PCT", default_ttl.jitter_pct)?,
        };

        if cache_ttl.jitter_pct > 50 {
            return Err(ConfigError::Invalid {
                key: "CACHE_JITTER_PCT",
                message: "must be between 0 and 50".to_string(),
            });
        }

        let cors_allowed_origins = env_opt("CORS_ALLOWED_ORIGINS")
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let oauth = load_oauth_config(app_env, public_base_url.as_deref())?;

        Ok(Self {
            app_env,
            app_name,
            app_version,
            bind_addr,
            public_base_url,
            frontend_redirect_url,
            repository_url,
            poe_auth_base_url,
            poe_api_base_url,
            oauth,
            valkey_url,
            session_encryption_secret,
            session_cookie_name,
            session_cookie_secure,
            oauth_state_ttl_secs,
            session_ttl_secs,
            upstream_timeout,
            cache_ttl,
            cors_allowed_origins,
        })
    }

    pub fn oauth_configured(&self) -> bool {
        self.oauth.is_some()
    }

    /// Computes the effective callback URL shown on status pages and registered with GGG.
    pub fn advertised_callback_url(&self) -> String {
        if let Some(oauth) = &self.oauth {
            return oauth.redirect_uri.clone();
        }
        if let Some(base) = &self.public_base_url {
            return format!("{}/api/v1/auth/callback", base.trim_end_matches('/'));
        }
        "https://<your-domain>/api/v1/auth/callback".to_string()
    }
}

fn load_oauth_config(
    app_env: AppEnv,
    public_base_url: Option<&str>,
) -> Result<Option<OAuthConfig>, ConfigError> {
    let client_id = env_opt("POE_CLIENT_ID");
    let client_secret = env_opt("POE_CLIENT_SECRET");

    match (client_id, client_secret) {
        (None, None) => {
            // Standby / pre-GGG-approval mode: boot cleanly so Coolify domain,
            // landing page, /privacy, and /healthz are live before emailing GGG.
            Ok(None)
        }
        (Some(_), None) => Err(ConfigError::Invalid {
            key: "POE_CLIENT_SECRET",
            message: "must be set when POE_CLIENT_ID is provided (Confidential Client)".to_string(),
        }),
        (None, Some(_)) => Err(ConfigError::Invalid {
            key: "POE_CLIENT_ID",
            message: "must be set when POE_CLIENT_SECRET is provided".to_string(),
        }),
        (Some(client_id), Some(client_secret)) => {
            let redirect_uri = env_opt("POE_REDIRECT_URI")
                .or_else(|| {
                    public_base_url
                        .map(|base| format!("{}/api/v1/auth/callback", base.trim_end_matches('/')))
                })
                .ok_or_else(|| ConfigError::Invalid {
                    key: "POE_REDIRECT_URI",
                    message: "must be set (or set PUBLIC_BASE_URL) when OAuth is enabled"
                        .to_string(),
                })?;

            validate_confidential_redirect_uri(&redirect_uri, app_env)?;

            let contact_email =
                env_opt("POE_CONTACT_EMAIL").ok_or_else(|| ConfigError::Invalid {
                    key: "POE_CONTACT_EMAIL",
                    message: "is required by GGG User-Agent policy when OAuth is enabled"
                        .to_string(),
                })?;
            if !contact_email.contains('@') || contact_email.contains(char::is_whitespace) {
                return Err(ConfigError::Invalid {
                    key: "POE_CONTACT_EMAIL",
                    message: "must be a valid email address".to_string(),
                });
            }

            let scopes_raw =
                env_opt("POE_SCOPES").unwrap_or_else(|| DEFAULT_POE_SCOPES.to_string());
            let scopes: Vec<String> = scopes_raw
                .split_whitespace()
                .map(ToOwned::to_owned)
                .collect();
            if scopes.is_empty() {
                return Err(ConfigError::Invalid {
                    key: "POE_SCOPES",
                    message: "must contain at least one scope (e.g. account:profile)".to_string(),
                });
            }

            let supports_revoke = scopes.iter().any(|s| s == "oauth:revoke");
            let use_pkce = env_bool("POE_USE_PKCE", true)?;

            Ok(Some(OAuthConfig {
                client_id,
                client_secret,
                redirect_uri,
                scopes,
                contact_email,
                use_pkce,
                supports_revoke,
            }))
        }
    }
}

/// Validates GGG OAuth 2.1 Confidential Client Redirect URI rules:
/// In production, GGG strictly requires HTTPS with a registered domain
/// (IP addresses and `localhost` are rejected by GGG even during development).
pub fn validate_confidential_redirect_uri(uri: &str, app_env: AppEnv) -> Result<(), ConfigError> {
    let parsed = Url::parse(uri).map_err(|err| ConfigError::Invalid {
        key: "POE_REDIRECT_URI",
        message: format!("invalid URL: {err}"),
    })?;

    if app_env.is_production() {
        if parsed.scheme() != "https" {
            return Err(ConfigError::Invalid {
                key: "POE_REDIRECT_URI",
                message: "GGG requires an https:// redirect URI for Confidential Clients"
                    .to_string(),
            });
        }
        let host = parsed.host_str().ok_or_else(|| ConfigError::Invalid {
            key: "POE_REDIRECT_URI",
            message: "must include a registered domain host".to_string(),
        })?;
        let host_lower = host.to_ascii_lowercase();
        if host_lower == "localhost"
            || host_lower.ends_with(".localhost")
            || host_lower.parse::<IpAddr>().is_ok()
            || !host_lower.contains('.')
        {
            return Err(ConfigError::Invalid {
                key: "POE_REDIRECT_URI",
                message:
                    "GGG does not accept localhost or raw IP addresses for Confidential Clients"
                        .to_string(),
            });
        }
    } else if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(ConfigError::Invalid {
            key: "POE_REDIRECT_URI",
            message: "must use http or https scheme".to_string(),
        });
    }

    if parsed.fragment().is_some() {
        return Err(ConfigError::Invalid {
            key: "POE_REDIRECT_URI",
            message: "OAuth 2.1 redirect URIs must not contain a fragment (#...)".to_string(),
        });
    }

    Ok(())
}

fn normalize_base_url(key: &'static str, raw: &str) -> Result<String, ConfigError> {
    let parsed = Url::parse(raw).map_err(|err| ConfigError::Invalid {
        key,
        message: format!("invalid URL '{raw}': {err}"),
    })?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(ConfigError::Invalid {
            key,
            message: "must use http or https scheme".to_string(),
        });
    }
    Ok(raw.trim_end_matches('/').to_string())
}

fn env_opt(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_u64(key: &'static str, default: u64) -> Result<u64, ConfigError> {
    match env_opt(key) {
        None => Ok(default),
        Some(v) => v.parse::<u64>().map_err(|err| ConfigError::Invalid {
            key,
            message: format!("expected unsigned integer, got '{v}': {err}"),
        }),
    }
}

fn env_u8(key: &'static str, default: u8) -> Result<u8, ConfigError> {
    match env_opt(key) {
        None => Ok(default),
        Some(v) => v.parse::<u8>().map_err(|err| ConfigError::Invalid {
            key,
            message: format!("expected integer 0..=255, got '{v}': {err}"),
        }),
    }
}

fn env_bool(key: &'static str, default: bool) -> Result<bool, ConfigError> {
    match env_opt(key) {
        None => Ok(default),
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(true),
            "false" | "0" | "no" => Ok(false),
            _ => Err(ConfigError::Invalid {
                key,
                message: format!("expected true/false, got '{v}'"),
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_localhost_and_ip_redirect_uri_in_production() {
        assert!(validate_confidential_redirect_uri(
            "http://localhost:8080/api/v1/auth/callback",
            AppEnv::Production
        )
        .is_err());
        assert!(validate_confidential_redirect_uri(
            "https://localhost/api/v1/auth/callback",
            AppEnv::Production
        )
        .is_err());
        assert!(validate_confidential_redirect_uri(
            "https://127.0.0.1/api/v1/auth/callback",
            AppEnv::Production
        )
        .is_err());
        assert!(validate_confidential_redirect_uri(
            "http://api.exilense.example.com/api/v1/auth/callback",
            AppEnv::Production
        )
        .is_err());
        assert!(validate_confidential_redirect_uri(
            "https://api.exilense.example.com/api/v1/auth/callback#frag",
            AppEnv::Production
        )
        .is_err());
        assert!(validate_confidential_redirect_uri(
            "https://api.exilense.example.com/api/v1/auth/callback",
            AppEnv::Production
        )
        .is_ok());
    }

    #[test]
    fn formats_ggg_compliant_user_agent() {
        let cfg = OAuthConfig {
            client_id: "exilense".to_string(),
            client_secret: "secret".to_string(),
            redirect_uri: "https://api.exilense.dev/api/v1/auth/callback".to_string(),
            scopes: vec![
                "account:profile".to_string(),
                "account:characters".to_string(),
            ],
            contact_email: "dev@exilense.dev".to_string(),
            use_pkce: true,
            supports_revoke: false,
        };
        assert_eq!(
            cfg.user_agent("0.1.0"),
            "OAuth exilense/0.1.0 (contact: dev@exilense.dev)"
        );
    }
}
