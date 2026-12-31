<img src="src-tauri/icons/128x128@2x.png" width="128" alt="Логотип: усміхнений брусок бринзи">

# Brynza Launcher

Неофіційний лаунчер Minecraft: Java Edition на Tauri 2 (Rust + React). Не пов'язаний із Mojang і Microsoft.
Назву можна змінити в `src-tauri/tauri.conf.json`, `crates/core/src/lib.rs` та інтерфейсі.

**Завантажити:** [остання версія для macOS, Windows і Linux](https://github.com/SashaSashaaa/brynza-launcher/releases/latest).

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
| 2. ely.by та authlib-injector | Написано; вхід справжнім акаунтом не перевірено |
| 3. Вхід через Microsoft | Написано; потрібні `BRYNZA_MS_CLIENT_ID` і схвалення: https://aka.ms/mce-reviewappid |
| 4. Профілі та Java | Готово |
| 5. Fabric і Modrinth | Готово: черга встановлення, категорії, іконки |
| 6. Бібліотека скінів | Готово; на ely.by скін завантажується вручну, бо публічного API немає |
| 7. Редактор скінів і 3D-перегляд | Готово |
| 8. Forge, NeoForge, Quilt, збірки .mrpack | Готово: у новий або наявний профіль, видалення цілком |
| 9. Копії світів і діагностика падінь | Готово |
| 10. Реліз | Збірка й чернетка релізу в GitHub Actions; підпису й автооновлення немає |

## Реліз

Тег `v0.1.0` запускає збірку для macOS, Windows і Linux та створює чернетку релізу з файлами й SHA-256.
Без платного Apple Developer macOS блокує перший запуск завантаженого файлу: «Системні параметри → Приватність і безпека → Усе одно відкрити».
Вхід Microsoft: ID застосунку Azure додається у змінну репозиторію `BRYNZA_MS_CLIENT_ID` (або у змінну середовища під час збірки).

## Будова

- `crates/core` — логіка без інтерфейсу: `versions` (маніфести, правила), `download` (SHA-1, повтори), `install`, `java`, `launch`, `logs`, `auth`, `ely`, `injector`, `microsoft`, `instances`, `loaders`, `content` (Modrinth), `skins`, `worlds`, `diagnostics`, `settings` (SQLite).
- `src-tauri` — вікно й команди для інтерфейсу.
- `src` — інтерфейс на React. Мови: `src/locales/*.ts`; ключ — англійський текст, ядро теж пише англійською, а `tx` в `i18n.ts` перекладає. Нова мова: словник, рядок у `LANGS` і прапор у `Language.tsx`.

## Перевірки

```sh
cargo test -p brynza-core
npm test
# справжня гра без інтерфейсу: папка, версія, секунди
cargo run -p brynza-core --example run -- /tmp/brynza-test 1.12.2 60
# мережеві перевірки Modrinth
cargo test -p brynza-core --test net -- --ignored
```

`BRYNZA_HOME=/шлях` переносить усі дані лаунчера в іншу папку.
Лаунчер звертається до серверів Mojang і Microsoft, а за потреби — ely.by, GitHub (authlib-injector, оновлення), Modrinth, Fabric, Quilt, Forge, NeoForge і до адреси скіна, яку вводить користувач.
