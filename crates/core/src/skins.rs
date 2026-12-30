use crate::content::{Item, Kind};
use crate::download::write_atomic;
use crate::paths::{single_name, Paths};
use crate::settings::Store;
use crate::{Error, Result};
use rusqlite::params;
use serde::Serialize;
use std::path::{Path, PathBuf};

const MAX_BYTES: usize = 1024 * 1024;
pub type Pixels = Vec<u8>;

#[derive(Debug, Clone, Serialize)]
pub struct Skin {
    pub id: String,
    pub name: String,
    pub tags: String,
    pub slim: bool,
    pub source: String,
    pub created: i64,
    pub image: String,
}

fn bad(s: &str) -> Error {
    Error::Other(s.into())
}

fn decode(bytes: &[u8]) -> Result<(Pixels, u32)> {
    if bytes.len() > MAX_BYTES {
        return Err(bad("Файл завеликий: скін має бути до 1 МБ."));
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(bad("Скін має бути у форматі PNG."));
    }
    let broken = |_| bad("PNG пошкоджено.");
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().map_err(broken)?;
    let (w, h) = (r.info().width, r.info().height);
    if w != 64 || (h != 64 && h != 32) {
        return Err(bad(&format!("Розмір {w}×{h} не підходить: потрібно 64×64 або 64×32.")));
    }
    let mut buf = vec![0; r.output_buffer_size().ok_or_else(|| bad("PNG пошкоджено."))?];
    let info = r.next_frame(&mut buf).map_err(broken)?;
    let px = &buf[..info.buffer_size()];
    let out = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::GrayscaleAlpha => px.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => return Err(bad("Непідтримуваний формат PNG.")),
    };
    Ok((out, h))
}

fn encode(px: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 64, 64);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut w| w.write_image_data(px))
        .expect("запис PNG у пам'ять");
    out
}

/// Базові ділянки розгортки: (x, y, ширина, висота, глибина, лінія зсуву V).
fn boxes(slim: bool) -> [(usize, usize, usize, usize, usize); 6] {
    let a = if slim { 3 } else { 4 };
    [
        (0, 0, 8, 8, 8),
        (16, 16, 8, 12, 4),
        (40, 16, a, 12, 4),
        (32, 48, a, 12, 4),
        (0, 16, 4, 12, 4),
        (16, 48, 4, 12, 4),
    ]
}

fn is_base(slim: bool, x: usize, y: usize) -> bool {
    boxes(slim).iter().any(|&(u, v, w, h, d)| {
        let top = y >= v && y < v + d && x >= u + d && x < u + d + 2 * w;
        let side = y >= v + d && y < v + d + h && x >= u && x < u + 2 * (w + d);
        top || side
    })
}

fn mirror_limb(px: &mut [u8], from: (usize, usize), to: (usize, usize)) {
    let src = px.to_vec();
    let mut face = |sx: usize, sy: usize, dx: usize, dy: usize, h: usize| {
        for y in 0..h {
            for x in 0..4 {
                let (s, d) = (
                    ((from.1 + sy + y) * 64 + from.0 + sx + 3 - x) * 4,
                    ((to.1 + dy + y) * 64 + to.0 + dx + x) * 4,
                );
                px[d..d + 4].copy_from_slice(&src[s..s + 4]);
            }
        }
    };
    face(4, 0, 4, 0, 4);
    face(8, 0, 8, 0, 4);
    face(8, 4, 0, 4, 12);
    face(4, 4, 4, 4, 12);
    face(0, 4, 8, 4, 12);
    face(12, 4, 12, 4, 12);
}

/// Перевіряє й приводить до 64×64 RGBA. Повертає PNG і чи модель тонка.
pub fn normalize(bytes: &[u8], slim: Option<bool>) -> Result<(Vec<u8>, bool)> {
    let (mut px, h) = decode(bytes)?;
    if h == 32 {
        px.resize(64 * 64 * 4, 0);
        // Старі скіни часто мають суцільний «шолом»: він закрив би голову.
        let hat = |x: usize, y: usize| (y * 64 + x) * 4 + 3;
        let solid = (0..16).all(|y| (32..64).all(|x| px[hat(x, y)] == 255));
        if solid {
            (0..16).for_each(|y| (32..64).for_each(|x| px[hat(x, y)] = 0));
        }
        mirror_limb(&mut px, (0, 16), (16, 48));
        mirror_limb(&mut px, (40, 16), (32, 48));
    }
    let guess = h == 64 && (20..32).all(|y| px[(y * 64 + 54) * 4 + 3] == 0);
    let slim = slim.unwrap_or(guess);
    for y in 0..64 {
        for x in 0..64 {
            let a = (y * 64 + x) * 4 + 3;
            if is_base(slim, x, y) {
                px[a] = 255;
            } else if slim && is_base(false, x, y) {
                px[a - 3..=a].fill(0);
            }
        }
    }
    Ok((encode(&px), slim))
}

pub fn file(paths: &Paths, id: &str) -> Result<PathBuf> {
    single_name(id)?;
    Ok(paths.root.join("skins").join(format!("{id}.png")))
}

impl Store {
    pub fn skins(&self, paths: &Paths) -> Result<Vec<Skin>> {
        use base64::Engine;
        let mut q = self
            .db
            .prepare("SELECT id, name, tags, slim, source, created FROM skins ORDER BY created DESC, rowid DESC")?;
        let rows = q.query_map([], |r| {
            Ok(Skin {
                id: r.get(0)?,
                name: r.get(1)?,
                tags: r.get(2)?,
                slim: r.get(3)?,
                source: r.get(4)?,
                created: r.get(5)?,
                image: String::new(),
            })
        })?;
        let mut out = Vec::new();
        for s in rows {
            let mut s = s?;
            if let Ok(b) = std::fs::read(file(paths, &s.id)?) {
                s.image = format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(b)
                );
                out.push(s);
            }
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put_skin(
        &self,
        paths: &Paths,
        id: Option<&str>,
        name: &str,
        tags: &str,
        slim: Option<bool>,
        source: &str,
        bytes: &[u8],
    ) -> Result<String> {
        let (png, slim) = normalize(bytes, slim)?;
        let id = id.map_or_else(crate::instances::new_id, String::from);
        write_atomic(&file(paths, &id)?, &png)?;
        let name = if name.trim().is_empty() {
            "Без назви"
        } else {
            name.trim()
        };
        self.db.execute(
            "INSERT INTO skins (id, name, tags, slim, source, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET name = ?2, tags = ?3, slim = ?4",
            params![id, name, tags.trim(), slim, source, crate::instances::now()],
        )?;
        Ok(id)
    }

    pub fn delete_skin(&self, paths: &Paths, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM skins WHERE id = ?1", [id])?;
        let _ = std::fs::remove_file(file(paths, id)?);
        Ok(())
    }
}

/// Кладе скін туди, де його шукає мод CustomSkinLoader.
pub fn apply_local(game_dir: &Path, nickname: &str, png: &[u8]) -> Result<()> {
    crate::auth::validate_nickname(nickname)?;
    let dir = game_dir.join("CustomSkinLoader");
    write_atomic(&dir.join(format!("LocalSkin/skins/{nickname}.png")), png)?;
    let site = serde_json::json!({"name": "BrynzaLocal", "type": "Legacy", "checkPNG": false,
        "skin": "LocalSkin/skins/{USERNAME}.png", "model": "auto"});
    write_atomic(&dir.join("ExtraList/BrynzaLocal.json"), site.to_string().as_bytes())
}

pub fn has_loader_mod(items: &[crate::content::Entry]) -> bool {
    items
        .iter()
        .any(|e| e.kind == Kind::Mod && e.enabled && e.file.to_lowercase().contains("customskinloader"))
}

pub fn is_loader_mod(i: &Item) -> bool {
    i.file.to_lowercase().contains("customskinloader")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        let data: Vec<u8> = (0..w * h)
            .flat_map(|i| [(i % 64) as u8, (i / 64) as u8, 9, 200])
            .collect();
        e.write_header().unwrap().write_image_data(&data).unwrap();
        out
    }

    #[test]
    fn validates_input() {
        assert!(normalize(b"<svg/>", None).is_err());
        assert!(normalize(&png(128, 128), None).is_err());
        assert!(normalize(&vec![0; MAX_BYTES + 1], None).is_err());
        let ok = png(64, 64);
        assert!(normalize(&ok[..ok.len() / 2], None).is_err());
        let (out, slim) = normalize(&ok, None).unwrap();
        assert!(!slim);
        let (px, _) = decode(&out).unwrap();
        assert_eq!(px[(8 * 64 + 8) * 4 + 3], 255);
        assert_eq!(px[(8 * 64 + 40) * 4 + 3], 200);
        let (out, _) = normalize(&ok, Some(true)).unwrap();
        assert!(normalize(&out, None).unwrap().1);
    }

    #[test]
    fn converts_legacy() {
        let (px, h) = decode(&normalize(&png(64, 32), None).unwrap().0).unwrap();
        assert_eq!(h, 64);
        let at = |x: usize, y: usize| px[(y * 64 + x) * 4..][..2].to_vec();
        assert_eq!(at(20, 52), [7, 20]);
        assert_eq!(at(16, 52), [11, 20]);
    }

    #[test]
    fn library_holds_many() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let store = Store::open(&paths.database()).unwrap();
        for i in 0..100 {
            store
                .put_skin(&paths, None, &format!("s{i}"), "", None, "файл", &png(64, 64))
                .unwrap();
        }
        let t = std::time::Instant::now();
        let all = store.skins(&paths).unwrap();
        assert_eq!(all.len(), 100);
        assert!(t.elapsed().as_millis() < 1000);
        store.delete_skin(&paths, &all[0].id).unwrap();
        assert_eq!(store.skins(&paths).unwrap().len(), 99);
    }
}
