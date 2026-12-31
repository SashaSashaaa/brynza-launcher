//! Завантаження authlib-injector — агента, що спрямовує гру на сервери ely.by.
use crate::download::{write_atomic, Downloader};
use crate::paths::{single_name, Paths};
use crate::versions::parse;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const RELEASE_URL: &str = "https://api.github.com/repos/yushijinhun/authlib-injector/releases/latest";
/// Адреса, яку ely.by повідомляє в заголовку X-Authlib-Injector-API-Location.
pub const ELY_API: &str = "https://account.ely.by/api/authlib-injector";
const CHECK_EVERY: u64 = 24 * 60 * 60;

/// Агент із наперед отриманими даними сервера: інакше гра впала б,
/// якби ely.by не відповів саме в мить запуску.
pub struct Agent {
    pub jar: PathBuf,
    pub metadata: Vec<u8>,
}

impl Agent {
    pub async fn prepare(paths: &Paths, dl: &Downloader) -> Result<Agent> {
        let metadata = dl.get_bytes(ELY_API).await?;
        parse::<serde_json::Value>("the ely.by data", &metadata)?;
        Ok(Agent {
            jar: ensure(paths, dl, RELEASE_URL).await?,
            metadata,
        })
    }

    pub fn args(&self) -> [String; 2] {
        use base64::Engine;
        let meta = base64::engine::general_purpose::STANDARD.encode(&self.metadata);
        [
            format!("-javaagent:{}={ELY_API}", self.jar.display()),
            format!("-Dauthlibinjector.yggdrasil.prefetched={meta}"),
        ]
    }
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Current {
    file: String,
    sha256: String,
    checked: u64,
}

/// Повертає перевірений JAR. Нову версію шукає не частіше ніж раз на добу;
/// якщо GitHub недоступний, працює вже завантажена.
pub async fn ensure(paths: &Paths, dl: &Downloader, release_url: &str) -> Result<PathBuf> {
    let dir = paths.root.join("authlib-injector");
    let saved = local(&dir);
    if let Some((path, cur)) = &saved {
        if now().saturating_sub(cur.checked) < CHECK_EVERY {
            return Ok(path.clone());
        }
    }
    match update(&dir, dl, release_url).await {
        Ok(path) => Ok(path),
        Err(e) => saved.map(|(path, _)| path).ok_or(e),
    }
}

fn local(dir: &Path) -> Option<(PathBuf, Current)> {
    let cur: Current = serde_json::from_slice(&std::fs::read(dir.join("current.json")).ok()?).ok()?;
    single_name(&cur.file).ok()?;
    let path = dir.join(&cur.file);
    (sha256(&std::fs::read(&path).ok()?) == cur.sha256).then_some((path, cur))
}

async fn update(dir: &Path, dl: &Downloader, release_url: &str) -> Result<PathBuf> {
    let release: Release = parse("the authlib-injector description", &dl.get_bytes(release_url).await?)?;
    let found = release.assets.iter().find_map(|a| {
        let ours = a.name.starts_with("authlib-injector") && a.name.ends_with(".jar");
        let sha = a.digest.as_deref()?.strip_prefix("sha256:")?;
        ours.then_some((a, sha.to_ascii_lowercase()))
    });
    // Без контрольної суми файл не беремо: він виконується всередині гри.
    let (asset, sha) = found.ok_or_else(|| Error::Other("The authlib-injector release has no verified JAR.".into()))?;
    single_name(&asset.name)?;
    let path = dir.join(&asset.name);
    let have = std::fs::read(&path).is_ok_and(|b| sha256(&b) == sha);
    if !have {
        let bytes = dl.get_bytes(&asset.browser_download_url).await?;
        if sha256(&bytes) != sha {
            return Err(Error::Checksum {
                file: asset.name.clone(),
            });
        }
        write_atomic(&path, &bytes)?;
    }
    let current = Current {
        file: asset.name.clone(),
        sha256: sha,
        checked: now(),
    };
    let raw = serde_json::to_vec(&current).map_err(|e| Error::Other(e.to_string()))?;
    write_atomic(&dir.join("current.json"), &raw)?;
    Ok(path)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
