use crate::{Error, Result};
use futures::{stream, StreamExt, TryStreamExt};
use serde::Serialize;
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const PARALLEL: usize = 16;
const ATTEMPTS: u32 = 3;

#[derive(Debug, Clone)]
pub struct FileTask {
    pub url: String,
    pub path: PathBuf,
    pub sha1: String,
    pub size: u64,
    pub executable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Наявність і розмір — перед кожним запуском.
    Quick,
    /// Повний SHA-1 — за командою «Перевірити файли».
    Full,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: String,
    pub done_files: u64,
    pub total_files: u64,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

pub type OnProgress = Arc<dyn Fn(Progress) + Send + Sync>;

#[derive(Clone)]
pub struct Downloader {
    client: reqwest::Client,
    retry_delay: Duration,
}

impl Downloader {
    pub fn new() -> Result<Self> {
        Self::build(true, Duration::from_millis(500))
    }

    /// Лише для тестів із локальним сервером без TLS.
    #[doc(hidden)]
    pub fn insecure_for_tests() -> Self {
        Self::build(false, Duration::from_millis(1)).expect("client")
    }

    fn build(https_only: bool, retry_delay: Duration) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("BrynzaLauncher/", env!("CARGO_PKG_VERSION")))
            .https_only(https_only)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| Error::Other(format!("Could not prepare the network: {e}")))?;
        Ok(Downloader { client, retry_delay })
    }

    pub async fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let res = self.send(url).await?;
        Ok(res.bytes().await.map_err(|_| network(url))?.to_vec())
    }

    /// POST із JSON; коди помилок віддає як є, бо їх зміст залежить від сервісу.
    pub async fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<(u16, Vec<u8>)> {
        let res = self
            .client
            .post(url)
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .map_err(|_| network(url))?;
        let status = res.status().as_u16();
        Ok((status, res.bytes().await.map_err(|_| network(url))?.to_vec()))
    }

    pub async fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, Vec<u8>)> {
        self.raw(url, self.client.post(url).form(form)).await
    }

    pub async fn get_auth(&self, url: &str, token: &str) -> Result<(u16, Vec<u8>)> {
        self.raw(url, self.client.get(url).bearer_auth(token)).await
    }

    pub async fn post_skin(&self, url: &str, token: &str, png: Vec<u8>, variant: &str) -> Result<(u16, Vec<u8>)> {
        use reqwest::multipart::{Form, Part};
        let part = Part::bytes(png)
            .file_name("skin.png")
            .mime_str("image/png")
            .map_err(|e| Error::Other(e.to_string()))?;
        let form = Form::new().text("variant", variant.to_string()).part("file", part);
        self.raw(url, self.client.post(url).bearer_auth(token).multipart(form))
            .await
    }

    async fn raw(&self, url: &str, req: reqwest::RequestBuilder) -> Result<(u16, Vec<u8>)> {
        let res = req.send().await.map_err(|_| network(url))?;
        let status = res.status().as_u16();
        Ok((status, res.bytes().await.map_err(|_| network(url))?.to_vec()))
    }

    /// Для файлів за посиланням користувача: не читає більше, ніж дозволено.
    pub async fn get_limited(&self, url: &str, max: usize) -> Result<Vec<u8>> {
        let mut res = self.send(url).await?;
        let mut out = Vec::new();
        while let Some(c) = res.chunk().await.map_err(|_| network(url))? {
            out.extend_from_slice(&c);
            if out.len() > max {
                return Err(Error::Other("The file is too large.".into()));
            }
        }
        Ok(out)
    }

    async fn send(&self, url: &str) -> Result<reqwest::Response> {
        let res = self.client.get(url).send().await.map_err(|_| network(url))?;
        if !res.status().is_success() {
            return Err(Error::Http {
                host: host(url),
                status: res.status().as_u16(),
            });
        }
        Ok(res)
    }

    /// Завантажує лише відсутні або пошкоджені файли. Скасування — через drop.
    pub async fn ensure(&self, stage: &str, tasks: Vec<FileTask>, check: Check, progress: &OnProgress) -> Result<()> {
        let mut seen = HashSet::new();
        let tasks: Vec<_> = tasks.into_iter().filter(|t| seen.insert(t.path.clone())).collect();
        let missing: Vec<FileTask> = stream::iter(tasks)
            .map(|t| async move {
                let bad = tokio::task::spawn_blocking(move || (!is_valid(&t, check)).then_some(t))
                    .await
                    .map_err(|e| Error::Other(e.to_string()))?;
                Ok::<_, Error>(bad)
            })
            .buffer_unordered(PARALLEL)
            .try_filter_map(|t| async move { Ok(t) })
            .try_collect()
            .await?;
        if missing.is_empty() {
            return Ok(());
        }

        let meter = Meter::new(stage, &missing, progress.clone());
        stream::iter(missing)
            .map(|t| {
                let meter = &meter;
                async move { self.fetch(&t, meter).await }
            })
            .buffer_unordered(PARALLEL)
            .try_collect::<Vec<()>>()
            .await?;
        meter.emit(true);
        Ok(())
    }

    async fn fetch(&self, task: &FileTask, meter: &Meter) -> Result<()> {
        let mut attempt = 1;
        loop {
            let mut counted = 0;
            match self.fetch_once(task, meter, &mut counted).await {
                Ok(()) => {
                    meter.files.fetch_add(1, Relaxed);
                    meter.emit(false);
                    return Ok(());
                }
                Err(e) => {
                    meter.bytes.fetch_sub(counted, Relaxed);
                    // Помилки диска й 4xx повторювати марно.
                    let retry = match &e {
                        Error::Http { status, .. } => *status >= 500 || *status == 429,
                        Error::Network { .. } | Error::Checksum { .. } => true,
                        _ => false,
                    };
                    if !retry || attempt == ATTEMPTS {
                        return Err(e);
                    }
                    tokio::time::sleep(self.retry_delay * attempt).await;
                    attempt += 1;
                }
            }
        }
    }

    async fn fetch_once(&self, task: &FileTask, meter: &Meter, counted: &mut u64) -> Result<()> {
        let mut res = self.send(&task.url).await?;
        if let Some(dir) = task.path.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(Error::io(dir))?;
        }
        let part = part_path(&task.path);
        let mut file = tokio::fs::File::create(&part).await.map_err(Error::io(&part))?;
        let mut hash = Sha1::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| network(&task.url))? {
            if task.size > 0 && *counted + chunk.len() as u64 > task.size {
                return Err(checksum(task));
            }
            hash.update(&chunk);
            file.write_all(&chunk).await.map_err(Error::io(&part))?;
            *counted += chunk.len() as u64;
            meter.bytes.fetch_add(chunk.len() as u64, Relaxed);
            meter.emit(false);
        }
        file.flush().await.map_err(Error::io(&part))?;
        drop(file);
        if hex(&hash.finalize()) != task.sha1.to_ascii_lowercase() {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(checksum(task));
        }
        if task.executable {
            make_executable(&part)?;
        }
        tokio::fs::rename(&part, &task.path)
            .await
            .map_err(Error::io(&task.path))
    }
}

struct Meter {
    stage: String,
    files: AtomicU64,
    bytes: AtomicU64,
    total_files: u64,
    total_bytes: u64,
    last: Mutex<Option<Instant>>,
    sink: OnProgress,
}

impl Meter {
    fn new(stage: &str, tasks: &[FileTask], sink: OnProgress) -> Meter {
        Meter {
            stage: stage.into(),
            files: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            total_files: tasks.len() as u64,
            total_bytes: tasks.iter().map(|t| t.size).sum(),
            last: Mutex::new(None),
            sink,
        }
    }

    /// Не частіше ніж 10 разів на секунду, щоб не перевантажувати інтерфейс.
    fn emit(&self, force: bool) {
        {
            let mut last = self.last.lock().unwrap();
            if !force && last.is_some_and(|t| t.elapsed() < Duration::from_millis(100)) {
                return;
            }
            *last = Some(Instant::now());
        }
        (self.sink)(Progress {
            stage: self.stage.clone(),
            done_files: self.files.load(Relaxed),
            total_files: self.total_files,
            done_bytes: self.bytes.load(Relaxed),
            total_bytes: self.total_bytes,
        });
    }
}

fn is_valid(task: &FileTask, check: Check) -> bool {
    let size_ok = std::fs::metadata(&task.path).is_ok_and(|m| m.is_file() && (task.size == 0 || m.len() == task.size));
    size_ok && (check == Check::Quick || sha1_file(&task.path).is_ok_and(|h| h.eq_ignore_ascii_case(&task.sha1)))
}

pub fn sha1_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha1::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex(&h.finalize()))
}

pub fn sha1_bytes(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

/// Запис через тимчасовий файл: збій не лишить половину документа.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
    }
    let part = part_path(path);
    std::fs::write(&part, bytes).map_err(Error::io(&part))?;
    std::fs::rename(&part, path).map_err(Error::io(path))
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(Error::io(path))?;
    }
    let _ = path;
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn host(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_else(|| "the server".into())
}

fn network(url: &str) -> Error {
    Error::Network { host: host(url) }
}

fn checksum(task: &FileTask) -> Error {
    Error::Checksum {
        file: task.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
    }
}
