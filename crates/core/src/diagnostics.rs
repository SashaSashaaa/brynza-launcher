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
        "Грі не вистачило пам'яті",
        "Збільш пам'ять у налаштуваннях або закрий інші програми.",
    ),
    (
        r"Could not reserve enough space|Invalid maximum heap size",
        "Java не може взяти стільки пам'яті",
        "Зменш пам'ять для гри в налаштуваннях.",
    ),
    (
        r"requires (?:any |version |at least )?[^\n]*?of ([\w\- ()]+), which is missing",
        "Бракує мода $1",
        "Знайди й установи його в розділі «Моди».",
    ),
    (
        r"Missing or unsupported mandatory dependencies|Missing Mods?:",
        "Бракує обов'язкових модів",
        "Назви є в журналі поруч із цим рядком. Установи їх у розділі «Моди».",
    ),
    (
        r"DuplicateModsFoundException|Duplicate mods? |Found a duplicate mod|duplicate mandatory mod",
        "Один мод установлено двічі",
        "Вимкни зайву копію в розділі «Моди».",
    ),
    (
        r"Incompatible mods? (?:set|found)|Some of your mods are incompatible",
        "Моди несумісні між собою або з версією гри",
        "Онови моди. Якщо не допоможе, вимикай останні додані по одному.",
    ),
    (
        r"UnsupportedClassVersionError|has been compiled by a more recent version of the Java",
        "Невідповідна версія Java",
        "Очисть поле «Власна Java» у налаштуваннях: лаунчер підбере потрібну сам.",
    ),
    (
        r"Mixin apply (?:for mod (\S+) )?failed|MixinApplyError|InvalidMixinException|MixinTransformerError",
        "Мод $1 не зміг вбудуватися в гру",
        "Онови цей мод або вимкни його.",
    ),
    (
        r"GLFW error 65542|GLFW error 65543|No supported graphics backend|Pixel format not accelerated|No OpenGL context|Couldn't find matching GLX visual",
        "Проблема з відеодрайвером",
        "Онови драйвер відеокарти й перезапусти комп'ютер.",
    ),
    (
        r"GLFW may only be used on the main thread",
        "Несумісний мод на macOS",
        "Якийсь мод відкриває власне вікно. Вимикай моди по одному.",
    ),
    (
        r"xrandr.*No such file|LinuxDisplay\.getAvailableDisplayModes",
        "Не знайдено xrandr",
        "Встанови пакет x11-xserver-utils (або xorg-xrandr).",
    ),
    (
        r"No space left on device|There is not enough space on the disk",
        "Закінчилося місце на диску",
        "Звільни місце й запусти гру знову.",
    ),
    (
        r"Failed to download file|SHA-1 mismatch|ZipException|zip END header not found|Invalid or corrupt jarfile",
        "Пошкоджений файл",
        "Запусти «Перевірити файли» в налаштуваннях.",
    ),
    (
        r"Exception reading .*level\.dat|Failed to load level|Not in GZIP format",
        "Світ може бути пошкоджений",
        "Віднови його з копії в розділі «Світи».",
    ),
    (
        r"\[authlib-injector\].*(?:ERROR|Failed)",
        "Не вдалося підключити ely.by",
        "Перевір інтернет або зіграй в офлайн-режимі.",
    ),
    (
        r"EXCEPTION_ACCESS_VIOLATION|SIGSEGV|A fatal error has been detected by the Java Runtime",
        "Збій на рівні системи",
        "Найчастіше винні відеодрайвер, оверлеї чи запис екрана. Онови драйвер і вимкни їх.",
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
            .join(" ");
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
            ["Грі не вистачило пам'яті"]
        );
        assert_eq!(
            t("- Mod 'Mod Menu' (modmenu) 11.0 requires any version of fabric-api, which is missing!"),
            ["Бракує мода fabric-api"]
        );
        assert_eq!(
            t("Mixin apply for mod sodium failed x"),
            ["Мод sodium не зміг вбудуватися в гру"]
        );
        assert!(t("Setting user: Taras").is_empty());
    }
}
