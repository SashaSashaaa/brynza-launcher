use brynza_core::{
    content, diagnostics, download::Downloader, ely::*, instances::*, microsoft::*, paths::Paths, settings::*, worlds,
};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn world() -> (tempfile::TempDir, Paths) {
    let d = tempfile::tempdir().unwrap();
    let p = Paths::new(d.path());
    (d, p)
}

#[test]
fn backup_and_restore() {
    let (_d, p) = world();
    let w = p.instance("i").unwrap().join("saves/Мій світ");
    std::fs::create_dir_all(w.join("region")).unwrap();
    std::fs::write(w.join("level.dat"), "v1").unwrap();
    std::fs::write(w.join("region/r.mca"), "data").unwrap();
    std::fs::write(w.join("session.lock"), "x").unwrap();
    let b = worlds::backup(&p, "i", "Мій світ").unwrap();
    std::fs::write(w.join("level.dat"), "v2-broken").unwrap();
    std::fs::write(w.join("junk"), "x").unwrap();
    worlds::restore(&p, "i", "Мій світ", &b).unwrap();
    assert_eq!(std::fs::read(w.join("level.dat")).unwrap(), b"v1");
    assert_eq!(std::fs::read(w.join("region/r.mca")).unwrap(), b"data");
    assert!(!w.join("junk").exists() && !w.join("session.lock").exists());
    let list = worlds::list(&p, "i").unwrap();
    assert_eq!((list.len(), list[0].backups.len()), (1, 2));
    std::fs::remove_dir_all(&w).unwrap();
    assert!(!worlds::list(&p, "i").unwrap()[0].exists);
    worlds::restore(&p, "i", "Мій світ", &b).unwrap();
    assert!(w.join("level.dat").is_file());
    assert!(worlds::backup(&p, "i", "../..").is_err());
}

#[test]
fn instances_are_isolated() {
    let (_d, p) = world();
    let s = Store::open(&p.database()).unwrap();
    let i = Instance {
        id: "a".into(),
        name: "A".into(),
        version_id: "1.12.2".into(),
        loader: None,
        loader_version: None,
        memory_mb: Some(3000),
        last_played: None,
        played: 0,
        scene: None,
    };
    s.put_instance(&i).unwrap();
    std::fs::create_dir_all(p.instance("a").unwrap().join("saves/w")).unwrap();
    let c = s.copy_instance(&p, "a").unwrap();
    std::fs::write(p.instance(&c.id).unwrap().join("saves/w/x"), "1").unwrap();
    assert!(!p.instance("a").unwrap().join("saves/w/x").exists());
    assert_eq!(s.instances().unwrap().len(), 2);
    s.delete_instance("a").unwrap();
    assert_eq!(s.instances().unwrap(), vec![c]);
    let jar = p.root.join("My.jar");
    std::fs::write(&jar, "x").unwrap();
    let dir = p.instance("b").unwrap();
    content::add_file(&dir, &jar).unwrap();
    assert!(s.content(&dir, "b").unwrap()[0].project_id.is_none());
}

#[test]
fn reads_only_new_crash_reports() {
    let (d, _) = world();
    std::fs::create_dir_all(d.path().join("crash-reports")).unwrap();
    std::fs::write(d.path().join("crash-reports/a.txt"), "java.lang.OutOfMemoryError").unwrap();
    assert!(diagnostics::crash_report(d.path(), now() + 100).is_none());
    assert_eq!(
        diagnostics::analyse(&diagnostics::crash_report(d.path(), now() - 100).unwrap()).len(),
        1
    );
}

#[tokio::test]
async fn microsoft_chain() {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let owned = Arc::new(Mutex::new(true));
    let own = owned.clone();
    tokio::spawn(async move {
        let mut polls = 0;
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            let mut b = vec![0; 8192];
            let n = s.read(&mut b).await.unwrap();
            let req = String::from_utf8_lossy(&b[..n]).into_owned();
            let (code, body) = match req.split(' ').nth(1).unwrap() {
                "/devicecode" => (
                    200,
                    json!({"device_code": "d", "user_code": "ABCD", "verification_uri": "https://x", "expires_in": 60, "interval": 0}),
                ),
                "/token" if req.contains("grant_type=refresh_token") => {
                    (200, json!({"access_token": "ms", "refresh_token": "r2"}))
                }
                "/token" => {
                    polls += 1;
                    if polls < 3 {
                        (400, json!({"error": "authorization_pending"}))
                    } else {
                        (200, json!({"access_token": "ms", "refresh_token": "r1"}))
                    }
                }
                "/xbl" => (200, json!({"Token": "x"})),
                "/xsts" => (200, json!({"Token": "y", "DisplayClaims": {"xui": [{"uhs": "h"}]}})),
                "/authentication/login_with_xbox" => (200, json!({"access_token": "mc", "expires_in": 86400})),
                _ if *own.lock().unwrap() => (200, json!({"id": "ffc8fdc95824509e8a57c99b940fb996", "name": "Taras"})),
                _ => (404, json!({})),
            };
            let body = body.to_string();
            let _ = s
                .write_all(
                    format!(
                        "HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    });
    let dl = Downloader::insecure_for_tests();
    let ms = Microsoft {
        dl: &dl,
        client_id: "c".into(),
        oauth: base.clone(),
        xbl: format!("{base}/xbl"),
        xsts: format!("{base}/xsts"),
        services: base,
    };
    let code = ms.start().await.unwrap();
    assert!(!serde_json::to_string(&code).unwrap().contains("device_code"));
    let (p, t) = ms.wait(&code).await.ok().unwrap();
    assert_eq!((p.name.as_str(), t.refresh.as_str()), ("Taras", "r1"));
    assert!(matches!(
        ms.prepare(&p, &t).await.ok().unwrap(),
        (Ready::Online(..), None)
    ));
    let old = brynza_core::microsoft::Tokens { expires: 0, ..t };
    let (_, fresh) = ms.prepare(&p, &old).await.ok().unwrap();
    assert_eq!(fresh.unwrap().refresh, "r2");
    *owned.lock().unwrap() = false;
    assert!(ms
        .prepare(&p, &old)
        .await
        .err()
        .unwrap()
        .to_string()
        .contains("does not own"));
}

#[tokio::test]
async fn pack_keeps_files_of_the_profile() {
    use std::io::Write;
    let (_d, p) = world();
    let pack = |deps: serde_json::Value| {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default();
        let index = json!({"name": "P", "files": [], "dependencies": deps}).to_string();
        for (n, d) in [
            ("modrinth.index.json", index.as_str()),
            ("overrides/options.txt", "pack"),
            ("overrides/config/mine.txt", "pack"),
            ("overrides/config/new.txt", "base"),
            ("client-overrides/config/new.txt", "client"),
            ("overrides/mods/off.jar", "pack"),
        ] {
            z.start_file(n, opt).unwrap();
            z.write_all(d.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    };
    let inst = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: "1.21.1".into(),
        loader: None,
        loader_version: None,
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    let dir = p.instance("a").unwrap();
    for f in ["config/mine.txt", "mods/off.jar.disabled", "options.txt"] {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), "mine").unwrap();
    }
    let dl = Downloader::new().unwrap();
    let add = async |i: &Instance, deps| {
        content::import_pack(&p, &dl, pack(deps), Some((i, &[])), &(Arc::new(|_| {}) as _)).await
    };
    let fabric = |v: &str| json!({"minecraft": "1.21.1", "fabric-loader": v});
    let added = add(&inst, fabric("0.16.9")).await.unwrap();
    let new = &added.inst;
    assert_eq!((new.id.as_str(), new.loader_version.as_deref()), ("a", Some("0.16.9")));
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    assert_eq!(
        (read("options.txt"), read("config/mine.txt")),
        ("mine".into(), "mine".into())
    );
    assert_eq!(read("config/new.txt"), "client");
    assert!(!dir.join("mods/off.jar").exists());
    for (v, want) in [("0.16.10", "0.16.10"), ("0.15.0", "0.16.9")] {
        assert_eq!(add(new, fabric(v)).await.unwrap().inst.loader_version.unwrap(), want);
    }
    assert_eq!(added.files.len(), 1);
    let store = Store::open(&p.database()).unwrap();
    store.put_pack("a", "p", None, &added).unwrap();
    store.put_instance(new).unwrap();
    store.add_played("a", 90).unwrap();
    store.put_instance(new).unwrap();
    assert_eq!(store.instance("a").unwrap().played, 90);
    let copy = store.copy_instance(&p, "a").unwrap().id;
    assert_eq!(store.instance(&copy).unwrap().played, 0);
    let remove = |id: &str| {
        let r = store.removal(id, "p").unwrap();
        store.remove_pack(&p.instance(id).unwrap(), id, &r).unwrap();
        assert!(store.packs(id).unwrap().is_empty());
    };
    std::fs::write(p.instance(&copy).unwrap().join("config/new.txt"), "edited").unwrap();
    remove(&copy);
    assert!(p.instance(&copy).unwrap().join("config/new.txt").exists());
    assert_eq!(store.packs("a").unwrap().len(), 1);
    remove("a");
    assert!(!dir.join("config/new.txt").exists() && dir.join("config/mine.txt").exists());
    assert!(add(new, json!({"minecraft": "1.20.1"})).await.is_err());
    assert!(add(new, json!({"minecraft": "1.21.1", "neoforge": "21.1.1"}))
        .await
        .is_err());
    assert_eq!(std::fs::read_dir(p.root.join("instances")).unwrap().count(), 2);
}

#[test]
fn maps_and_schematics_from_files() {
    use brynza_core::maps;
    use std::io::Write;
    let (d, p) = world();
    let pack = |name: &str, files: &[(&str, &[u8])]| {
        let path = d.path().join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        path
    };
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(b"\x0a\x00\x00\x0a\x00\x04Data\x0a\x00\x07Version\x03\x00\x02Id\x00\x00\x0f\x9f\x08\x00\x04Name\x00\x061.21.1\x00\x00\x00")
        .unwrap();
    let level = gz.finish().unwrap();
    let game = p.instance("i").unwrap();

    let nested = pack(
        "a.zip",
        &[
            ("readme.txt", b"x"),
            ("maps/Острів: 1/level.dat", &level),
            ("maps/Острів: 1/region/r.0.0.mca", b"r"),
            ("maps/Острів: 1/session.lock", b"l"),
            ("maps/Острів: 1/old/level.dat", b"x"),
            ("__MACOSX/maps/level.dat", b"x"),
        ],
    );
    assert_eq!(maps::add(&p, "i", &nested).unwrap().maps, ["Острів 1"]);
    assert_eq!(maps::add(&p, "i", &nested).unwrap().maps, ["Острів 1 (2)"]);
    let w = game.join("saves/Острів 1");
    assert!(w.join("region/r.0.0.mca").is_file() && !w.join("session.lock").exists());
    let flat = pack("Flat.zip", &[("level.dat", &level), ("data\\x.dat", b"1")]);
    assert_eq!(maps::add(&p, "i", &flat).unwrap().maps, ["Flat"]);
    assert!(game.join("saves/Flat/data/x.dat").is_file());
    assert_eq!(maps::add(&p, "i", &w).unwrap().maps, ["Острів 1 (3)"]);
    let list = worlds::list(&p, "i").unwrap();
    assert!(list.len() == 4 && list.iter().all(|w| w.version.as_deref() == Some("1.21.1")));

    for bad in [
        pack("evil.zip", &[("level.dat", &level), ("../../x", b"1")]),
        pack("none.zip", &[("a.txt", b"1")]),
        nested.with_extension("rar"),
    ] {
        assert!(maps::add(&p, "i", &bad).is_err());
    }
    assert_eq!(std::fs::read_dir(game.join("saves")).unwrap().count(), 4);

    std::fs::create_dir_all(game.join("config/worldedit")).unwrap();
    let many = pack(
        "s.zip",
        &[("x/Дім.litematic", b"1"), ("x/a.schem", b"22"), ("x/b.txt", b"")],
    );
    assert_eq!(
        maps::add(&p, "i", &many).unwrap().schematics,
        ["Дім.litematic", "a.schem"]
    );
    assert!(game.join("config/worldedit/schematics/a.schem").is_file());
    let files = || maps::schematics(&game).into_iter().map(|s| s.file).collect::<Vec<_>>();
    assert_eq!(files(), ["a.schem", "Дім.litematic"]);
    maps::remove_schematic(&game, "a.schem").unwrap();
    assert_eq!(files(), ["Дім.litematic"]);
    assert!(maps::remove_schematic(&game, "../options.txt").is_err() && maps::world(&p, "i", "..").is_err());
}

#[test]
fn pack_settings_follow_the_game_version() {
    use brynza_core::download::sha1_bytes;
    let (_d, p) = world();
    let store = Store::open(&p.database()).unwrap();
    let mut inst = Instance {
        id: "a".into(),
        name: "x".into(),
        version_id: "26.3".into(),
        loader: None,
        loader_version: None,
        memory_mb: None,
        last_played: None,
        played: 0,
        scene: None,
    };
    let dir = p.instance("a").unwrap();
    let write = |f: &str, s: &str| {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), s).unwrap();
    };
    let old = [
        "config/same",
        "config/edited",
        "config/gone",
        "config/deleted",
        "saves/w/level.dat",
    ];
    old.iter().for_each(|f| write(f, "old"));
    let mut added = brynza_core::packs::Added {
        inst: inst.clone(),
        name: "P".into(),
        items: vec![],
        files: old.iter().map(|f| (f.to_string(), sha1_bytes(b"old"))).collect(),
        needs: vec![],
    };
    store.put_pack("a", "p", None, &added).unwrap();
    store.put_pack("a", "file-P", None, &added).unwrap();
    assert!(store.stale_packs(&inst).unwrap().is_empty());
    inst.version_id = "1.21.11".into();
    assert_eq!(store.stale_packs(&inst).unwrap(), ["p"]);
    // Повторне встановлення не міняє старих файлів, тож модпак і далі застарілий.
    (added.inst, added.files) = (inst.clone(), vec![]);
    store.put_pack("a", "p", None, &added).unwrap();
    assert_eq!(store.stale_packs(&inst).unwrap(), ["p"]);
    write("config/edited", "mine");
    write("config/own", "mine");
    std::fs::remove_file(dir.join("config/deleted")).unwrap();
    let new = [
        "config/same",
        "config/edited",
        "config/deleted",
        "config/own",
        "config/new",
        "mods/x.jar",
    ];
    let new = new.iter().map(|f| (f.to_string(), b"new".to_vec())).collect();
    store.refit_pack(&dir, &inst, "p", Some(&new)).unwrap();
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
    let got = [
        "config/same",
        "config/edited",
        "config/gone",
        "config/deleted",
        "saves/w/level.dat",
        "config/own",
        "config/new",
        "mods/x.jar",
    ]
    .map(read);
    assert_eq!(got, ["new", "mine", "", "", "old", "mine", "new", ""]);
    assert!(store.stale_packs(&inst).unwrap().is_empty());
    let r = store.removal("a", "p").unwrap();
    store.remove_pack(&dir, "a", &r).unwrap();
    assert!(!dir.join("config/new").exists() && dir.join("config/own").exists());
}
