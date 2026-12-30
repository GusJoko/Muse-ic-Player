//! App update checker via public GitHub Releases API and validated GitHub link opener.
//!
//! Runs network requests on Tauri's blocking pool so UI and local audio playback
//! are never blocked, and degrades gracefully when offline or rate-limited.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, ErrorCode};

const GITHUB_AUTHOR_URL: &str = "https://github.com/GusJoko";
const GITHUB_REPO_URL: &str = "https://github.com/GusJoko/Muse-ic-Player";
const GITHUB_RELEASES_URL: &str = "https://github.com/GusJoko/Muse-ic-Player/releases";
const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/GusJoko/Muse-ic-Player/releases/latest";
const REQUEST_TIMEOUT_SECS: u64 = 8;
const MAX_NOTES_CHARS: usize = 1_600;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubReleasePayload {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Parse a `vMAJOR.MINOR.PATCH` (or `MAJOR.MINOR.PATCH[-pre]`) tag into `(major, minor, patch)`.
fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

fn clean_release_notes(raw: Option<String>) -> String {
    let text = raw.unwrap_or_default().replace("\r\n", "\n");
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() <= MAX_NOTES_CHARS {
        return trimmed.to_string();
    }
    let truncated: String = trimmed.chars().take(MAX_NOTES_CHARS).collect();
    format!("{}…", truncated.trim_end())
}

/// Strictly validates GitHub URLs belonging to GusJoko / Muse-ic-Player before opening in the OS browser.
fn validate_github_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_whitespace)
        || trimmed.contains("..")
        || trimmed.contains('\\')
    {
        return Err(AppError::new(
            ErrorCode::ProviderUnsupported,
            "Invalid GitHub URL",
        ));
    }

    if trimmed == GITHUB_AUTHOR_URL || trimmed == GITHUB_REPO_URL {
        return Ok(trimmed.to_string());
    }

    let allowed_prefixes = [
        "https://github.com/GusJoko/Muse-ic-Player/releases",
        "https://github.com/GusJoko/Muse-ic-Player/issues",
        "https://github.com/GusJoko/Muse-ic-Player/blob/",
    ];
    if allowed_prefixes
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
    {
        return Ok(trimmed.to_string());
    }

    Err(AppError::new(
        ErrorCode::ProviderUnsupported,
        "Only GusJoko Muse GitHub links can be opened here",
    ))
}

fn fetch_latest_release() -> Result<UpdateCheckResult, AppError> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let user_agent = format!("Muse/{current_version} (+{GITHUB_REPO_URL})");

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .user_agent(user_agent)
        .build()
        .map_err(|error| {
            AppError::new(
                ErrorCode::ProviderError,
                format!("Could not initialize update HTTP client: {error}"),
            )
        })?;

    let response = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|error| {
            AppError::new(
                ErrorCode::ProviderError,
                format!("Unable to reach GitHub Releases: {error}"),
            )
        })?;

    let status = response.status();
    if status.as_u16() == 404 {
        return Ok(UpdateCheckResult {
            current_version: current_version.clone(),
            latest_version: current_version,
            update_available: false,
            release_name: String::new(),
            release_notes: String::new(),
            release_url: GITHUB_RELEASES_URL.to_string(),
            published_at: None,
        });
    }
    if !status.is_success() {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            format!("GitHub Releases returned HTTP {}", status.as_u16()),
        ));
    }

    let payload: GithubReleasePayload = response.json().map_err(|error| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Invalid GitHub Release response: {error}"),
        )
    })?;

    let latest_version = payload
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let update_available = !payload.draft
        && !payload.prerelease
        && is_newer_version(&current_version, &latest_version);

    let release_url = payload
        .html_url
        .as_deref()
        .and_then(|url| validate_github_url(url).ok())
        .unwrap_or_else(|| GITHUB_RELEASES_URL.to_string());

    let release_name = payload
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Muse v{latest_version}"));

    Ok(UpdateCheckResult {
        current_version,
        latest_version,
        update_available,
        release_name,
        release_notes: clean_release_notes(payload.body),
        release_url,
        published_at: payload.published_at,
    })
}

/// Checks GitHub Releases for a newer Muse version without blocking UI or audio.
#[tauri::command]
pub async fn check_app_update() -> Result<UpdateCheckResult, AppError> {
    tauri::async_runtime::spawn_blocking(fetch_latest_release)
        .await
        .map_err(|error| {
            AppError::new(
                ErrorCode::ProviderError,
                format!("Update check task failed: {error}"),
            )
        })?
}

/// Opens a validated GusJoko / Muse-ic-Player GitHub URL in the system default browser.
#[tauri::command]
pub fn open_github_link(url: String) -> Result<(), AppError> {
    let validated = validate_github_url(&url)?;
    open::that(&validated).map_err(|error| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Could not open browser: {error}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_prefixes_and_ordering() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.9.9", "v1.0.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.0", "not-a-version"));
    }

    #[test]
    fn github_url_validator_allows_only_gusjoko_muse_links() {
        assert!(validate_github_url("https://github.com/GusJoko").is_ok());
        assert!(validate_github_url("https://github.com/GusJoko/Muse-ic-Player").is_ok());
        assert!(validate_github_url("https://github.com/GusJoko/Muse-ic-Player/releases").is_ok());
        assert!(
            validate_github_url("https://github.com/GusJoko/Muse-ic-Player/releases/tag/v0.2.0")
                .is_ok()
        );

        for bad in [
            "http://github.com/GusJoko",
            "https://github.com/OtherUser/Muse-ic-Player",
            "https://evil.example/https://github.com/GusJoko",
            "https://github.com/GusJoko/Muse-ic-Player/releases/../../other",
            "https://github.com/GusJoko/Muse-ic-Player/releases tag",
            "javascript:alert(1)",
            "",
        ] {
            let err = validate_github_url(bad).unwrap_err();
            assert_eq!(err.code, ErrorCode::ProviderUnsupported, "input: {bad}");
        }
    }

    #[test]
    fn release_notes_are_trimmed_and_bounded() {
        assert_eq!(clean_release_notes(None), "");
        assert_eq!(
            clean_release_notes(Some("  hello\r\nworld  ".into())),
            "hello\nworld"
        );
        let long = "a".repeat(MAX_NOTES_CHARS + 100);
        let cleaned = clean_release_notes(Some(long));
        assert!(cleaned.ends_with('…'));
        assert!(cleaned.chars().count() <= MAX_NOTES_CHARS + 1);
    }
}
