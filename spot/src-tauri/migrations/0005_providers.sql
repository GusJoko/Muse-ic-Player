-- M8: per-provider connection settings. Secrets live in the OS credential store, never here.
CREATE TABLE provider_configs (
    provider   TEXT PRIMARY KEY,
    base_url   TEXT,
    username   TEXT,
    enabled    INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
