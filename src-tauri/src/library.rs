use crate::{cancellable, idle, progress_sink, text, App, CmdResult, Outcome};
use base64::Engine;
use brynza_core::{
    accounts::Provider,
    content::{self, Entry, Found, Item, Kind},
    diagnostics::{self, Advice},
    fit::{self, Fit, Links},
    instances::Instance,
    loaders::{self, Loader},
    maps::{self, Added, Schematic},
    packs::Pack,
    skins::{self, Skin},
    worlds::{self, World},
    Error,
};
use std::{collections::HashSet, path::PathBuf};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

pub fn dir(app: &App, id: &str) -> CmdResult<PathBuf> {
    app.installer.paths.instance(id).map_err(text)
}

fn entries(app: &App, id: &str) -> CmdResult<Vec<Entry>> {
    app.store.lock().unwrap().content(&dir(app, id)?, id).map_err(text)
}

#[tauri::command(async)]
pub fn instances(app: State<'_, App>) -> CmdResult<Vec<Instance>> {
    app.store.lock().unwrap().instances().map_err(text)
}

#[tauri::command(async)]
pub fn save_instance(app: State<'_, App>, mut instance: Instance) -> CmdResult<Instance> {
    let store = app.store.lock().unwrap();
    if instance.id.is_empty() {
        let first = store.instances().map_err(text)?.is_empty();
        instance.id = if first {
            "default".into()
        } else {
            brynza_core::instances::new_id()
        };
    }
    store.put_instance(&instance).map_err(text)?;
    Ok(instance)
}

#[tauri::command(async)]
pub fn copy_instance(app: State<'_, App>, id: String) -> CmdResult<Instance> {
    app.store
        .lock()
        .unwrap()
        .copy_instance(&app.installer.paths, &id)
        .map_err(text)
}

#[tauri::command(async)]
pub fn delete_instance(app: State<'_, App>, id: String) -> CmdResult<()> {
    idle(&app)?;
    let d = dir(&app, &id)?;
    if d.exists() {
        trash::delete(&d).map_err(|e| format!("Could not move the profile to the trash: {e}"))?;
    }
    app.store.lock().unwrap().delete_instance(&id).map_err(text)
}

#[tauri::command]
pub async fn loader_versions(app: State<'_, App>, loader: Loader, version_id: String) -> CmdResult<Vec<String>> {
    loaders::versions(&app.installer.downloader, loader, &version_id)
        .await
        .map_err(text)
}

#[tauri::command(async)]
pub fn content_list(app: State<'_, App>, id: String) -> CmdResult<Vec<Entry>> {
    entries(&app, &id)
}

/// Дозавантажує іконки, яких бракує в базі; `true` — список змінився.
#[tauri::command]
pub async fn content_icons(app: State<'_, App>, id: String) -> CmdResult<bool> {
    let ids: Vec<String> = entries(&app, &id)?
        .into_iter()
        .filter(|e| e.icon_url.is_none())
        .filter_map(|e| e.project_id)
        .collect();
    let icons = content::icons(&app.installer.downloader, &ids).await.map_err(text)?;
    app.store.lock().unwrap().set_icons(&icons).map_err(text)?;
    Ok(!icons.is_empty())
}

#[tauri::command]
pub async fn content_search(
    app: State<'_, App>,
    id: Option<String>,
    kind: Kind,
    query: String,
    categories: Vec<String>,
    offset: u32,
) -> CmdResult<Found> {
    let inst = id
        .map(|i| app.store.lock().unwrap().instance(&i))
        .transpose()
        .map_err(text)?;
    content::search(
        &app.installer.downloader,
        kind,
        &query,
        &categories,
        inst.as_ref(),
        offset,
    )
    .await
    .map_err(text)
}

async fn install(
    handle: &AppHandle,
    app: &App,
    inst: &Instance,
    project: &str,
    kind: Kind,
    queued: bool,
) -> CmdResult<Outcome> {
    let (task, event) = if queued {
        (&app.queue, "queue-progress")
    } else {
        (&app.task, "progress")
    };
    let have: HashSet<String> = entries(app, &inst.id)?
        .into_iter()
        .filter_map(|e| e.project_id)
        .collect();
    let (d, dl, progress) = (
        dir(app, &inst.id)?,
        &app.installer.downloader,
        progress_sink(handle, event),
    );
    let work = async {
        let items = content::plan(dl, inst, &have, project, kind).await?;
        content::fetch(dl, &d, &items, &progress).await?;
        Ok(items)
    };
    finish(app, inst, cancellable(task, work).await?)
}

fn finish(app: &App, inst: &Instance, items: Option<Vec<Item>>) -> CmdResult<Outcome> {
    let Some(items) = items else {
        return Ok(Outcome::Cancelled);
    };
    app.store
        .lock()
        .unwrap()
        .put_content(&dir(app, &inst.id)?, &inst.id, &items)
        .map_err(text)?;
    Ok(Outcome::Done)
}

#[tauri::command]
pub async fn content_install(
    handle: AppHandle,
    app: State<'_, App>,
    id: String,
    project: String,
    kind: Kind,
) -> CmdResult<Outcome> {
    let inst = app.store.lock().unwrap().instance(&id).map_err(text)?;
    install(&handle, &app, &inst, &project, kind, true).await
}

#[tauri::command]
pub async fn content_updates(app: State<'_, App>, id: String) -> CmdResult<Vec<String>> {
    let inst = app.store.lock().unwrap().instance(&id).map_err(text)?;
    let list = content::updates(&app.installer.downloader, &inst, &entries(&app, &id)?)
        .await
        .map_err(text)?;
    Ok(list.into_iter().map(|i| i.title).collect())
}

#[tauri::command]
pub async fn content_update_all(handle: AppHandle, app: State<'_, App>, id: String) -> CmdResult<Outcome> {
    idle(&app)?;
    let inst = app.store.lock().unwrap().instance(&id).map_err(text)?;
    let (list, d, dl, progress) = (
        entries(&app, &id)?,
        dir(&app, &id)?,
        &app.installer.downloader,
        progress_sink(&handle, "queue-progress"),
    );
    let work = async {
        let items = content::updates(dl, &inst, &list).await?;
        content::fetch(dl, &d, &items, &progress).await?;
        Ok(items)
    };
    let done = cancellable(&app.queue, work).await?;
    finish(&app, &inst, done)
}

/// Windows не дає чіпати файли, які відкрила гра; macOS і Linux дають.
fn locked(app: &App, e: Error) -> String {
    idle(app).err().unwrap_or_else(|| text(e))
}

#[tauri::command(async)]
pub fn content_toggle(app: State<'_, App>, id: String, kind: Kind, file: String, enabled: bool) -> CmdResult<()> {
    content::toggle(&dir(&app, &id)?, kind, &file, enabled).map_err(|e| locked(&app, e))
}

#[tauri::command(async)]
pub fn content_remove(app: State<'_, App>, id: String, kind: Kind, file: String) -> CmdResult<()> {
    app.store
        .lock()
        .unwrap()
        .remove_content(&dir(&app, &id)?, &id, kind, &file)
        .map_err(|e| locked(&app, e))
}

#[tauri::command(async)]
pub fn content_add(handle: AppHandle, app: State<'_, App>, id: String) -> CmdResult<()> {
    let files = handle
        .dialog()
        .file()
        .add_filter("JAR, ZIP", &["jar", "zip"])
        .blocking_pick_files();
    for f in files.unwrap_or_default() {
        content::add_file(&dir(&app, &id)?, &f.into_path().map_err(|e| e.to_string())?).map_err(text)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn pack_import(
    handle: AppHandle,
    app: State<'_, App>,
    project: Option<String>,
    into: Option<String>,
) -> CmdResult<Option<Instance>> {
    // Модпак із каталогу в наявний профіль іде через чергу модів.
    let (task, event) = if project.is_some() && into.is_some() {
        (&app.queue, "queue-progress")
    } else {
        (&app.task, "progress")
    };
    let (dl, paths, progress) = (
        &app.installer.downloader,
        &app.installer.paths,
        progress_sink(&handle, event),
    );
    let target = match &into {
        Some(id) => {
            // Окремим рядком: `entries` теж бере цей замок.
            let inst = app.store.lock().unwrap().instance(id).map_err(text)?;
            Some((inst, entries(&app, id)?))
        }
        None => None,
    };
    let target = target.as_ref().map(|(i, e)| (i, e.as_slice()));
    let picked = match &project {
        Some(_) => None,
        None => {
            let Some(f) = handle
                .dialog()
                .file()
                .add_filter("Modrinth", &["mrpack"])
                .blocking_pick_file()
            else {
                return Ok(None);
            };
            Some(f.into_path().map_err(|e| e.to_string())?)
        }
    };
    let work = async {
        let bytes = match (&project, &picked) {
            (Some(p), _) => content::modpack_file(dl, p, target.map(|t| t.0)).await?,
            (_, Some(f)) => tokio::fs::read(f).await.map_err(Error::io(f))?,
            _ => unreachable!(),
        };
        content::import_pack(paths, dl, bytes, target, &progress).await
    };
    let Some(mut added) = cancellable(task, work).await? else {
        return Ok(None);
    };
    let inst = &mut added.inst;
    if into.is_some() {
        // Поки модпак завантажувався, профіль могли змінити.
        let now = app.store.lock().unwrap().instance(&inst.id).map_err(text)?;
        *inst = Instance {
            loader: inst.loader,
            loader_version: inst.loader_version.take(),
            ..now
        };
    }
    let icon = match &project {
        Some(p) => content::icons(dl, std::slice::from_ref(p)).await.ok(),
        None => None,
    };
    let icon = icon.and_then(|l| l.into_iter().next()).map(|i| i.1);
    let id = project.unwrap_or_else(|| format!("file-{}", added.name));
    let store = app.store.lock().unwrap();
    let inst = &added.inst;
    store.put_instance(inst).map_err(text)?;
    store
        .put_content(&dir(&app, &inst.id)?, &inst.id, &added.items)
        .map_err(text)?;
    store.put_pack(&inst.id, &id, icon.as_deref(), &added).map_err(text)?;
    Ok(Some(added.inst))
}

#[tauri::command(async)]
pub fn pack_list(app: State<'_, App>, id: String) -> CmdResult<Vec<Pack>> {
    app.store.lock().unwrap().packs(&id).map_err(text)
}

#[tauri::command]
pub async fn content_links(app: State<'_, App>, id: String) -> CmdResult<Links> {
    let inst = app.store.lock().unwrap().instance(&id).map_err(text)?;
    let (d, list) = (dir(&app, &id)?, entries(&app, &id)?);
    let packs = app.store.lock().unwrap().stale_packs(&inst).map_err(text)?;
    let links = fit::links(&app.installer.downloader, &d, &inst, &list)
        .await
        .map_err(text)?;
    Ok(Links { packs, ..links })
}

/// Замінює моди від іншої версії гри; повертає назви вимкнених, бо для них збірки немає.
#[tauri::command]
pub async fn content_fit(handle: AppHandle, app: State<'_, App>, id: String) -> CmdResult<Option<Vec<String>>> {
    idle(&app)?;
    let inst = app.store.lock().unwrap().instance(&id).map_err(text)?;
    let (list, d, dl, progress) = (
        entries(&app, &id)?,
        dir(&app, &id)?,
        &app.installer.downloader,
        progress_sink(&handle, "queue-progress"),
    );
    let packs = app.store.lock().unwrap().stale_packs(&inst).map_err(text)?;
    let work = async {
        let mut fit = Fit::plan(dl, &d, &inst, &list).await?;
        fit.packs(dl, &inst, packs).await?;
        content::fetch(dl, &d, &fit.items, &progress).await?;
        Ok(fit)
    };
    let Some(fit) = cancellable(&app.queue, work).await? else {
        return Ok(None);
    };
    app.store.lock().unwrap().apply_fit(&d, &inst, &fit).map_err(text)?;
    Ok(Some(fit.off.into_iter().map(|o| o.1).collect()))
}

/// Повертає назви модів, які лишилися, бо без них не працюють інші.
#[tauri::command]
pub async fn pack_remove(app: State<'_, App>, id: String, pack: String) -> CmdResult<Vec<String>> {
    let (d, list) = (dir(&app, &id)?, entries(&app, &id)?);
    let mut r = app.store.lock().unwrap().removal(&id, &pack).map_err(text)?;
    r.plan(&app.installer.downloader, &d, &list).await.map_err(text)?;
    let done = app.store.lock().unwrap().remove_pack(&d, &id, &r);
    done.map_err(|e| locked(&app, e))
}

#[tauri::command]
pub async fn pack_export(handle: AppHandle, app: State<'_, App>, id: String) -> CmdResult<bool> {
    let inst = app.store.lock().unwrap().instance(&id).map_err(text)?;
    let name = format!("{}.mrpack", inst.name.replace(['/', '\\', ':'], "-"));
    let Some(to) = handle
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter("Modrinth", &["mrpack"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let to = to.into_path().map_err(|e| e.to_string())?;
    content::export_pack(
        &app.installer.downloader,
        &inst,
        &dir(&app, &id)?,
        &entries(&app, &id)?,
        &to,
    )
    .await
    .map_err(text)?;
    Ok(true)
}

#[tauri::command(async)]
pub fn world_list(app: State<'_, App>, id: String) -> CmdResult<Vec<World>> {
    worlds::list(&app.installer.paths, &id).map_err(text)
}

#[tauri::command(async)]
pub fn world_backup(app: State<'_, App>, id: String, world: String) -> CmdResult<()> {
    idle(&app)?;
    worlds::backup(&app.installer.paths, &id, &world)
        .map(|_| ())
        .map_err(text)
}

#[tauri::command(async)]
pub fn world_restore(app: State<'_, App>, id: String, world: String, file: String) -> CmdResult<()> {
    idle(&app)?;
    worlds::restore(&app.installer.paths, &id, &world, &file).map_err(text)
}

#[tauri::command(async)]
pub fn world_forget(app: State<'_, App>, id: String, world: String, file: String) -> CmdResult<()> {
    worlds::delete_backup(&app.installer.paths, &id, &world, &file).map_err(text)
}

#[tauri::command(async)]
pub fn world_delete(app: State<'_, App>, id: String, world: String) -> CmdResult<()> {
    idle(&app)?;
    let d = maps::world(&app.installer.paths, &id, &world).map_err(text)?;
    trash::delete(&d).map_err(|e| format!("Could not move the world to the trash: {e}"))
}

/// Без `files` відкриває вікно вибору; інакше це перетягнуте у вікно.
#[tauri::command(async)]
pub fn map_add(handle: AppHandle, app: State<'_, App>, id: String, files: Option<Vec<PathBuf>>) -> CmdResult<Added> {
    let files = match files {
        Some(f) => f,
        None => handle
            .dialog()
            .file()
            .add_filter(
                "ZIP, Litematica, WorldEdit",
                &["zip", "litematic", "schem", "schematic", "nbt"],
            )
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.into_path().map_err(|e| e.to_string()))
            .collect::<CmdResult<_>>()?,
    };
    let mut all = Added::default();
    for f in files {
        let one = maps::add(&app.installer.paths, &id, &f).map_err(text)?;
        all.maps.extend(one.maps);
        all.schematics.extend(one.schematics);
    }
    Ok(all)
}

#[tauri::command(async)]
pub fn schematic_list(app: State<'_, App>, id: String) -> CmdResult<Vec<Schematic>> {
    Ok(maps::schematics(&dir(&app, &id)?))
}

#[tauri::command(async)]
pub fn schematic_remove(app: State<'_, App>, id: String, file: String) -> CmdResult<()> {
    maps::remove_schematic(&dir(&app, &id)?, &file).map_err(text)
}

#[tauri::command(async)]
pub fn diagnose(app: State<'_, App>, id: String, tail: String) -> CmdResult<Vec<Advice>> {
    let since = app
        .store
        .lock()
        .unwrap()
        .instance(&id)
        .map_err(text)?
        .last_played
        .unwrap_or(0);
    let report = diagnostics::crash_report(&dir(&app, &id)?, since).unwrap_or_default();
    Ok(diagnostics::analyse(&format!("{tail}\n{report}")))
}

#[tauri::command(async)]
pub fn skin_list(app: State<'_, App>) -> CmdResult<Vec<Skin>> {
    app.store.lock().unwrap().skins(&app.installer.paths).map_err(text)
}

#[tauri::command(async)]
pub fn skin_save(
    app: State<'_, App>,
    id: Option<String>,
    name: String,
    tags: String,
    slim: bool,
    png: String,
) -> CmdResult<String> {
    let bytes = B64.decode(png).map_err(|e| e.to_string())?;
    app.store
        .lock()
        .unwrap()
        .put_skin(
            &app.installer.paths,
            id.as_deref(),
            &name,
            &tags,
            Some(slim),
            "editor",
            &bytes,
        )
        .map_err(text)
}

#[tauri::command(async)]
pub fn skin_import(handle: AppHandle, app: State<'_, App>, folder: bool) -> CmdResult<u32> {
    let dialog = handle.dialog().file();
    let files: Vec<PathBuf> = if folder {
        let Some(d) = dialog.blocking_pick_folder() else {
            return Ok(0);
        };
        let d = d.into_path().map_err(|e| e.to_string())?;
        let list = std::fs::read_dir(d)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path());
        list.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
            .collect()
    } else {
        dialog
            .add_filter("PNG", &["png"])
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|f| f.into_path().ok())
            .collect()
    };
    let (mut count, mut last) = (0, None);
    for f in &files {
        let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let size = std::fs::metadata(f).map_or(u64::MAX, |m| m.len());
        let saved = if size > 1024 * 1024 {
            Err("The file is too large: a skin must be under 1 MB.".to_string())
        } else {
            let bytes = std::fs::read(f).map_err(|e| e.to_string())?;
            app.store
                .lock()
                .unwrap()
                .put_skin(&app.installer.paths, None, &name, "", None, "file", &bytes)
                .map_err(text)
        };
        match saved {
            Ok(_) => count += 1,
            Err(e) => last = Some(format!("{name}: {e}")),
        }
    }
    match last {
        Some(e) if count == 0 => Err(e),
        _ => Ok(count),
    }
}

#[tauri::command]
pub async fn skin_import_url(app: State<'_, App>, url: String) -> CmdResult<()> {
    if !url.starts_with("https://") {
        return Err("The link must start with https://".into());
    }
    let bytes = app
        .installer
        .downloader
        .get_limited(&url, 1024 * 1024)
        .await
        .map_err(text)?;
    let name = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_end_matches(".png")
        .to_string();
    app.store
        .lock()
        .unwrap()
        .put_skin(&app.installer.paths, None, &name, "", None, &url, &bytes)
        .map(|_| ())
        .map_err(text)
}

#[tauri::command(async)]
pub fn skin_delete(app: State<'_, App>, id: String) -> CmdResult<()> {
    app.store
        .lock()
        .unwrap()
        .delete_skin(&app.installer.paths, &id)
        .map_err(text)
}

#[tauri::command(async)]
pub fn skin_export(handle: AppHandle, app: State<'_, App>, id: String, name: String) -> CmdResult<bool> {
    let from = skins::file(&app.installer.paths, &id).map_err(text)?;
    let name = format!("{}.png", name.replace(['/', '\\', ':'], "-"));
    let Some(to) = handle
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter("PNG", &["png"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    std::fs::copy(from, to.into_path().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Стандартний скін береться з уже завантаженої гри, а не з лаунчера.
#[tauri::command(async)]
pub fn skin_template(app: State<'_, App>, slim: bool) -> CmdResult<String> {
    let names: &[&str] = if slim {
        &["player/slim/alex", "alex"]
    } else {
        &["player/wide/steve", "steve"]
    };
    let dirs = std::fs::read_dir(app.installer.paths.root.join("versions"))
        .into_iter()
        .flatten()
        .flatten();
    for d in dirs {
        let jar = d
            .path()
            .join(d.file_name())
            .with_file_name(format!("{}.jar", d.file_name().to_string_lossy()));
        for n in names {
            if let Ok(b) = loaders::read_entry(&jar, &format!("assets/minecraft/textures/entity/{n}.png")) {
                return Ok(B64.encode(skins::normalize(&b, Some(slim)).map_err(text)?.0));
            }
        }
    }
    Err("The default skins come from the game: download any version from 1.8 up first.".into())
}

/// Повертає пояснення, що сталося: для кожного входу шлях свій.
#[tauri::command]
pub async fn skin_apply(handle: AppHandle, app: State<'_, App>, id: String, instance: String) -> CmdResult<String> {
    let (skin, mut settings, inst, account) = {
        let store = app.store.lock().unwrap();
        let skin = store
            .skins(&app.installer.paths)
            .map_err(text)?
            .into_iter()
            .find(|s| s.id == id);
        (
            skin.ok_or("Skin not found.")?,
            store.load().map_err(text)?,
            store.instance(&instance).map_err(text)?,
            store.account().map_err(text)?,
        )
    };
    let png = std::fs::read(skins::file(&app.installer.paths, &id).map_err(text)?).map_err(|e| e.to_string())?;
    match account.map_or((Provider::Offline, None), |a| (a.provider, Some(a))) {
        (Provider::Microsoft, Some(a)) => {
            crate::microsoft_skin(&app, a, png, skin.slim).await.map_err(text)?;
            Ok("The skin was applied to your Microsoft account.".into())
        }
        (Provider::Ely, _) => {
            if skin_export(handle.clone(), app, id, skin.name)? {
                crate::open_site(handle, "ely-skins".into())?;
                Ok("ely.by accepts skins only through its site: upload the saved file there.".into())
            } else {
                Ok("Cancelled.".into())
            }
        }
        _ => {
            if inst.loader.is_none() {
                return Err("To see your skin in singleplayer you need the CustomSkinLoader mod. Choose a profile with Fabric, Quilt, Forge or NeoForge.".into());
            }
            if !skins::has_loader_mod(&entries(&app, &inst.id)?) {
                install(&handle, &app, &inst, content::CUSTOM_SKIN_LOADER, Kind::Mod, false).await?;
            }
            settings.skin_id = Some(id);
            app.store.lock().unwrap().save(&settings).map_err(text)?;
            Ok(format!(
                "The skin will appear in the profile “{}” after you start the game.",
                inst.name
            ))
        }
    }
}
