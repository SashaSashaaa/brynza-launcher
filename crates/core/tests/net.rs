//! Перевірки на справжніх сервісах: cargo test -p brynza-core --test net -- --ignored
use brynza_core::{content::*, download::*, instances::*, loaders::*, paths::Paths, settings::Store};
use std::{collections::HashSet, sync::Arc};

fn quiet() -> OnProgress {
    Arc::new(|_| {})
}

fn world() -> (tempfile::TempDir, Paths, Store, Downloader) {
    let d = tempfile::tempdir().unwrap();
    let p = Paths::new(d.path());
    let s = Store::open(&p.database()).unwrap();
    (d, p, s, Downloader::new().unwrap())
}

#[tokio::test]
#[ignore]
async fn mod_with_dependencies_update_and_pack_roundtrip() {
    let (_d, paths, store, dl) = world();
    let inst = Instance {
        id: "a".into(),
        name: "Тест".into(),
        version_id: "1.21.1".into(),
        loader: Some(Loader::Fabric),
        loader_version: versions(&dl, Loader::Fabric, "1.21.1")
            .await
            .unwrap()
            .into_iter()
            .next(),
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    store.put_instance(&inst).unwrap();
    let dir = paths.instance("a").unwrap();
    let found = search(&dl, Kind::Mod, "mod menu", &[], Some(&inst), 0).await.unwrap();
    let hit = found.hits.iter().find(|h| h.title == "Mod Menu").unwrap();
    let items = plan(&dl, &inst, &HashSet::new(), &hit.project_id, Kind::Mod)
        .await
        .unwrap();
    println!("{:?}", items.iter().map(|i| &i.title).collect::<Vec<_>>());
    assert!(items.iter().any(|i| i.title == "Fabric API"));
    let light = search(&dl, Kind::Mod, "", &["optimization".into()], Some(&inst), 0)
        .await
        .unwrap();
    assert!(light.total > 0 && light.total < search(&dl, Kind::Mod, "", &[], Some(&inst), 0).await.unwrap().total);
    assert!(items.iter().all(|i| i.icon.is_some()));
    assert_eq!(
        icons(&dl, &[items[0].project_id.clone()]).await.unwrap()[0].1,
        items[0].icon.clone().unwrap()
    );
    fetch(&dl, &dir, &items, &quiet()).await.unwrap();
    store.put_content(&dir, "a", &items).unwrap();
    let list = store.content(&dir, "a").unwrap();
    assert_eq!(list.len(), items.len());
    println!("оновлень: {}", updates(&dl, &inst, &list).await.unwrap().len());

    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("config/a.txt"), "x").unwrap();
    std::fs::create_dir_all(dir.join("saves/w")).unwrap();
    std::fs::write(dir.join("saves/w/level.dat"), "x").unwrap();
    let out = paths.root.join("p.mrpack");
    export_pack(&dl, &inst, &dir, &list, &out).await.unwrap();
    assert!(std::fs::metadata(&out).unwrap().len() < 20_000);
    let added = import_pack(&paths, &dl, std::fs::read(&out).unwrap(), None, &quiet())
        .await
        .unwrap();
    let (copy, got) = (added.inst, added.items);
    assert_eq!(
        (copy.loader, &copy.loader_version, got.len()),
        (inst.loader, &inst.loader_version, items.len())
    );
    let to = paths.instance(&copy.id).unwrap();
    assert!(to.join("config/a.txt").is_file() && !to.join("saves").exists());

    toggle(&dir, Kind::Mod, &list[0].file, false).unwrap();
    assert!(!store.content(&dir, "a").unwrap()[0].enabled);
    store.remove_content(&dir, "a", Kind::Mod, &list[0].file).unwrap();
    assert_eq!(store.content(&dir, "a").unwrap().len(), items.len() - 1);
}

#[tokio::test]
#[ignore]
async fn real_modpack() {
    let (_d, paths, _s, dl) = world();
    let bytes = modpack_file(&dl, "fabulously-optimized", None).await.unwrap();
    let added = import_pack(&paths, &dl, bytes, None, &quiet()).await.unwrap();
    let (inst, items) = (added.inst, added.items);
    println!("{inst:?} {}", items.len());
    assert!(items.len() > 10 && inst.loader == Some(Loader::Fabric));
}

#[tokio::test]
#[ignore]
async fn modpack_joins_profile() {
    let (_d, paths, store, dl) = world();
    let mut inst = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: "1.21.1".into(),
        loader: Some(Loader::Fabric),
        loader_version: Some("0.15.0".into()),
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    store.put_instance(&inst).unwrap();
    let dir = paths.instance("a").unwrap();
    for p in ["sodium", "appleskin"] {
        let items = plan(&dl, &inst, &Default::default(), p, Kind::Mod).await.unwrap();
        fetch(&dl, &dir, &items, &quiet()).await.unwrap();
        store.put_content(&dir, "a", &items).unwrap();
    }
    let sodium = |l: &[Entry]| l.iter().find(|e| e.title == "Sodium").cloned().unwrap();
    toggle(&dir, Kind::Mod, &sodium(&store.content(&dir, "a").unwrap()).file, false).unwrap();
    let before = store.content(&dir, "a").unwrap();
    let bytes = modpack_file(&dl, "fabulously-optimized", Some(&inst)).await.unwrap();
    let added = import_pack(&paths, &dl, bytes, Some((&inst, &before)), &quiet())
        .await
        .unwrap();
    store.put_content(&dir, "a", &added.items).unwrap();
    store.put_pack("a", "fo", None, &added).unwrap();
    let (new, items) = (&added.inst, &added.items);
    let after = store.content(&dir, "a").unwrap();
    println!(
        "{} + {} = {}, {:?}",
        before.len(),
        items.len(),
        after.len(),
        new.loader_version
    );
    assert!(items.len() > 10 && after.len() >= before.len() + items.len());
    for e in &before {
        assert!(
            after.iter().any(|a| a.file == e.file && a.enabled == e.enabled),
            "{}",
            e.file
        );
    }
    assert!(new.id == "a" && new.loader_version != inst.loader_version);

    // Власний мод, поставлений уже після модпака, спирається на його бібліотеки.
    let have: HashSet<_> = after.iter().filter_map(|e| e.project_id.clone()).collect();
    let own = plan(&dl, &inst, &have, "better-clouds", Kind::Mod).await.unwrap();
    fetch(&dl, &dir, &own, &quiet()).await.unwrap();
    store.put_content(&dir, "a", &own).unwrap();
    let l = brynza_core::fit::links(&dl, &dir, &inst, &store.content(&dir, "a").unwrap())
        .await
        .unwrap();
    assert!(l.wrong.is_empty(), "{:?}", l.wrong);
    let l = l.needs;
    assert!(l["1eAoo2KR"].contains(&own[0].title), "{l:?}");
    let mut r = store.removal("a", "fo").unwrap();
    r.plan(&dl, &dir, &store.content(&dir, "a").unwrap()).await.unwrap();
    let kept = store.remove_pack(&dir, "a", &r).unwrap();
    let left: Vec<_> = store.content(&dir, "a").unwrap().into_iter().map(|e| e.file).collect();
    println!(
        "поставлено {:?}, лишилися {kept:?}, усього {left:?}",
        own.iter().map(|i| &i.title).collect::<Vec<_>>()
    );
    assert_eq!(left.len(), before.len() + own.len() + kept.len());
    assert!(!kept.is_empty());
    assert!(before.iter().all(|e| left.contains(&e.file)) && store.packs("a").unwrap().is_empty());
    inst.loader = Some(Loader::Forge);
    assert!(modpack_file(&dl, "fabulously-optimized", Some(&inst)).await.is_err());
    assert_eq!(std::fs::read_dir(paths.root.join("instances")).unwrap().count(), 1);
}

#[tokio::test]
#[ignore]
async fn shaders_and_resourcepacks_and_skin_mod() {
    let (_d, _p, _s, dl) = world();
    let i = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: "1.21.1".into(),
        loader: Some(Loader::Fabric),
        loader_version: None,
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    for kind in [Kind::Shader, Kind::Resourcepack, Kind::Modpack] {
        assert!(!search(&dl, kind, "", &[], Some(&i), 0).await.unwrap().hits.is_empty());
    }
    for (l, v) in [
        (Loader::Fabric, "1.21.1"),
        (Loader::Forge, "1.12.2"),
        (Loader::Forge, "1.20.1"),
        (Loader::Neoforge, "1.21.1"),
    ] {
        let i = Instance {
            loader: Some(l),
            version_id: v.into(),
            ..i.clone()
        };
        let r = plan(&dl, &i, &HashSet::new(), CUSTOM_SKIN_LOADER, Kind::Mod).await;
        println!(
            "{l:?} {v}: {:?}",
            r.map(|x| x.into_iter().map(|i| i.file).collect::<Vec<_>>())
        );
    }
}

/// Профіль із модами для 26.3 і 1.21.1 перевели на 1.21.11.
#[tokio::test]
#[ignore]
async fn mods_follow_the_game_version() {
    use brynza_core::fit::{links, Fit};
    let (_d, paths, store, dl) = world();
    let mut inst = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: String::new(),
        loader: Some(Loader::Fabric),
        loader_version: None,
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    let dir = paths.instance("a").unwrap();
    for (mc, mods) in [
        ("1.21.1", &["indium"][..]),
        ("26.3", &["iris", "modmenu", "forge-config-api-port"]),
    ] {
        inst.version_id = mc.into();
        store.put_instance(&inst).unwrap();
        for m in mods {
            let items = plan(&dl, &inst, &Default::default(), m, Kind::Mod).await.unwrap();
            fetch(&dl, &dir, &items, &quiet()).await.unwrap();
            store.put_content(&dir, "a", &items).unwrap();
        }
    }
    let list = |s: &Store| s.content(&dir, "a").unwrap();
    // Той самий мод ще раз, доданий вручну, а потрібну бібліотеку видалено.
    let menu = list(&store).into_iter().find(|e| e.title == "Mod Menu").unwrap();
    std::fs::copy(dir.join("mods").join(&menu.file), dir.join("mods/copy.jar")).unwrap();
    let api = list(&store).into_iter().find(|e| e.title == "Fabric API").unwrap();
    store.remove_content(&dir, "a", Kind::Mod, &api.file).unwrap();
    inst.version_id = "1.21.11".into();
    store.put_instance(&inst).unwrap();
    assert!(links(&dl, &dir, &inst, &list(&store)).await.unwrap().wrong.len() >= 6);
    let fit = Fit::plan(&dl, &dir, &inst, &list(&store)).await.unwrap();
    fetch(&dl, &dir, &fit.items, &quiet()).await.unwrap();
    store.apply_fit(&dir, &inst, &fit).unwrap();
    let after = list(&store);
    println!(
        "{:#?}",
        after.iter().map(|e| (&e.title, &e.file, e.enabled)).collect::<Vec<_>>()
    );
    assert_eq!(fit.off.iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["Indium"]);
    assert!(after.iter().all(|e| e.enabled == (e.title != "Indium")));
    assert!(after.iter().any(|e| e.title == "Fabric API"));
    assert_eq!(
        after
            .iter()
            .filter(|e| e.title == "Mod Menu" || e.file == "copy.jar")
            .count(),
        1
    );
    assert!(links(&dl, &dir, &inst, &after).await.unwrap().wrong.is_empty());
    assert!(std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .all(|e| !e.file_name().to_string_lossy().starts_with(".new")));
}

#[tokio::test]
#[ignore]
async fn litematica_brings_malilib() {
    let (_d, _p, _s, dl) = world();
    let i = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: "1.21.11".into(),
        loader: Some(Loader::Fabric),
        loader_version: None,
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    let items = plan(&dl, &i, &HashSet::new(), "litematica", Kind::Mod).await.unwrap();
    let names: Vec<_> = items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(names, ["Litematica", "MaLiLib"]);
}

/// Налаштування Fabulously Optimized для 26.3 мають стати налаштуваннями для 1.21.11.
#[tokio::test]
#[ignore]
async fn pack_settings_follow_the_game_version() {
    let (_d, paths, store, dl) = world();
    let id = "1KVo5zza";
    let mut inst = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: "26.3".into(),
        loader: Some(Loader::Fabric),
        loader_version: None,
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    let bytes = modpack_file(&dl, id, Some(&inst)).await.unwrap();
    let added = import_pack(&paths, &dl, bytes, Some((&inst, &[])), &quiet())
        .await
        .unwrap();
    let dir = paths.instance("a").unwrap();
    store.put_instance(&added.inst).unwrap();
    store.put_content(&dir, "a", &added.items).unwrap();
    store.put_pack("a", id, None, &added).unwrap();
    let script =
        || std::fs::read_to_string(dir.join("config/crash_assistant/scripts/log_analysis/blame-mods.jexl")).unwrap();
    assert!(script().contains("expectedJavaVersion = \"25\""));
    inst.version_id = "1.21.11".into();
    store.put_instance(&inst).unwrap();
    let list = store.content(&dir, "a").unwrap();
    let mut fit = brynza_core::fit::Fit::plan(&dl, &dir, &inst, &list).await.unwrap();
    fit.packs(&dl, &inst, store.stale_packs(&inst).unwrap()).await.unwrap();
    fetch(&dl, &dir, &fit.items, &quiet()).await.unwrap();
    store.apply_fit(&dir, &inst, &fit).unwrap();
    println!(
        "{:?}",
        script()
            .lines()
            .filter(|l| l.contains("expected"))
            .take(5)
            .collect::<Vec<_>>()
    );
    assert!(!script().contains("\"26.3\"") && !script().contains("expectedJavaVersion = \"25\""));
    assert!(store.stale_packs(&inst).unwrap().is_empty());
}
