use crate::download::{sha1_bytes, write_atomic, Check, Downloader, FileTask, OnProgress, Progress};
use crate::java;
use crate::loaders::{self, Loader};
use crate::paths::{safe_join, single_name, Paths};
use crate::platform::Target;
use crate::versions::{parse, AssetIndex, Manifest, ManifestEntry, RemoteFile, VersionDetail};
use crate::{Error, Result};
use std::path::{Path, PathBuf};

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const ASSETS_URL: &str = "https://resources.download.minecraft.net";

pub struct Installer {
    pub paths: Paths,
    pub downloader: Downloader,
    pub target: Target,
    pub manifest_url: String,
    pub java_index_url: String,
    pub assets_url: String,
}

/// Усе, що потрібно для складання команди запуску.
#[derive(Debug)]
pub struct Installed {
    pub detail: VersionDetail,
    pub target: Target,
    pub java: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub natives: PathBuf,
    pub assets_root: PathBuf,
    /// Папка ресурсів зі справжніми іменами для версій до 1.7.2.
    pub legacy_assets: PathBuf,
    pub log_config: Option<PathBuf>,
}

impl Installer {
    pub fn new(paths: Paths) -> Result<Self> {
        Ok(Installer {
            paths,
            downloader: Downloader::new()?,
            target: Target::current(),
            manifest_url: MANIFEST_URL.into(),
            java_index_url: java::RUNTIME_INDEX_URL.into(),
            assets_url: ASSETS_URL.into(),
        })
    }

    /// Свіжий список версій або збережений, якщо мережі немає (тоді `true`).
    pub async fn manifest(&self) -> Result<(Manifest, bool)> {
        let cache = self.paths.manifest_cache();
        match self.downloader.get_bytes(&self.manifest_url).await {
            Ok(bytes) => {
                let manifest = parse("the version list", &bytes)?;
                write_atomic(&cache, &bytes)?;
                Ok((manifest, false))
            }
            Err(e) => Ok((self.cached_manifest().ok_or(e)?, true)),
        }
    }

    pub fn cached_manifest(&self) -> Option<Manifest> {
        let bytes = std::fs::read(self.paths.manifest_cache()).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.paths.version_marker(id).is_ok_and(|p| p.is_file())
    }

    /// Доводить версію до готовності. Якщо все вже на диску, мережа не потрібна.
    pub async fn install(
        &self,
        id: &str,
        loader: Option<(Loader, &str)>,
        game_dir: &Path,
        java_path: Option<&str>,
        check: Check,
        progress: &OnProgress,
    ) -> Result<Installed> {
        let result = self
            .install_inner(id, loader, game_dir, java_path, check, progress)
            .await;
        match result {
            Err(Error::Network { host }) if !self.is_installed(id) => Err(Error::NotInstalled {
                version: id.into(),
                host,
            }),
            other => other,
        }
    }

    async fn install_inner(
        &self,
        id: &str,
        loader: Option<(Loader, &str)>,
        game_dir: &Path,
        java_path: Option<&str>,
        check: Check,
        progress: &OnProgress,
    ) -> Result<Installed> {
        let say = |stage: &str| {
            progress(Progress {
                stage: stage.into(),
                done_files: 0,
                total_files: 0,
                done_bytes: 0,
                total_bytes: 0,
            })
        };
        say("Checking files");
        let mut detail = self.detail(id).await?;
        let prepared = match loader {
            Some((l, v)) => {
                let p = loaders::prepare(&self.paths, &self.downloader, l, id, v).await?;
                p.overlay.apply(&mut detail);
                Some(p)
            }
            None => None,
        };
        let target = detail.game_target(&self.target);
        let libraries = self.paths.libraries();
        let assets_root = self.paths.assets();

        let jar = self.paths.version_jar(id)?;
        let mut game = vec![task(&detail.downloads.client, jar.clone())];
        let mut classpath = Vec::new();
        for lib in detail.classpath_libraries(&target) {
            let path = safe_join(&libraries, &lib.path)?;
            game.push(task(&lib.file, path.clone()));
            if !classpath.contains(&path) {
                classpath.push(path);
            }
        }
        classpath.push(jar.clone());
        if let Some(p) = &prepared {
            for lib in p.tool_libraries()? {
                if let Some(f) = lib
                    .downloads
                    .and_then(|d| d.artifact)
                    .filter(|f| !f.file.url.is_empty())
                {
                    game.push(task(&f.file, safe_join(&libraries, &f.path)?));
                }
            }
        }
        let mut archives = Vec::new();
        for native in detail.native_archives(&target) {
            let path = safe_join(&libraries, &native.file.path)?;
            game.push(task(&native.file.file, path.clone()));
            archives.push((path, native.exclude.to_vec()));
        }
        let mut log_config = None;
        if let Some(log) = detail.logging.as_ref().and_then(|l| l.client.as_ref()) {
            single_name(&log.file.id)?;
            let path = assets_root.join("log_configs").join(&log.file.id);
            game.push(task(&log.file.file, path.clone()));
            log_config = Some(path);
        }
        single_name(&detail.asset_index.id)?;
        let index_path = assets_root
            .join("indexes")
            .join(format!("{}.json", detail.asset_index.id));
        game.push(task(&detail.asset_index.file, index_path.clone()));
        let dl = &self.downloader;
        dl.ensure("Game and libraries", game, check, progress).await?;

        let index_bytes = std::fs::read(&index_path).map_err(Error::io(&index_path))?;
        let index: AssetIndex = parse("the resource list", &index_bytes)?;
        let mut objects = Vec::with_capacity(index.objects.len());
        for obj in index.objects.values() {
            let rel = object_path(&obj.hash)?;
            objects.push(FileTask {
                url: format!("{}/{rel}", self.assets_url),
                path: assets_root.join("objects").join(&rel),
                sha1: obj.hash.clone(),
                size: obj.size,
                executable: false,
            });
        }
        dl.ensure("Sounds and resources", objects, check, progress).await?;

        let java = java::ensure(
            &self.paths,
            dl,
            &self.java_index_url,
            &detail.java(),
            &target,
            java_path,
            check,
            progress,
        )
        .await?;

        if let Some(p) = &prepared {
            p.process(&self.paths, &java, id, &jar, &target, progress).await?;
        }
        say("Preparing to launch");
        let natives = self.paths.natives(id, target.arch.label())?;
        std::fs::create_dir_all(&natives).map_err(Error::io(&natives))?;
        let mut legacy_assets = assets_root.join("virtual/legacy");
        if index.map_to_resources {
            legacy_assets = game_dir.join("resources");
        }
        {
            let natives = natives.clone();
            let legacy = (index.r#virtual || index.map_to_resources).then(|| legacy_assets.clone());
            let objects_dir = assets_root.join("objects");
            blocking(move || {
                for (jar, exclude) in &archives {
                    extract_natives(jar, &natives, exclude)?;
                }
                match legacy {
                    Some(dir) => copy_named_assets(&index, &objects_dir, &dir),
                    None => Ok(()),
                }
            })
            .await?;
        }
        write_atomic(&self.paths.version_marker(id)?, b"")?;

        Ok(Installed {
            detail,
            target,
            java,
            classpath,
            natives,
            assets_root,
            legacy_assets,
            log_config,
        })
    }

    async fn detail(&self, id: &str) -> Result<VersionDetail> {
        let path = self.paths.version_json(id)?;
        let local = std::fs::read(&path).ok();
        let find = |m: Manifest| m.versions.into_iter().find(|v| v.id == id);
        let mut entry: Option<ManifestEntry> = self.cached_manifest().and_then(find);
        if entry.is_none() && local.is_none() {
            entry = find(self.manifest().await?.0);
        }
        let bytes = match (local, entry) {
            (Some(b), None) => b,
            (Some(b), Some(e)) if sha1_bytes(&b) == e.sha1 => b,
            (None, None) => return Err(Error::UnknownVersion(id.into())),
            (local, Some(e)) => match self.fetch_detail(&e).await {
                Ok(b) => {
                    write_atomic(&path, &b)?;
                    b
                }
                // Mojang оновив опис, але мережі немає: працює попередній,
                // якщо він читається (інакше це пошкоджений файл).
                Err(err) if err.is_connectivity() => local
                    .filter(|b| serde_json::from_slice::<VersionDetail>(b).is_ok())
                    .ok_or(err)?,
                Err(err) => return Err(err),
            },
        };
        parse(&format!("the description of version {id}"), &bytes)
    }

    async fn fetch_detail(&self, entry: &ManifestEntry) -> Result<Vec<u8>> {
        let bytes = self.downloader.get_bytes(&entry.url).await?;
        if sha1_bytes(&bytes) != entry.sha1 {
            return Err(Error::Checksum {
                file: format!("{}.json", entry.id),
            });
        }
        Ok(bytes)
    }
}

fn task(file: &RemoteFile, path: PathBuf) -> FileTask {
    FileTask {
        url: file.url.clone(),
        path,
        sha1: file.sha1.clone(),
        size: file.size,
        executable: false,
    }
}

fn object_path(hash: &str) -> Result<String> {
    if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(format!("{}/{hash}", &hash[..2]))
    } else {
        Err(Error::UnsafePath(hash.into()))
    }
}

async fn blocking(f: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Error::Other(e.to_string()))?
}

/// Розпаковує нативні бібліотеки; шляхи за межі папки (zip-slip) відхиляє.
pub fn extract_natives(jar: &Path, dest: &Path, exclude: &[String]) -> Result<()> {
    let bad = || Error::Archive(jar.display().to_string());
    let file = std::fs::File::open(jar).map_err(Error::io(jar))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| bad())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|_| bad())?;
        let name = entry.name().to_string();
        if entry.is_dir() || name.starts_with("META-INF/") || exclude.iter().any(|e| name.starts_with(e.as_str())) {
            continue;
        }
        let out = safe_join(dest, &name)?;
        // Файл може бути зайнятий уже запущеною грою, тож однаковий не чіпаємо.
        if std::fs::metadata(&out).is_ok_and(|m| m.len() == entry.size()) {
            continue;
        }
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut data).map_err(|_| bad())?;
        write_atomic(&out, &data)?;
    }
    Ok(())
}

fn copy_named_assets(index: &AssetIndex, objects: &Path, dest: &Path) -> Result<()> {
    for (name, obj) in &index.objects {
        let out = safe_join(dest, name)?;
        if std::fs::metadata(&out).is_ok_and(|m| m.len() == obj.size) {
            continue;
        }
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
        }
        std::fs::copy(objects.join(object_path(&obj.hash)?), &out).map_err(Error::io(&out))?;
    }
    Ok(())
}
