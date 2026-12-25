use crate::config::OAuthConfig;
use crate::error::AppError;
use crate::rate_limit::GggRateLimitSnapshot;
use axum::http::StatusCode;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use url::Url;

/// Result of calling GGG API that always preserves parsed rate-limit headers
/// even when the upstream returned an error (such as HTTP 429).
pub struct UpstreamCall<T> {
    pub result: Result<T, AppError>,
    pub rate_limit: Option<GggRateLimitSnapshot>,
}

/// Official GGG `/oauth/token` success payload (OAuth 2.1).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthTokenResponse {
    pub access_token: String,
    pub expires_in: u64,
    pub token_type: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub sub: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

/// Official GGG `GET /profile` response (`account:profile`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeProfile {
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub twitch: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Official GGG `GET /character/poe2` list item (`account:characters`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeCharacterSummary {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub realm: Option<String>,
    pub class: String,
    #[serde(default)]
    pub league: Option<String>,
    pub level: u32,
    #[serde(default)]
    pub experience: Option<u64>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Official GGG `GET /character/poe2` wrapper response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeCharacterListResponse {
    pub characters: Vec<PoeCharacterSummary>,
}

/// Official GGG `GET /character/poe2/{name}` wrapper response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeCharacterDetailResponse {
    pub character: Option<serde_json::Value>,
}

/// Official GGG `GET /account/leagues/poe2` item (`account:leagues`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoeLeague {
    pub id: String,
    #[serde(default)]
    pub realm: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "registerAt", default)]
    pub register_at: Option<String>,
    #[serde(rename = "startAt", default)]
    pub start_at: Option<String>,
    #[serde(rename = "endAt", default)]
    pub end_at: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum PoeLeaguesWire {
    Wrapped { leagues: Vec<PoeLeague> },
    Bare(Vec<PoeLeague>),
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum GggErrorWire {
    OAuth {
        error: String,
        #[serde(default)]
        error_description: Option<String>,
    },
    ApiObject {
        error: GggNestedError,
    },
}

#[derive(Debug, Deserialize)]
struct GggNestedError {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Clone)]
pub struct PoeClient {
    http: reqwest::Client,
    auth_base_url: String,
    api_base_url: String,
    app_version: String,
}

impl PoeClient {
    pub fn new(
        auth_base_url: String,
        api_base_url: String,
        app_version: String,
        timeout: Duration,
    ) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(5))
            .pool_idle_timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| AppError::Internal(format!("failed to build HTTP client: {err}")))?;

        Ok(Self {
            http,
            auth_base_url: auth_base_url.trim_end_matches('/').to_string(),
            api_base_url: api_base_url.trim_end_matches('/').to_string(),
            app_version,
        })
    }

    /// Builds `{auth_base_url}/oauth/authorize` per GGG OAuth 2.1 specification.
    pub fn build_authorize_url(
        &self,
        oauth: &OAuthConfig,
        state: &str,
        code_challenge: Option<&str>,
    ) -> Result<String, AppError> {
        let mut url = Url::parse(&format!("{}/oauth/authorize", self.auth_base_url))
            .map_err(|err| AppError::Internal(format!("invalid authorize URL: {err}")))?;

        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("client_id", &oauth.client_id);
            pairs.append_pair("response_type", "code");
            pairs.append_pair("scope", &oauth.scope_string());
            pairs.append_pair("state", state);
            pairs.append_pair("redirect_uri", &oauth.redirect_uri);
            if let Some(challenge) = code_challenge {
                pairs.append_pair("code_challenge", challenge);
                pairs.append_pair("code_challenge_method", "S256");
            }
        }

        Ok(url.into())
    }

    /// Exchanges an authorization code at `POST /oauth/token` (`application/x-www-form-urlencoded`).
    pub async fn exchange_authorization_code(
        &self,
        oauth: &OAuthConfig,
        code: &str,
        code_verifier: Option<&str>,
    ) -> Result<OAuthTokenResponse, AppError> {
        let mut form: Vec<(&str, &str)> = vec![
            ("client_id", &oauth.client_id),
            ("client_secret", &oauth.client_secret),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &oauth.redirect_uri),
        ];
        let scope_owned = oauth.scope_string();
        form.push(("scope", &scope_owned));
        if let Some(verifier) = code_verifier {
            form.push(("code_verifier", verifier));
        }

        self.post_token_form(oauth, &form).await
    }

    /// Renews an access token using `grant_type=refresh_token` at `POST /oauth/token`.
    pub async fn refresh_access_token(
        &self,
        oauth: &OAuthConfig,
        refresh_token: &str,
    ) -> Result<OAuthTokenResponse, AppError> {
        let form: Vec<(&str, &str)> = vec![
            ("client_id", &oauth.client_id),
            ("client_secret", &oauth.client_secret),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ];

        self.post_token_form(oauth, &form).await
    }

    /// Attempts best-effort revocation at `POST /oauth/token/revoke` (requires `oauth:revoke`).
    pub async fn revoke_token(
        &self,
        oauth: &OAuthConfig,
        token: &str,
        token_type_hint: &str,
    ) -> Result<(), AppError> {
        let endpoint = format!("{}/oauth/token/revoke", self.auth_base_url);
        let form = [
            ("client_id", oauth.client_id.as_str()),
            ("client_secret", oauth.client_secret.as_str()),
            ("token", token),
            ("token_type_hint", token_type_hint),
        ];

        let resp = self
            .http
            .post(&endpoint)
            .header(USER_AGENT, oauth.user_agent(&self.app_version))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .form(&form)
            .send()
            .await
            .map_err(|err| AppError::UpstreamError {
                status: StatusCode::BAD_GATEWAY,
                message: format!("failed to contact GGG revoke endpoint: {err}"),
            })?;

        if resp.status().is_success() {
            Ok(())
        } else {
            let status =
                StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let body = resp.text().await.unwrap_or_default();
            Err(map_upstream_error(status, &body, None))
        }
    }

    /// Official GGG `GET /profile` (`account:profile`).
    pub async fn get_profile(
        &self,
        oauth: &OAuthConfig,
        access_token: &str,
    ) -> UpstreamCall<PoeProfile> {
        let url = format!("{}/profile", self.api_base_url);
        self.get_json(oauth, access_token, &url, "profile-request-limit")
            .await
    }

    /// Official GGG `GET /character/poe2` (`account:characters`).
    pub async fn list_poe2_characters(
        &self,
        oauth: &OAuthConfig,
        access_token: &str,
    ) -> UpstreamCall<PoeCharacterListResponse> {
        let url = format!("{}/character/poe2", self.api_base_url);
        self.get_json(oauth, access_token, &url, "character-request-limit")
            .await
    }

    /// Official GGG `GET /character/poe2/{name}` (`account:characters`).
    pub async fn get_poe2_character(
        &self,
        oauth: &OAuthConfig,
        access_token: &str,
        character_name: &str,
    ) -> UpstreamCall<serde_json::Value> {
        let encoded = urlencoding::encode(character_name);
        let url = format!("{}/character/poe2/{encoded}", self.api_base_url);
        let call: UpstreamCall<PoeCharacterDetailResponse> = self
            .get_json(oauth, access_token, &url, "character-request-limit")
            .await;

        let result = match call.result {
            Ok(wrapper) => match wrapper.character {
                Some(character) if !character.is_null() => Ok(serde_json::json!({
                    "realm": "poe2",
                    "character": character
                })),
                _ => Err(AppError::NotFound(format!(
                    "PoE 2 character '{character_name}' was not found"
                ))),
            },
            Err(err) => Err(err),
        };

        UpstreamCall {
            result,
            rate_limit: call.rate_limit,
        }
    }

    /// Official GGG `GET /account/leagues/poe2` (`account:leagues`).
    pub async fn list_poe2_account_leagues(
        &self,
        oauth: &OAuthConfig,
        access_token: &str,
    ) -> UpstreamCall<Vec<PoeLeague>> {
        let url = format!("{}/account/leagues/poe2", self.api_base_url);
        let call: UpstreamCall<PoeLeaguesWire> = self
            .get_json(oauth, access_token, &url, "account-leagues-request-limit")
            .await;

        let result = call.result.map(|wire| match wire {
            PoeLeaguesWire::Wrapped { leagues } => leagues,
            PoeLeaguesWire::Bare(leagues) => leagues,
        });

        UpstreamCall {
            result,
            rate_limit: call.rate_limit,
        }
    }

    async fn post_token_form(
        &self,
        oauth: &OAuthConfig,
        form: &[(&str, &str)],
    ) -> Result<OAuthTokenResponse, AppError> {
        let endpoint = format!("{}/oauth/token", self.auth_base_url);
        let resp = self
            .http
            .post(&endpoint)
            .header(USER_AGENT, oauth.user_agent(&self.app_version))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .form(form)
            .send()
            .await
            .map_err(|err| AppError::UpstreamError {
                status: StatusCode::BAD_GATEWAY,
                message: format!("failed to contact GGG OAuth token endpoint: {err}"),
            })?;

        let status =
            StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        let rate_limit = GggRateLimitSnapshot::from_headers(resp.headers(), "oauth-token");
        let body = resp.text().await.unwrap_or_default();

        if status.is_success() {
            serde_json::from_str::<OAuthTokenResponse>(&body).map_err(|err| {
                AppError::UpstreamError {
                    status: StatusCode::BAD_GATEWAY,
                    message: format!("unexpected GGG OAuth token payload: {err}"),
                }
            })
        } else {
            Err(map_oauth_token_error(status, &body, rate_limit.as_ref()))
        }
    }

    async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        oauth: &OAuthConfig,
        access_token: &str,
        url: &str,
        default_policy: &str,
    ) -> UpstreamCall<T> {
        let resp = match self
            .http
            .get(url)
            .header(USER_AGENT, oauth.user_agent(&self.app_version))
            .header(ACCEPT, "application/json")
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(err) => {
                let status = if err.is_timeout() {
                    StatusCode::GATEWAY_TIMEOUT
                } else {
                    StatusCode::BAD_GATEWAY
                };
                return UpstreamCall {
                    result: Err(AppError::UpstreamError {
                        status,
                        message: format!("failed to reach Path of Exile API: {err}"),
                    }),
                    rate_limit: None,
                };
            }
        };

        let status =
            StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        let rate_limit = GggRateLimitSnapshot::from_headers(resp.headers(), default_policy);
        let body = resp.text().await.unwrap_or_default();

        if status == StatusCode::OK {
            let parsed = serde_json::from_str::<T>(&body).map_err(|err| AppError::UpstreamError {
                status: StatusCode::BAD_GATEWAY,
                message: format!("failed to decode Path of Exile API response: {err}"),
            });
            UpstreamCall {
                result: parsed,
                rate_limit,
            }
        } else {
            UpstreamCall {
                result: Err(map_upstream_error(status, &body, rate_limit.as_ref())),
                rate_limit,
            }
        }
    }
}

fn map_oauth_token_error(
    status: StatusCode,
    body: &str,
    rate_limit: Option<&GggRateLimitSnapshot>,
) -> AppError {
    if status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED {
        if let Ok(GggErrorWire::OAuth {
            error,
            error_description,
        }) = serde_json::from_str::<GggErrorWire>(body)
        {
            if error.eq_ignore_ascii_case("invalid_grant") {
                let message = match error_description {
                    Some(desc) if !desc.trim().is_empty() => format!("{error}: {desc}"),
                    _ => error,
                };
                return AppError::InvalidGrant(message);
            }
        }
    }

    map_upstream_error(status, body, rate_limit)
}

fn map_upstream_error(
    status: StatusCode,
    body: &str,
    rate_limit: Option<&GggRateLimitSnapshot>,
) -> AppError {
    let parsed_message = parse_ggg_error_message(body);

    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after_secs = rate_limit
            .map(|rl| rl.compute_cooldown(true).max_secs())
            .filter(|&s| s > 0)
            .unwrap_or(60);
        return AppError::RateLimited {
            retry_after_secs,
            message: parsed_message
                .unwrap_or_else(|| "Path of Exile API rate limit exceeded".to_string()),
        };
    }

    if status == StatusCode::UNAUTHORIZED {
        return AppError::Unauthorized(
            parsed_message
                .unwrap_or_else(|| "Path of Exile OAuth token is invalid or expired".to_string()),
        );
    }

    if status == StatusCode::FORBIDDEN {
        return AppError::Forbidden(parsed_message.unwrap_or_else(|| {
            "Insufficient OAuth scope or account privacy restriction on Path of Exile API"
                .to_string()
        }));
    }

    if status == StatusCode::NOT_FOUND {
        return AppError::NotFound(
            parsed_message
                .unwrap_or_else(|| "Requested Path of Exile resource was not found".to_string()),
        );
    }

    AppError::UpstreamError {
        status,
        message: parsed_message
            .unwrap_or_else(|| format!("Path of Exile API returned HTTP {}", status.as_u16())),
    }
}

fn parse_ggg_error_message(body: &str) -> Option<String> {
    let parsed = serde_json::from_str::<GggErrorWire>(body).ok()?;
    match parsed {
        GggErrorWire::OAuth {
            error,
            error_description,
        } => Some(match error_description {
            Some(desc) if !desc.trim().is_empty() => format!("{error}: {desc}"),
            _ => error,
        }),
        GggErrorWire::ApiObject { error } => match (error.code, error.message) {
            (Some(code), Some(msg)) => Some(format!("GGG error {code}: {msg}")),
            (None, Some(msg)) => Some(msg),
            (Some(code), None) => Some(format!("GGG error {code}")),
            (None, None) => None,
        },
    }
}
