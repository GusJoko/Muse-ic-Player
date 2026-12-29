//! Per-provider connection settings. Secrets are never stored here — only the OS credential store.

use rusqlite::{OptionalExtension, params};

use super::{Database, db_error, now_ms};
use crate::error::AppError;
use crate::providers::model::ProviderConfig;

impl Database {
    /// Upsert one provider's non-secret connection settings.
    pub fn save_provider_config(
        &self,
        provider: &str,
        base_url: Option<&str>,
        username: Option<&str>,
        enabled: bool,
    ) -> Result<(), AppError> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO provider_configs (provider, base_url, username, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(provider) DO UPDATE SET
                 base_url = excluded.base_url,
                 username = excluded.username,
                 enabled = excluded.enabled,
                 updated_at = excluded.updated_at",
            params![provider, base_url, username, enabled as i64, now_ms()],
        )
        .map_err(db_error)?;
        Ok(())
    }

    /// Stored config for `provider`, or `None` when absent.
    pub fn provider_config(&self, provider: &str) -> Result<Option<ProviderConfig>, AppError> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT provider, base_url, username, enabled FROM provider_configs
                 WHERE provider = ?1",
                params![provider],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, i64>(3)? != 0,
                    ))
                },
            )
            .optional()
            .map_err(db_error)?;
        Ok(
            row.map(|(provider, base_url, username, enabled)| ProviderConfig {
                provider,
                base_url,
                username,
                enabled,
            }),
        )
    }

    /// Remove a provider's stored config. Deleting a missing row is not an error.
    pub fn delete_provider_config(&self, provider: &str) -> Result<(), AppError> {
        let conn = self.conn();
        conn.execute(
            "DELETE FROM provider_configs WHERE provider = ?1",
            params![provider],
        )
        .map_err(db_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::database::Database;

    #[test]
    fn provider_config_round_trips_and_upserts() {
        let db = Database::in_memory().unwrap();
        db.save_provider_config("navidrome", Some("http://n"), Some("me"), true)
            .unwrap();
        let loaded = db.provider_config("navidrome").unwrap().unwrap();
        assert_eq!(loaded.provider, "navidrome");
        assert_eq!(loaded.base_url.as_deref(), Some("http://n"));
        assert_eq!(loaded.username.as_deref(), Some("me"));
        assert!(loaded.enabled);

        db.save_provider_config("navidrome", Some("http://n2"), None, false)
            .unwrap();
        let changed = db.provider_config("navidrome").unwrap().unwrap();
        assert_eq!(changed.base_url.as_deref(), Some("http://n2"));
        assert_eq!(changed.username, None);
        assert!(!changed.enabled);
        let rows: i64 = db
            .conn()
            .query_row("SELECT count(*) FROM provider_configs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);

        db.delete_provider_config("navidrome").unwrap();
        assert_eq!(db.provider_config("navidrome").unwrap(), None);
    }

    #[test]
    fn enabled_defaults_to_false() {
        let db = Database::in_memory().unwrap();
        db.conn()
            .execute(
                "INSERT INTO provider_configs (provider, base_url, username, updated_at)
                 VALUES ('jellyfin', 'http://j', NULL, 1)",
                [],
            )
            .unwrap();
        let loaded = db.provider_config("jellyfin").unwrap().unwrap();
        assert!(!loaded.enabled);
    }

    #[test]
    fn youtube_music_row_has_null_base_url() {
        let db = Database::in_memory().unwrap();
        db.save_provider_config("youtube-music", None, None, true)
            .unwrap();
        let loaded = db.provider_config("youtube-music").unwrap().unwrap();
        assert_eq!(loaded.base_url, None);
        assert_eq!(loaded.username, None);
        assert!(loaded.enabled);
    }
}
