//! Модпаки, додані в профіль: що саме вони принесли і як це прибрати.
use crate::content::{versions_by_hash, Entry, Item};
use crate::download::{sha1_file, Downloader};
use crate::instances::Instance;
use crate::paths::safe_join;
use crate::settings::Store;
use crate::Result;
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Результат встановлення модпака.
pub struct Added {
    pub inst: Instance,
    pub name: String,
    pub items: Vec<Item>,
    /// Файли поза каталогом (налаштування тощо): шлях у профілі та sha1.
    pub files: Vec<(String, String)>,
    /// Усі проєкти модпака, навіть ті, що вже були в профілі.
    pub needs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub count: u32,
}

impl Store {
    pub fn put_pack(&self, instance: &str, id: &str, icon: Option<&str>, a: &Added) -> Result<()> {
        let mut files = self.pack_files(instance, id)?;
        files.extend(a.files.iter().cloned());
        self.db.execute(
            "INSERT OR REPLACE INTO packs (instance_id, id, title, icon, files, needs) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                instance,
                id,
                a.name,
                icon,
                serde_json::to_string(&files).unwrap_or_default(),
                serde_json::to_string(&a.needs).unwrap_or_default()
            ],
        )?;
        for i in &a.items {
            self.db.execute(
                "UPDATE content SET pack = ?3 WHERE instance_id = ?1 AND project_id = ?2",
                [instance, &i.project_id, id],
            )?;
        }
        Ok(())
    }

    pub fn packs(&self, instance: &str) -> Result<Vec<Pack>> {
        let mut q = self.db.prepare(
            "SELECT id, title, icon, (SELECT COUNT(*) FROM content c WHERE c.instance_id = p.instance_id AND c.pack = p.id)
             FROM packs p WHERE instance_id = ?1 ORDER BY title COLLATE NOCASE",
        )?;
        let all = q
            .query_map([instance], |r| {
                Ok(Pack {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    icon_url: r.get(2)?,
                    count: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(all)
    }

    fn pack_files(&self, instance: &str, id: &str) -> Result<Vec<(String, String)>> {
        let raw: Vec<String> = self
            .db
            .prepare("SELECT files FROM packs WHERE instance_id = ?1 AND id = ?2")?
            .query_map([instance, id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(raw
            .first()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default())
    }

    fn rows(&self, instance: &str) -> Result<Vec<Row>> {
        let mut q = self
            .db
            .prepare("SELECT project_id, version_id, file, pack, sha1 FROM content WHERE instance_id = ?1")?;
        let all = q
            .query_map([instance], |r| {
                Ok(Row {
                    project: r.get(0)?,
                    version: r.get(1)?,
                    file: r.get(2)?,
                    pack: r.get(3)?,
                    sha1: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(all)
    }

    /// Знімок профілю для [`Removal::plan`]; базу на час мережі не тримаємо.
    pub fn removal(&self, instance: &str, id: &str) -> Result<Removal> {
        let mut others = HashMap::new();
        let mut q = self
            .db
            .prepare("SELECT id, needs FROM packs WHERE instance_id = ?1 AND id <> ?2")?;
        for r in q.query_map([instance, id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (other, needs) = r?;
            for p in serde_json::from_str::<Vec<String>>(&needs).unwrap_or_default() {
                others.insert(p, other.clone());
            }
        }
        Ok(Removal {
            pack: id.into(),
            rows: self.rows(instance)?,
            files: self.pack_files(instance, id)?,
            others,
            keep: HashSet::new(),
        })
    }

    /// Повертає назви модів, які лишилися, бо потрібні іншим.
    pub fn remove_pack(&self, game_dir: &Path, instance: &str, r: &Removal) -> Result<Vec<String>> {
        let mut kept = Vec::new();
        for e in self.content(game_dir, instance)? {
            let Some(row) = r
                .rows
                .iter()
                .find(|x| x.pack.as_ref() == Some(&r.pack) && x.file == e.file)
            else {
                continue;
            };
            let owner = r.others.get(&row.project);
            if owner.is_none() && !r.keep.contains(&row.project) {
                self.remove_content(game_dir, instance, e.kind, &e.file)?;
                continue;
            }
            self.db.execute(
                "UPDATE content SET pack = ?3 WHERE instance_id = ?1 AND project_id = ?2",
                params![instance, row.project, owner],
            )?;
            kept.push(e.title);
        }
        for (path, sha1) in &r.files {
            for name in [path.clone(), format!("{path}.disabled")] {
                let p = safe_join(game_dir, &name)?;
                // Змінені файли вже не модпака, а користувача.
                if sha1_file(&p).is_ok_and(|h| h == *sha1) {
                    std::fs::remove_file(&p).map_err(crate::Error::io(&p))?;
                }
            }
        }
        self.db.execute(
            "UPDATE content SET pack = NULL WHERE instance_id = ?1 AND pack = ?2",
            [instance, &r.pack],
        )?;
        self.db.execute(
            "DELETE FROM packs WHERE instance_id = ?1 AND id = ?2",
            [instance, &r.pack],
        )?;
        Ok(kept)
    }
}

/// sha1 файлів, доданих вручну: про них база не знає.
fn loose(game_dir: &Path, e: &Entry) -> Option<String> {
    let p = game_dir.join(e.kind.dir()).join(&e.file);
    sha1_file(&p)
        .or_else(|_| sha1_file(&p.with_file_name(format!("{}.disabled", e.file))))
        .ok()
}

/// Проєкт → назви ввімкнених модів, які без нього не працюють.
pub async fn links(dl: &Downloader, game_dir: &Path, entries: &[Entry]) -> Result<HashMap<String, Vec<String>>> {
    let on: Vec<(String, &Entry)> = entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| match e.project_id {
            Some(_) => Some((e.sha1.clone(), e)),
            None => Some((loose(game_dir, e)?, e)),
        })
        .collect();
    let hashes: Vec<_> = on.iter().map(|o| o.0.clone()).collect();
    let known = versions_by_hash(dl, &hashes).await?;
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for (h, e) in &on {
        for (project, _) in known.get(h).into_iter().flat_map(|v| v.required()) {
            if let Some(p) = project {
                out.entry(p.clone()).or_default().push(e.title.clone());
            }
        }
    }
    Ok(out)
}

struct Row {
    project: String,
    version: String,
    file: String,
    sha1: String,
    pack: Option<String>,
}

pub struct Removal {
    pack: String,
    rows: Vec<Row>,
    files: Vec<(String, String)>,
    /// Проєкт → інший модпак, якому він теж потрібен.
    others: HashMap<String, String>,
    keep: HashSet<String>,
}

impl Removal {
    /// Шукає моди модпака, без яких не запустяться власні моди користувача.
    pub async fn plan(&mut self, dl: &Downloader, game_dir: &Path, entries: &[Entry]) -> Result<()> {
        let mine = |r: &Row| r.pack.as_ref() == Some(&self.pack) && !self.others.contains_key(&r.project);
        let hashes: Vec<String> = entries
            .iter()
            .filter(|e| e.project_id.is_none())
            .filter_map(|e| loose(game_dir, e))
            .filter(|h| !self.files.iter().any(|f| f.1 == *h))
            .collect();
        if !self.rows.iter().any(mine) || (hashes.is_empty() && self.rows.iter().all(mine)) {
            return Ok(());
        }
        let all: Vec<_> = hashes
            .iter()
            .chain(self.rows.iter().map(|r| &r.sha1))
            .cloned()
            .collect();
        let known = versions_by_hash(dl, &all).await?;
        let own = self.rows.iter().filter(|r| !mine(r)).map(|r| &r.sha1);
        let mut queue: Vec<_> = hashes.iter().chain(own).filter_map(|h| known.get(h)).collect();
        let mut keep = HashSet::new();
        while let Some(v) = queue.pop() {
            for (project, version) in v.required() {
                let Some(r) = self
                    .rows
                    .iter()
                    .find(|r| Some(&r.project) == project || (project.is_none() && Some(&r.version) == version))
                else {
                    continue;
                };
                if mine(r) && keep.insert(r.project.clone()) {
                    queue.extend(known.get(&r.sha1));
                }
            }
        }
        self.keep = keep;
        Ok(())
    }
}
