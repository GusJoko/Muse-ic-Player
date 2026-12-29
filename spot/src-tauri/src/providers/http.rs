//! Shared HTTP helpers for providers. One blocking client, our UA, bounded timeouts.
//! Never log or embed URLs in error messages: they can carry API keys/tokens.

use std::sync::OnceLock;
use std::time::Duration;

use crate::error::{AppError, ErrorCode};

pub const USER_AGENT: &str = "Muse/0.1.0 (desktop music player)";

/// Shared blocking client: 10 s per request, no cookies, our UA.
pub fn client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(USER_AGENT)
            .build()
            .expect("HTTP client")
    })
}

/// A provider failure whose message is safe to show: never contains a URL or secret.
pub fn provider_error(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::ProviderError, message)
}

/// Validates and normalizes a user-entered base URL.
/// Accepts `http`/`https` with a host and optional path prefix; trims a trailing slash.
pub fn validate_base_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::new(ErrorCode::InvalidProvider, "Enter a valid server URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Server URL must start with http:// or https://",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Server URL needs a host",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Server URL must not contain credentials",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Server URL must not contain a query or fragment",
        ));
    }
    Ok(url.as_str().trim_end_matches('/').to_string())
}

/// Rejects a stream URL that points at a different origin than the configured server.
pub fn stream_url_matches_base(base: &str, stream: &str) -> Result<(), AppError> {
    let base = reqwest::Url::parse(base)
        .map_err(|_| provider_error("The provider returned an invalid stream address"))?;
    let stream = reqwest::Url::parse(stream)
        .map_err(|_| provider_error("The provider returned an invalid stream address"))?;
    let same_origin = base.scheme() == stream.scheme()
        && base.host_str() == stream.host_str()
        && base.port_or_known_default() == stream.port_or_known_default();
    if !same_origin {
        return Err(provider_error(
            "The provider returned a stream from an unexpected server",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_base_url_accepts_http_https_and_trims_slash() {
        assert_eq!(
            validate_base_url("http://nav.example:4533/").unwrap(),
            "http://nav.example:4533"
        );
        assert_eq!(
            validate_base_url(" https://jf.example/jellyfin/ ").unwrap(),
            "https://jf.example/jellyfin"
        );
    }

    #[test]
    fn validate_base_url_rejects_bad_input() {
        for bad in [
            "",
            "ftp://x",
            "http://",
            "http://user:pass@host",
            "not a url",
            "http://h/path?x=1",
            "http://h/path#frag",
        ] {
            assert_eq!(
                validate_base_url(bad).unwrap_err().code,
                ErrorCode::InvalidProvider,
                "input: {bad}"
            );
        }
    }

    #[test]
    fn stream_url_must_match_base_origin() {
        assert!(stream_url_matches_base("http://h:4533", "http://h:4533/rest/stream?id=1").is_ok());
        for bad in [
            "https://h:4533/rest/stream?id=1",
            "http://evil/x?key=secret",
        ] {
            let err = stream_url_matches_base("http://h:4533", bad).unwrap_err();
            assert_eq!(err.code, ErrorCode::ProviderError);
            assert!(
                !err.message.contains("secret"),
                "leaked url: {}",
                err.message
            );
            assert!(!err.message.contains(bad), "leaked url: {}", err.message);
        }
    }
}
