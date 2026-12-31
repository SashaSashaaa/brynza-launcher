mod library;
mod secrets;

use brynza_core::{
    accounts::{Account, Provider},
    auth,
    download::{Check, OnProgress},
    ely::{Ely, Profile, Ready, Tokens},
    injector,
    install::Installer,
    launch::{self, GameEvent, GameHandle, OnGameEvent},
    logs::LogLine,
    microsoft::{self, DeviceCode, Microsoft},
    paths::Paths,
    platform::{Arch, Os},
    settings::{Settings, Store},
    skins,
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

type Task = Mutex<Option<oneshot::Sender<()>>>;

struct App {
    installer: Installer,
    store: Mutex<Store>,
    /// Скасування поточного встановлення або перевірки.
    task: Task,
    /// Скасування поточного елемента черги модів.
    queue: Task,
    running: Arc<AtomicBool>,
    game: Mutex<Option<GameHandle>>,
    device: Mutex<Option<DeviceCode>>,
}

type CmdResult<T> = Result<T, String>;

fn idle(app: &App) -> CmdResult<()> {
    if app.running.load(SeqCst) {
        return Err("Close the game first.".into());
    }
    Ok(())
}

fn text(e: Error) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Startup {
    settings: Settings,
    accounts: Vec<Account>,
    microsoft_enabled: bool,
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
    let store = app.store.lock().unwrap();
    Ok(Startup {
        accounts: store.accounts().map_err(text)?,
        microsoft_enabled: microsoft::CLIENT_ID.is_some_and(|c| !c.is_empty()),
        settings: store.load().map_err(text)?,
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
async fn cancellable<T>(
    task: &Task,
    work: impl std::future::Future<Output = Result<T, Error>>,
) -> CmdResult<Option<T>> {
    let (tx, rx) = oneshot::channel();
    {
        let mut slot = task.lock().unwrap();
        if slot.is_some() {
            return Err("Wait until the current download finishes.".into());
        }
        *slot = Some(tx);
    }
    let result = tokio::select! {
        r = work => r.map(Some).map_err(text),
        _ = rx => Ok(None),
    };
    *task.lock().unwrap() = None;
    result
}

fn progress_sink(handle: &AppHandle, event: &'static str) -> OnProgress {
    let handle = handle.clone();
    Arc::new(move |p| {
        let _ = handle.emit(event, p);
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

/// `true` — сервіс входу відповів; інакше гра піде офлайн під тим самим ніком.
async fn account_session(app: &App, account: Account) -> Result<(auth::Session, bool), Error> {
    let Account {
        id: key,
        provider,
        profile,
    } = account;
    let dl = &app.installer.downloader;
    let ready = if provider == Provider::Microsoft {
        let tokens: microsoft::Tokens = secrets::get(&key)?.ok_or(Error::SessionExpired)?;
        let (ready, fresh) = Microsoft::new(dl)?.prepare(&profile, &tokens).await?;
        fresh.map(|t| secrets::set(&key, &t)).transpose()?;
        ready
    } else {
        let tokens: Tokens = secrets::get(&key)?.ok_or(Error::SessionExpired)?;
        let (ready, fresh) = Ely::new(dl).prepare(&profile, &tokens).await?;
        fresh.map(|t| secrets::set(&key, &t)).transpose()?;
        ready
    };
    match ready {
        Ready::Unreachable(s) => Ok((s, false)),
        Ready::Online(s, fresh) => {
            if fresh != profile {
                app.store.lock().unwrap().put_account(&Account::new(provider, fresh))?;
            }
            Ok((s, true))
        }
    }
}

async fn microsoft_skin(app: &App, account: Account, png: Vec<u8>, slim: bool) -> Result<(), Error> {
    match account_session(app, account).await? {
        (s, true) => {
            Microsoft::new(&app.installer.downloader)?
                .upload_skin(&s.access_token, png, slim)
                .await
        }
        _ => Err(Error::Network {
            host: "Microsoft".into(),
        }),
    }
}

#[tauri::command]
async fn ms_start(app: State<'_, App>) -> CmdResult<DeviceCode> {
    let code = Microsoft::new(&app.installer.downloader)
        .map_err(text)?
        .start()
        .await
        .map_err(text)?;
    *app.device.lock().unwrap() = Some(code.clone());
    Ok(code)
}

#[tauri::command]
async fn ms_wait(app: State<'_, App>) -> CmdResult<Option<Account>> {
    let code = app.device.lock().unwrap().take().ok_or("Start signing in again.")?;
    let ms = Microsoft::new(&app.installer.downloader).map_err(text)?;
    let Some((profile, tokens)) = cancellable(&app.task, ms.wait(&code)).await? else {
        return Ok(None);
    };
    signed_in(&app, Provider::Microsoft, profile, &tokens)
}

fn signed_in(
    app: &App,
    provider: Provider,
    profile: Profile,
    tokens: &impl serde::Serialize,
) -> CmdResult<Option<Account>> {
    let a = Account::new(provider, profile);
    secrets::set(&a.id, tokens).map_err(text)?;
    app.store.lock().unwrap().put_account(&a).map_err(text)?;
    Ok(Some(a))
}

/// Додає нік без пароля або міняє ним `old`.
#[tauri::command(async)]
fn account_offline(app: State<'_, App>, name: String, old: Option<String>) -> CmdResult<Account> {
    let a = Account::offline(&name).map_err(text)?;
    let store = app.store.lock().unwrap();
    match old {
        Some(old) => store.rename_offline(&old, &a),
        None => store.put_account(&a),
    }
    .map_err(text)?;
    Ok(a)
}

/// `None` — потрібен код двофакторного захисту.
#[tauri::command]
async fn ely_login(
    app: State<'_, App>,
    login: String,
    password: String,
    code: Option<String>,
) -> CmdResult<Option<Account>> {
    let code = code.filter(|c| !c.trim().is_empty());
    let client = auth::random_token();
    let ely = Ely::new(&app.installer.downloader);
    match ely.login(&login, &password, code.as_deref(), &client).await {
        Err(Error::TwoFactorRequired) => Ok(None),
        Err(e) => Err(text(e)),
        Ok((profile, tokens)) => signed_in(&app, Provider::Ely, profile, &tokens),
    }
}

#[tauri::command]
async fn account_remove(app: State<'_, App>, id: String) -> CmdResult<()> {
    let all = app.store.lock().unwrap().accounts().map_err(text)?;
    let Some(a) = all.into_iter().find(|a| a.id == id) else {
        return Ok(());
    };
    if a.provider == Provider::Ely {
        if let Ok(Some(tokens)) = secrets::get::<Tokens>(&id) {
            let _ = Ely::new(&app.installer.downloader).logout(&tokens).await;
        }
    }
    if a.provider != Provider::Offline {
        secrets::delete(&id).map_err(text)?;
    }
    app.store.lock().unwrap().remove_account(&id).map_err(text)
}

/// Новіший випуск лаунчера, якщо він є.
#[tauri::command]
async fn check_update(app: State<'_, App>) -> CmdResult<Option<String>> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let url = "https://api.github.com/repos/SashaSashaaa/brynza-launcher/releases/latest";
    let Ok(bytes) = app.installer.downloader.get_bytes(url).await else {
        return Ok(None);
    };
    let Ok(r) = serde_json::from_slice::<Release>(&bytes) else {
        return Ok(None);
    };
    let num = |v: &str| {
        v.trim_start_matches('v')
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect::<Vec<u32>>()
    };
    Ok((num(&r.tag_name) > num(brynza_core::LAUNCHER_VERSION)).then_some(r.tag_name))
}

#[tauri::command]
async fn play(handle: AppHandle, app: State<'_, App>, instance_id: String) -> CmdResult<Outcome> {
    if app.running.load(SeqCst) {
        return Err("The game is already running.".into());
    }
    let settings = app.store.lock().unwrap().load().map_err(text)?;
    let mut profile = app.store.lock().unwrap().instance(&instance_id).map_err(text)?;
    let version_id = profile.version_id.clone();
    let game_dir = app.installer.paths.instance(&instance_id).map_err(text)?;
    let inst = &app.installer;
    let mut jar = None;
    let account = app.store.lock().unwrap().account().map_err(text)?;
    let account = account.ok_or("Add an account first.")?;
    let ely = account.provider == Provider::Ely;
    let session = match account.provider {
        Provider::Offline => auth::offline_session(&account.profile.name).map_err(text)?,
        _ => match account_session(&app, account).await.map_err(text)? {
            (session, true) if ely => {
                jar = Some(
                    injector::Agent::prepare(&inst.paths, &inst.downloader)
                        .await
                        .map_err(text)?,
                );
                session
            }
            (session, true) => session,
            (session, false) => {
                note(
                    &handle,
                    "WARN",
                    "The sign-in service is unavailable: the game starts offline, without a skin or online servers."
                        .into(),
                );
                session
            }
        },
    };
    let progress = progress_sink(&handle, "progress");
    let install = inst.install(
        &version_id,
        profile.loader.zip(profile.loader_version.as_deref()),
        &game_dir,
        settings.java_path.as_deref(),
        Check::Quick,
        &progress,
    );
    let Some(ready) = cancellable(&app.task, install).await? else {
        return Ok(Outcome::Cancelled);
    };

    let mut args = launch::build_args(
        &ready,
        &session,
        &game_dir,
        &inst.paths.libraries(),
        profile.memory_mb.unwrap_or(settings.memory_mb),
        jar.as_ref(),
    );
    if settings.fullscreen && launch::supports_fullscreen(&ready.detail) {
        args.push("--fullscreen".into());
    }
    if session.access_token == "0" {
        if let Some(id) = &settings.skin_id {
            let png = skins::file(&inst.paths, id).ok().and_then(|p| std::fs::read(p).ok());
            if let Some(png) = png {
                skins::apply_local(&game_dir, &session.name, &png).map_err(text)?;
            }
        }
    }
    profile.last_played = Some(brynza_core::instances::now());
    app.store.lock().unwrap().put_instance(&profile).map_err(text)?;
    if app.running.swap(true, SeqCst) {
        return Err("The game is already running.".into());
    }
    if launch::uses_rosetta(&ready, &inst.target) {
        let _ = handle.emit(
            "game-log",
            LogLine {
                level: "INFO".into(),
                source: "Brynza Launcher".into(),
                text: format!("Version {version_id} has no Apple Silicon build, so it runs through Rosetta 2."),
            },
        );
    }
    let events: OnGameEvent = {
        let (handle, running) = (handle.clone(), app.running.clone());
        let (started, id) = (std::time::Instant::now(), instance_id.clone());
        Arc::new(move |event| match event {
            GameEvent::Log(line) => {
                let _ = handle.emit("game-log", line);
            }
            GameEvent::Exited { code, stopped } => {
                let app = handle.state::<App>();
                let _ = app.store.lock().unwrap().add_played(&id, started.elapsed().as_secs());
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
async fn verify(handle: AppHandle, app: State<'_, App>, instance_id: String) -> CmdResult<Outcome> {
    if app.running.load(SeqCst) {
        return Err("Close the game first.".into());
    }
    let settings = app.store.lock().unwrap().load().map_err(text)?;
    let profile = app.store.lock().unwrap().instance(&instance_id).map_err(text)?;
    let version_id = profile.version_id.clone();
    let game_dir = app.installer.paths.instance(&instance_id).map_err(text)?;
    let progress = progress_sink(&handle, "progress");
    let work = app.installer.install(
        &version_id,
        profile.loader.zip(profile.loader_version.as_deref()),
        &game_dir,
        settings.java_path.as_deref(),
        Check::Full,
        &progress,
    );
    Ok(match cancellable(&app.task, work).await? {
        Some(_) => Outcome::Done,
        None => Outcome::Cancelled,
    })
}

#[tauri::command]
fn cancel(app: State<'_, App>, queue: bool) {
    let task = if queue { &app.queue } else { &app.task };
    if let Some(tx) = task.lock().unwrap().take() {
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
fn open_game_folder(handle: AppHandle, app: State<'_, App>, id: String) -> CmdResult<()> {
    let dir = app.installer.paths.instance(&id).map_err(text)?;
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
        "microsoft-code" => "https://www.microsoft.com/link",
        "releases" => "https://github.com/SashaSashaaa/brynza-launcher/releases/latest",
        "maps" => "https://www.planetminecraft.com/projects/",
        "schematics" => "https://www.minecraft-schematics.com/",
        "ely-skins" => "https://ely.by/skins",
        _ => return Err("Unknown link.".into()),
    };
    handle.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Сторінка мода на Modrinth.
#[tauri::command]
fn open_project(handle: AppHandle, project: String) -> CmdResult<()> {
    if project.is_empty() || !project.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Unknown link.".into());
    }
    let url = format!("https://modrinth.com/project/{project}");
    handle.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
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
                queue: Mutex::new(None),
                running: Arc::new(AtomicBool::new(false)),
                game: Mutex::new(None),
                device: Mutex::new(None),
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
            account_remove,
            account_offline,
            ms_start,
            ms_wait,
            check_update,
            library::instances,
            library::save_instance,
            library::copy_instance,
            library::delete_instance,
            library::loader_versions,
            library::content_list,
            library::content_search,
            library::content_icons,
            library::content_install,
            library::content_updates,
            library::content_update_all,
            library::content_toggle,
            library::content_remove,
            library::content_links,
            library::content_fit,
            open_project,
            library::content_add,
            library::pack_import,
            library::pack_export,
            library::pack_list,
            library::pack_remove,
            library::world_list,
            library::world_backup,
            library::world_restore,
            library::world_forget,
            library::world_delete,
            library::map_add,
            library::schematic_list,
            library::schematic_remove,
            library::diagnose,
            library::skin_list,
            library::skin_save,
            library::skin_import,
            library::skin_import_url,
            library::skin_delete,
            library::skin_export,
            library::skin_template,
            library::skin_apply
        ])
        .run(tauri::generate_context!())
        .expect("не вдалося запустити лаунчер");
}
