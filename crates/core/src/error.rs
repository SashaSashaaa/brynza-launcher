use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

/// Тексти показуються користувачеві, тому пояснюють, що сталося і що робити.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Немає зв'язку з {host}. Перевір інтернет і спробуй ще раз.")]
    Network { host: String },
    #[error("Сервер {host} відповів помилкою {status}. Спробуй пізніше.")]
    Http { host: String, status: u16 },
    #[error("Файл «{file}» завантажився пошкодженим (хеш не збігається). Спробуй ще раз.")]
    Checksum { file: String },
    #[error(
        "Немає зв'язку з {host}, а версію {version} завантажено не повністю. Перевір інтернет і запусти її ще раз."
    )]
    NotInstalled { version: String, host: String },
    #[error("Версії {0} немає у списку Mojang.")]
    UnknownVersion(String),
    #[error("Нік має містити від 3 до 16 символів: латинські літери, цифри або «_».")]
    InvalidNickname,
    #[error("Небезпечний шлях у даних завантаження: {0}")]
    UnsafePath(String),
    #[error("Не вдалося прочитати {what}: {source}")]
    Parse { what: String, source: serde_json::Error },
    #[error("Для цієї системи Mojang не надає Java ({component}). Вкажи шлях до Java {major} у налаштуваннях.")]
    NoJavaRuntime { component: String, major: u32 },
    #[error("Не вдалося запустити Java за шляхом «{path}»: {reason}")]
    JavaBroken { path: String, reason: String },
    #[error("Вказана Java має версію {found}, а для цієї версії гри потрібна Java {need}. Зміни шлях або очисть поле, щоб лаунчер підібрав Java сам.")]
    JavaVersion { found: u32, need: u32 },
    #[error("Вказана Java має архітектуру {found}, а для цієї версії гри потрібна {need}. Очисть поле, щоб лаунчер підібрав Java сам.")]
    JavaArch { found: String, need: String },
    #[error("Ця версія гри потребує Rosetta 2. Встанови її командою: softwareupdate --install-rosetta")]
    RosettaMissing,
    #[error("Помилка доступу до «{path}»: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("Пошкоджений архів «{0}». Запусти перевірку файлів.")]
    Archive(String),
    #[error("Помилка бази налаштувань: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("{0}")]
    Auth(String),
    #[error("Неправильний логін або пароль ely.by.")]
    BadCredentials,
    #[error("Потрібен код двофакторного захисту.")]
    TwoFactorRequired,
    #[error("Сесія ely.by закінчилася. Увійди ще раз.")]
    SessionExpired,
    #[error("Системне сховище паролів недоступне: {0}")]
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
