//! Ручна перевірка ядра без інтерфейсу:
//! cargo run -p brynza-core --example run -- <папка> <версія|latest> [секунди]
//! Встановлює версію, запускає гру й зупиняє її через вказаний час.
use brynza_core::{auth, download::Check, install::Installer, launch, paths::Paths};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (dir, version) = (args.next().ok_or("папка?")?, args.next().ok_or("версія?")?);
    let seconds: u64 = args.next().map_or(Ok(60), |s| s.parse())?;
    let loader = args.next().and_then(|l| brynza_core::loaders::Loader::parse(&l));
    let inst = Installer::new(Paths::new(std::path::absolute(dir)?))?;
    let (manifest, offline) = inst.manifest().await?;
    let id = if version == "latest" {
        manifest.latest.release
    } else {
        version
    };
    let lv = match loader {
        Some(l) => brynza_core::loaders::versions(&inst.downloader, l, &id)
            .await?
            .into_iter()
            .next(),
        None => None,
    };
    println!("== завантажувач: {loader:?} {lv:?}");
    let start = Instant::now();
    let game_dir = inst.paths.default_instance();
    let stage = Mutex::new(String::new());
    let progress: brynza_core::download::OnProgress = Arc::new(move |p| {
        let mut s = stage.lock().unwrap();
        if *s != p.stage {
            println!("== {} ({} файлів, {} МБ)", p.stage, p.total_files, p.total_bytes >> 20);
            *s = p.stage;
        }
    });
    let ready = inst
        .install(&id, loader.zip(lv.as_deref()), &game_dir, None, Check::Quick, &progress)
        .await?;
    println!(
        "== {id} готова за {:?}, список офлайн: {offline}, Java: {}",
        start.elapsed(),
        ready.java.display()
    );
    let session = auth::offline_session("Brynza_Test")?;
    let agent = match std::env::var_os("INJECTOR") {
        Some(jar) => Some(brynza_core::injector::Agent {
            jar: jar.into(),
            metadata: inst.downloader.get_bytes(brynza_core::injector::ELY_API).await?,
        }),
        None => None,
    };
    let mut argv = launch::build_args(
        &ready,
        &session,
        &game_dir,
        &inst.paths.libraries(),
        2048,
        agent.as_ref(),
    );
    let extra = std::env::var("EXTRA_JVM").unwrap_or_default();
    argv.splice(0..0, extra.split_whitespace().map(String::from));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut game = launch::spawn(
        &ready.java,
        &argv,
        &game_dir,
        vec![],
        Arc::new(move |e| {
            let _ = tx.send(e);
        }),
    )?;
    let timer = tokio::time::sleep(Duration::from_secs(seconds));
    tokio::pin!(timer);
    loop {
        tokio::select! {
            Some(e) = rx.recv() => match e {
                launch::GameEvent::Log(l) => println!("[{}] {}", l.level, l.text),
                e => { println!("== {e:?}"); return Ok(()); }
            },
            _ = &mut timer, if !timer.is_elapsed() => game.stop(),
        }
    }
}
