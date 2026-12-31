//! Логіка лаунчера без залежності від інтерфейсу.
pub mod accounts;
pub mod auth;
pub mod content;
pub mod diagnostics;
pub mod download;
pub mod ely;
pub mod error;
pub mod fit;
pub mod injector;
pub mod install;
pub mod instances;
pub mod java;
pub mod launch;
pub mod loaders;
pub mod logs;
pub mod maps;
pub mod microsoft;
pub mod packs;
pub mod paths;
pub mod platform;
pub mod settings;
pub mod skins;
pub mod versions;
pub mod worlds;

pub use error::{Error, Result};

pub const LAUNCHER_NAME: &str = "Brynza Launcher";
pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
