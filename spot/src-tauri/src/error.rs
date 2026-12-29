use serde::Serialize;

/// Stable error codes shared with the frontend (`src/lib/types/errors.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidPath,
    InvalidVolume,
    #[allow(dead_code)]
    InvalidSeek,
    AudioDevice,
    DecodeFailed,
    AudioThreadUnavailable,
    DatabaseError,
    InvalidFolder,
    TrackNotFound,
    ScanAlreadyRunning,
    ScanNotFound,
    ScanUnavailable,
    PlaylistNotFound,
    InvalidPlaylistName,
    InvalidPlaylistOrder,
    InvalidProvider,
    ProviderNotConfigured,
    ProviderError,
    ProviderUnsupported,
}

/// Structured error returned from every Tauri command and emitted on `playback-error`.
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_error_codes_serialize_to_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&ErrorCode::InvalidProvider).unwrap(),
            "\"INVALID_PROVIDER\""
        );
        assert_eq!(
            serde_json::to_string(&ErrorCode::ProviderNotConfigured).unwrap(),
            "\"PROVIDER_NOT_CONFIGURED\""
        );
        assert_eq!(
            serde_json::to_string(&ErrorCode::ProviderError).unwrap(),
            "\"PROVIDER_ERROR\""
        );
        assert_eq!(
            serde_json::to_string(&ErrorCode::ProviderUnsupported).unwrap(),
            "\"PROVIDER_UNSUPPORTED\""
        );
    }
}
