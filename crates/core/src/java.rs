use crate::download::{sha1_bytes, write_atomic, Check, Downloader, FileTask, OnProgress};
use crate::paths::{java_executable, link_stays_inside, safe_join, Paths};
use crate::platform::{Arch, Os, Target};
use crate::versions::{parse, JavaVersion, RemoteFile};
use crate::{Error, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const RUNTIME_INDEX_URL: &str = "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

type RuntimeIndex = HashMap<String, HashMap<String, Vec<RuntimeEntry>>>;

#[derive(Deserialize)]
struct RuntimeEntry {
    manifest: RemoteFile,
}

#[derive(Deserialize)]
struct RuntimeManifest {
    files: BTreeMap<String, RuntimeFile>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum RuntimeFile {
    Directory,
    File {
        #[serde(default)]
        executable: bool,
        downloads: RuntimeDownloads,
    },
    Link {
        target: String,
    },
}

#[derive(Deserialize)]
struct RuntimeDownloads {
    raw: RemoteFile,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JavaInfo {
    pub major: u32,
    pub arch: Option<Arch>,
    pub arch_name: String,
}

/// Порядок: шлях із налаштувань → Java від Mojang → відповідна системна Java.
pub async fn ensure(
    paths: &Paths,
    dl: &Downloader,
    index_url: &str,
    need: &JavaVersion,
    target: &Target,
    custom: Option<&str>,
    check: Check,
    progress: &OnProgress,
) -> Result<PathBuf> {
    if let Some(custom) = custom {
        let path = PathBuf::from(custom);
        let info = probe(&path).await?;
        if info.major != need.major_version {
            return Err(Error::JavaVersion {
                found: info.major,
                need: need.major_version,
            });
        }
        if info.arch != Some(target.arch) {
            return Err(Error::JavaArch {
                found: info.arch_name,
                need: target.arch.label().into(),
            });
        }
        return Ok(path);
    }
    match managed(paths, dl, index_url, need, target, check, progress).await {
        Ok(path) => Ok(path),
        Err(e) if e.is_connectivity() || matches!(e, Error::NoJavaRuntime { .. }) => {
            match find_system(need.major_version, target).await {
                Some(path) => Ok(path),
                None => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

async fn managed(
    paths: &Paths,
    dl: &Downloader,
    index_url: &str,
    need: &JavaVersion,
    target: &Target,
    check: Check,
    progress: &OnProgress,
) -> Result<PathBuf> {
    let missing = || Error::NoJavaRuntime {
        component: need.component.clone(),
        major: need.major_version,
    };
    let key = target.runtime_key().ok_or_else(missing)?;
    let dir = paths.runtime_dir(key, &need.component)?;
    let saved = dir.with_extension("json");

    // Збережений маніфест означає, що Java вже встановлено повністю.
    let local = std::fs::read(&saved).ok();
    let bytes = match local {
        Some(bytes) if check == Check::Quick => bytes,
        local => match remote_manifest(paths, dl, index_url, key, need).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Err(missing()),
            Err(e) => local.ok_or(e)?,
        },
    };
    let manifest: RuntimeManifest = parse("список файлів Java", &bytes)?;

    let mut tasks = Vec::new();
    let mut links = Vec::new();
    for (name, file) in &manifest.files {
        let path = safe_join(&dir, name)?;
        match file {
            RuntimeFile::Directory => {
                std::fs::create_dir_all(&path).map_err(Error::io(&path))?;
            }
            RuntimeFile::File {
                executable,
                downloads,
            } => tasks.push(FileTask {
                url: downloads.raw.url.clone(),
                sha1: downloads.raw.sha1.clone(),
                size: downloads.raw.size,
                executable: *executable,
                path,
            }),
            RuntimeFile::Link { target } => {
                if !link_stays_inside(name, target) {
                    return Err(Error::UnsafePath(target.clone()));
                }
                links.push((path, target));
            }
        }
    }
    let stage = format!("Java {}", need.major_version);
    dl.ensure(&stage, tasks, check, progress).await?;
    for (path, target) in links {
        create_link(&path, target)?;
    }
    write_atomic(&saved, &bytes)?;
    Ok(java_executable(&dir, target.os))
}

async fn remote_manifest(
    paths: &Paths,
    dl: &Downloader,
    index_url: &str,
    key: &str,
    need: &JavaVersion,
) -> Result<Option<Vec<u8>>> {
    let cache = paths.java_index_cache();
    let bytes = match dl.get_bytes(index_url).await {
        Ok(b) => b,
        Err(e) => std::fs::read(&cache).map_err(|_| e)?,
    };
    let index: RuntimeIndex = parse("список Java від Mojang", &bytes)?;
    write_atomic(&cache, &bytes)?;
    let entry = index
        .get(key)
        .and_then(|p| p.get(&need.component))
        .and_then(|v| v.first());
    let Some(entry) = entry else { return Ok(None) };
    let manifest = dl.get_bytes(&entry.manifest.url).await?;
    if sha1_bytes(&manifest) != entry.manifest.sha1 {
        return Err(Error::Checksum {
            file: format!("{}.json", need.component),
        });
    }
    Ok(Some(manifest))
}

fn create_link(path: &Path, target: &str) -> Result<()> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, path).map_err(Error::io(path))?;
    #[cfg(not(unix))]
    let _ = target;
    Ok(())
}

/// Запускає Java й читає її версію та архітектуру.
pub async fn probe(path: &Path) -> Result<JavaInfo> {
    let broken = |reason: String| Error::JavaBroken {
        path: path.display().to_string(),
        reason,
    };
    let mut cmd = tokio::process::Command::new(path);
    cmd.args(["-XshowSettings:properties", "-version"])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    hide_console(&mut cmd);
    let run = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output());
    let out = run
        .await
        .map_err(|_| broken("немає відповіді".into()))?
        .map_err(|e| broken(e.to_string()))?;
    parse_properties(&String::from_utf8_lossy(&out.stderr))
        .ok_or_else(|| broken("це не схоже на Java".into()))
}

fn parse_properties(text: &str) -> Option<JavaInfo> {
    let prop = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().to_string())
        })
    };
    let version = prop("java.version")?;
    let arch_name = prop("os.arch").unwrap_or_default();
    Some(JavaInfo {
        major: major(&version)?,
        arch: Arch::parse(&arch_name),
        arch_name,
    })
}

fn major(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '-', '+']);
    match parts.next()?.parse().ok()? {
        1 => parts.next()?.parse().ok(),
        n => Some(n),
    }
}

async fn find_system(need: u32, target: &Target) -> Option<PathBuf> {
    for path in candidates(target.os) {
        if let Ok(info) = probe(&path).await {
            if info.major == need && info.arch == Some(target.arch) {
                return Some(path);
            }
        }
    }
    None
}

fn candidates(os: Os) -> Vec<PathBuf> {
    let exe = if os == Os::Windows {
        "java.exe"
    } else {
        "java"
    };
    let mut out = Vec::new();
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        out.push(PathBuf::from(home).join("bin").join(exe));
    }
    if let Some(path) = std::env::var_os("PATH") {
        out.extend(std::env::split_paths(&path).map(|d| d.join(exe)));
    }
    let (roots, suffix): (&[&str], &str) = match os {
        Os::Macos => (&["/Library/Java/JavaVirtualMachines"], "Contents/Home/bin"),
        Os::Windows => (
            &[
                "C:\\Program Files\\Java",
                "C:\\Program Files\\Eclipse Adoptium",
            ],
            "bin",
        ),
        Os::Linux => (&["/usr/lib/jvm"], "bin"),
    };
    for root in roots {
        if let Ok(dirs) = std::fs::read_dir(root) {
            out.extend(dirs.flatten().map(|d| d.path().join(suffix).join(exe)));
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| {
        // На macOS /usr/bin/java без встановленої Java відкриває системне вікно.
        let stub = os == Os::Macos && p == Path::new("/usr/bin/java");
        !stub && p.is_file() && seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
    });
    out
}

/// На Windows не показувати чорне вікно консолі.
pub(crate) fn hide_console(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let _ = cmd;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_java_properties() {
        let j8 = "    java.version = 1.8.0_402\n    os.arch = x86_64\n";
        let j21 = "    java.version = 21.0.3\n    os.arch = aarch64\n";
        assert_eq!(parse_properties(j8).unwrap().major, 8);
        let i = parse_properties(j21).unwrap();
        assert_eq!((i.major, i.arch), (21, Some(Arch::Arm64)));
        assert_eq!(major("25-ea"), Some(25));
        assert!(parse_properties("nope").is_none());
    }
}
