use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Errors the API shows to users. Each has a stable `code` the UI maps to its own wording and next step.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("That path is not allowed.")]
    BadPath,
    #[error("Nothing exists at that path.")]
    NotFound,
    #[error("That path is a file, not a folder.")]
    NotADir,
    #[error("Sign in to open this.")]
    LoginRequired,
    #[error("Your account doesn’t have access to this.")]
    Forbidden,
    #[error("You can download files here with a direct link, but you can’t list this folder.")]
    GetOnly,
    #[error("Wrong username or password.")]
    BadLogin,
    #[error("This key isn’t valid. Make a new one in Settings, Links & drive.")]
    BadKey,
    #[error("Too many failed sign-ins from this device. Try again in {0} min.")]
    Banned(u64),
    #[error("That name can’t be used. Avoid / \\ : * ? \" < > | and a leading dot.")]
    BadName,
    #[error("Something with that name is already here.")]
    Exists,
    #[error("Someone changed this file after you opened it.")]
    Changed,
    #[error("Not enough free space on the server’s disk for this file.")]
    NoSpace,
    #[error("A chunk arrived damaged. It will be sent again.")]
    HashMismatch,
    #[error("This upload is no longer known to the server. Start it again.")]
    UploadGone,
    #[error("This link has expired. Ask whoever shared it for a new one.")]
    ShareExpired,
    #[error("This link needs a password.")]
    ShareLocked,
    #[error("That password isn’t right.")]
    BadPassword,
    #[error("{0}")]
    BadRequest(String),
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
            ApiError::LoginRequired => (StatusCode::UNAUTHORIZED, "login_required"),
            ApiError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            ApiError::GetOnly => (StatusCode::FORBIDDEN, "get_only"),
            ApiError::BadLogin => (StatusCode::UNAUTHORIZED, "bad_login"),
            ApiError::BadKey => (StatusCode::UNAUTHORIZED, "bad_key"),
            ApiError::Banned(_) => (StatusCode::TOO_MANY_REQUESTS, "banned"),
            ApiError::BadName => (StatusCode::BAD_REQUEST, "bad_name"),
            ApiError::Exists => (StatusCode::CONFLICT, "exists"),
            ApiError::Changed => (StatusCode::CONFLICT, "changed"),
            ApiError::NoSpace => (StatusCode::INSUFFICIENT_STORAGE, "no_space"),
            ApiError::HashMismatch => (StatusCode::UNPROCESSABLE_ENTITY, "hash_mismatch"),
            ApiError::UploadGone => (StatusCode::GONE, "upload_gone"),
            ApiError::ShareExpired => (StatusCode::GONE, "share_expired"),
            ApiError::ShareLocked => (StatusCode::UNAUTHORIZED, "share_locked"),
            ApiError::BadPassword => (StatusCode::UNAUTHORIZED, "bad_password"),
            ApiError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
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
        let mut body = json!({ "error": self.to_string(), "code": code });
        if let ApiError::Banned(m) = self {
            body["retry_minutes"] = m.into();
        }
        (status, Json(body)).into_response()
    }
}
