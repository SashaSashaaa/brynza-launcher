<img src="src-tauri/icons/128x128@2x.png" width="128" alt="Логотип: усміхнений брусок бринзи">

# Brynza Launcher

Неофіційний лаунчер Minecraft: Java Edition на Tauri 2 (Rust + React). Не пов'язаний із Mojang і Microsoft.
Назву можна змінити в `src-tauri/tauri.conf.json`, `crates/core/src/lib.rs` та інтерфейсі.

## Запуск на macOS

```sh
xcode-select --install                                  # один раз
curl --proto '=https' -sSf https://sh.rustup.rs | sh    # Rust, якщо ще немає
# Node.js 22+: https://nodejs.org
npm install
npm run tauri dev      # режим розробки
npm run tauri build    # .app і .dmg у target/release/bundle
```

На Apple Silicon версії гри до 1.19 працюють через Rosetta 2: `softwareupdate --install-rosetta`.
Windows і Linux: спершу [залежності Tauri](https://v2.tauri.app/start/prerequisites/), далі ті самі команди `npm`.

## Стан плану

| Етап | Стан |
|---|---|
| 1. Офлайн-вхід і запуск ванільної гри | Готово |
| 2. ely.by та authlib-injector | Ні |
| 3. Вхід через Microsoft | Ні (потрібне схвалення: https://aka.ms/mce-reviewappid) |
| 4. Профілі та Java | Частково: Java підбирається сама, папка гри поки одна |
| 5–10 | Ні |

## Будова

- `crates/core` — логіка без інтерфейсу: `versions` (маніфести, правила), `download` (SHA-1, повтори), `install`, `java`, `launch`, `logs`, `auth`, `settings` (SQLite).
- `src-tauri` — вікно й команди для інтерфейсу.
- `src` — інтерфейс на React.

## Перевірки

```sh
cargo test -p brynza-core
npm test
# справжня гра без інтерфейсу: папка, версія, секунди
cargo run -p brynza-core --example run -- /tmp/brynza-test 1.12.2 60
```

`BRYNZA_HOME=/шлях` переносить усі дані лаунчера в іншу папку.
Лаунчер звертається лише до: `*.mojang.com`, `resources.download.minecraft.net`, `libraries.minecraft.net`.
