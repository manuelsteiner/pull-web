use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// An error as JSON: `{"status": 400, "message": "…"}` (PocketBase-like; the
/// hub only reads the status).
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn bad(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::BAD_REQUEST, msg.into())
    }
    pub fn unauthorized(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::UNAUTHORIZED, msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::NOT_FOUND, msg.into())
    }
}

impl From<pull_service::Error> for ApiError {
    fn from(e: pull_service::Error) -> Self {
        use pull_service::Error::*;
        match e {
            NotFound => ApiError::not_found("Not found."),
            Invalid(m) => ApiError::bad(m),
            Conflict(m) => ApiError(StatusCode::CONFLICT, m),
            Unauthorized => ApiError::unauthorized("Unauthorized."),
            Media(m) => match m {
                pull_media::MediaError::TooLarge => ApiError(StatusCode::PAYLOAD_TOO_LARGE, m.to_string()),
                pull_media::MediaError::Io(_) => ApiError(StatusCode::INTERNAL_SERVER_ERROR, "File error.".into()),
                _ => ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, m.to_string()),
            },
            Internal(m) => {
                tracing::error!("internal: {m}");
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Internal error.".into())
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "status": self.0.as_u16(), "message": self.1 }))).into_response()
    }
}
