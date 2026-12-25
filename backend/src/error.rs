use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub error: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("OAuth is not configured yet")]
    OAuthNotConfigured,

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("invalid OAuth grant: {0}")]
    InvalidGrant(String),

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("rate limited by Path of Exile API")]
    RateLimited {
        retry_after_secs: u64,
        message: String,
    },

    #[error("upstream Path of Exile API error ({status}): {message}")]
    UpstreamError { status: StatusCode, message: String },

    #[error("cache/store error: {0}")]
    Store(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::OAuthNotConfigured => "oauth_not_configured",
            Self::Unauthorized(_) => "unauthorized",
            Self::InvalidGrant(_) => "invalid_grant",
            Self::Forbidden(_) => "forbidden",
            Self::BadRequest(_) => "bad_request",
            Self::NotFound(_) => "not_found",
            Self::RateLimited { .. } => "rate_limited",
            Self::UpstreamError { .. } => "upstream_error",
            Self::Store(_) => "store_unavailable",
            Self::Internal(_) => "internal_error",
        }
    }

    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::OAuthNotConfigured => StatusCode::SERVICE_UNAVAILABLE,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::InvalidGrant(_) => StatusCode::BAD_REQUEST,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::UpstreamError { status, .. } => {
                if status.is_server_error() {
                    StatusCode::BAD_GATEWAY
                } else {
                    *status
                }
            }
            Self::Store(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn is_stale_fallback_eligible(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. }
                | Self::UpstreamError {
                    status: StatusCode::TOO_MANY_REQUESTS
                        | StatusCode::INTERNAL_SERVER_ERROR
                        | StatusCode::BAD_GATEWAY
                        | StatusCode::SERVICE_UNAVAILABLE
                        | StatusCode::GATEWAY_TIMEOUT,
                    ..
                }
        )
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let code = self.error_code().to_string();
        let (message, retry_after_secs) = match &self {
            Self::OAuthNotConfigured => (
                "Path of Exile OAuth credentials are not configured yet. Service is in standby mode."
                    .to_string(),
                None,
            ),
            Self::Unauthorized(msg)
            | Self::InvalidGrant(msg)
            | Self::Forbidden(msg)
            | Self::BadRequest(msg)
            | Self::NotFound(msg) => (msg.clone(), None),
            Self::RateLimited {
                retry_after_secs,
                message,
            } => (message.clone(), Some(*retry_after_secs)),
            Self::UpstreamError { message, .. } => (message.clone(), None),
            Self::Store(_) => (
                "Backing cache/session store is temporarily unavailable.".to_string(),
                None,
            ),
            Self::Internal(_) => ("An unexpected server error occurred.".to_string(), None),
        };

        let mut response = (
            status,
            Json(ErrorBody {
                error: code,
                message,
                retry_after_secs,
            }),
        )
            .into_response();

        if let Some(secs) = retry_after_secs {
            if let Ok(val) = HeaderValue::from_str(&secs.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, val);
            }
        }

        response
    }
}
