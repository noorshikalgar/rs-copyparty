use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Errors the API shows to users. Each has a stable `code` the UI can map to a message.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("That path is not allowed.")]
    BadPath,
    #[error("Nothing exists at that path.")]
    NotFound,
    #[error("That path is a file, not a folder.")]
    NotADir,
    #[error("Disk error: {0}")]
    Io(#[from] std::io::Error),
}

impl ApiError {
    pub fn status(&self) -> StatusCode {
        self.status_and_code().0
    }

    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            ApiError::BadPath => (StatusCode::BAD_REQUEST, "bad_path"),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::NotADir => (StatusCode::BAD_REQUEST, "not_a_dir"),
            ApiError::Io(_) => (StatusCode::INTERNAL_SERVER_ERROR, "io"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        if status.is_server_error() {
            tracing::error!(error = %self, "request failed");
        }
        (status, Json(json!({ "error": self.to_string(), "code": code }))).into_response()
    }
}
