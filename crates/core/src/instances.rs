use crate::loaders::Loader;
use crate::paths::Paths;
use crate::settings::Store;
use crate::{Error, Result};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version_id: String,
    pub loader: Option<Loader>,
    pub loader_version: Option<String>,
    pub memory_mb: Option<u32>,
    pub last_played: Option<i64>,
    /// Час у грі, секунди; змінює лише [`Store::add_played`].
    #[serde(default)]
    pub played: i64,
    /// Фон на головній сторінці; None — за назвою профілю.
    #[serde(default)]
    pub scene: Option<String>,
}

impl Instance {
    /// Для чого підбираються моди: версія гри й завантажувач.
    pub fn target(&self) -> String {
        format!("{} {}", self.version_id, self.loader.map_or("", |l| l.id()))
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn row(r: &Row) -> rusqlite::Result<Instance> {
    Ok(Instance {
        id: r.get(0)?,
        name: r.get(1)?,
        version_id: r.get(2)?,
        loader: r.get::<_, Option<String>>(3)?.and_then(|s| Loader::parse(&s)),
        loader_version: r.get(4)?,
        memory_mb: r.get(5)?,
        last_played: r.get(6)?,
        played: r.get(7)?,
        scene: r.get(8)?,
    })
}

const COLS: &str = "id, name, version_id, loader, loader_version, memory_mb, last_played, played, scene";

impl Paths {
    pub fn instance(&self, id: &str) -> Result<PathBuf> {
        crate::paths::single_name(id)?;
        Ok(self.root.join("instances").join(id))
    }
}

impl Store {
    pub fn instances(&self) -> Result<Vec<Instance>> {
        let sql = format!("SELECT {COLS} FROM instances ORDER BY last_played DESC, rowid DESC");
        let mut q = self.db.prepare(&sql)?;
        let all = q.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
        Ok(all)
    }

    pub fn instance(&self, id: &str) -> Result<Instance> {
        let sql = format!("SELECT {COLS} FROM instances WHERE id = ?1");
        self.db
            .query_row(&sql, [id], row)
            .optional()?
            .ok_or_else(|| Error::Other("Profile not found.".into()))
    }

    pub fn put_instance(&self, i: &Instance) -> Result<()> {
        if i.name.trim().is_empty() {
            return Err(Error::Other("Enter a profile name.".into()));
        }
        self.db.execute(
            "INSERT INTO instances (id, name, version_id, loader, loader_version, memory_mb, last_played, scene)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET name = ?2, version_id = ?3, loader = ?4,
             loader_version = ?5, memory_mb = ?6, last_played = ?7, scene = ?8",
            params![
                i.id,
                i.name.trim(),
                i.version_id,
                i.loader.map(|l| l.id()),
                i.loader_version,
                i.memory_mb,
                i.last_played,
                i.scene
            ],
        )?;
        Ok(())
    }

    pub fn add_played(&self, id: &str, secs: u64) -> Result<()> {
        self.db.execute(
            "UPDATE instances SET played = played + ?2 WHERE id = ?1",
            params![id, secs as i64],
        )?;
        Ok(())
    }

    pub fn delete_instance(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM content WHERE instance_id = ?1", [id])?;
        self.db.execute("DELETE FROM packs WHERE instance_id = ?1", [id])?;
        self.db.execute("DELETE FROM instances WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn copy_instance(&self, paths: &Paths, id: &str) -> Result<Instance> {
        let mut copy = self.instance(id)?;
        copy.id = new_id();
        copy.name = format!("{} (2)", copy.name);
        copy.last_played = None;
        copy.played = 0;
        let from = paths.instance(id)?;
        if from.is_dir() {
            copy_dir(&from, &paths.instance(&copy.id)?)?;
        }
        self.put_instance(&copy)?;
        self.db.execute(
            "INSERT INTO content (instance_id, project_id, version_id, title, kind, file, sha1, icon, pack, target)
             SELECT ?1, project_id, version_id, title, kind, file, sha1, icon, pack, target FROM content WHERE instance_id = ?2",
            [&copy.id, id],
        )?;
        self.db.execute(
            "INSERT INTO packs SELECT ?1, id, title, icon, files, needs, target FROM packs WHERE instance_id = ?2",
            [&copy.id, id],
        )?;
        Ok(copy)
    }
}

pub fn new_id() -> String {
    crate::auth::random_token()[..12].to_string()
}

pub fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(Error::io(to))?;
    for e in std::fs::read_dir(from).map_err(Error::io(from))?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let kind = e.file_type().map_err(Error::io(&src))?;
        if kind.is_dir() {
            copy_dir(&src, &dst)?;
        } else if kind.is_file() {
            std::fs::copy(&src, &dst).map_err(Error::io(&dst))?;
        }
    }
    Ok(())
}
