use crate::download::{sha1_file, Check, Downloader, FileTask, OnProgress};
use crate::instances::{new_id, Instance};
use crate::loaders::{self, Loader};
use crate::packs::Added;
use crate::paths::{safe_join, single_name, Paths};
use crate::settings::Store;
use crate::versions::parse;
use crate::{Error, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::path::Path;

pub const API: &str = "https://api.modrinth.com/v2";
pub const CUSTOM_SKIN_LOADER: &str = "customskinloader";
const HOSTS: [&str; 4] = [
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mod,
    Resourcepack,
    Shader,
    Modpack,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::Resourcepack => "resourcepack",
            Kind::Shader => "shader",
            Kind::Modpack => "modpack",
        }
    }
    pub fn dir(self) -> &'static str {
        match self {
            Kind::Resourcepack => "resourcepacks",
            Kind::Shader => "shaderpacks",
            _ => "mods",
        }
    }
    fn parse(s: &str) -> Kind {
        [Kind::Resourcepack, Kind::Shader, Kind::Modpack]
            .into_iter()
            .find(|k| k.id() == s)
            .unwrap_or(Kind::Mod)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Hit {
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Found {
    #[serde(rename(deserialize = "total_hits"))]
    pub total: u64,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Version {
    id: String,
    pub(crate) project_id: String,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    files: Vec<VersionFile>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
struct VersionFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    size: u64,
    hashes: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Dependency {
    version_id: Option<String>,
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub project_id: String,
    pub version_id: String,
    pub title: String,
    pub kind: Kind,
    pub file: String,
    pub sha1: String,
    pub url: String,
    pub size: u64,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub project_id: Option<String>,
    pub title: String,
    pub kind: Kind,
    pub file: String,
    pub enabled: bool,
    /// `None` — ще не питали; порожній рядок — іконки немає.
    pub icon_url: Option<String>,
    #[serde(skip)]
    pub sha1: String,
    /// [`Instance::target`] на час встановлення.
    #[serde(skip)]
    pub target: Option<String>,
}

impl Version {
    /// Обов'язкові залежності: проєкт і версія, якщо їх названо.
    pub(crate) fn required(&self) -> impl Iterator<Item = (Option<&String>, Option<&String>)> {
        self.dependencies
            .iter()
            .filter(|d| d.dependency_type == "required")
            .map(|d| (d.project_id.as_ref(), d.version_id.as_ref()))
    }
    pub(crate) fn suits(&self, inst: &Instance) -> bool {
        let ids = loader_ids(inst.loader);
        self.game_versions.contains(&inst.version_id) && self.loaders.iter().any(|l| ids.contains(&l.as_str()))
    }
    /// Ця збірка на місце `e`.
    pub(crate) fn item(&self, e: &Entry) -> Option<Item> {
        let f = self.file()?;
        single_name(&f.filename).ok()?;
        Some(Item {
            project_id: self.project_id.clone(),
            version_id: self.id.clone(),
            title: e.title.clone(),
            kind: e.kind,
            file: f.filename.clone(),
            sha1: f.hashes.get("sha1")?.clone(),
            url: f.url.clone(),
            size: f.size,
            icon: e.icon_url.clone(),
        })
    }
    fn file(&self) -> Option<&VersionFile> {
        self.files.iter().find(|f| f.primary).or(self.files.first())
    }
}

fn enc(v: &Value) -> String {
    v.to_string()
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub(crate) async fn versions_by_hash(dl: &Downloader, hashes: &[String]) -> Result<HashMap<String, Version>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let body = json!({"hashes": hashes, "algorithm": "sha1"});
    let (status, bytes) = dl.post_json(&format!("{API}/version_files"), &body).await?;
    if status != 200 {
        return Err(Error::Http {
            host: "api.modrinth.com".into(),
            status,
        });
    }
    parse("the mod files", &bytes)
}

fn loader_ids(l: Option<Loader>) -> Vec<&'static str> {
    match l {
        Some(Loader::Quilt) => vec!["quilt", "fabric"],
        Some(l) => vec![l.id()],
        None => vec![],
    }
}

pub async fn search(
    dl: &Downloader,
    kind: Kind,
    query: &str,
    categories: &[String],
    inst: Option<&Instance>,
    offset: u32,
) -> Result<Found> {
    let mut facets = vec![vec![format!("project_type:{}", kind.id())]];
    facets.extend(categories.iter().map(|c| vec![format!("categories:{c}")]));
    if let Some(i) = inst {
        facets.push(vec![format!("versions:{}", i.version_id)]);
        if kind == Kind::Mod || (kind == Kind::Modpack && i.loader.is_some()) {
            facets.push(loader_ids(i.loader).iter().map(|l| format!("categories:{l}")).collect());
        }
    }
    let q = enc(&json!(query))
        .trim_start_matches("%22")
        .trim_end_matches("%22")
        .to_string();
    let url = format!(
        "{API}/search?limit=20&offset={offset}&query={q}&facets={}",
        enc(&json!(facets))
    );
    parse("the Modrinth response", &dl.get_bytes(&url).await?)
}

pub(crate) async fn best(dl: &Downloader, project: &str, kind: Kind, inst: &Instance) -> Result<Option<Version>> {
    let mut url = format!(
        "{API}/project/{project}/version?game_versions={}",
        enc(&json!([inst.version_id]))
    );
    if kind == Kind::Mod {
        url += &format!("&loaders={}", enc(&json!(loader_ids(inst.loader))));
    }
    let list: Vec<Version> = parse("the mod versions", &dl.get_bytes(&url).await?)?;
    Ok(list
        .iter()
        .find(|v| v.version_type == "release")
        .or(list.first())
        .cloned())
}

/// Мод разом з усіма обов'язковими залежностями, яких ще немає в профілі.
pub async fn plan(
    dl: &Downloader,
    inst: &Instance,
    have: &HashSet<String>,
    project: &str,
    kind: Kind,
) -> Result<Vec<Item>> {
    if kind == Kind::Mod && inst.loader.is_none() {
        return Err(Error::Other(
            "Profile mods need Fabric, Quilt, Forge or NeoForge.".into(),
        ));
    }
    let mut seen = HashSet::new();
    let mut queue = VecDeque::from([(project.to_string(), None::<String>, kind)]);
    let mut out: Vec<Item> = Vec::new();
    while let Some((id, version, kind)) = queue.pop_front() {
        if !seen.insert(id.clone()) || (id != project && have.contains(&id)) {
            continue;
        }
        let pinned = match &version {
            Some(v) => Some(parse::<Version>(
                "the mod version",
                &dl.get_bytes(&format!("{API}/version/{v}")).await?,
            )?),
            None => None,
        };
        // Названа автором збірка буває для іншої версії гри.
        let id = pinned.as_ref().map_or(id, |v| v.project_id.clone());
        let v = match pinned.filter(|v| v.suits(inst)) {
            Some(v) => v,
            None => best(dl, &id, kind, inst).await?.ok_or_else(|| {
                Error::Other(format!(
                    "There is no build of “{id}” for {} {}.",
                    inst.loader.map_or("", |l| l.id()),
                    inst.version_id
                ))
            })?,
        };
        seen.insert(v.project_id.clone());
        let f = v
            .file()
            .ok_or_else(|| Error::Other("This version has no file.".into()))?;
        single_name(&f.filename)?;
        let sha1 = f.hashes.get("sha1").cloned().ok_or(Error::Checksum {
            file: f.filename.clone(),
        })?;
        for d in &v.dependencies {
            if d.dependency_type != "required" {
                continue;
            }
            match (&d.project_id, &d.version_id) {
                (Some(p), ver) => queue.push_back((p.clone(), ver.clone(), Kind::Mod)),
                (None, Some(ver)) => queue.push_back((ver.clone(), Some(ver.clone()), Kind::Mod)),
                _ => {}
            }
        }
        if out.iter().any(|i| i.project_id == v.project_id) {
            continue;
        }
        out.push(Item {
            project_id: v.project_id.clone(),
            version_id: v.id.clone(),
            title: f.filename.clone(),
            kind,
            file: f.filename.clone(),
            sha1,
            url: f.url.clone(),
            size: f.size,
            icon: None,
        });
    }
    titles(dl, &mut out).await?;
    Ok(out)
}

pub(crate) async fn titles(dl: &Downloader, items: &mut [Item]) -> Result<()> {
    for chunk in items.chunks_mut(100) {
        let ids: Vec<_> = chunk
            .iter()
            .map(|i| i.project_id.as_str())
            .filter(|i| !i.is_empty())
            .collect();
        if ids.is_empty() {
            continue;
        }
        let list: Vec<Value> = parse(
            "the mod names",
            &dl.get_bytes(&format!("{API}/projects?ids={}", enc(&json!(ids))))
                .await?,
        )?;
        for i in chunk.iter_mut() {
            if let Some(p) = list.iter().find(|p| p["id"] == i.project_id.as_str()) {
                i.title = p["title"].as_str().unwrap_or(&i.title).into();
                i.icon = Some(p["icon_url"].as_str().unwrap_or_default().into());
                i.kind = Kind::parse(p["project_type"].as_str().unwrap_or("mod"));
            }
        }
    }
    Ok(())
}

/// Іконки для модів, установлених до того, як лаунчер почав їх зберігати.
pub async fn icons(dl: &Downloader, ids: &[String]) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for chunk in ids.chunks(100) {
        let url = format!("{API}/projects?ids={}", enc(&json!(chunk)));
        let list: Vec<Value> = parse("the mod icons", &dl.get_bytes(&url).await?)?;
        out.extend(chunk.iter().map(|id| {
            let p = list.iter().find(|p| p["id"] == id.as_str());
            (
                id.clone(),
                p.and_then(|p| p["icon_url"].as_str()).unwrap_or_default().to_string(),
            )
        }));
    }
    Ok(out)
}

/// Спершу все завантажує збоку: скасування не лишає в профілі двох версій одного мода.
pub async fn fetch(dl: &Downloader, game_dir: &Path, items: &[Item], progress: &OnProgress) -> Result<()> {
    let temp = Temp(game_dir.join(format!(".new-{}", new_id())));
    let place = |root: &Path, i: &Item| safe_join(&root.join(i.kind.dir()), &i.file);
    let tasks = items
        .iter()
        .map(|i| {
            Ok(FileTask {
                url: i.url.clone(),
                path: place(&temp.0, i)?,
                sha1: i.sha1.clone(),
                size: i.size,
                executable: false,
            })
        })
        .collect::<Result<_>>()?;
    dl.ensure("Mods", tasks, Check::Full, progress).await?;
    for i in items {
        let (from, to) = (place(&temp.0, i)?, place(game_dir, i)?);
        if !from.exists() {
            continue; // той самий файл двічі у списку
        }
        std::fs::create_dir_all(game_dir.join(i.kind.dir())).map_err(Error::io(&to))?;
        std::fs::rename(&from, &to).map_err(Error::io(&to))?;
    }
    Ok(())
}

/// Найновіша збірка для версії профілю за sha1 наявного файлу.
pub(crate) async fn latest(
    dl: &Downloader,
    inst: &Instance,
    hashes: &[String],
    extra: &[&'static str],
) -> Result<HashMap<String, Version>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let loaders = [&loader_ids(inst.loader)[..], extra].concat();
    let body = json!({"hashes": hashes, "algorithm": "sha1", "loaders": loaders, "game_versions": [inst.version_id]});
    let (status, bytes) = dl.post_json(&format!("{API}/version_files/update"), &body).await?;
    if status != 200 {
        return Err(Error::Http {
            host: "api.modrinth.com".into(),
            status,
        });
    }
    parse("the mod updates", &bytes)
}

pub async fn updates(dl: &Downloader, inst: &Instance, entries: &[Entry]) -> Result<Vec<Item>> {
    let hashes: Vec<_> = entries
        .iter()
        .filter(|e| e.project_id.is_some() && e.enabled)
        .map(|e| e.sha1.clone())
        .collect();
    let map = latest(dl, inst, &hashes, &["minecraft", "iris", "optifine"]).await?;
    Ok(entries
        .iter()
        .filter_map(|e| map.get(&e.sha1)?.item(e))
        .filter(|i| entries.iter().all(|e| e.sha1 != i.sha1))
        .collect())
}

impl Store {
    pub fn put_content(&self, game_dir: &Path, instance: &str, items: &[Item]) -> Result<()> {
        for i in items.iter().filter(|i| !i.project_id.is_empty()) {
            let old: Vec<String> = self
                .db
                .prepare("SELECT file FROM content WHERE instance_id = ?1 AND project_id = ?2")?
                .query_map([instance, &i.project_id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for f in old.iter().filter(|f| **f != i.file) {
                let _ = std::fs::remove_file(game_dir.join(i.kind.dir()).join(f));
            }
            self.db.execute(
                "INSERT OR REPLACE INTO content (instance_id, project_id, version_id, title, kind, file, sha1, icon, pack, target)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                   (SELECT pack FROM content WHERE instance_id = ?1 AND project_id = ?2),
                   (SELECT version_id || ' ' || COALESCE(loader, '') FROM instances WHERE id = ?1))",
                params![
                    instance,
                    i.project_id,
                    i.version_id,
                    i.title,
                    i.kind.id(),
                    i.file,
                    i.sha1,
                    i.icon
                ],
            )?;
        }
        Ok(())
    }

    /// Те, що справді лежить у папках профілю, з назвами з бази.
    pub fn content(&self, game_dir: &Path, instance: &str) -> Result<Vec<Entry>> {
        type Known = (String, String, String, Option<String>, Option<String>);
        let known: HashMap<String, Known> = self
            .db
            .prepare("SELECT file, project_id, title, sha1, icon, target FROM content WHERE instance_id = ?1")?
            .query_map([instance], |r| {
                Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::new();
        for kind in [Kind::Mod, Kind::Resourcepack, Kind::Shader] {
            let Ok(dir) = std::fs::read_dir(game_dir.join(kind.dir())) else {
                continue;
            };
            for e in dir.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let file = name.strip_suffix(".disabled").unwrap_or(&name).to_string();
                if !(file.ends_with(".jar") || file.ends_with(".zip")) {
                    continue;
                }
                let info = known.get(&file).cloned();
                out.push(Entry {
                    enabled: file == name,
                    project_id: info.as_ref().map(|i| i.0.clone()),
                    title: info.as_ref().map_or_else(|| file.clone(), |i| i.1.clone()),
                    icon_url: info.as_ref().and_then(|i| i.3.clone()),
                    target: info.as_ref().and_then(|i| i.4.clone()),
                    sha1: info.map(|i| i.2).unwrap_or_default(),
                    kind,
                    file,
                });
            }
        }
        out.sort_by_key(|e| (e.kind.id(), e.title.to_lowercase()));
        Ok(out)
    }

    pub fn set_icons(&self, icons: &[(String, String)]) -> Result<()> {
        for (id, url) in icons {
            self.db
                .execute("UPDATE content SET icon = ?2 WHERE project_id = ?1", [id, url])?;
        }
        Ok(())
    }

    pub fn remove_content(&self, game_dir: &Path, instance: &str, kind: Kind, file: &str) -> Result<()> {
        single_name(file)?;
        for name in [file.to_string(), format!("{file}.disabled")] {
            let p = game_dir.join(kind.dir()).join(name);
            if p.is_file() {
                std::fs::remove_file(&p).map_err(Error::io(&p))?;
            }
        }
        self.db.execute(
            "DELETE FROM content WHERE instance_id = ?1 AND file = ?2",
            [instance, file],
        )?;
        Ok(())
    }
}

pub fn toggle(game_dir: &Path, kind: Kind, file: &str, enabled: bool) -> Result<()> {
    single_name(file)?;
    let dir = game_dir.join(kind.dir());
    let (on, off) = (dir.join(file), dir.join(format!("{file}.disabled")));
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    std::fs::rename(&from, &to).map_err(Error::io(&from))
}

pub fn add_file(game_dir: &Path, path: &Path) -> Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    single_name(&name)?;
    let kind = if name.ends_with(".jar") {
        Kind::Mod
    } else if name.ends_with(".zip") {
        let f = std::fs::File::open(path).map_err(Error::io(path))?;
        let mut z = zip::ZipArchive::new(f).map_err(|_| Error::Archive(name.clone()))?;
        let shader = (0..z.len()).any(|i| z.by_index(i).is_ok_and(|e| e.name().starts_with("shaders/")));
        if shader {
            Kind::Shader
        } else {
            Kind::Resourcepack
        }
    } else {
        return Err(Error::Other("Only .jar and .zip files are supported.".into()));
    };
    let to = game_dir.join(kind.dir());
    std::fs::create_dir_all(&to).map_err(Error::io(&to))?;
    std::fs::copy(path, to.join(&name)).map_err(Error::io(path))?;
    Ok(())
}

// ---------- Модпаки .mrpack ----------

#[derive(Deserialize)]
struct Pack {
    name: String,
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: HashMap<String, String>,
    downloads: Vec<String>,
    file_size: u64,
}

/// Файли з `overrides`, а поверх них — із `client-overrides`.
fn overrides(zip: &mut zip::ZipArchive<std::io::Cursor<Vec<u8>>>) -> Result<BTreeMap<String, Vec<u8>>> {
    let bad = |_| Error::Archive("modpack".into());
    let mut out = BTreeMap::new();
    for prefix in ["overrides/", "client-overrides/"] {
        for i in 0..zip.len() {
            let mut e = zip.by_index(i).map_err(|_| Error::Archive("modpack".into()))?;
            let name = e.name().to_string();
            let Some(rel) = name.strip_prefix(prefix).filter(|r| !r.is_empty() && !e.is_dir()) else {
                continue;
            };
            let mut data = Vec::new();
            e.read_to_end(&mut data).map_err(bad)?;
            out.insert(rel.to_string(), data);
        }
    }
    Ok(out)
}

/// Власні файли модпака для версії профілю; `None`, якщо такої збірки немає.
pub(crate) async fn pack_overrides(
    dl: &Downloader,
    project: &str,
    inst: &Instance,
) -> Result<Option<BTreeMap<String, Vec<u8>>>> {
    let list = pack_versions(dl, project, Some(inst)).await?;
    if list.is_empty() {
        return Ok(None);
    }
    let bytes = pack_bytes(dl, &list).await?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| Error::Archive("modpack".into()))?;
    overrides(&mut zip).map(Some)
}

async fn pack_versions(dl: &Downloader, project: &str, into: Option<&Instance>) -> Result<Vec<Version>> {
    let mut url = format!("{API}/project/{project}/version");
    if let Some(i) = into {
        url += &format!("?game_versions={}", enc(&json!([i.version_id])));
    }
    let mut list: Vec<Version> = parse("the modpack versions", &dl.get_bytes(&url).await?)?;
    if let Some(i) = into {
        // Фільтр `loaders` для модпаків сервер ігнорує.
        let ids = loader_ids(i.loader);
        list.retain(|v| ids.is_empty() || v.loaders.iter().any(|l| ids.contains(&l.as_str())));
    }
    Ok(list)
}

pub async fn modpack_file(dl: &Downloader, project: &str, into: Option<&Instance>) -> Result<Vec<u8>> {
    let list = pack_versions(dl, project, into).await?;
    if into.is_some() && list.is_empty() {
        return Err(Error::Other(
            "This modpack has no version for this profile. Install it as a new profile.".into(),
        ));
    }
    pack_bytes(dl, &list).await
}

async fn pack_bytes(dl: &Downloader, list: &[Version]) -> Result<Vec<u8>> {
    let v = list.iter().find(|v| v.version_type == "release").or(list.first());
    let f = v
        .and_then(|v| v.file())
        .ok_or_else(|| Error::Other("The modpack has no files.".into()))?;
    let bytes = dl.get_bytes(&f.url).await?;
    if Some(&crate::download::sha1_bytes(&bytes)) != f.hashes.get("sha1") {
        return Err(Error::Checksum {
            file: f.filename.clone(),
        });
    }
    Ok(bytes)
}

/// Тека, що зникає разом із невдалим або скасованим встановленням.
pub(crate) struct Temp(pub(crate) std::path::PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Переносить лише те, чого в `to` ще немає (вимкнений мод теж є), і записує перенесене в `moved`.
fn merge_dir(from: &Path, to: &Path, prefix: &str, moved: &mut Vec<String>) -> Result<()> {
    std::fs::create_dir_all(to).map_err(Error::io(to))?;
    for e in std::fs::read_dir(from).map_err(Error::io(from))?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let name = e.file_name().to_string_lossy().into_owned();
        let off = to.join(format!("{name}.disabled"));
        if src.is_dir() && (dst.is_dir() || !dst.exists()) {
            merge_dir(&src, &dst, &format!("{prefix}{name}/"), moved)?;
        } else if !dst.exists() && !off.exists() {
            std::fs::rename(&src, &dst).map_err(Error::io(&dst))?;
            moved.push(format!("{prefix}{name}"));
        }
    }
    Ok(())
}

fn newer(a: &str, b: &str) -> bool {
    let num = |v: &str| -> Vec<u32> {
        v.split(|c: char| !c.is_ascii_digit())
            .filter_map(|p| p.parse().ok())
            .collect()
    };
    num(a) > num(b)
}

/// Профіль після додавання модпака: завантажувач з'являється або новішає, але не змінюється.
fn joined(inst: &Instance, mc: &str, loader: Option<(Loader, String)>) -> Result<Instance> {
    let mut out = inst.clone();
    if mc != inst.version_id {
        return Err(Error::Other(format!(
            "This modpack is for Minecraft {mc}, and the profile uses {}. Install it as a new profile.",
            inst.version_id
        )));
    }
    match (inst.loader, loader) {
        (_, None) | (Some(Loader::Quilt), Some((Loader::Fabric, _))) => {}
        (Some(have), Some((l, v))) if have == l => {
            if inst.loader_version.as_deref().is_none_or(|old| newer(&v, old)) {
                out.loader_version = Some(v);
            }
        }
        (None, Some((l, v))) => (out.loader, out.loader_version) = (Some(l), Some(v)),
        (Some(have), Some((l, _))) => {
            return Err(Error::Other(format!(
                "This modpack needs {}, and the profile uses {}. Install it as a new profile.",
                l.id(),
                have.id()
            )))
        }
    }
    Ok(out)
}

/// Без `into` створює новий профіль; інакше додає до наявного, не чіпаючи його файлів.
pub async fn import_pack(
    paths: &Paths,
    dl: &Downloader,
    bytes: Vec<u8>,
    into: Option<(&Instance, &[Entry])>,
    progress: &OnProgress,
) -> Result<Added> {
    let bad = |_| Error::Archive("modpack".into());
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(bad)?;
    let mut raw = Vec::new();
    zip.by_name("modrinth.index.json")
        .map_err(|_| Error::Other("This is not a Modrinth modpack (.mrpack).".into()))?
        .read_to_end(&mut raw)
        .map_err(|_| Error::Archive("modpack".into()))?;
    let pack: Pack = parse("the modpack description", &raw)?;
    let mc = pack
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| Error::Other("The modpack does not name a game version.".into()))?;
    let mut loader = None;
    for (key, l) in [
        ("fabric-loader", Loader::Fabric),
        ("quilt-loader", Loader::Quilt),
        ("neoforge", Loader::Neoforge),
        ("forge", Loader::Forge),
    ] {
        if let Some(v) = pack.dependencies.get(key) {
            let mut v = v.clone();
            if l == Loader::Forge {
                let prefix = format!("{mc}-{v}");
                v = loaders::versions(dl, l, &mc)
                    .await?
                    .into_iter()
                    .find(|x| *x == prefix || x.starts_with(&format!("{prefix}-")))
                    .unwrap_or(prefix);
            }
            loader = Some((l, v));
            break;
        }
    }
    let temp = Temp(paths.instance(&new_id())?);
    let dir = &temp.0;
    let inst = match into {
        Some((i, _)) => joined(i, &mc, loader)?,
        None => Instance {
            id: new_id(),
            name: pack.name.clone(),
            version_id: mc,
            loader: loader.as_ref().map(|l| l.0),
            loader_version: loader.map(|l| l.1),
            memory_mb: None,
            last_played: None,
            played: 0,
            scene: None,
        },
    };
    let have = into.map_or(&[][..], |i| i.1);
    let (mut tasks, mut items, mut needs) = (Vec::new(), Vec::new(), Vec::new());
    for f in pack
        .files
        .iter()
        .filter(|f| f.env.get("client").is_none_or(|c| c != "unsupported"))
    {
        let url = f
            .downloads
            .iter()
            .find(|u| HOSTS.iter().any(|h| u.starts_with(&format!("https://{h}/"))))
            .ok_or_else(|| Error::Other(format!("Forbidden source for the file {}.", f.path)))?;
        let sha1 = f
            .hashes
            .get("sha1")
            .cloned()
            .ok_or(Error::Checksum { file: f.path.clone() })?;
        let ids: Vec<&str> = url.split("/data/").nth(1).unwrap_or("").split('/').collect();
        let kind = [Kind::Mod, Kind::Resourcepack, Kind::Shader]
            .into_iter()
            .find(|k| f.path.starts_with(&format!("{}/", k.dir())));
        let name = f.path.rsplit('/').next().unwrap_or("");
        if !ids[0].is_empty() {
            needs.push(ids[0].to_string());
        }
        if have
            .iter()
            .any(|e| (Some(e.kind) == kind && e.file == name) || e.project_id.as_deref().is_some_and(|p| ids[0] == p))
        {
            continue;
        }
        tasks.push(FileTask {
            url: url.clone(),
            path: safe_join(dir, &f.path)?,
            sha1: sha1.clone(),
            size: f.file_size,
            executable: false,
        });
        if let (Some(kind), [project, "versions", version, ..]) = (kind, ids.as_slice()) {
            let file = name.to_string();
            items.push(Item {
                project_id: project.to_string(),
                version_id: version.to_string(),
                title: file.clone(),
                kind,
                file,
                sha1,
                url: url.clone(),
                size: f.file_size,
                icon: None,
            });
        }
    }
    dl.ensure("Modpack", tasks, Check::Full, progress).await?;
    for (rel, data) in overrides(&mut zip)? {
        crate::download::write_atomic(&safe_join(dir, &rel)?, &data)?;
    }
    let kinds: Vec<Kind> = items.iter().map(|i| i.kind).collect();
    titles(dl, &mut items).await?;
    items.iter_mut().zip(kinds).for_each(|(i, k)| i.kind = k);
    let (to, mut moved) = (paths.instance(&inst.id)?, Vec::new());
    if dir.is_dir() {
        merge_dir(dir, &to, "", &mut moved)?;
    }
    moved.retain(|m| !items.iter().any(|i| *m == format!("{}/{}", i.kind.dir(), i.file)));
    let files = moved
        .into_iter()
        .filter_map(|m| sha1_file(&to.join(&m)).ok().map(|h| (m, h)))
        .collect();
    Ok(Added {
        inst,
        name: pack.name.clone(),
        items,
        files,
        needs,
    })
}

const EXPORT: [&str; 7] = [
    "mods",
    "config",
    "defaultconfigs",
    "kubejs",
    "resourcepacks",
    "shaderpacks",
    "options.txt",
];

/// Моди з Modrinth ідуть посиланнями, решта — файлами. Світи не потрапляють.
pub async fn export_pack(
    dl: &Downloader,
    inst: &Instance,
    game_dir: &Path,
    entries: &[Entry],
    to: &Path,
) -> Result<()> {
    let hashes: Vec<_> = entries
        .iter()
        .filter(|e| e.enabled && e.project_id.is_some())
        .map(|e| e.sha1.clone())
        .collect();
    let known = versions_by_hash(dl, &hashes).await?;
    let (mut files, mut linked) = (Vec::new(), HashSet::new());
    for e in entries.iter().filter(|e| e.enabled) {
        let Some(f) = known
            .get(&e.sha1)
            .and_then(|v| v.files.iter().find(|f| f.hashes.get("sha1") == Some(&e.sha1)))
        else {
            continue;
        };
        let path = format!("{}/{}", e.kind.dir(), e.file);
        if !sha1_file(&game_dir.join(&path)).is_ok_and(|h| h == e.sha1) {
            continue;
        }
        files.push(json!({"path": path, "hashes": f.hashes, "downloads": [f.url], "fileSize": f.size}));
        linked.insert(path);
    }
    let mut deps = json!({"minecraft": inst.version_id});
    if let (Some(l), Some(v)) = (inst.loader, &inst.loader_version) {
        let key = match l {
            Loader::Fabric => "fabric-loader",
            Loader::Quilt => "quilt-loader",
            l => l.id(),
        };
        let v = v.strip_prefix(&format!("{}-", inst.version_id)).unwrap_or(v);
        deps[key] = v.trim_end_matches(&format!("-{}", inst.version_id)).into();
    }
    let index = json!({"formatVersion": 1, "game": "minecraft", "versionId": "1.0.0", "name": inst.name, "files": files, "dependencies": deps});
    write_zip(to, |zip, opt| {
        let io = Error::io(to);
        zip.start_file("modrinth.index.json", opt)
            .map_err(|e| Error::Other(e.to_string()))?;
        zip.write_all(index.to_string().as_bytes()).map_err(io)?;
        for name in EXPORT {
            add_tree(zip, opt, &game_dir.join(name), name, "overrides/", &linked)?;
        }
        Ok(())
    })
}

pub(crate) type Zip = zip::ZipWriter<std::io::BufWriter<std::fs::File>>;

pub(crate) fn write_zip(
    to: &Path,
    fill: impl FnOnce(&mut Zip, zip::write::SimpleFileOptions) -> Result<()>,
) -> Result<()> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(Error::io(d))?;
    }
    let part = to.with_extension("part");
    let f = std::fs::File::create(&part).map_err(Error::io(&part))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(f));
    let opt = zip::write::SimpleFileOptions::default().large_file(true);
    let done = fill(&mut zip, opt).and_then(|_| zip.finish().map_err(|e| Error::Other(e.to_string())));
    match done.and_then(|mut w| w.flush().map_err(Error::io(&part))) {
        Ok(()) => std::fs::rename(&part, to).map_err(Error::io(to)),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

pub(crate) fn add_tree(
    zip: &mut Zip,
    opt: zip::write::SimpleFileOptions,
    path: &Path,
    name: &str,
    prefix: &str,
    skip: &HashSet<String>,
) -> Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.is_dir() {
        for e in std::fs::read_dir(path).map_err(Error::io(path))?.flatten() {
            add_tree(
                zip,
                opt,
                &e.path(),
                &format!("{name}/{}", e.file_name().to_string_lossy()),
                prefix,
                skip,
            )?;
        }
    } else if meta.is_file() && !skip.contains(name) {
        let mut f = std::fs::File::open(path).map_err(Error::io(path))?;
        zip.start_file(format!("{prefix}{name}"), opt)
            .map_err(|e| Error::Other(e.to_string()))?;
        std::io::copy(&mut f, zip).map_err(Error::io(path))?;
    }
    Ok(())
}
