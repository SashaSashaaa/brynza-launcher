//! Карти й схематики з файлів користувача.
use crate::content::Temp;
use crate::instances::{copy_dir, new_id};
use crate::paths::{safe_join, single_name, Paths};
use crate::{Error, Result};
use serde::Serialize;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

const SCHEMATICS: [&str; 4] = ["litematic", "schem", "schematic", "nbt"];
/// Litematica читає першу теку, WorldEdit — другу.
const HOMES: [&str; 2] = ["schematics", "config/worldedit/schematics"];

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Added {
    pub maps: Vec<String>,
    pub schematics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Schematic {
    /// Шлях у теці схематик, через `/`.
    pub file: String,
    pub size: u64,
}

fn ext(name: &str) -> String {
    name.rsplit_once('.').map_or("", |n| n.1).to_ascii_lowercase()
}
fn is_schematic(name: &str) -> bool {
    SCHEMATICS.contains(&ext(name).as_str())
}
fn base(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Назва, яку приймуть усі системи; зайняту доповнює номером.
fn free(name: &str, suffix: &str, taken: impl Fn(&str) -> bool) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c))
        .collect();
    let clean = clean.trim_matches(['.', ' ']);
    let clean = if clean.is_empty() { "Map" } else { clean };
    (1..)
        .map(|n| match n {
            1 => format!("{clean}{suffix}"),
            n => format!("{clean} ({n}){suffix}"),
        })
        .find(|n| !taken(n))
        .unwrap()
}

/// Сам визначає, що це: карта (архів або тека), схематика чи архів схематик.
pub fn add(paths: &Paths, inst: &str, path: &Path) -> Result<Added> {
    let game = paths.instance(inst)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut out = Added::default();
    if path.is_dir() {
        if !path.join("level.dat").is_file() {
            return Err(Error::Other(format!("“{name}” has no map or schematic inside.")));
        }
        out.maps.push(put_map(paths, inst, &name, |to| copy_dir(path, to))?);
    } else if is_schematic(&name) {
        let f = File::open(path).map_err(Error::io(path))?;
        out.schematics.push(put_schematic(&game, &name, f)?);
    } else if ext(&name) == "zip" {
        let f = File::open(path).map_err(Error::io(path))?;
        let mut zip = zip::ZipArchive::new(f).map_err(|_| broken(&name))?;
        let names: Vec<(usize, String)> = (0..zip.len())
            .filter_map(|i| {
                let e = zip.by_index_raw(i).ok()?;
                let n = e.name().replace('\\', "/");
                (!e.is_dir() && !e.is_symlink() && !n.starts_with("__MACOSX/")).then_some((i, n))
            })
            .collect();
        for root in roots(&names) {
            let title = root.trim_end_matches('/');
            let title = if title.is_empty() { stem.as_str() } else { base(title) };
            out.maps.push(put_map(paths, inst, title, |to| {
                unpack(&mut zip, &names, &root, to, &name)
            })?);
        }
        if out.maps.is_empty() {
            for (i, n) in names.iter().filter(|(_, n)| is_schematic(n)) {
                let e = zip.by_index(*i).map_err(|_| broken(&name))?;
                out.schematics.push(put_schematic(&game, base(n), e)?);
            }
        }
        if out == Added::default() {
            return Err(Error::Other(format!("“{name}” has no map or schematic inside.")));
        }
    } else {
        return Err(Error::Other(
            "Only .zip maps and .litematic, .schem, .schematic and .nbt schematics are supported.".into(),
        ));
    }
    Ok(out)
}

fn broken(name: &str) -> Error {
    Error::Other(format!("Could not unpack “{name}”. Download the file again."))
}

/// Теки з `level.dat`, крім вкладених в інший світ.
fn roots(names: &[(usize, String)]) -> Vec<String> {
    let mut all: Vec<&str> = names
        .iter()
        .filter_map(|(_, n)| n.strip_suffix("level.dat"))
        .filter(|r| r.is_empty() || r.ends_with('/'))
        .collect();
    all.sort();
    let mut out: Vec<String> = Vec::new();
    for r in all {
        if !out.iter().any(|o| r.starts_with(o.as_str())) {
            out.push(r.to_string());
        }
    }
    out
}

fn unpack<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    names: &[(usize, String)],
    root: &str,
    to: &Path,
    archive: &str,
) -> Result<()> {
    for (i, n) in names {
        let Some(rel) = n.strip_prefix(root).filter(|r| *r != "session.lock") else {
            continue;
        };
        let p = safe_join(to, rel)?;
        std::fs::create_dir_all(p.parent().unwrap_or(to)).map_err(Error::io(&p))?;
        let mut f = File::create(&p).map_err(Error::io(&p))?;
        let mut e = zip.by_index(*i).map_err(|_| broken(archive))?;
        copy(&mut e, &mut f, &p, archive)?;
    }
    Ok(())
}

/// Пошкоджений архів і повний диск — різні біди, тож і повідомлення різні.
fn copy(from: &mut impl Read, to: &mut File, path: &Path, name: &str) -> Result<()> {
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = from.read(&mut buf).map_err(|_| broken(name))?;
        if n == 0 {
            return Ok(());
        }
        std::io::Write::write_all(to, &buf[..n]).map_err(Error::io(path))?;
    }
}

fn put_map(paths: &Paths, inst: &str, title: &str, fill: impl FnOnce(&Path) -> Result<()>) -> Result<String> {
    let saves = paths.instance(inst)?.join("saves");
    let backups = paths.root.join("backups").join(inst);
    let temp = Temp(saves.join(format!(".new-{}", new_id())));
    std::fs::create_dir_all(&temp.0).map_err(Error::io(&temp.0))?;
    fill(&temp.0)?;
    let name = free(title, "", |n| saves.join(n).exists() || backups.join(n).exists());
    let to = saves.join(&name);
    std::fs::rename(&temp.0, &to).map_err(Error::io(&to))?;
    Ok(name)
}

fn homes(game: &Path, file: &str) -> Vec<PathBuf> {
    let worldedit = game.join("config/worldedit").is_dir() && ["schem", "schematic"].contains(&ext(file).as_str());
    HOMES[..if worldedit { 2 } else { 1 }]
        .iter()
        .map(|h| game.join(h))
        .collect()
}

fn put_schematic(game: &Path, name: &str, mut from: impl Read) -> Result<String> {
    let homes = homes(game, name);
    let temp = Temp(game.join(format!(".new-{}", new_id())));
    std::fs::create_dir_all(&temp.0).map_err(Error::io(&temp.0))?;
    let part = temp.0.join("file");
    copy(
        &mut from,
        &mut File::create(&part).map_err(Error::io(&part))?,
        &part,
        name,
    )?;
    let (stem, e) = name.rsplit_once('.').unwrap_or((name, ""));
    let file = free(stem, &format!(".{e}"), |n| homes.iter().any(|h| h.join(n).exists()));
    for h in homes {
        std::fs::create_dir_all(&h).map_err(Error::io(&h))?;
        let to = h.join(&file);
        std::fs::copy(&part, &to).map_err(Error::io(&to))?;
    }
    Ok(file)
}

pub fn schematics(game: &Path) -> Vec<Schematic> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<Schematic>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let file = format!("{prefix}{}", e.file_name().to_string_lossy());
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path(), &format!("{file}/"), out),
                Ok(t) if t.is_file() && is_schematic(&file) && out.iter().all(|s| s.file != file) => {
                    let size = e.metadata().map_or(0, |m| m.len());
                    out.push(Schematic { file, size });
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for h in HOMES {
        walk(&game.join(h), "", &mut out);
    }
    out.sort_by_key(|s| s.file.to_lowercase());
    out
}

pub fn remove_schematic(game: &Path, file: &str) -> Result<()> {
    for h in HOMES {
        let p = safe_join(&game.join(h), file)?;
        if is_schematic(file) && p.is_file() {
            std::fs::remove_file(&p).map_err(Error::io(&p))?;
        }
    }
    Ok(())
}

/// Тека наявного світу.
pub fn world(paths: &Paths, inst: &str, name: &str) -> Result<PathBuf> {
    single_name(name)?;
    let dir = paths.instance(inst)?.join("saves").join(name);
    if !dir.is_dir() {
        return Err(Error::Other("World not found.".into()));
    }
    Ok(dir)
}

/// Версія гри, у якій світ відкривали востаннє: рядок `Version.Name` (є з 1.9).
pub fn game_version(level: &Path) -> Option<String> {
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(File::open(level).ok()?)
        .take(64 << 20)
        .read_to_end(&mut data)
        .ok()?;
    let after = |from: usize, tag: &[u8]| {
        let at = data[from..].windows(tag.len()).position(|w| w == tag)?;
        Some(from + at + tag.len())
    };
    let at = after(after(0, b"\x0a\x00\x07Version")?, b"\x08\x00\x04Name")?;
    let len = u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]) as usize;
    let s = std::str::from_utf8(data.get(at + 2..at + 2 + len)?).ok()?;
    (!s.is_empty() && s.len() < 40).then(|| s.to_string())
}
