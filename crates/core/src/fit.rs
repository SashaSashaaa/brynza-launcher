//! Моди профілю після зміни версії гри чи завантажувача: що не підходить і на що це замінити.
use crate::content::{best, latest, plan, titles, versions_by_hash, Entry, Item, Kind};
use crate::download::Downloader;
use crate::instances::Instance;
use crate::packs::{loose, Overrides};
use crate::settings::Store;
use crate::{content, Error, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Default, Serialize)]
pub struct Links {
    /// Проєкт → назви ввімкнених модів, які без нього не працюють.
    pub needs: HashMap<String, Vec<String>>,
    /// Файли модів, зроблених для іншої версії гри чи іншого завантажувача.
    pub wrong: Vec<String>,
    /// Модпаки з налаштуваннями від іншої версії гри.
    pub packs: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Fit {
    pub items: Vec<Item>,
    /// Файли, які поступаються місцем `items`.
    pub old: Vec<String>,
    /// Моди без збірки для цієї версії: файл і назва.
    pub off: Vec<(String, String)>,
    /// Модпак → його файли для цієї версії.
    pub packs: Vec<(String, Option<Overrides>)>,
}

/// sha1 увімкнених модів; для доданих вручну рахується з файлу.
fn hashed<'a>(game_dir: &Path, entries: &'a [Entry]) -> Vec<(String, &'a Entry)> {
    entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| match e.project_id {
            Some(_) => Some((e.sha1.clone(), e)),
            None => Some((loose(game_dir, e)?, e)),
        })
        .collect()
}

/// Встановлене саме для цієї версії (зокрема модпаком) підходить, що б не писав Modrinth.
fn wrong(inst: &Instance, e: &Entry, v: &content::Version) -> bool {
    e.kind == Kind::Mod && inst.loader.is_some() && e.target.as_ref() != Some(&inst.target()) && !v.suits(inst)
}

pub async fn links(dl: &Downloader, game_dir: &Path, inst: &Instance, entries: &[Entry]) -> Result<Links> {
    let on = hashed(game_dir, entries);
    let hashes: Vec<_> = on.iter().map(|o| o.0.clone()).collect();
    let known = versions_by_hash(dl, &hashes).await?;
    let mut out = Links::default();
    for (v, e) in on.iter().filter_map(|(h, e)| Some((known.get(h)?, e))) {
        for p in v.required().filter_map(|r| r.0) {
            out.needs.entry(p.clone()).or_default().push(e.title.clone());
        }
        if wrong(inst, e, v) {
            out.wrong.push(e.file.clone());
        }
    }
    Ok(out)
}

impl Fit {
    pub async fn plan(dl: &Downloader, game_dir: &Path, inst: &Instance, entries: &[Entry]) -> Result<Fit> {
        let on = hashed(game_dir, entries);
        let hashes: Vec<_> = on.iter().map(|o| o.0.clone()).collect();
        let known = versions_by_hash(dl, &hashes).await?;
        let bad: Vec<_> = on
            .iter()
            .filter(|(h, e)| known.get(h).is_some_and(|v| wrong(inst, e, v)))
            .collect();
        let hashes: Vec<_> = bad.iter().map(|o| o.0.clone()).collect();
        let fresh = latest(dl, inst, &hashes, &[]).await?;
        let mut have: HashSet<String> = entries.iter().filter_map(|e| e.project_id.clone()).collect();
        have.extend(known.values().map(|v| v.project_id.clone()));
        let (mut fit, mut needs) = (Fit::default(), Vec::new());
        for (h, e) in bad {
            let Some((v, i)) = fresh.get(h).and_then(|v| Some((v, v.item(e)?))) else {
                fit.off.push((e.file.clone(), e.title.clone()));
                continue;
            };
            if i.file != e.file {
                fit.old.push(e.file.clone());
            }
            if fit.items.iter().all(|x| x.project_id != i.project_id) {
                fit.items.push(i);
            }
            needs.extend(v.required().filter_map(|r| r.0).cloned());
        }
        // Новим збіркам могли знадобитися бібліотеки, яких у профілі не було.
        for p in needs {
            if have.contains(&p) || best(dl, &p, Kind::Mod, inst).await?.is_none() {
                continue;
            }
            let more = plan(dl, inst, &have, &p, Kind::Mod).await?;
            have.insert(p);
            have.extend(more.iter().map(|i| i.project_id.clone()));
            fit.items.extend(more);
        }
        titles(dl, &mut fit.items).await?;
        Ok(fit)
    }

    /// `ids` — зі [`Store::stale_packs`].
    pub async fn packs(&mut self, dl: &Downloader, inst: &Instance, ids: Vec<String>) -> Result<()> {
        for id in ids {
            let files = content::pack_overrides(dl, &id, inst).await?;
            self.packs.push((id, files));
        }
        Ok(())
    }
}

impl Store {
    /// Файли з `fit.items` уже мають лежати в профілі.
    pub fn apply_fit(&self, game_dir: &Path, inst: &Instance, fit: &Fit) -> Result<()> {
        let instance = inst.id.as_str();
        self.put_content(game_dir, instance, &fit.items)?;
        for f in fit.old.iter().filter(|f| fit.items.iter().all(|i| i.file != **f)) {
            self.remove_content(game_dir, instance, Kind::Mod, f)?;
        }
        for (f, _) in &fit.off {
            match content::toggle(game_dir, Kind::Mod, f, false) {
                Err(Error::Io { .. }) if !game_dir.join("mods").join(f).exists() => {}
                r => r?,
            }
        }
        for (id, files) in &fit.packs {
            self.refit_pack(game_dir, inst, id, files.as_ref())?;
        }
        Ok(())
    }
}
