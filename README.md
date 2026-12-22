# Mirage v1.0.0

**[Русский](#русский)** · **[English](#english)**

Нативный десктопный Telegram-клиент на **Rust** (`grammers` MTProto Layer 233, `SQLite` FTS5, `RNNoise`) и **Tauri v2** (React + Liquid Glass UI).  
Native Telegram desktop client built with **Rust** (`grammers` MTProto Layer 233, `SQLite` FTS5, `RNNoise`) and **Tauri v2** (React + Liquid Glass UI).

![Mirage Demo](docs/screenshots/mirage_demo.gif)

<details>
<summary><b>Скриншоты / Screenshots (Каналы, Диалоги, OLED Pure Black и BYOK-вход)</b></summary>

| Каналы и папки / Channels & Folders | Личные сообщения / Direct Messages |
| :---: | :---: |
| ![Channel View](docs/screenshots/01_channel.png) | ![DM View](docs/screenshots/02_dm_chat.png) |

| OLED Pure Black / Supergroup | Чистый BYOK-вход (Windows DPAPI) |
| :---: | :---: |
| ![OLED Supergroup](docs/screenshots/03_oled_group.png) | ![BYOK Setup](docs/screenshots/04_onboarding_byok.png) |

</details>

---

## Русский

### Основные возможности
- **Высокий FPS и экономия ОЗУ:** виртуализация списка чатов и подарков, Canvas-рендеринг `.tgs` Lottie-стикеров без просадок FPS, автоматическое усыпление WebView2 при сворачивании в трей, неблокирующий SQLite FTS5 поиск.
- **Режим призрака (Ghost Mode) и Anti-Delete:** скрытие онлайна, набора текста, прочтения сообщений, голосовых и кружочков, просмотров историй; локальное сохранение удалённых сообщений и истории редактирований в SQLite.
- **Приватность и безопасность:** локальный пароль-код с хэшированием `v2$` и защитой от перебора, шифрование API-ключей через **Windows DPAPI**, строгая изоляция данных (никаких сторонних серверов и телеметрии).
- **Полный функционал Telegram:** вход по QR-коду или телефону + 2FA, голосовые сообщения (OGG/Opus) с шумоподавлением **RNNoise**, видеокружочки, расшифровка голоса, звонки, 21 цвет профиля, подарки (Star Gifts), переводчик, экспорт истории чата в HTML/JSON.

### Быстрый старт (Windows x64)

#### Вариант A — Установщик (рекомендуется)
1. Скачайте **`Mirage_Setup_1.0.0.exe`** в разделе [**GitHub Releases**](https://github.com/absolutso2new-collab/mirage/releases/latest).
2. Запустите установщик (устанавливается в `%LOCALAPPDATA%\Mirage`, права администратора не требуются) и откройте **Mirage**.

#### Вариант B — Portable ZIP
1. Скачайте **`Mirage_Portable.zip`** из [**GitHub Releases**](https://github.com/absolutso2new-collab/mirage/releases/latest).
2. Распакуйте архив в любую папку с правами записи (например, `D:\Apps\Mirage` — не запускайте прямо изнутри ZIP или из `C:\Program Files`).
3. Запустите **`Mirage.exe`**. Рядом автоматически создастся чистая локальная папка `data/`.

### Первый запуск и вход в аккаунт (BYOK)
Mirage **никогда** не хранит и не распространяет чужие API-ключи, сессии или данные. Каждый пользователь входит строго в **свой** аккаунт Telegram со своими ключами:
1. Откройте [my.telegram.org](https://my.telegram.org) и войдите по своему номеру телефона.
2. Перейдите в **API development tools**, создайте приложение (платформа `Desktop`) и скопируйте **`api_id`** (число) и **`api_hash`** (32-символьный hex).
3. При первом запуске Mirage введите `api_id`, `api_hash` и (при необходимости) прокси (`socks5://host:port`), затем войдите по **QR-коду** (Telegram на телефоне → Настройки → Устройства → Подключить устройство) или по **номеру телефона + коду + 2FA**.
4. Ключи шифруются локально средствами **Windows DPAPI** (`data/credentials.dpapi`) и никогда не покидают ваш ПК.

---

## English

### Features
- **High-FPS UI & Anti-OOM:** Virtualized chat lists and gift grids, Canvas-rendered `.tgs` Lottie stickers, automatic WebView2 suspension when minimized to tray, non-blocking SQLite FTS5 instant search.
- **Ghost Mode & Anti-Delete:** Granular control over online status, typing indicators, read receipts (messages, voice notes, round videos), story views, and local SQLite vault for deleted/edited messages.
- **Security & Privacy:** Salted passcode hashing (`v2$`) with lockout rate limiting, strict Tauri CSP & capability scopes, local **Windows DPAPI** credential encryption, zero telemetry.
- **Rich Telegram Parity:** Interactive QR / Phone / 2FA sign-in, calls & custom ringtones, OGG/Opus voice messages with **RNNoise** denoising, round videos, voice transcription, 21 peer colors, star gifts, translation, and local HTML/JSON chat export.

### Quick Start (Windows x64)

#### Option A — Installer (Recommended)
1. Download **`Mirage_Setup_1.0.0.exe`** from [**GitHub Releases**](https://github.com/absolutso2new-collab/mirage/releases/latest).
2. Run the installer (installs into `%LOCALAPPDATA%\Mirage`, no admin rights required) and launch **Mirage**.

#### Option B — Portable ZIP
1. Download **`Mirage_Portable.zip`** from [**GitHub Releases**](https://github.com/absolutso2new-collab/mirage/releases/latest).
2. Extract the archive into any writable folder (e.g. `D:\Apps\Mirage` — do **not** run directly from inside the ZIP or inside `C:\Program Files`).
3. Launch **`Mirage.exe`**. A clean local `data/` folder will be created automatically next to the executable.

### Configuration & BYOK Sign-In
Mirage **never** bundles API keys, sessions, or user data. Every user connects strictly to their own Telegram account using **BYOK (Bring Your Own Keys)**:
1. Open [my.telegram.org](https://my.telegram.org) and log in with your phone number.
2. Go to **API development tools**, create a new application (Platform: `Desktop`), and copy your **App `api_id`** (integer) and **App `api_hash`** (32-char hex).
3. On first launch, enter your `api_id`, `api_hash`, and optional proxy (`socks5://host:port`), then sign in via **QR code** (Telegram Mobile → Settings → Devices → Link Desktop Device) or **Phone number + code + 2FA password**.
4. Credentials are encrypted locally via **Windows DPAPI** (`data/credentials.dpapi`) and never leave your machine.
5. For headless/CLI runs (`tg-daemon auth`), copy `.env.example` to `data/.env`:

```dotenv
TG_API_ID=
TG_API_HASH=
TG_PROXY_URL=
```

Note: `.env`, `*.dpapi`, `*.session*`, `*.db*`, `accounts.json`, `data/`, and `dist_release/` are excluded via `.gitignore` so personal sessions and secrets are never committed.

### Building from Source

Prerequisites (Windows):
- **Rust** toolchain (stable) + **Visual Studio C++ Build Tools (MSVC)**
- **Node.js 20+**
- **Python 3.10+**
- **WebView2 Runtime** (pre-installed on Windows 10/11)

```powershell
# 1. Install frontend dependencies
cd apps/tg-ui
npm ci
cd ../..

# 2. Verify Rust workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Build clean portable ZIP & Windows installer (dist_release/)
python tools/build_release.py
```

## License
Distributed under the [MIT License](LICENSE).
