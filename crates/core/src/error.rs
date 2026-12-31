use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

/// Тексти показуються користувачеві, тому пояснюють, що сталося і що робити.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("No connection to {host}. Check your internet and try again.")]
    Network { host: String },
    #[error("{host} replied with error {status}. Try again later.")]
    Http { host: String, status: u16 },
    #[error("The file “{file}” was damaged during download (its hash does not match). Try again.")]
    Checksum { file: String },
    #[error(
        "No connection to {host}, and version {version} is not fully downloaded. Check your internet and start it again."
    )]
    NotInstalled { version: String, host: String },
    #[error("Version {0} is not in Mojang's list.")]
    UnknownVersion(String),
    #[error("A nickname must have 3 to 16 characters: Latin letters, digits or “_”.")]
    InvalidNickname,
    #[error("Unsafe path in the download data: {0}")]
    UnsafePath(String),
    #[error("Could not read {what}: {source}")]
    Parse { what: String, source: serde_json::Error },
    #[error("Mojang provides no Java for this system ({component}). Set the path to Java {major} in the settings.")]
    NoJavaRuntime { component: String, major: u32 },
    #[error("Could not start Java at “{path}”: {reason}")]
    JavaBroken { path: String, reason: String },
    #[error("The chosen Java is version {found}, but this game version needs Java {need}. Change the path or clear the field so the launcher picks Java itself.")]
    JavaVersion { found: u32, need: u32 },
    #[error("The chosen Java is built for {found}, but this game version needs {need}. Clear the field so the launcher picks Java itself.")]
    JavaArch { found: String, need: String },
    #[error("This game version needs Rosetta 2. Install it with: softwareupdate --install-rosetta")]
    RosettaMissing,
    #[error("Could not access “{path}”: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("The archive “{0}” is damaged. Run the file check.")]
    Archive(String),
    #[error("Settings database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("{0}")]
    Auth(String),
    #[error("Wrong ely.by login or password.")]
    BadCredentials,
    #[error("A two-factor code is required.")]
    TwoFactorRequired,
    #[error("Your ely.by session has expired. Sign in again.")]
    SessionExpired,
    #[error("The system password store is unavailable: {0}")]
    Secrets(String),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn io(path: impl AsRef<Path>) -> impl FnOnce(std::io::Error) -> Error {
        let path = path.as_ref().to_path_buf();
        move |source| Error::Io { path, source }
    }

    pub fn is_connectivity(&self) -> bool {
        matches!(self, Error::Network { .. } | Error::Http { .. })
    }
}
