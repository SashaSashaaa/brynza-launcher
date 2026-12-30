mod secrets;

use brynza_core::{
    auth,
    download::{Check, OnProgress},
    ely::{Ely, Profile, Ready, Tokens},
    injector,
    install::Installer,
    launch::{self, GameEvent, GameHandle, OnGameEvent},
    logs::LogLine,
    paths::Paths,
    platform::{Arch, Os},
    settings::{Provider, Settings, Store},
    versions::Latest,
    Error,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

struct App {
    installer: Installer,
    store: Mutex<Store>,
    /// Скасування поточного встановлення або перевірки.
    task: Mutex<Option<oneshot::Sender<()>>>,
    running: Arc<AtomicBool>,
    game: Mutex<Option<GameHandle>>,
}

type CmdResult<T> = Result<T, String>;

fn text(e: Error) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Startup {
    settings: Settings,
    ely: Option<Profile>,
    os: Os,
    arch: Arch,
    total_memory_mb: u64,
    data_dir: String,
    launcher_version: &'static str,
    game_running: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionItem {
    id: String,
    kind: String,
    release_time: String,
    installed: bool,
}

#[derive(Serialize)]
struct VersionList {
    latest: Latest,
    versions: Vec<VersionItem>,
    /// Показано збережений список, бо мережі немає.
    offline: bool,
}

#[derive(Serialize, Clone)]
struct Exit {
    code: Option<i32>,
    stopped: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Done,
    Cancelled,
}

#[tauri::command]
fn startup(app: State<'_, App>) -> CmdResult<Startup> {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    Ok(Startup {
        ely: app.store.lock().unwrap().ely_profile().map_err(text)?,
        settings: app.store.lock().unwrap().load().map_err(text)?,
        os: app.installer.target.os,
        arch: app.installer.target.arch,
        total_memory_mb: sys.total_memory() / 1024 / 1024,
        data_dir: app.installer.paths.root.display().to_string(),
        launcher_version: brynza_core::LAUNCHER_VERSION,
        game_running: app.running.load(SeqCst),
    })
}

#[tauri::command]
fn save_settings(app: State<'_, App>, settings: Settings) -> CmdResult<Settings> {
    app.store.lock().unwrap().save(&settings).map_err(text)
}

#[tauri::command]
async fn list_versions(app: State<'_, App>) -> CmdResult<VersionList> {
    let (manifest, offline) = app.installer.manifest().await.map_err(text)?;
    let versions = manifest
        .versions
        .into_iter()
        .map(|v| VersionItem {
            installed: app.installer.is_installed(&v.id),
            id: v.id,
            kind: v.kind,
            release_time: v.release_time,
        })
        .collect();
    Ok(VersionList {
        latest: manifest.latest,
        versions,
        offline,
    })
}

/// Виконує роботу, яку можна скасувати кнопкою; одночасно лише одну.
async fn cancellable<T>(app: &App, work: impl std::future::Future<Output = Result<T, Error>>) -> CmdResult<Option<T>> {
    let (tx, rx) = oneshot::channel();
    {
        let mut slot = app.task.lock().unwrap();
        if slot.is_some() {
            return Err("Зачекай, поки завершиться поточне завантаження.".into());
        }
        *slot = Some(tx);
    }
    let result = tokio::select! {
        r = work => r.map(Some).map_err(text),
        _ = rx => Ok(None),
    };
    *app.task.lock().unwrap() = None;
    result
}

fn progress_sink(handle: &AppHandle) -> OnProgress {
    let handle = handle.clone();
    Arc::new(move |p| {
        let _ = handle.emit("progress", p);
    })
}

fn note(handle: &AppHandle, level: &str, text: String) {
    let line = LogLine {
        level: level.into(),
        source: "Brynza Launcher".into(),
        text,
    };
    let _ = handle.emit("game-log", line);
}

/// `true` — ely.by відповів і гру можна запускати з його авторизацією.
async fn ely_session(app: &App) -> Result<(auth::Session, bool), Error> {
    let profile = app.store.lock().unwrap().ely_profile()?;
    let profile = profile.ok_or_else(|| Error::Auth("Спершу увійди в ely.by.".into()))?;
    let key = format!("ely:{}", profile.uuid);
    let tokens: Tokens = secrets::get(&key)?.ok_or(Error::SessionExpired)?;
    match Ely::new(&app.installer.downloader).prepare(&profile, &tokens).await? {
        Ready::Unreachable(s) => Ok((s, false)),
        Ready::Online(s, fresh, new) => {
            if new != tokens {
                secrets::set(&key, &new)?;
            }
            if fresh != profile {
                app.store.lock().unwrap().set_ely_profile(Some(&fresh))?;
            }
            Ok((s, true))
        }
    }
}

/// `None` — потрібен код двофакторного захисту.
#[tauri::command]
async fn ely_login(
    app: State<'_, App>,
    login: String,
    password: String,
    code: Option<String>,
) -> CmdResult<Option<Profile>> {
    let code = code.filter(|c| !c.trim().is_empty());
    let client = auth::random_token();
    let ely = Ely::new(&app.installer.downloader);
    match ely.login(&login, &password, code.as_deref(), &client).await {
        Err(Error::TwoFactorRequired) => Ok(None),
        Err(e) => Err(text(e)),
        Ok((profile, tokens)) => {
            secrets::set(&format!("ely:{}", profile.uuid), &tokens).map_err(text)?;
            app.store
                .lock()
                .unwrap()
                .set_ely_profile(Some(&profile))
                .map_err(text)?;
            Ok(Some(profile))
        }
    }
}

#[tauri::command]
async fn ely_logout(app: State<'_, App>) -> CmdResult<()> {
    let profile = app.store.lock().unwrap().ely_profile().map_err(text)?;
    if let Some(p) = profile {
        let key = format!("ely:{}", p.uuid);
        if let Ok(Some(tokens)) = secrets::get::<Tokens>(&key) {
            let _ = Ely::new(&app.installer.downloader).logout(&tokens).await;
        }
        secrets::delete(&key).map_err(text)?;
    }
    app.store.lock().unwrap().set_ely_profile(None).map_err(text)
}

#[tauri::command]
async fn play(handle: AppHandle, app: State<'_, App>, version_id: String) -> CmdResult<Outcome> {
    if app.running.load(SeqCst) {
        return Err("Гра вже запущена.".into());
    }
    let settings = app.store.lock().unwrap().load().map_err(text)?;
    let inst = &app.installer;
    let mut jar = None;
    let session = match settings.provider {
        Provider::Offline => auth::offline_session(&settings.nickname).map_err(text)?,
        Provider::Ely => match ely_session(&app).await.map_err(text)? {
            (session, true) => {
                jar = Some(
                    injector::ensure(&inst.paths, &inst.downloader, injector::RELEASE_URL)
                        .await
                        .map_err(text)?,
                );
                session
            }
            (session, false) => {
                note(
                    &handle,
                    "WARN",
                    "ely.by недоступний: гра запускається офлайн, без скіна й серверів ely.by.".into(),
                );
                session
            }
        },
    };
    let progress = progress_sink(&handle);
    let install = inst.install(&version_id, settings.java_path.as_deref(), Check::Quick, &progress);
    let Some(ready) = cancellable(&app, install).await? else {
        return Ok(Outcome::Cancelled);
    };

    let game_dir = inst.paths.default_instance();
    let args = launch::build_args(
        &ready,
        &session,
        &game_dir,
        &inst.paths.libraries(),
        settings.memory_mb,
        jar.as_deref(),
    );
    if app.running.swap(true, SeqCst) {
        return Err("Гра вже запущена.".into());
    }
    if launch::uses_rosetta(&ready, &inst.target) {
        let _ = handle.emit(
            "game-log",
            LogLine {
                level: "INFO".into(),
                source: "Brynza Launcher".into(),
                text: format!("Версія {version_id} не має збірки для Apple Silicon, тому працює через Rosetta 2."),
            },
        );
    }
    let events: OnGameEvent = {
        let (handle, running) = (handle.clone(), app.running.clone());
        Arc::new(move |event| match event {
            GameEvent::Log(line) => {
                let _ = handle.emit("game-log", line);
            }
            GameEvent::Exited { code, stopped } => {
                running.store(false, SeqCst);
                let _ = handle.emit("game-exit", Exit { code, stopped });
            }
        })
    };
    // Подія виходу може прийти раніше, ніж повернеться команда,
    // тому про старт повідомляємо окремою подією до запуску.
    let _ = handle.emit("game-start", &version_id);
    match launch::spawn(&ready.java, &args, &game_dir, vec![session.access_token], events) {
        Ok(game) => {
            *app.game.lock().unwrap() = Some(game);
            Ok(Outcome::Done)
        }
        Err(e) => {
            app.running.store(false, SeqCst);
            let _ = handle.emit(
                "game-exit",
                Exit {
                    code: None,
                    stopped: true,
                },
            );
            Err(text(e))
        }
    }
}

#[tauri::command]
async fn verify(handle: AppHandle, app: State<'_, App>, version_id: String) -> CmdResult<Outcome> {
    if app.running.load(SeqCst) {
        return Err("Спершу закрий гру.".into());
    }
    let settings = app.store.lock().unwrap().load().map_err(text)?;
    let progress = progress_sink(&handle);
    let work = app
        .installer
        .install(&version_id, settings.java_path.as_deref(), Check::Full, &progress);
    Ok(match cancellable(&app, work).await? {
        Some(_) => Outcome::Done,
        None => Outcome::Cancelled,
    })
}

#[tauri::command]
fn cancel(app: State<'_, App>) {
    if let Some(tx) = app.task.lock().unwrap().take() {
        let _ = tx.send(());
    }
}

#[tauri::command]
fn stop_game(app: State<'_, App>) {
    if let Some(game) = app.game.lock().unwrap().as_mut() {
        game.stop();
    }
}

#[tauri::command]
fn open_game_folder(handle: AppHandle, app: State<'_, App>) -> CmdResult<()> {
    let dir = app.installer.paths.default_instance();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    handle
        .opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_site(handle: AppHandle, site: String) -> CmdResult<()> {
    let url = match site.as_str() {
        "minecraft" => "https://www.minecraft.net/",
        "ely-register" => "https://account.ely.by/register",
        "ely-skins" => "https://ely.by/skins",
        _ => return Err("Невідоме посилання.".into()),
    };
    handle.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // BRYNZA_HOME дає змогу тримати дані в іншій папці (тести, флешка).
            let root = match std::env::var_os("BRYNZA_HOME") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let paths = Paths::new(root);
            app.manage(App {
                store: Mutex::new(Store::open(&paths.database())?),
                installer: Installer::new(paths)?,
                task: Mutex::new(None),
                running: Arc::new(AtomicBool::new(false)),
                game: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            startup,
            save_settings,
            list_versions,
            play,
            verify,
            cancel,
            stop_game,
            open_game_folder,
            open_site,
            ely_login,
            ely_logout
        ])
        .run(tauri::generate_context!())
        .expect("не вдалося запустити лаунчер");
}
