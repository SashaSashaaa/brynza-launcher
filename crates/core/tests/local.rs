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
        .contains("немає купленого"));
}
