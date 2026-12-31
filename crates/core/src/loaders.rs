use crate::download::{sha1_file, write_atomic, Downloader, OnProgress, Progress};
use crate::java::hide_console;
use crate::paths::{safe_join, Paths};
use crate::platform::Target;
use crate::versions::{parse, Arguments, Library, VersionDetail};
use crate::{Error, Result};
use futures::{stream, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Fabric,
    Quilt,
    Forge,
    Neoforge,
}

const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/";
const NEO_MAVEN: &str = "https://maven.neoforged.net/releases/";
const MOJANG_MAVEN: &str = "https://libraries.minecraft.net/";

impl Loader {
    pub fn id(self) -> &'static str {
        match self {
            Loader::Fabric => "fabric",
            Loader::Quilt => "quilt",
            Loader::Forge => "forge",
            Loader::Neoforge => "neoforge",
        }
    }
    pub fn parse(s: &str) -> Option<Loader> {
        [Loader::Fabric, Loader::Quilt, Loader::Forge, Loader::Neoforge]
            .into_iter()
            .find(|l| l.id() == s)
    }
    fn meta(self) -> &'static str {
        match self {
            Loader::Quilt => "https://meta.quiltmc.org/v3/versions/loader",
            _ => "https://meta.fabricmc.net/v2/versions/loader",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    pub main_class: String,
    #[serde(default)]
    pub arguments: Arguments,
    pub minecraft_arguments: Option<String>,
    pub libraries: Vec<Library>,
}

#[derive(Deserialize)]
struct Processor {
    #[serde(default)]
    sides: Vec<String>,
    jar: String,
    classpath: Vec<String>,
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
}

/// Версії завантажувача для версії гри, від найкращої до найстарішої.
pub async fn versions(dl: &Downloader, loader: Loader, mc: &str) -> Result<Vec<String>> {
    let mut out: Vec<String> = match loader {
        Loader::Fabric | Loader::Quilt => {
            let bytes = match dl.get_bytes(&format!("{}/{mc}", loader.meta())).await {
                Err(Error::Http { status: 400 | 404, .. }) => return Ok(vec![]),
                r => r?,
            };
            let list: Vec<Value> = parse("the loader versions", &bytes)?;
            list.iter()
                .filter_map(|v| v["loader"]["version"].as_str().map(String::from))
                .collect()
        }
        Loader::Forge => {
            let url = "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
            let all: HashMap<String, Vec<String>> = parse("the Forge versions", &dl.get_bytes(url).await?)?;
            if numbers(mc) < vec![1, 6] {
                return Ok(vec![]);
            }
            all.get(mc).cloned().unwrap_or_default()
        }
        Loader::Neoforge => {
            let url = format!("{NEO_MAVEN}net/neoforged/neoforge/maven-metadata.xml");
            let xml = String::from_utf8_lossy(&dl.get_bytes(&url).await?).into_owned();
            xml.split("<version>")
                .skip(1)
                .filter_map(|s| s.split('<').next())
                .filter(|v| neo_minecraft(v).as_deref() == Some(mc))
                .map(String::from)
                .collect()
        }
    };
    let build = |v: &str| {
        let v = v.strip_prefix(&format!("{mc}-")).unwrap_or(v);
        (
            !["beta", "alpha", "pre", "rc"].iter().any(|w| v.contains(w)),
            numbers(v),
        )
    };
    out.sort_by_cached_key(|v| std::cmp::Reverse(build(v)));
    Ok(out)
}

fn numbers(v: &str) -> Vec<u32> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect()
}

fn neo_minecraft(v: &str) -> Option<String> {
    if v.contains('+') || v.starts_with("0.") {
        return None;
    }
    let n = numbers(v);
    let (a, b, c) = (*n.first()?, *n.get(1)?, *n.get(2)?);
    Some(match (a >= 26, b, c) {
        (true, b, 0) => format!("{a}.{b}"),
        (true, b, c) => format!("{a}.{b}.{c}"),
        (false, 0, _) => format!("1.{a}"),
        (false, b, _) => format!("1.{a}.{b}"),
    })
}

/// `group:artifact:version[:classifier][@ext]` → шлях у maven.
pub fn maven_path(name: &str) -> Result<String> {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coords.split(':').collect();
    if p.len() < 3 {
        return Err(Error::UnsafePath(name.into()));
    }
    let class = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Ok(format!(
        "{}/{}/{}/{}-{}{class}.{ext}",
        p[0].replace('.', "/"),
        p[1],
        p[2],
        p[1],
        p[2]
    ))
}

fn key(name: &str) -> String {
    let p: Vec<&str> = name.split('@').next().unwrap_or(name).split(':').collect();
    format!("{}:{}:{}", p[0], p.get(1).unwrap_or(&""), p.get(3).unwrap_or(&""))
}

pub struct Prepared {
    pub overlay: Overlay,
    dir: PathBuf,
    installer: Option<PathBuf>,
}

fn dir(paths: &Paths, loader: Loader, mc: &str, version: &str) -> Result<PathBuf> {
    let id = format!("{mc}-{}-{version}", loader.id());
    crate::paths::single_name(&id)?;
    Ok(paths.root.join("loaders").join(id))
}

pub async fn prepare(paths: &Paths, dl: &Downloader, loader: Loader, mc: &str, version: &str) -> Result<Prepared> {
    let dir = dir(paths, loader, mc, version)?;
    let file = dir.join("overlay.json");
    let forge = matches!(loader, Loader::Forge | Loader::Neoforge);
    let installer = forge.then(|| dir.join("installer.jar"));
    if let Ok(bytes) = std::fs::read(&file) {
        if installer.as_ref().is_none_or(|p| p.is_file()) {
            if let Some(jar) = &installer {
                extract_maven(jar, &paths.libraries())?;
            }
            return Ok(Prepared {
                overlay: parse("the loader description", &bytes)?,
                dir,
                installer,
            });
        }
    }
    let mut raw: Value = if let Some(jar) = &installer {
        let base = match loader {
            Loader::Forge => format!("{FORGE_MAVEN}net/minecraftforge/forge/{version}/forge-{version}-installer.jar"),
            _ => format!("{NEO_MAVEN}net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"),
        };
        let sha1 = remote_sha1(dl, &base).await?;
        let bytes = dl.get_bytes(&base).await?;
        if crate::download::sha1_bytes(&bytes) != sha1 {
            return Err(Error::Checksum {
                file: format!("{}-installer.jar", loader.id()),
            });
        }
        write_atomic(jar, &bytes)?;
        extract_maven(jar, &paths.libraries())?;
        let profile: Value = parse("the Forge description", &read_entry(jar, "install_profile.json")?)?;
        if let Some(info) = profile.get("versionInfo") {
            let inst = &profile["install"];
            let (from, to) = (
                inst["filePath"].as_str().unwrap_or(""),
                inst["path"].as_str().unwrap_or(""),
            );
            let path = safe_join(&paths.libraries(), &maven_path(to)?)?;
            write_atomic(&path, &read_entry(jar, from)?)?;
            let mut info = info.clone();
            for lib in info["libraries"].as_array_mut().into_iter().flatten() {
                if lib["name"] == to {
                    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                    lib["downloads"] = json!({"artifact": {"path": maven_path(to)?, "url": "",
                        "sha1": sha1_file(&path).map_err(Error::io(&path))?, "size": size}});
                }
            }
            info
        } else {
            let name = profile["json"].as_str().unwrap_or("/version.json");
            parse("the Forge description", &read_entry(jar, name.trim_start_matches('/'))?)?
        }
    } else {
        let url = format!("{}/{mc}/{version}/profile/json", loader.meta());
        parse("the loader description", &dl.get_bytes(&url).await?)?
    };
    let libs = raw["libraries"].as_array().cloned().unwrap_or_default();
    let libs: Vec<Value> = stream::iter(libs)
        .map(|l| normalize(dl, l))
        .buffered(12)
        .try_collect()
        .await?;
    raw["libraries"] = libs.into();
    let bytes = raw.to_string().into_bytes();
    let overlay = parse("the loader description", &bytes)?;
    write_atomic(&file, &bytes)?;
    Ok(Prepared {
        overlay,
        dir,
        installer,
    })
}

async fn normalize(dl: &Downloader, mut lib: Value) -> Result<Value> {
    if lib["downloads"]["artifact"].is_object() || lib["natives"].is_object() {
        return Ok(lib);
    }
    let path = maven_path(lib["name"].as_str().unwrap_or(""))?;
    let base = lib["url"].as_str().unwrap_or(MOJANG_MAVEN).to_string();
    let base = if base.contains("minecraftforge.net") {
        FORGE_MAVEN.into()
    } else {
        base.replacen("http://", "https://", 1)
    };
    let url = format!("{}/{path}", base.trim_end_matches('/'));
    let known = lib["sha1"].as_str().or(lib["checksums"][0].as_str()).map(String::from);
    let sha1 = match known {
        Some(s) => s,
        None => remote_sha1(dl, &url).await?,
    };
    let size = lib["size"].as_u64().unwrap_or(0);
    lib["downloads"] = json!({"artifact": {"path": path, "url": url, "sha1": sha1, "size": size}});
    Ok(lib)
}

async fn remote_sha1(dl: &Downloader, url: &str) -> Result<String> {
    let text = String::from_utf8_lossy(&dl.get_bytes(&format!("{url}.sha1")).await?).into_owned();
    let sha = text.split_whitespace().next().unwrap_or("").to_lowercase();
    if sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(sha)
    } else {
        Err(Error::Checksum {
            file: url.rsplit('/').next().unwrap_or("").into(),
        })
    }
}

fn archive(jar: &Path) -> Result<zip::ZipArchive<std::fs::File>> {
    let f = std::fs::File::open(jar).map_err(Error::io(jar))?;
    zip::ZipArchive::new(f).map_err(|_| Error::Archive(jar.display().to_string()))
}

pub fn read_entry(jar: &Path, name: &str) -> Result<Vec<u8>> {
    let bad = || Error::Archive(format!("{}: {name}", jar.display()));
    let mut zip = archive(jar)?;
    let mut out = Vec::new();
    zip.by_name(name)
        .map_err(|_| bad())?
        .read_to_end(&mut out)
        .map_err(|_| bad())?;
    Ok(out)
}

fn extract_maven(jar: &Path, libraries: &Path) -> Result<()> {
    let mut zip = archive(jar)?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|_| Error::Archive(jar.display().to_string()))?;
        let name = e.name().to_string();
        let Some(rel) = name.strip_prefix("maven/").filter(|r| !r.is_empty() && !e.is_dir()) else {
            continue;
        };
        let out = safe_join(libraries, rel)?;
        if std::fs::metadata(&out).is_ok_and(|m| m.len() == e.size()) {
            continue;
        }
        let mut data = Vec::new();
        e.read_to_end(&mut data).map_err(Error::io(jar))?;
        write_atomic(&out, &data)?;
    }
    Ok(())
}

impl Overlay {
    pub fn apply(&self, base: &mut VersionDetail) {
        let ours: Vec<String> = self.libraries.iter().map(|l| key(&l.name)).collect();
        base.libraries
            .retain(|l| !l.natives.is_empty() || !ours.contains(&key(&l.name)));
        let mut libs = self.libraries.clone();
        libs.append(&mut base.libraries);
        base.libraries = libs;
        base.main_class = self.main_class.clone();
        if let Some(a) = &mut base.arguments {
            a.game.extend(self.arguments.game.iter().cloned());
            a.jvm.extend(self.arguments.jvm.iter().cloned());
        } else if !self.arguments.game.is_empty() || !self.arguments.jvm.is_empty() {
            base.extra = self.arguments.clone();
        }
        if self.minecraft_arguments.is_some() {
            base.minecraft_arguments = self.minecraft_arguments.clone();
        }
    }
}

impl Prepared {
    /// Бібліотеки, потрібні лише інсталятору Forge.
    pub fn tool_libraries(&self) -> Result<Vec<Library>> {
        let Some(jar) = self
            .installer
            .as_ref()
            .filter(|_| !self.dir.join("processed").is_file())
        else {
            return Ok(vec![]);
        };
        let p: Value = parse("the Forge description", &read_entry(jar, "install_profile.json")?)?;
        if p.get("versionInfo").is_some() {
            return Ok(vec![]);
        }
        serde_json::from_value(p["libraries"].clone()).map_err(|source| Error::Parse {
            what: "the Forge description".into(),
            source,
        })
    }

    pub async fn process(
        &self,
        paths: &Paths,
        java: &Path,
        mc: &str,
        jar: &Path,
        target: &Target,
        progress: &OnProgress,
    ) -> Result<()> {
        let marker = self.dir.join("processed");
        let Some(installer) = self.installer.as_ref().filter(|_| !marker.is_file()) else {
            return Ok(());
        };
        let p: Value = parse("the Forge description", &read_entry(installer, "install_profile.json")?)?;
        let steps: Vec<Processor> = match p.get("processors") {
            Some(v) => serde_json::from_value(v.clone()).map_err(|source| Error::Parse {
                what: "the Forge description".into(),
                source,
            })?,
            None => vec![],
        };
        let steps: Vec<_> = steps
            .into_iter()
            .filter(|s| s.sides.is_empty() || s.sides.iter().any(|s| s == "client"))
            .collect();
        let libs = paths.libraries();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let artifact = |n: &str| Ok::<_, Error>(s(&safe_join(&libs, &maven_path(n)?)?));
        let mut vars = HashMap::from([
            ("SIDE".to_string(), "client".to_string()),
            ("MINECRAFT_JAR".into(), s(jar)),
            ("MINECRAFT_VERSION".into(), mc.into()),
            ("ROOT".into(), s(&paths.root)),
            ("INSTALLER".into(), s(installer)),
            ("LIBRARY_DIR".into(), s(&libs)),
        ]);
        for (k, v) in p["data"].as_object().into_iter().flatten() {
            let v = v["client"].as_str().unwrap_or("");
            let value = if let Some(n) = v.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                artifact(n)?
            } else if let Some(n) = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
                n.into()
            } else {
                let rel = v.trim_start_matches('/');
                let out = safe_join(&self.dir, rel)?;
                write_atomic(&out, &read_entry(installer, rel)?)?;
                s(&out)
            };
            vars.insert(k.clone(), value);
        }
        let fill = |a: &str| -> Result<String> {
            if let Some(n) = a.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                return artifact(n);
            }
            let mut a = a.to_string();
            for (k, v) in &vars {
                a = a.replace(&format!("{{{k}}}"), v);
            }
            Ok(a.trim_matches('\'').to_string())
        };
        let total = steps.len() as u64;
        for (i, step) in steps.iter().enumerate() {
            progress(Progress {
                stage: "Preparing the mod loader".into(),
                done_files: i as u64,
                total_files: total,
                done_bytes: i as u64,
                total_bytes: 0,
            });
            let mut outputs = Vec::new();
            for (f, h) in &step.outputs {
                outputs.push((fill(f)?, fill(h)?));
            }
            let ready =
                |outs: &[(String, String)]| outs.iter().all(|(f, h)| sha1_file(Path::new(f)).is_ok_and(|x| x == *h));
            if !outputs.is_empty() && ready(&outputs) {
                continue;
            }
            let tool = artifact(&step.jar)?;
            let manifest = String::from_utf8_lossy(&read_entry(Path::new(&tool), "META-INF/MANIFEST.MF")?)
                .replace("\r\n ", "")
                .replace("\n ", "");
            let main = manifest
                .lines()
                .find_map(|l| l.strip_prefix("Main-Class:"))
                .map(str::trim)
                .ok_or_else(|| Error::Archive(tool.clone()))?;
            let mut cp = vec![tool.clone()];
            for c in &step.classpath {
                cp.push(artifact(c)?);
            }
            let args: Vec<String> = step.args.iter().map(|a| fill(a)).collect::<Result<_>>()?;
            let mut cmd = tokio::process::Command::new(java);
            cmd.arg("-cp")
                .arg(cp.join(target.classpath_separator()))
                .arg(main)
                .args(&args)
                .current_dir(&self.dir)
                .stdin(std::process::Stdio::null())
                .kill_on_drop(true);
            for v in ["_JAVA_OPTIONS", "JDK_JAVA_OPTIONS"] {
                cmd.env_remove(v);
            }
            hide_console(&mut cmd);
            let out = cmd.output().await.map_err(Error::io(java))?;
            if !out.status.success() || !ready(&outputs) {
                let text = String::from_utf8_lossy(if out.stderr.is_empty() {
                    &out.stdout
                } else {
                    &out.stderr
                })
                .into_owned();
                let tail: Vec<&str> = text.lines().rev().take(6).collect();
                return Err(Error::Other(format!(
                    "Could not install the mod loader: {}",
                    tail.into_iter().rev().collect::<Vec<_>>().join("\n")
                )));
            }
        }
        write_atomic(&marker, b"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_and_neoforge_names() {
        assert_eq!(maven_path("a.b:c:1:x@zip").unwrap(), "a/b/c/1/c-1-x.zip");
        assert!(maven_path("a:b").is_err());
        for (v, mc) in [
            ("21.1.269", "1.21.1"),
            ("21.0.10-beta", "1.21"),
            ("20.4.1", "1.20.4"),
            ("26.4.1.7-beta", "26.4.1"),
            ("26.1.0.3", "26.1"),
        ] {
            assert_eq!(neo_minecraft(v).as_deref(), Some(mc));
        }
        assert_eq!(neo_minecraft("26.1.0.0-alpha.1+snapshot-1"), None);
    }
}
