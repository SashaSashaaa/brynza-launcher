//! Акаунти лаунчера: офлайн-ніки, ely.by і Microsoft. Токени лежать окремо, у системному сховищі.
use crate::auth::{offline_uuid, validate_nickname};
use crate::ely::Profile;
use crate::settings::Store;
use crate::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Account {
    /// `вхід:uuid`; під цим же ключем лежать токени.
    pub id: String,
    pub provider: Provider,
    #[serde(flatten)]
    pub profile: Profile,
}

impl Account {
    pub fn new(provider: Provider, profile: Profile) -> Account {
        Account {
            id: format!("{}:{}", provider.key(), profile.uuid),
            provider,
            profile,
        }
    }

    pub fn offline(name: &str) -> Result<Account> {
        let name = name.trim();
        validate_nickname(name)?;
        let (uuid, name) = (offline_uuid(name), name.to_string());
        Ok(Account::new(Provider::Offline, Profile { uuid, name }))
    }
}

fn read(r: &Row) -> rusqlite::Result<Account> {
    let provider = match r.get::<_, String>(0)?.as_str() {
        "ely" => Provider::Ely,
        "microsoft" => Provider::Microsoft,
        _ => Provider::Offline,
    };
    let (uuid, name) = (r.get(1)?, r.get(2)?);
    Ok(Account::new(provider, Profile { uuid, name }))
}

fn put(db: &Connection, a: &Account) -> Result<()> {
    db.execute(
        "INSERT INTO accounts (id, provider, uuid, name) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name",
        params![a.id, a.provider.key(), a.profile.uuid, a.profile.name],
    )?;
    Ok(())
}

/// Раніше був один нік і по одному акаунту на кожен вхід.
pub(crate) fn migrate(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE accounts (n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, provider TEXT NOT NULL,
           uuid TEXT NOT NULL, name TEXT NOT NULL);",
    )?;
    let get = |key: &str| -> Result<Option<String>> {
        Ok(tx
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    };
    let mut app: Option<Value> = get("app")?.and_then(|s| serde_json::from_str(&s).ok());
    let mut all = Vec::new();
    if let Some(name) = app.as_ref().and_then(|a| a["nickname"].as_str()) {
        all.extend(Account::offline(name).ok());
    }
    for p in [Provider::Ely, Provider::Microsoft] {
        let profile = get(p.key())?.and_then(|s| serde_json::from_str(&s).ok());
        all.extend(profile.map(|x| Account::new(p, x)));
    }
    for a in &all {
        put(&tx, a)?;
    }
    if let Some(app) = app.as_mut() {
        let last = all.iter().find(|a| app["provider"] == a.provider.key());
        app["account"] = last.map(|a| a.id.clone()).into();
        tx.execute("UPDATE settings SET value = ?1 WHERE key = 'app'", [app.to_string()])?;
    }
    tx.execute_batch("DELETE FROM settings WHERE key IN ('ely', 'microsoft'); PRAGMA user_version = 7;")?;
    Ok(tx.commit()?)
}

impl Store {
    pub fn accounts(&self) -> Result<Vec<Account>> {
        let mut q = self
            .db
            .prepare("SELECT provider, uuid, name FROM accounts ORDER BY n")?;
        let all = q.query_map([], read)?.collect::<rusqlite::Result<_>>()?;
        Ok(all)
    }

    /// Вибраний акаунт, а якщо його вже немає — перший.
    pub fn account(&self) -> Result<Option<Account>> {
        let (id, mut all) = (self.load()?.account, self.accounts()?);
        let i = all.iter().position(|a| Some(&a.id) == id.as_ref()).unwrap_or(0);
        Ok((i < all.len()).then(|| all.swap_remove(i)))
    }

    pub fn put_account(&self, a: &Account) -> Result<()> {
        put(&self.db, a)
    }

    /// Новий нік замість `old` стає на його місце в списку.
    pub fn rename_offline(&self, old: &str, a: &Account) -> Result<()> {
        if old != a.id && self.accounts()?.iter().any(|x| x.id == a.id) {
            return Err(Error::Other("This nickname is already in the list.".into()));
        }
        self.db.execute(
            "UPDATE accounts SET id = ?2, uuid = ?3, name = ?4 WHERE id = ?1 AND provider = 'offline'",
            params![old, a.id, a.profile.uuid, a.profile.name],
        )?;
        Ok(())
    }

    pub fn remove_account(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(s: &Store) -> Vec<String> {
        s.accounts().unwrap().into_iter().map(|a| a.profile.name).collect()
    }

    #[test]
    fn keeps_old_sign_ins() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.db");
        drop(Store::open(&path).unwrap());
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            r#"DROP TABLE accounts; PRAGMA user_version = 6;
            INSERT INTO settings VALUES ('app', '{"lang":"uk","provider":"ely","nickname":"Taras"}');
            INSERT INTO settings VALUES ('ely', '{"uuid":"1","name":"Lesia"}');"#,
        )
        .unwrap();
        drop(db);
        for _ in 0..2 {
            let s = Store::open(&path).unwrap();
            assert_eq!(names(&s), ["Taras", "Lesia"]);
            assert_eq!(s.account().unwrap().unwrap().id, "ely:1");
            assert_eq!(s.load().unwrap().lang, "uk");
        }
    }

    #[test]
    fn list_of_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("a.db")).unwrap();
        assert!(s.account().unwrap().is_none());
        let [a, b, c] = ["Taras", "Lesia", " Ivan "].map(|n| Account::offline(n).unwrap());
        for x in [&a, &b, &a] {
            s.put_account(x).unwrap();
        }
        assert_eq!(names(&s), ["Taras", "Lesia"]);
        assert!(s.rename_offline(&a.id, &b).is_err());
        s.rename_offline(&a.id, &c).unwrap();
        assert_eq!(names(&s), ["Ivan", "Lesia"]);
        let mut set = s.load().unwrap();
        set.account = Some(b.id.clone());
        s.save(&set).unwrap();
        assert_eq!(s.account().unwrap(), Some(b.clone()));
        s.remove_account(&b.id).unwrap();
        assert_eq!(s.account().unwrap(), Some(c));
        assert!(Account::offline("я").is_err());
    }
}
