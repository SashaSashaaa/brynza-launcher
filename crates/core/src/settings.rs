use crate::ely::Profile;
use crate::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MIN_MEMORY_MB: u32 = 1024;
pub const MAX_MEMORY_MB: u32 = 32768;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Offline,
    Ely,
    Microsoft,
}

impl Provider {
    pub fn key(self) -> &'static str {
        match self {
            Provider::Offline => "offline",
            Provider::Ely => "ely",
            Provider::Microsoft => "microsoft",
        }
    }
}

/// Токенів тут немає й не буде: вони зберігатимуться лише в системному сховищі.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub lang: String,
    pub provider: Provider,
    pub nickname: String,
    pub instance_id: Option<String>,
    pub skin_id: Option<String>,
    pub version_id: Option<String>,
    pub memory_mb: u32,
    pub java_path: Option<String>,
    pub fullscreen: bool,
    pub show_snapshots: bool,
    pub show_old: bool,
    pub notice_accepted: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: "en".into(),
            provider: Provider::Offline,
            nickname: String::new(),
            instance_id: None,
            skin_id: None,
            version_id: None,
            memory_mb: 2048,
            java_path: None,
            fullscreen: false,
            show_snapshots: false,
            show_old: false,
            notice_accepted: false,
        }
    }
}

pub struct Store {
    pub(crate) db: Connection,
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
        if version < 2 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE instances (id TEXT PRIMARY KEY, name TEXT NOT NULL, version_id TEXT NOT NULL,
                   loader TEXT, loader_version TEXT, memory_mb INTEGER, last_played INTEGER);
                 CREATE TABLE content (instance_id TEXT NOT NULL, project_id TEXT NOT NULL, version_id TEXT NOT NULL,
                   title TEXT NOT NULL, kind TEXT NOT NULL, file TEXT NOT NULL, sha1 TEXT NOT NULL,
                   PRIMARY KEY (instance_id, project_id));
                 CREATE TABLE skins (id TEXT PRIMARY KEY, name TEXT NOT NULL, tags TEXT NOT NULL DEFAULT '',
                   slim INTEGER NOT NULL, source TEXT NOT NULL, created INTEGER NOT NULL);
                 PRAGMA user_version = 2;
                 COMMIT;",
            )?;
        }
        if version < 3 {
            db.execute_batch(
                "BEGIN;
                 ALTER TABLE content ADD COLUMN icon TEXT;
                 PRAGMA user_version = 3;
                 COMMIT;",
            )?;
        }
        if version < 4 {
            db.execute_batch(
                "BEGIN;
                 ALTER TABLE content ADD COLUMN pack TEXT;
                 ALTER TABLE instances ADD COLUMN played INTEGER NOT NULL DEFAULT 0;
                 CREATE TABLE packs (instance_id TEXT NOT NULL, id TEXT NOT NULL, title TEXT NOT NULL, icon TEXT,
                   files TEXT NOT NULL, needs TEXT NOT NULL, PRIMARY KEY (instance_id, id));
                 PRAGMA user_version = 4;
                 COMMIT;",
            )?;
        }
        if version < 5 {
            db.execute_batch(
                "BEGIN;
                 ALTER TABLE instances ADD COLUMN scene TEXT;
                 ALTER TABLE content ADD COLUMN target TEXT;
                 PRAGMA user_version = 5;
                 COMMIT;",
            )?;
        }
        if version < 6 {
            db.execute_batch(
                "BEGIN;
                 ALTER TABLE packs ADD COLUMN target TEXT;
                 PRAGMA user_version = 6;
                 COMMIT;",
            )?;
        }
        Ok(Store { db })
    }

    pub fn load(&self) -> Result<Settings> {
        let raw: Option<String> = self
            .db
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn profile(&self, p: Provider) -> Result<Option<Profile>> {
        let raw: Option<String> = self
            .db
            .query_row("SELECT value FROM settings WHERE key = ?1", [p.key()], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn set_profile(&self, provider: Provider, profile: Option<&Profile>) -> Result<()> {
        match profile {
            Some(p) => self.put(provider.key(), p),
            None => {
                self.db
                    .execute("DELETE FROM settings WHERE key = ?1", [provider.key()])?;
                Ok(())
            }
        }
    }

    fn put(&self, key: &str, value: &impl Serialize) -> Result<()> {
        let raw = serde_json::to_string(value).map_err(|source| Error::Parse {
            what: "the settings".into(),
            source,
        })?;
        self.db.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, raw],
        )?;
        Ok(())
    }

    pub fn save(&self, settings: &Settings) -> Result<Settings> {
        let mut s = settings.clone();
        s.nickname = s.nickname.trim().to_string();
        s.memory_mb = s.memory_mb.clamp(MIN_MEMORY_MB, MAX_MEMORY_MB);
        s.java_path = s.java_path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        self.put("app", &s)?;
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
