use crate::{platform::Os, Error, Result};
use std::path::{Component, Path, PathBuf};

/// Усі каталоги лаунчера всередині однієї кореневої папки.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Paths { root: root.into() }
    }
    pub fn database(&self) -> PathBuf {
        self.root.join("brynza.db")
    }
    pub fn manifest_cache(&self) -> PathBuf {
        self.root.join("cache/version_manifest_v2.json")
    }
    pub fn java_index_cache(&self) -> PathBuf {
        self.root.join("cache/java_runtimes.json")
    }
    pub fn version_json(&self, id: &str) -> Result<PathBuf> {
        Ok(self.version_dir(id)?.join(format!("{id}.json")))
    }
    pub fn version_jar(&self, id: &str) -> Result<PathBuf> {
        Ok(self.version_dir(id)?.join(format!("{id}.jar")))
    }
    /// З'являється лише після повного встановлення.
    pub fn version_marker(&self, id: &str) -> Result<PathBuf> {
        Ok(self.version_dir(id)?.join(".complete"))
    }
    fn version_dir(&self, id: &str) -> Result<PathBuf> {
        single_name(id)?;
        Ok(self.root.join("versions").join(id))
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn natives(&self, id: &str, arch: &str) -> Result<PathBuf> {
        single_name(id)?;
        Ok(self.root.join("natives").join(format!("{id}-{arch}")))
    }
    pub fn runtime_dir(&self, platform: &str, component: &str) -> Result<PathBuf> {
        single_name(platform)?;
        single_name(component)?;
        Ok(self.root.join("runtime").join(platform).join(component))
    }
    /// Поки що одна папка гри; окремі профілі з'являться на етапі 4.
    pub fn default_instance(&self) -> PathBuf {
        self.root.join("instances/default")
    }
}

/// Ім'я одного файлу чи папки, без переходів між каталогами.
pub fn single_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.ends_with(['.', ' ']);
    if ok {
        Ok(())
    } else {
        Err(Error::UnsafePath(name.to_string()))
    }
}

/// Приєднує відносний шлях із мережевих даних, не випускаючи його за межі `base`.
pub fn safe_join(base: &Path, relative: &str) -> Result<PathBuf> {
    let bad = || Error::UnsafePath(relative.to_string());
    if relative.is_empty() || relative.contains(['\\', ':', '\0']) {
        return Err(bad());
    }
    let mut out = base.to_path_buf();
    for part in Path::new(relative).components() {
        match part {
            Component::Normal(p) => out.push(p),
            _ => return Err(bad()),
        }
    }
    Ok(out)
}

/// Чи лишається символьне посилання `link -> target` всередині свого кореня.
pub fn link_stays_inside(link: &str, target: &str) -> bool {
    let mut depth = Path::new(link).components().count() as i64 - 1;
    if target.contains(['\\', ':', '\0']) {
        return false;
    }
    for part in Path::new(target).components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            _ => return false,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

pub fn java_executable(runtime: &Path, os: Os) -> PathBuf {
    match os {
        Os::Macos => runtime.join("jre.bundle/Contents/Home/bin/java"),
        Os::Windows => runtime.join("bin/java.exe"),
        Os::Linux => runtime.join("bin/java"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escaping_paths() {
        let base = Path::new("/data");
        assert_eq!(
            safe_join(base, "a/b.jar").unwrap(),
            Path::new("/data/a/b.jar")
        );
        for bad in ["../x", "a/../../x", "/etc/passwd", "C:\\x", "a\\..\\b", ""] {
            assert!(safe_join(base, bad).is_err(), "{bad}");
        }
        assert!(single_name("1.21.4").is_ok());
        assert!(single_name("1.14 Pre-Release 1").is_ok());
        for bad in ["..", "a/b", "", "a\\b"] {
            assert!(single_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn checks_symlinks() {
        assert!(link_stays_inside(
            "legal/java.xml/LICENSE",
            "../java.base/LICENSE"
        ));
        assert!(!link_stays_inside("bin/x", "../../evil"));
        assert!(!link_stays_inside("bin/x", "/etc/passwd"));
    }
}
