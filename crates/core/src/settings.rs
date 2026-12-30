use crate::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MIN_MEMORY_MB: u32 = 1024;
pub const MAX_MEMORY_MB: u32 = 32768;

/// Токенів тут немає й не буде: вони зберігатимуться лише в системному сховищі.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub nickname: String,
    pub version_id: Option<String>,
    pub memory_mb: u32,
    pub java_path: Option<String>,
    pub show_snapshots: bool,
    pub show_old: bool,
    pub notice_accepted: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            nickname: String::new(),
            version_id: None,
            memory_mb: 2048,
            java_path: None,
            show_snapshots: false,
            show_old: false,
            notice_accepted: false,
        }
    }
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
        }
        Self::init(Connection::open(path)?)
    }

    fn init(db: Connection) -> Result<Store> {
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        Ok(Store { db })
    }

    pub fn load(&self) -> Result<Settings> {
        let raw: Option<String> = self
            .db
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default())
    }

    pub fn save(&self, settings: &Settings) -> Result<Settings> {
        let mut s = settings.clone();
        s.nickname = s.nickname.trim().to_string();
        s.memory_mb = s.memory_mb.clamp(MIN_MEMORY_MB, MAX_MEMORY_MB);
        s.java_path = s
            .java_path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        let raw = serde_json::to_string(&s).map_err(|source| Error::Parse {
            what: "налаштування".into(),
            source,
        })?;
        self.db.execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![raw],
        )?;
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_normalizes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/a.db");
        let s = Settings {
            nickname: " Taras ".into(),
            memory_mb: 1,
            java_path: Some("  ".into()),
            ..Default::default()
        };
        Store::open(&path).unwrap().save(&s).unwrap();
        let got = Store::open(&path).unwrap().load().unwrap();
        assert_eq!(got.nickname, "Taras");
        assert_eq!(got.memory_mb, MIN_MEMORY_MB);
        assert_eq!(got.java_path, None);
    }

    #[test]
    fn old_settings_get_defaults_for_new_fields() {
        let s: Settings = serde_json::from_str(r#"{"nickname":"abc"}"#).unwrap();
        assert_eq!(s.memory_mb, 2048);
    }
}
