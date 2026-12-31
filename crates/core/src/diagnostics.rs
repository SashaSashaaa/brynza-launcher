use regex::Regex;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Advice {
    pub title: String,
    pub advice: String,
}

const RULES: &[(&str, &str, &str)] = &[
    (
        r"java\.lang\.OutOfMemoryError|There is insufficient memory for the Java",
        "The game ran out of memory",
        "Raise the memory in the settings or close other programs.",
    ),
    (
        r"Could not reserve enough space|Invalid maximum heap size",
        "Java cannot take that much memory",
        "Lower the game memory in the settings.",
    ),
    (
        r"requires (?:any |version |at least )?[^\n]*?of ([\w\- ()]+), which is missing",
        "Missing mod: $1",
        "Find and install it in “Mods”.",
    ),
    (
        r"Missing or unsupported mandatory dependencies|Missing Mods?:",
        "Required mods are missing",
        "Their names are in the log next to this line. Install them in “Mods”.",
    ),
    (
        r"DuplicateModsFoundException|Duplicate mods? |Found a duplicate mod|duplicate mandatory mod",
        "One mod is installed twice",
        "Disable the extra copy in “Mods”.",
    ),
    (
        r"Incompatible mods? (?:set|found)|Some of your mods are incompatible",
        "Mods conflict with each other or with the game version",
        "If “Mods” shows a “Match to…” button, press it. If that does not help, disable the most recently added mods one by one.",
    ),
    (
        r"UnsupportedClassVersionError|has been compiled by a more recent version of the Java",
        "Wrong Java version",
        "Clear “Custom Java” in the settings: the launcher will pick the right one itself.",
    ),
    (
        r"Mixin apply (?:for mod (\S+) )?failed|MixinApplyError|InvalidMixinException|MixinTransformerError",
        "A mod could not hook into the game: $1",
        "Update this mod or disable it.",
    ),
    (
        r"GLFW error 65542|GLFW error 65543|No supported graphics backend|Pixel format not accelerated|No OpenGL context|Couldn't find matching GLX visual",
        "Graphics driver problem",
        "Update your graphics driver and restart the computer.",
    ),
    (
        r"GLFW may only be used on the main thread",
        "A mod is incompatible with macOS",
        "Some mod opens its own window. Disable mods one by one.",
    ),
    (
        r"xrandr.*No such file|LinuxDisplay\.getAvailableDisplayModes",
        "xrandr not found",
        "Install the x11-xserver-utils package (or xorg-xrandr).",
    ),
    (
        r"No space left on device|There is not enough space on the disk",
        "The disk is full",
        "Free up some space and start the game again.",
    ),
    (
        r"Failed to download file|SHA-1 mismatch|ZipException|zip END header not found|Invalid or corrupt jarfile",
        "Damaged file",
        "Run “Check files” in the settings.",
    ),
    (
        r"Exception reading .*level\.dat|Failed to load level|Not in GZIP format",
        "The world may be damaged",
        "Restore it from a backup in “Worlds”.",
    ),
    (
        r"\[authlib-injector\].*(?:ERROR|Failed)",
        "Could not connect to ely.by",
        "Check your internet or play in offline mode.",
    ),
    (
        r"EXCEPTION_ACCESS_VIOLATION|SIGSEGV|A fatal error has been detected by the Java Runtime",
        "System-level crash",
        "Usually caused by the graphics driver, overlays or screen recording. Update the driver and turn them off.",
    ),
];

pub fn analyse(text: &str) -> Vec<Advice> {
    let mut out: Vec<Advice> = Vec::new();
    for (re, title, advice) in RULES {
        let Some(c) = Regex::new(re).expect("правило").captures(text) else {
            continue;
        };
        let name = c.get(1).map_or("", |m| m.as_str().trim());
        let title = title
            .replace("$1", name)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_end_matches(':')
            .to_string();
        if !out.iter().any(|a| a.title == title) {
            out.push(Advice {
                title,
                advice: advice.to_string(),
            });
        }
    }
    out
}

/// Найновіший звіт про збій, створений після запуску гри.
pub fn crash_report(game_dir: &Path, since: i64) -> Option<String> {
    let new = |p: &Path| {
        p.metadata()
            .ok()?
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs() as i64)
    };
    let reports = std::fs::read_dir(game_dir.join("crash-reports"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path());
    let jvm = std::fs::read_dir(game_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("hs_err_pid"))
        });
    let last = reports
        .chain(jvm)
        .filter_map(|p| Some((new(&p)?, p)))
        .filter(|(t, _)| *t >= since)
        .max()?;
    std::fs::read(last.1)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_causes() {
        let t = |s: &str| analyse(s).into_iter().map(|a| a.title).collect::<Vec<_>>();
        assert_eq!(
            t("java.lang.OutOfMemoryError: Java heap space"),
            ["The game ran out of memory"]
        );
        assert_eq!(
            t("- Mod 'Mod Menu' (modmenu) 11.0 requires any version of fabric-api, which is missing!"),
            ["Missing mod: fabric-api"]
        );
        assert_eq!(
            t("Mixin apply for mod sodium failed x"),
            ["A mod could not hook into the game: sodium"]
        );
        assert!(t("Setting user: Taras").is_empty());
    }
}
