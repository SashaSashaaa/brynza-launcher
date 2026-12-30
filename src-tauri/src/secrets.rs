use brynza_core::{Error, Result};
use serde::{de::DeserializeOwned, Serialize};

fn entry(key: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("dev.brynza.launcher", key).map_err(|e| Error::Secrets(e.to_string()))
}

pub fn set(key: &str, value: &impl Serialize) -> Result<()> {
    let raw = serde_json::to_string(value).map_err(|e| Error::Secrets(e.to_string()))?;
    entry(key)?
        .set_password(&raw)
        .map_err(|e| Error::Secrets(e.to_string()))
}

pub fn get<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    match entry(key)?.get_password() {
        Ok(raw) => Ok(serde_json::from_str(&raw).ok()),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::Secrets(e.to_string())),
    }
}

pub fn delete(key: &str) -> Result<()> {
    match entry(key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(Error::Secrets(e.to_string())),
    }
}
