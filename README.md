<img src="src-tauri/icons/128x128@2x.png" width="128" alt="Логотип: усміхнений брусок бринзи">

# Brynza Launcher

Неофіційний лаунчер Minecraft: Java Edition на Tauri 2 (Rust + React). Не пов'язаний із Mojang і Microsoft.
Назву можна змінити в `src-tauri/tauri.conf.json`, `crates/core/src/lib.rs` та інтерфейсі.

Працюють і старі версії: альфа, бета й перші релізи, зі звуком. Перевірено на Beta 1.7.3.

## Встановлення

Завантаж файл для своєї системи з [останнього релізу](https://github.com/SashaSashaaa/brynza-launcher/releases/latest), розділ **Assets**. Java окремо ставити не треба: лаунчер завантажить потрібну сам.
Це тестова версія

### Windows (64-біт)

1. Завантаж і запусти файл `…_x64-setup.exe` (або `.msi`).
2. Платного підпису немає, тож SmartScreen може показати синє вікно: «Докладніше» → «Усе одно виконати».

### macOS (Intel і Apple Silicon)

1. Відкрий `…_universal.dmg` і перетягни Brynza Launcher у «Програми».
2. Якщо macOS блокує перший запуск: «Системні параметри» → «Приватність і безпека» → «Все одно відкрити».
3. На Apple Silicon версії гри до 1.19 потребують Rosetta 2: `softwareupdate --install-rosetta`.

### Linux (x86-64)

Збірка робиться на Ubuntu 22.04, тож у старіших дистрибутивах може не запуститися.

Ubuntu, Debian, Mint — пакет `.deb`:

```sh
sudo apt install ./Brynza.Launcher_*_amd64.deb
```

Інші дистрибутиви — `.AppImage`:

```sh
chmod +x Brynza.Launcher_*_amd64.AppImage
./Brynza.Launcher_*_amd64.AppImage
```

Якщо AppImage скаржиться на FUSE, встанови `libfuse2` (в Ubuntu 24.04 — `libfuse2t64`) або додай `--appimage-extract-and-run`.
Токени входу зберігаються в системному сховищі, тож для ely.by потрібне GNOME Keyring, KWallet чи інше сховище з підтримкою Secret Service.

## Запуск із коду

Потрібні [Node.js 22+](https://nodejs.org), [Rust](https://rustup.rs) і системні залежності:

- **Windows:** [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) з пунктом «Desktop development with C++» і WebView2 (у Windows 11 уже є).
- **macOS:** `xcode-select --install`
- **Linux (Ubuntu, Debian):** `sudo apt install build-essential libwebkit2gtk-4.1-dev librsvg2-dev libdbus-1-dev patchelf`

Для інших дистрибутивів дивись [залежності Tauri](https://v2.tauri.app/start/prerequisites/). Далі всюди однаково:

```sh
git clone https://github.com/SashaSashaaa/brynza-launcher.git
cd brynza-launcher
npm install
npm run tauri dev      # режим розробки
npm run tauri build    # установники у target/release/bundle
```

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
