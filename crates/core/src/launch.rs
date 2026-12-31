use crate::auth::Session;
use crate::install::Installed;
use crate::java::hide_console;
use crate::logs::{LogLine, LogParser};
use crate::platform::{Arch, Os};
use crate::versions::select_args;
use crate::{Error, Result, LAUNCHER_NAME, LAUNCHER_VERSION};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::oneshot;

/// Аргументи Java у порядку: JVM → головний клас → гра.
/// `injector` передається лише для входу через ely.by.
pub fn build_args(
    inst: &Installed,
    session: &Session,
    game_dir: &Path,
    libraries: &Path,
    memory_mb: u32,
    injector: Option<&crate::injector::Agent>,
) -> Vec<String> {
    let d = &inst.detail;
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let sep = inst.target.classpath_separator();
    let classpath = inst.classpath.iter().map(|p| s(p)).collect::<Vec<_>>().join(sep);
    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", session.name.clone()),
        ("auth_uuid", session.uuid.replace('-', "")),
        ("auth_access_token", session.access_token.clone()),
        (
            "auth_session",
            format!("token:{}:{}", session.access_token, session.uuid.replace('-', "")),
        ),
        ("user_type", session.user_type.into()),
        ("user_properties", "{}".into()),
        ("version_name", d.id.clone()),
        ("version_type", d.kind.clone()),
        ("game_directory", s(game_dir)),
        ("assets_root", s(&inst.assets_root)),
        ("assets_index_name", d.asset_index.id.clone()),
        ("game_assets", s(&inst.legacy_assets)),
        ("natives_directory", s(&inst.natives)),
        ("library_directory", s(libraries)),
        ("classpath_separator", sep.into()),
        ("classpath", classpath),
        ("launcher_name", LAUNCHER_NAME.into()),
        ("launcher_version", LAUNCHER_VERSION.into()),
    ]);
    let fill = |a: String| substitute(&a, &vars);

    let mut out = vec![format!("-Xms{}M", memory_mb.min(512)), format!("-Xmx{memory_mb}M")];
    if let Some(agent) = injector {
        out.extend(agent.args());
    }
    match &d.arguments {
        Some(args) if !args.jvm.is_empty() => {
            out.extend(select_args(&args.jvm, &inst.target).into_iter().map(fill));
        }
        // Старий формат описує лише аргументи гри.
        _ => {
            out.extend(["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"].map(|a| fill(a.to_string())))
        }
    }
    out.extend(select_args(&d.extra.jvm, &inst.target).into_iter().map(fill));
    if let (Some(path), Some(cfg)) = (&inst.log_config, d.logging.as_ref().and_then(|l| l.client.as_ref())) {
        // Ця конфігурація також закриває вразливість Log4Shell у 1.7–1.18.
        out.push(cfg.argument.replace("${path}", &s(path)));
    }
    out.push(d.main_class.clone());
    if let Some(args) = &d.arguments {
        out.extend(select_args(&args.game, &inst.target).into_iter().map(fill));
    }
    if let Some(line) = &d.minecraft_arguments {
        // Спершу ділимо, потім підставляємо: шляхи можуть містити пробіли.
        out.extend(line.split_whitespace().map(|a| fill(a.to_string())));
    }
    out.extend(select_args(&d.extra.game, &inst.target).into_iter().map(fill));
    out
}

/// `--fullscreen` розуміють версії з іменованими аргументами, тобто від 1.6.
pub fn supports_fullscreen(d: &crate::versions::VersionDetail) -> bool {
    d.arguments.is_some() || d.minecraft_arguments.as_ref().is_some_and(|a| a.contains("--"))
}

/// Один прохід, тому значення з `${...}` усередині вдруге не розгортаються.
/// Невідомі змінні стають порожніми.
fn substitute(input: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find("${") {
        let Some(len) = rest[start..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        if let Some(v) = vars.get(&rest[start + 2..start + len]) {
            out.push_str(v);
        }
        rest = &rest[start + len + 1..];
    }
    out + rest
}

#[derive(Debug, Clone)]
pub enum GameEvent {
    Log(LogLine),
    /// `None` — процес завершено сигналом.
    Exited {
        code: Option<i32>,
        stopped: bool,
    },
}

pub struct GameHandle {
    stop: Option<oneshot::Sender<()>>,
}

impl GameHandle {
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
    }
}

pub type OnGameEvent = Arc<dyn Fn(GameEvent) + Send + Sync>;

/// Запускає гру. Викликати всередині tokio runtime.
pub fn spawn(
    java: &Path,
    args: &[String],
    game_dir: &Path,
    secrets: Vec<String>,
    on_event: OnGameEvent,
) -> Result<GameHandle> {
    let on_event = redacting(secrets, on_event);
    std::fs::create_dir_all(game_dir).map_err(Error::io(game_dir))?;
    let mut cmd = tokio::process::Command::new(java);
    cmd.args(args)
        .current_dir(game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Глобальні параметри Java користувача могли б змінити гру непомітно.
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS");
    if std::env::var_os("APPIMAGE").is_some() {
        // Бібліотеки з AppImage не повинні потрапити у гру.
        cmd.env_remove("LD_LIBRARY_PATH");
    }
    hide_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| match e.raw_os_error() {
        // EBADARCH: немає Rosetta 2.
        Some(86) if cfg!(target_os = "macos") => Error::RosettaMissing,
        _ => Error::JavaBroken {
            path: java.display().to_string(),
            reason: e.to_string(),
        },
    })?;
    let out = child.stdout.take().map(|p| tokio::spawn(pump(p, on_event.clone())));
    let err = child.stderr.take().map(|p| tokio::spawn(pump(p, on_event.clone())));
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        // Якщо відправника просто знищено, гра працює далі.
        let stop = async {
            if rx.await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        let (status, stopped) = tokio::select! {
            s = child.wait() => (s, false),
            _ = stop => {
                let _ = child.start_kill();
                (child.wait().await, true)
            }
        };
        // Дочитуємо журнал, але не чекаємо вічно на дочірні процеси гри.
        let drain = async {
            for t in [out, err].into_iter().flatten() {
                let _ = t.await;
            }
        };
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), drain).await;
        on_event(GameEvent::Exited {
            code: status.ok().and_then(|s| s.code()),
            stopped,
        });
    });
    Ok(GameHandle { stop: Some(tx) })
}

/// Старі версії друкують токен у журнал («Session ID is token:…»), тож ховаємо його.
fn redacting(secrets: Vec<String>, next: OnGameEvent) -> OnGameEvent {
    // Короткі значення (офлайн-токен «0») не є таємницею.
    let secrets: Vec<String> = secrets.into_iter().filter(|s| s.len() >= 8).collect();
    Arc::new(move |event| {
        next(match event {
            GameEvent::Log(mut line) => {
                for s in &secrets {
                    line.text = line.text.replace(s, "<hidden>");
                }
                GameEvent::Log(line)
            }
            other => other,
        })
    })
}

async fn pump(pipe: impl AsyncRead + Unpin, on_event: OnGameEvent) {
    let mut reader = BufReader::new(pipe);
    let mut parser = LogParser::default();
    let mut buf = Vec::new();
    // Не `lines()`: стара Java на Windows пише не в UTF-8.
    while matches!(reader.read_until(b'\n', &mut buf).await, Ok(n) if n > 0) {
        let line = String::from_utf8_lossy(&buf);
        if let Some(l) = parser.feed(line.trim_end_matches(['\r', '\n'])) {
            on_event(GameEvent::Log(l));
        }
        buf.clear();
    }
    if let Some(l) = parser.flush() {
        on_event(GameEvent::Log(l));
    }
}

/// Чи піде ця версія через Rosetta 2 — щоб попередити в інтерфейсі.
pub fn uses_rosetta(inst: &Installed, host: &crate::platform::Target) -> bool {
    host.os == Os::Macos && host.arch == Arch::Arm64 && inst.target.arch == Arch::X64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitutes_once() {
        let vars = HashMap::from([("a", "${b}".to_string()), ("b", "x".to_string())]);
        assert_eq!(substitute("--n=${a};${b}${zzz}!", &vars), "--n=${b};x!");
        assert_eq!(substitute("tail ${open", &vars), "tail ${open");
    }
}
