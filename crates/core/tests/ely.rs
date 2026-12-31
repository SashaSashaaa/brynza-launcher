//! Вхід через ely.by на підставному сервері.
use brynza_core::{
    download::Downloader,
    ely::{Ely, Profile, Ready, Tokens},
    injector::{self, sha256},
    paths::Paths,
    Error,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Handler = Arc<Mutex<dyn FnMut(&str, &str) -> (u16, Vec<u8>) + Send>>;

async fn serve(f: impl FnMut(&str, &str) -> (u16, Vec<u8>) + Send + 'static) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let f: Handler = Arc::new(Mutex::new(f));
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            let mut buf = [0; 4096];
            loop {
                let n = s.read(&mut buf).await.unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let len = head
                    .lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.parse().ok())
                    .unwrap_or(0);
                if body.len() < len && n > 0 {
                    continue;
                }
                let path = head.split(' ').nth(1).unwrap();
                let (code, out) = (f.lock().unwrap())(path, body);
                let head = format!(
                    "HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    out.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&out).await;
                break;
            }
        }
    });
    base
}

fn denied(msg: &str) -> (u16, Vec<u8>) {
    let b = json!({"error": "ForbiddenOperationException", "errorMessage": msg});
    (401, b.to_string().into_bytes())
}

fn granted(token: &str) -> (u16, Vec<u8>) {
    let b = json!({"accessToken": token, "clientToken": "ct",
        "selectedProfile": {"id": "ffc8fdc95824509e8a57c99b940fb996", "name": "Taras"}});
    (200, b.to_string().into_bytes())
}

fn saved() -> (Profile, Tokens) {
    (
        Profile {
            uuid: "ffc8fdc9-5824-509e-8a57-c99b940fb996".into(),
            name: "Taras".into(),
        },
        Tokens {
            access_token: "old-token".into(),
            client_token: "ct".into(),
        },
    )
}

#[tokio::test]
async fn login_password_and_second_factor() {
    let base = serve(|path, body| {
        assert_eq!(path, "/authenticate");
        let b: Value = serde_json::from_str(body).unwrap();
        match b["password"].as_str().unwrap() {
            "pa:ss" => denied("Account protected with two factor auth."),
            "pa:ss:000000" => denied("Invalid credentials. Invalid email or password."),
            "pa:ss:123456" => granted("new-token"),
            _ => denied("Invalid credentials. Invalid nickname or password."),
        }
    })
    .await;
    let dl = Downloader::insecure_for_tests();
    let ely = Ely { dl: &dl, base };
    let run = |p: &'static str, c: Option<&'static str>| ely.login(" taras ", p, c, "ct");
    assert!(matches!(run("wrong", None).await, Err(Error::BadCredentials)));
    assert!(matches!(run("pa:ss", None).await, Err(Error::TwoFactorRequired)));
    assert!(matches!(run("pa:ss", Some("000000")).await, Err(Error::Auth(m)) if m.contains("code")));
    let (profile, tokens) = run("pa:ss", Some(" 123456 ")).await.ok().unwrap();
    assert_eq!(profile, saved().0);
    assert_eq!(tokens.access_token, "new-token");
}

#[tokio::test]
async fn refreshes_expired_token() {
    let base = serve(|path, _| match path {
        "/validate" => denied("Token expired."),
        _ => granted("fresh-token"),
    })
    .await;
    let dl = Downloader::insecure_for_tests();
    let (p, t) = saved();
    match (Ely { dl: &dl, base }).prepare(&p, &t).await.ok().unwrap() {
        (Ready::Online(s, _), Some(t)) => {
            assert_eq!(
                (s.access_token.as_str(), t.access_token.as_str()),
                ("fresh-token", "fresh-token")
            );
            assert_eq!(s.user_type, "mojang");
        }
        _ => panic!("мало бути онлайн"),
    }
}

#[tokio::test]
async fn revoked_session_and_outage_differ() {
    let dl = Downloader::insecure_for_tests();
    let (p, t) = saved();
    let revoked = serve(|_, _| denied("Invalid token.")).await;
    assert!(matches!(
        (Ely { dl: &dl, base: revoked }).prepare(&p, &t).await,
        Err(Error::SessionExpired)
    ));
    let down = serve(|_, _| (503, vec![])).await;
    for base in [down, "http://127.0.0.1:1".into()] {
        match (Ely { dl: &dl, base }).prepare(&p, &t).await.ok().unwrap() {
            // Нік і UUID ті самі, але справжній токен у гру не йде.
            (Ready::Unreachable(s), _) => {
                assert_eq!((s.uuid, s.access_token), (p.uuid.clone(), "0".into()))
            }
            _ => panic!("мав бути офлайн"),
        }
    }
}

#[tokio::test]
async fn injector_is_verified_and_cached() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    let dl = Downloader::insecure_for_tests();
    let release = |url: String, digest: Value| {
        json!({"assets": [{"name": "authlib-injector-9.jar", "browser_download_url": url, "digest": digest}]})
            .to_string()
    };
    let files = serve(|_, _| (200, b"jar".to_vec())).await;
    for digest in [Value::Null, json!(format!("sha256:{}", sha256(b"other")))] {
        let body = release(files.clone(), digest);
        let api = serve(move |_, _| (200, body.clone().into_bytes())).await;
        assert!(injector::ensure(&paths, &dl, &api).await.is_err());
        assert!(!dir.path().join("authlib-injector/authlib-injector-9.jar").exists());
    }
    let body = release(files, json!(format!("sha256:{}", sha256(b"jar"))));
    let api = serve(move |_, _| (200, body.clone().into_bytes())).await;
    let jar = injector::ensure(&paths, &dl, &api).await.unwrap();
    // Далі мережа не потрібна, але підмінений файл не приймається.
    assert_eq!(injector::ensure(&paths, &dl, "http://127.0.0.1:1").await.unwrap(), jar);
    std::fs::write(&jar, "evil").unwrap();
    assert!(injector::ensure(&paths, &dl, "http://127.0.0.1:1").await.is_err());
}
