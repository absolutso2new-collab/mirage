# Mirage v1.0.0

Native Telegram desktop client built on Rust (`grammers` MTProto Layer 233, `SQLite` FTS5, `RNNoise`) and Tauri v2 (React + Liquid Glass UI).

![Mirage Demo](docs/screenshots/mirage_demo.gif)

<details>
<summary><b>Screenshots (Channels, DM, OLED Pure Black & BYOK Onboarding)</b></summary>

| Channels & Folders | Direct Messages |
| :---: | :---: |
| ![Channel View](docs/screenshots/01_channel.png) | ![DM View](docs/screenshots/02_dm_chat.png) |

| OLED Pure Black Supergroup | Clean BYOK Onboarding (DPAPI) |
| :---: | :---: |
| ![OLED Supergroup](docs/screenshots/03_oled_group.png) | ![BYOK Setup](docs/screenshots/04_onboarding_byok.png) |

</details>

## Features
- **High-FPS UI & Anti-OOM:** Virtualized chat lists and gift grids, offscreen `<canvas>` / WebP cached `.tgs` stickers, GPU-composited animations, zero main-thread blocking IPC.
- **Security & Privacy:** PBKDF2-like salted passcode hashing (`v2$`) with lockout rate limiting, strict Tauri CSP & capability scopes, sanitized external URLs, optional auto-lock and lock-screen isolation.
- **Ghost & Spy Mode:** Granular control over read receipts, online status, typing indicators, story view receipts, and deleted/edited message vault.
- **Rich Telegram Parity:** Interactive QR / Phone / 2FA sign-in, calls & custom ringtones, OGG/Opus voice messages, round video messages, voice transcription, 21 peer colors, star gifts, translation, and local chat export.

## Quick Start (Windows)

### Option A — Installer (Recommended)
1. Download **`Mirage_Setup_1.0.0.exe`** from **GitHub Releases**.
2. Run the installer (installs into `%LOCALAPPDATA%\Mirage`, no admin rights required) and launch **Mirage**.

### Option B — Portable ZIP
1. Download **`Mirage_Portable.zip`** from **GitHub Releases**.
2. Extract the archive into any writable folder (e.g. `D:\Apps\Mirage` — do **not** run directly from inside the ZIP or inside `C:\Program Files`).
3. Launch **`Mirage.exe`**. A clean local `data/` folder will be created automatically next to the executable.

## Configuration & BYOK Sign-In (Your Own Account & API Keys)
Mirage **never** bundles API keys, sessions, or user data. Every user connects strictly to their own Telegram account using **BYOK (Bring Your Own Keys)**:
1. Open [my.telegram.org](https://my.telegram.org) and log in with your phone number.
2. Go to **API development tools**, create a new application (Platform: `Desktop`), and copy your **App `api_id`** (integer) and **App `api_hash`** (32-char hex).
3. On first launch, enter your `api_id`, `api_hash`, and optional proxy (`socks5://host:port`) on the Mirage setup screen, then sign in via **QR code** (Telegram Mobile → Settings → Devices → Link Desktop Device) or **Phone number + code + 2FA password**.
4. Credentials are encrypted locally on Windows via **Windows DPAPI** (`data/credentials.dpapi`) and never leave your machine.
5. For headless/CLI runs (`tg-daemon auth`), you can copy `.env.example` to `data/.env`:

```dotenv
TG_API_ID=
TG_API_HASH=
TG_PROXY_URL=
```

Note: `.env`, `*.dpapi`, `*.session*`, `*.db*`, `accounts.json`, `data/`, and `dist_release/` are excluded via `.gitignore` so personal sessions and secrets are never committed.

## Building from Source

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

# 3. Build clean portable release bundle (dist_release/Mirage & Mirage_Portable.zip)
python tools/build_release.py
```

## License
Distributed under the [MIT License](LICENSE).
