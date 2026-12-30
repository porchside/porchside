use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use russh_sftp::protocol::StatusCode as FileStatus;
use serde_json::json;

use crate::ssh::SshError;

/// An error a person can read. Details of internal failures go to the log.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn bad(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn sign_in() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "Please sign in.")
    }

    pub fn forbidden() -> Self {
        Self::new(StatusCode::FORBIDDEN, "You don't have access to this.")
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "This doesn't exist, or was removed.")
    }

    pub fn internal(error: impl std::fmt::Display) -> Self {
        tracing::error!(%error, "request failed");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong. The server log has the details.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::QueryReturnedNoRows => Self::not_found(),
            error => Self::internal(error),
        }
    }
}

impl From<SshError> for ApiError {
    fn from(error: SshError) -> Self {
        match error.status() {
            Some(FileStatus::NoSuchFile) => return Self::not_found(),
            Some(FileStatus::PermissionDenied) => {
                return Self::new(
                    StatusCode::FORBIDDEN,
                    "The device doesn't let Porchside use this. Check who owns it there.",
                );
            }
            _ => {}
        }
        Self::new(
            StatusCode::BAD_GATEWAY,
            format!("Can't use the device: {error}."),
        )
    }
}
