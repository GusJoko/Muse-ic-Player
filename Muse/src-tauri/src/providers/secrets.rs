//! Provider secrets in the OS credential store (Windows Credential Manager).
//! Secrets never reach SQLite, the frontend, logs, or error messages.

use keyring::Entry;

use crate::error::{AppError, ErrorCode};

const SERVICE: &str = "com.spot.player";

fn entry(provider: &str) -> Result<Entry, AppError> {
    Entry::new(SERVICE, &format!("provider:{provider}")).map_err(|_| {
        AppError::new(
            ErrorCode::ProviderError,
            "The system credential store is unavailable",
        )
    })
}

pub fn set_secret(provider: &str, secret: &str) -> Result<(), AppError> {
    entry(provider)?.set_password(secret).map_err(|_| {
        AppError::new(
            ErrorCode::ProviderError,
            "Could not save the credential to the system store",
        )
    })
}

/// Stored secret, or `None` when none was saved.
pub fn get_secret(provider: &str) -> Result<Option<String>, AppError> {
    match entry(provider)?.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(AppError::new(
            ErrorCode::ProviderError,
            "Could not read the credential from the system store",
        )),
    }
}

/// Delete the stored secret. A missing entry is not an error.
pub fn delete_secret(provider: &str) -> Result<(), AppError> {
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(AppError::new(
            ErrorCode::ProviderError,
            "Could not remove the credential from the system store",
        )),
    }
}
