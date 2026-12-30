use crate::platform::{Arch, Os, Target};
use crate::{Error, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------- Список версій ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub latest: Latest,
    pub versions: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: String,
    pub release_time: String,
}

// ---------- Опис однієї версії ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionDetail {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub main_class: String,
    /// Формат до 1.12.2 включно.
    pub minecraft_arguments: Option<String>,
    /// Формат від 1.13.
    pub arguments: Option<Arguments>,
    pub libraries: Vec<Library>,
    pub asset_index: AssetIndexRef,
    pub assets: String,
    pub downloads: ClientDownloads,
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
    /// Аргументи завантажувача модів для версій зі старим форматом.
    #[serde(skip)]
    pub extra: Arguments,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Arguments {
    pub game: Vec<Argument>,
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional { rules: Vec<Rule>, value: OneOrMany },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: HashMap<String, bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub version: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub natives: HashMap<String, String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub extract: Extract,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<LibraryFile>,
    #[serde(default)]
    pub classifiers: HashMap<String, LibraryFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryFile {
    pub path: String,
    #[serde(flatten)]
    pub file: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteFile {
    #[serde(default)]
    pub url: String,
    pub sha1: String,
    /// 0 — розмір невідомий.
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    #[serde(flatten)]
    pub file: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClientDownloads {
    pub client: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    #[serde(flatten)]
    pub file: RemoteFile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndex {
    pub objects: HashMap<String, AssetObject>,
    /// До 1.7.2 гра читає ресурси за справжніми іменами.
    #[serde(default)]
    pub r#virtual: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

pub fn parse<T: serde::de::DeserializeOwned>(what: &str, bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|source| Error::Parse {
        what: what.to_string(),
        source,
    })
}

// ---------- Правила ----------

impl Rule {
    fn matches(&self, t: &Target) -> bool {
        // Додаткових можливостей (демо, quickPlay, власна роздільність) поки не вмикаємо.
        if self.features.values().any(|wanted| *wanted) {
            return false;
        }
        let Some(os) = &self.os else { return true };
        let name = os.name.as_deref().map_or(true, |n| n == t.mojang_os());
        let arch = os.arch.as_deref().map_or(true, |a| Arch::parse(a) == Some(t.arch));
        let version = os
            .version
            .as_deref()
            .map_or(true, |v| Regex::new(v).is_ok_and(|re| re.is_match(&t.os_version)));
        name && arch && version
    }
}

/// Перемагає останнє правило, що підійшло; без правил — дозволено.
pub fn allowed(rules: &[Rule], t: &Target) -> bool {
    rules.is_empty()
        || rules
            .iter()
            .rev()
            .find(|r| r.matches(t))
            .is_some_and(|r| r.action == "allow")
}

pub fn select_args(args: &[Argument], t: &Target) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Argument::Plain(s) => out.push(s.clone()),
            Argument::Conditional { rules, value } if allowed(rules, t) => match value {
                OneOrMany::One(s) => out.push(s.clone()),
                OneOrMany::Many(v) => out.extend(v.iter().cloned()),
            },
            _ => {}
        }
    }
    out
}

// ---------- Бібліотеки ----------

pub struct NativeArchive<'a> {
    pub file: &'a LibraryFile,
    pub exclude: &'a [String],
}

impl VersionDetail {
    pub fn java(&self) -> JavaVersion {
        self.java_version.clone().unwrap_or(JavaVersion {
            component: "jre-legacy".into(),
            major_version: 8,
        })
    }

    /// Версії до 1.19 не мають бібліотек для ARM, тож на Apple Silicon
    /// (через Rosetta 2) і Windows ARM (через емуляцію) їм потрібна x64 Java.
    pub fn game_target(&self, host: &Target) -> Target {
        let marker = match (host.os, host.arch) {
            (Os::Macos, Arch::Arm64) => "natives-macos-arm64",
            (Os::Windows, Arch::Arm64) => "natives-windows-arm64",
            _ => return host.clone(),
        };
        let mut t = host.clone();
        if !self.libraries.iter().any(|l| l.name.contains(marker)) {
            t.arch = Arch::X64;
        }
        t
    }

    pub fn classpath_libraries<'a>(&'a self, t: &'a Target) -> impl Iterator<Item = &'a LibraryFile> {
        self.libraries
            .iter()
            .filter(|l| allowed(&l.rules, t))
            .filter_map(|l| l.downloads.as_ref()?.artifact.as_ref())
    }

    /// Архіви з нативними бібліотеками старого формату, які треба розпакувати.
    pub fn native_archives<'a>(&'a self, t: &'a Target) -> impl Iterator<Item = NativeArchive<'a>> {
        let bits = if t.arch == Arch::X86 { "32" } else { "64" };
        self.libraries
            .iter()
            .filter(|l| allowed(&l.rules, t))
            .filter_map(move |l| {
                let key = l.natives.get(t.mojang_os())?.replace("${arch}", bits);
                Some(NativeArchive {
                    file: l.downloads.as_ref()?.classifiers.get(&key)?,
                    exclude: &l.extract.exclude,
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(os: Os, arch: Arch, v: &str) -> Target {
        Target {
            os,
            arch,
            os_version: v.into(),
        }
    }
    fn rules(json: &str) -> Vec<Rule> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn rule_order_and_os() {
        let r = rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#);
        assert!(allowed(&r, &target(Os::Linux, Arch::X64, "6")));
        assert!(!allowed(&r, &target(Os::Macos, Arch::Arm64, "15.1")));
        assert!(allowed(&[], &target(Os::Macos, Arch::Arm64, "15.1")));
    }

    #[test]
    fn rule_version_arch_features() {
        let old_mac = rules(r#"[{"action":"allow","os":{"name":"osx","version":"^10\\.5\\.\\d$"}}]"#);
        assert!(allowed(&old_mac, &target(Os::Macos, Arch::X64, "10.5.8")));
        assert!(!allowed(&old_mac, &target(Os::Macos, Arch::X64, "14.2.1")));
        let x86 = rules(r#"[{"action":"allow","os":{"arch":"x86"}}]"#);
        assert!(!allowed(&x86, &target(Os::Windows, Arch::X64, "10")));
        assert!(allowed(&x86, &target(Os::Windows, Arch::X86, "10")));
        let demo = rules(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#);
        assert!(!allowed(&demo, &target(Os::Linux, Arch::X64, "")));
    }
}
