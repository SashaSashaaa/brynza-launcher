use crate::content::{add_tree, write_zip};
use crate::paths::{safe_join, single_name, Paths};
use crate::{Error, Result};
use serde::Serialize;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub name: String,
    pub modified: u64,
    pub size: u64,
    pub exists: bool,
    pub version: Option<String>,
    pub backups: Vec<Backup>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Backup {
    pub file: String,
    pub created: u64,
    pub size: u64,
}

fn modified(p: &Path) -> u64 {
    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok();
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn size(p: &Path) -> u64 {
    match std::fs::read_dir(p) {
        Ok(d) => d.flatten().map(|e| size(&e.path())).sum(),
        Err(_) => std::fs::metadata(p).map_or(0, |m| m.len()),
    }
}

fn backups_dir(paths: &Paths, inst: &str, world: &str) -> Result<PathBuf> {
    single_name(inst)?;
    single_name(world)?;
    Ok(paths.root.join("backups").join(inst).join(world))
}

fn dirs(p: &Path) -> Vec<String> {
    let list = std::fs::read_dir(p).into_iter().flatten().flatten();
    list.filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

pub fn list(paths: &Paths, inst: &str) -> Result<Vec<World>> {
    let saves = paths.instance(inst)?.join("saves");
    let mut names: HashSet<String> = dirs(&saves)
        .into_iter()
        .filter(|n| saves.join(n).join("level.dat").is_file())
        .collect();
    names.extend(dirs(&paths.root.join("backups").join(inst)));
    let mut out = Vec::new();
    for name in names {
        let dir = saves.join(&name);
        let mut backups: Vec<Backup> = std::fs::read_dir(backups_dir(paths, inst, &name)?)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "zip"))
            .map(|e| Backup {
                file: e.file_name().to_string_lossy().into_owned(),
                created: modified(&e.path()),
                size: size(&e.path()),
            })
            .collect();
        if backups.is_empty() && !dir.is_dir() {
            continue;
        }
        backups.sort_by_key(|b| std::cmp::Reverse((b.created, b.file.clone())));
        out.push(World {
            modified: modified(&dir.join("level.dat")),
            size: size(&dir),
            exists: dir.is_dir(),
            version: crate::maps::game_version(&dir.join("level.dat")),
            name,
            backups,
        });
    }
    out.sort_by_key(|w| std::cmp::Reverse(w.modified));
    Ok(out)
}

pub fn backup(paths: &Paths, inst: &str, world: &str) -> Result<String> {
    single_name(world)?;
    let dir = paths.instance(inst)?.join("saves").join(world);
    if !dir.join("level.dat").is_file() {
        return Err(Error::Other("World not found.".into()));
    }
    let mut ms = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let to = backups_dir(paths, inst, world)?;
    while to.join(format!("{ms}.zip")).exists() {
        ms += 1;
    }
    let file = format!("{ms}.zip");
    let skip = HashSet::from(["world/session.lock".to_string()]);
    write_zip(&to.join(&file), |z, o| add_tree(z, o, &dir, "world", "", &skip))?;
    Ok(file)
}

/// Перед відновленням поточний стан теж копіюється, тож дію можна відмінити.
pub fn restore(paths: &Paths, inst: &str, world: &str, file: &str) -> Result<()> {
    single_name(file)?;
    let zip_path = backups_dir(paths, inst, world)?.join(file);
    let saves = paths.instance(inst)?.join("saves");
    let (dir, tmp, old) = (
        saves.join(world),
        saves.join(format!(".{world}.new")),
        saves.join(format!(".{world}.old")),
    );
    for p in [&tmp, &old] {
        let _ = std::fs::remove_dir_all(p);
    }
    let bad = || Error::Archive(file.to_string());
    let f = std::fs::File::open(&zip_path).map_err(Error::io(&zip_path))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| bad())?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|_| bad())?;
        let name = e.name().to_string();
        let Some(rel) = name.strip_prefix("world/").filter(|_| !e.is_dir()) else {
            continue;
        };
        let mut data = Vec::new();
        e.read_to_end(&mut data).map_err(|_| bad())?;
        crate::download::write_atomic(&safe_join(&tmp, rel)?, &data)?;
    }
    if !tmp.join("level.dat").is_file() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(bad());
    }
    if dir.is_dir() {
        if dir.join("level.dat").is_file() {
            backup(paths, inst, world)?;
        }
        std::fs::rename(&dir, &old).map_err(Error::io(&dir))?;
    }
    if let Err(e) = std::fs::rename(&tmp, &dir) {
        let _ = std::fs::rename(&old, &dir);
        return Err(Error::io(&dir)(e));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

pub fn delete_backup(paths: &Paths, inst: &str, world: &str, file: &str) -> Result<()> {
    single_name(file)?;
    let p = backups_dir(paths, inst, world)?.join(file);
    std::fs::remove_file(&p).map_err(Error::io(&p))
}
