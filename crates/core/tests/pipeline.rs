//! Повний шлях «встановити → запустити» на локальному сервері з вигаданою грою.
#![cfg(unix)]
use brynza_core::{
    auth::offline_session,
    download::{sha1_bytes, Check, Downloader, OnProgress},
    install::{Installed, Installer},
    launch::{build_args, spawn, GameEvent},
    paths::Paths,
    platform::{Arch, Os, Target},
    Error,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

struct World {
    files: Files,
    base: String,
    hits: Arc<Mutex<Vec<String>>>,
    server: tokio::task::JoinHandle<()>,
    dir: tempfile::TempDir,
    installer: Installer,
}

const FAKE_JAVA: &str = "#!/bin/sh\necho \"cwd=$(pwd)\"\nfor a in \"$@\"; do echo \"arg=$a\"; done\nexit 3\n";

fn zip_with(name: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for n in [name, "META-INF/MANIFEST.MF"] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"native code").unwrap();
    }
    z.finish().unwrap().into_inner()
}

impl World {
    async fn new() -> World {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let files: Files = Default::default();
        let hits: Arc<Mutex<Vec<String>>> = Default::default();
        let (f, h) = (files.clone(), hits.clone());
        let server = tokio::spawn(async move {
            loop {
                let (mut s, _) = listener.accept().await.unwrap();
                let (f, h) = (f.clone(), h.clone());
                tokio::spawn(async move {
                    let mut buf = vec![0; 8192];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let path = req.split(' ').nth(1).unwrap_or("").to_string();
                    h.lock().unwrap().push(path.clone());
                    let body = f.lock().unwrap().get(&path).cloned();
                    let (code, body) = body.map_or(("404 Not Found", vec![]), |b| ("200 OK", b));
                    let head = format!(
                        "HTTP/1.1 {code}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body).await;
                });
            }
        });
        // Пробіл і кирилиця в шляху — звичайна річ для папок користувача.
        let dir = tempfile::Builder::new().prefix("мій лаунчер ").tempdir().unwrap();
        let installer = Installer {
            paths: Paths::new(dir.path()),
            downloader: Downloader::insecure_for_tests(),
            target: Target {
                os: Os::Linux,
                arch: Arch::X64,
                os_version: "6.1".into(),
            },
            manifest_url: format!("{base}/manifest.json"),
            java_index_url: format!("{base}/java.json"),
            assets_url: format!("{base}/assets"),
        };
        World {
            files,
            base,
            hits,
            server,
            dir,
            installer,
        }
    }

    fn put(&self, path: &str, body: impl Into<Vec<u8>>) -> Value {
        let body = body.into();
        let v = json!({"url": format!("{}{path}", self.base), "sha1": sha1_bytes(&body), "size": body.len()});
        self.files.lock().unwrap().insert(path.into(), body);
        v
    }

    fn put_json(&self, path: &str, body: &Value) -> Value {
        self.put(path, body.to_string())
    }

    fn lib(&self, path: &str, body: impl Into<Vec<u8>>) -> Value {
        let mut v = self.put(&format!("/{path}"), body);
        v["path"] = path.into();
        v
    }

    /// Публікує версії старого й нового форматів.
    fn publish(&self, native_entry: &str) {
        let sound = b"ogg".to_vec();
        let hash = sha1_bytes(&sound);
        self.put(&format!("/assets/{}/{hash}", &hash[..2]), sound);
        let index = json!({"virtual": true, "objects": {"sounds/a.ogg": {"hash": hash, "size": 3}}});
        let mut index = self.put_json("/index.json", &index);
        index["id"] = "idx".into();
        let mut log = self.put("/log.xml", "<x/>");
        log["id"] = "client.xml".into();

        let common = |id: &str| {
            json!({
                "id": id, "type": "release", "mainClass": "net.minecraft.client.Main",
                "assetIndex": index, "assets": "idx",
                "downloads": {"client": self.put(&format!("/{id}.jar"), format!("jar {id}"))},
                "logging": {"client": {"argument": "-Dlog4j.configurationFile=${path}", "file": log, "type": "log4j2-xml"}},
            })
        };
        let mut old = common("1.7.10");
        old["minecraftArguments"] = "--username ${auth_player_name} --gameDir ${game_directory} --assetsDir ${game_assets} --uuid ${auth_uuid} --userProperties ${user_properties}".into();
        old["libraries"] = json!([
            {"name": "a:lib:1", "downloads": {"artifact": self.lib("a/lib.jar", "lib")}},
            {"name": "a:maconly:1", "rules": [{"action": "allow", "os": {"name": "osx"}}],
             "downloads": {"artifact": {"path": "a/mac.jar", "url": "http://127.0.0.1:1/x", "sha1": "00", "size": 1}}},
            {"name": "a:native:1", "natives": {"linux": "natives-linux-${arch}"}, "extract": {"exclude": ["META-INF/"]},
             "downloads": {"classifiers": {"natives-linux-64": self.lib("a/native.jar", zip_with(native_entry))}}},
        ]);
        let mut new = common("1.21");
        new["javaVersion"] = json!({"component": "java-runtime-delta", "majorVersion": 21});
        new["libraries"] = old["libraries"].as_array().unwrap()[..2].into();
        new["arguments"] = json!({
            "jvm": [
                {"rules": [{"action": "allow", "os": {"name": "osx"}}], "value": ["-XstartOnFirstThread"]},
                {"rules": [{"action": "allow", "os": {"name": "linux"}}], "value": "-Dlinux=1"},
                "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
            "game": ["--username", "${auth_player_name}", "--accessToken", "${auth_access_token}",
                {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"}],
        });
        let versions: Vec<Value> = [old, new]
            .iter()
            .map(|v| {
                let id = v["id"].as_str().unwrap();
                let mut e = self.put_json(&format!("/{id}.json"), v);
                e["id"] = id.into();
                e["type"] = "release".into();
                e["releaseTime"] = "2024-01-01T00:00:00+00:00".into();
                e
            })
            .collect();
        self.put_json(
            "/manifest.json",
            &json!({"latest": {"release": "1.21", "snapshot": "1.21"}, "versions": versions}),
        );

        let runtime = json!({"files": {
            "bin": {"type": "directory"},
            "bin/java": {"type": "file", "executable": true, "downloads": {"raw": self.put("/java", FAKE_JAVA)}},
            "bin/java2": {"type": "link", "target": "java"},
        }});
        let manifest = self.put_json("/runtime.json", &runtime);
        self.put_json(
            "/java.json",
            &json!({"linux": {
            "jre-legacy": [{"manifest": manifest}], "java-runtime-delta": [{"manifest": manifest}]}}),
        );
    }

    async fn install(&self, id: &str, check: Check) -> Result<Installed, Error> {
        let quiet: OnProgress = Arc::new(|_| {});
        self.installer
            .install(id, None, &self.installer.paths.default_instance(), None, check, &quiet)
            .await
    }

    async fn run(&self, inst: &Installed) -> (Vec<String>, Option<i32>) {
        let game_dir = self.installer.paths.default_instance();
        let session = offline_session("Taras_1").unwrap();
        let args = build_args(inst, &session, &game_dir, &self.installer.paths.libraries(), 2048, None);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let _handle = spawn(
            &inst.java,
            &args,
            &game_dir,
            vec![],
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        )
        .unwrap();
        let mut lines = Vec::new();
        loop {
            match rx.recv().await.unwrap() {
                GameEvent::Log(l) => lines.push(l.text),
                GameEvent::Exited { code, stopped } => {
                    assert!(!stopped);
                    return (lines, code);
                }
            }
        }
    }
}

#[tokio::test]
async fn installs_and_launches_legacy_format() {
    let w = World::new().await;
    w.publish("liblwjgl.so");
    let inst = w.install("1.7.10", Check::Quick).await.unwrap();
    assert!(inst.natives.join("liblwjgl.so").is_file());
    assert!(!inst.natives.join("META-INF").exists());
    assert_eq!(std::fs::read(inst.legacy_assets.join("sounds/a.ogg")).unwrap(), b"ogg");
    assert!(inst.java.with_file_name("java2").exists());

    let (lines, code) = w.run(&inst).await;
    assert_eq!(code, Some(3));
    let root = w.dir.path().display();
    let has = |s: String| assert!(lines.contains(&s), "немає {s}\n{lines:#?}");
    has("arg=-Xmx2048M".into());
    has(format!("arg=-Djava.library.path={root}/natives/1.7.10-x64"));
    has(format!(
        "arg={root}/libraries/a/lib.jar:{root}/versions/1.7.10/1.7.10.jar"
    ));
    has(format!(
        "arg=-Dlog4j.configurationFile={root}/assets/log_configs/client.xml"
    ));
    has("arg=Taras_1".into());
    has(format!("arg={root}/instances/default"));
    has("arg={}".into());
    // Ін'єкція authlib-injector — лише для ely.by, не для офлайн-входу.
    assert!(!lines.iter().any(|l| l.contains("-javaagent")));
}

#[tokio::test]
async fn launches_modern_format() {
    let w = World::new().await;
    w.publish("x.so");
    let inst = w.install("1.21", Check::Quick).await.unwrap();
    let (lines, _) = w.run(&inst).await;
    assert!(lines.contains(&"arg=-Dlinux=1".into()));
    for absent in ["arg=-XstartOnFirstThread", "arg=--demo"] {
        assert!(!lines.contains(&absent.into()), "{absent}");
    }
    let main = lines.iter().position(|l| l == "arg=net.minecraft.client.Main").unwrap();
    let cp = lines.iter().position(|l| l == "arg=-cp").unwrap();
    let user = lines.iter().position(|l| l == "arg=--username").unwrap();
    assert!(cp < main && main < user);
}

#[tokio::test]
async fn works_without_network_after_install() {
    let w = World::new().await;
    w.publish("x.so");
    w.install("1.21", Check::Quick).await.unwrap();
    w.hits.lock().unwrap().clear();
    w.server.abort();
    let _ = w.server.is_finished();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;

    let inst = w.install("1.21", Check::Quick).await.unwrap();
    assert_eq!(w.run(&inst).await.1, Some(3));
    // Повна перевірка цілих файлів теж не вимагає мережі.
    w.install("1.21", Check::Full).await.unwrap();
    assert!(w.installer.manifest().await.unwrap().1, "список має бути зі сховища");
    assert!(w.hits.lock().unwrap().is_empty());

    let err = w.install("1.7.10", Check::Quick).await.unwrap_err();
    assert!(matches!(err, Error::NotInstalled { .. }), "{err}");
    assert!(!w.installer.is_installed("1.7.10"));
}

#[tokio::test]
async fn empty_cache_without_network() {
    let w = World::new().await;
    w.server.abort();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert!(matches!(w.installer.manifest().await, Err(Error::Network { .. })));
    assert!(matches!(
        w.install("1.21", Check::Quick).await,
        Err(Error::NotInstalled { .. })
    ));
}

#[tokio::test]
async fn full_check_repairs_same_size_corruption() {
    let w = World::new().await;
    w.publish("x.so");
    w.install("1.21", Check::Quick).await.unwrap();
    let lib = w.installer.paths.libraries().join("a/lib.jar");
    std::fs::write(&lib, "LIB").unwrap();
    w.install("1.21", Check::Full).await.unwrap();
    assert_eq!(std::fs::read(&lib).unwrap(), b"lib");
}

#[tokio::test]
async fn rejects_wrong_hash_and_unknown_version() {
    let w = World::new().await;
    w.publish("x.so");
    w.files.lock().unwrap().insert("/a/lib.jar".into(), b"bad".to_vec());
    let err = w.install("1.21", Check::Quick).await.unwrap_err();
    assert!(matches!(err, Error::Checksum { .. }), "{err}");
    assert!(!w.installer.paths.libraries().join("a/lib.jar").exists());
    assert!(!w.installer.is_installed("1.21"));
    assert!(matches!(
        w.install("9.9", Check::Quick).await,
        Err(Error::UnknownVersion(_))
    ));
    assert!(matches!(
        w.install("../x", Check::Quick).await,
        Err(Error::UnsafePath(_))
    ));
}

#[tokio::test]
async fn rejects_zip_slip() {
    let w = World::new().await;
    w.publish("../../evil.so");
    let err = w.install("1.7.10", Check::Quick).await.unwrap_err();
    assert!(matches!(err, Error::UnsafePath(_)), "{err}");
    assert!(!w.dir.path().join("evil.so").exists());
}

#[tokio::test]
async fn stop_kills_game() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut h = spawn(
        "sleep".as_ref(),
        &["30".into()],
        dir.path(),
        vec![],
        Arc::new(move |e| {
            let _ = tx.send(e);
        }),
    )
    .unwrap();
    h.stop();
    let e = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(e, GameEvent::Exited { stopped: true, .. }));
}

#[test]
fn apple_silicon_uses_x64_for_old_versions() {
    let host = Target {
        os: Os::Macos,
        arch: Arch::Arm64,
        os_version: "15.1".into(),
    };
    let detail = |lib: &str| -> brynza_core::versions::VersionDetail {
        let f = json!({"url": "", "sha1": "", "size": 0});
        serde_json::from_value(json!({
            "id": "x", "type": "release", "mainClass": "M", "assets": "a",
            "assetIndex": {"id": "a", "url": "", "sha1": "", "size": 0, "totalSize": 1},
            "downloads": {"client": f}, "libraries": [{"name": lib}],
        }))
        .unwrap()
    };
    let old = detail("org.lwjgl:lwjgl:3.2.2").game_target(&host);
    assert_eq!((old.arch, old.runtime_key()), (Arch::X64, Some("mac-os")));
    let new = detail("org.lwjgl:lwjgl:3.3.1:natives-macos-arm64").game_target(&host);
    assert_eq!((new.arch, new.runtime_key()), (Arch::Arm64, Some("mac-os-arm64")));
}

#[tokio::test]
async fn ely_adds_agent_and_hides_token() {
    let w = World::new().await;
    w.publish("x.so");
    let inst = w.install("1.7.10", Check::Quick).await.unwrap();
    let mut session = offline_session("Taras_1").unwrap();
    session.access_token = "very-secret-token".into();
    let agent = brynza_core::injector::Agent {
        jar: w.dir.path().join("inj.jar"),
        metadata: b"{}".to_vec(),
    };
    let args = build_args(&inst, &session, w.dir.path(), w.dir.path(), 2048, Some(&agent));
    let agent = agent.args()[0].clone();
    let main = args.iter().position(|a| a.ends_with(".Main")).unwrap();
    assert!(args.iter().position(|a| *a == agent).unwrap() < main);

    let script = "echo \"(Session ID is token:very-secret-token:x)\"";
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _h = spawn(
        "sh".as_ref(),
        &["-c".into(), script.into()],
        w.dir.path(),
        vec![session.access_token],
        Arc::new(move |e| {
            let _ = tx.send(e);
        }),
    )
    .unwrap();
    let GameEvent::Log(l) = rx.recv().await.unwrap() else {
        panic!()
    };
    assert_eq!(l.text, "(Session ID is token:<приховано>:x)");
}
