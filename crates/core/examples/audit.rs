//! Перевіряє, що лаунчер розуміє опис кожної версії зі списку Mojang:
//! cargo run -p brynza-core --example audit
use brynza_core::{
    download::Downloader,
    install::Installer,
    java::RUNTIME_INDEX_URL,
    paths::Paths,
    platform::*,
    versions::{parse, VersionDetail},
};
use futures::{stream, StreamExt};
use std::collections::BTreeMap;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let inst = Installer::new(Paths::new(std::env::temp_dir().join("brynza-audit")))?;
    let (manifest, _) = inst.manifest().await?;
    let dl = Downloader::new()?;
    let runtimes: serde_json::Value =
        serde_json::from_slice(&dl.get_bytes(RUNTIME_INDEX_URL).await?)?;
    let hosts = [
        (Os::Macos, Arch::Arm64),
        (Os::Macos, Arch::X64),
        (Os::Windows, Arch::X64),
        (Os::Linux, Arch::X64),
    ];
    let mut counts: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut jobs = stream::iter(manifest.versions)
        .map(|v| {
            let dl = &dl;
            async move {
                let b = dl.get_bytes(&v.url).await;
                (v, b)
            }
        })
        .buffer_unordered(24);
    while let Some((v, bytes)) = jobs.next().await {
        let mut problems = Vec::new();
        match bytes.and_then(|b| parse::<VersionDetail>(&v.id, &b)) {
            Err(e) => problems.push(e.to_string()),
            Ok(d) => {
                for (os, arch) in hosts {
                    let t = d.game_target(&Target {
                        os,
                        arch,
                        os_version: "14.0".into(),
                    });
                    let java = d.java();
                    let found = &runtimes[t.runtime_key().unwrap()][&java.component];
                    if !found.as_array().is_some_and(|a| !a.is_empty()) {
                        problems.push(format!("немає Java {} для {os:?}/{arch:?}", java.component));
                    }
                    let http = d
                        .classpath_libraries(&t)
                        .any(|l| !l.file.url.starts_with("https://"));
                    if http || !d.downloads.client.url.starts_with("https://") {
                        problems.push("посилання без https".into());
                    }
                }
            }
        }
        let c = counts.entry(v.kind.clone()).or_default();
        c.0 += 1;
        if !problems.is_empty() {
            c.1 += 1;
            println!("{}: {problems:?}", v.id);
        }
    }
    for (kind, (all, bad)) in counts {
        println!("{kind}: {all}, з проблемами: {bad}");
    }
    Ok(())
}
