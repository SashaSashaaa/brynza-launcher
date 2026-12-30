use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X86,
    X64,
    Arm64,
}

impl Arch {
    /// Розпізнає назви з Java (`os.arch`), Rust і маніфестів Mojang.
    pub fn parse(s: &str) -> Option<Arch> {
        match s {
            "x86" | "i386" | "i486" | "i586" | "i686" => Some(Arch::X86),
            "x86_64" | "amd64" | "x64" => Some(Arch::X64),
            "aarch64" | "arm64" => Some(Arch::Arm64),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Arch::X86 => "x86",
            Arch::X64 => "x64",
            Arch::Arm64 => "arm64",
        }
    }
}

/// Система, для якої підбираються бібліотеки й Java. Передається явно,
/// щоб поведінку кожної ОС можна було перевірити тестами на будь-якій.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub os: Os,
    pub arch: Arch,
    pub os_version: String,
}

impl Target {
    pub fn current() -> Target {
        let os = if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        };
        Target {
            os,
            arch: Arch::parse(std::env::consts::ARCH).unwrap_or(Arch::X64),
            os_version: os_info::get().version().to_string(),
        }
    }

    /// Назва ОС у файлах версій Mojang.
    pub fn mojang_os(&self) -> &'static str {
        match self.os {
            Os::Macos => "osx",
            Os::Windows => "windows",
            Os::Linux => "linux",
        }
    }

    /// Ключ платформи у списку Java від Mojang.
    pub fn runtime_key(&self) -> Option<&'static str> {
        Some(match (self.os, self.arch) {
            (Os::Macos, Arch::Arm64) => "mac-os-arm64",
            (Os::Macos, _) => "mac-os",
            (Os::Windows, Arch::X64) => "windows-x64",
            (Os::Windows, Arch::X86) => "windows-x86",
            (Os::Windows, Arch::Arm64) => "windows-arm64",
            (Os::Linux, Arch::X64) => "linux",
            (Os::Linux, Arch::X86) => "linux-i386",
            (Os::Linux, Arch::Arm64) => return None,
        })
    }

    pub fn classpath_separator(&self) -> &'static str {
        if self.os == Os::Windows {
            ";"
        } else {
            ":"
        }
    }
}
