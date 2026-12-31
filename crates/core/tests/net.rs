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
    let l = brynza_core::packs::links(&dl, &dir, &store.content(&dir, "a").unwrap())
        .await
        .unwrap();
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
