//! Application error type. Every Tauri command returns `Result<T, AppError>`;
//! the frontend receives it as `{ code, message }` (see `ErrorPayload`).

use serde::{Serialize, Serializer};
use ts_rs::TS;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0} not found")]
    NotFound(String),
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unimplemented(String),
    #[error(
        "The WIP limit is {limit} tasks in progress and {current} are already in progress. Finish or move one first."
    )]
    WipLimit { current: i64, limit: i64 },
    #[error("{0}")]
    ProjectCap(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("migration error: {0}")]
    Migration(#[from] refinery::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("data error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

/// Machine-readable error code sent to the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    NotFound,
    Validation,
    Conflict,
    Unimplemented,
    WipLimit,
    ProjectCap,
    Forbidden,
    Db,
    Io,
    Internal,
}

/// The shape of every error the frontend receives from a command.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ErrorPayload {
    pub code: ErrorCode,
    pub message: String,
}

impl AppError {
    pub fn code(&self) -> ErrorCode {
        match self {
            AppError::NotFound(_) => ErrorCode::NotFound,
            AppError::Validation(_) => ErrorCode::Validation,
            AppError::Conflict(_) => ErrorCode::Conflict,
            AppError::Unimplemented(_) => ErrorCode::Unimplemented,
            AppError::WipLimit { .. } => ErrorCode::WipLimit,
            AppError::ProjectCap(_) => ErrorCode::ProjectCap,
            AppError::Forbidden(_) => ErrorCode::Forbidden,
            AppError::Db(_) | AppError::Migration(_) => ErrorCode::Db,
            AppError::Io(_) => ErrorCode::Io,
            AppError::Json(_) | AppError::Internal(_) => ErrorCode::Internal,
        }
    }

    pub fn validation(msg: impl Into<String>) -> Self {
        AppError::Validation(msg.into())
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ErrorPayload {
            code: self.code(),
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

impl<T> From<std::sync::PoisonError<T>> for AppError {
    fn from(_: std::sync::PoisonError<T>) -> Self {
        AppError::Internal("a background task failed while holding the database lock".into())
    }
}
