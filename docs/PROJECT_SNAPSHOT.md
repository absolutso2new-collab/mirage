# PROJECT SNAPSHOT

## 1. Directory Tree
```
tgrust/
├── apps
│   └── tg-ui
│       ├── public
│       │   └── emoji
│       │       └── sheet_apple_64.webp
│       ├── src
│       │   ├── api
│       │   │   ├── mediaCache.ts
│       │   │   └── mirageClient.ts
│       │   ├── audio
│       │   │   ├── globalAudioStore.ts
│       │   │   ├── oggOpusEncoder.ts
│       │   │   ├── rnnoisePipeline.ts
│       │   │   └── wavRecorder.ts
│       │   ├── calls
│       │   │   └── webrtcCallEngine.ts
│       │   ├── components
│       │   │   ├── AccountMenuPopover.tsx
│       │   │   ├── AdaptiveEmojiGlyph.tsx
│       │   │   ├── AppleEmoji.tsx
│       │   │   ├── AuthScreen.tsx
│       │   │   ├── Avatar.tsx
│       │   │   ├── CachedImg.tsx
│       │   │   ├── CallOverlayModal.tsx
│       │   │   ├── CallsContactsModals.tsx
│       │   │   ├── ChatExportModal.tsx
│       │   │   ├── ChatThemeWallpaperDrawer.tsx
│       │   │   ├── ChatView.tsx
│       │   │   ├── ConfirmDialog.tsx
│       │   │   ├── CustomScrollbar.tsx
│       │   │   ├── FormattedText.tsx
│       │   │   ├── ForwardModal.tsx
│       │   │   ├── GiftBackdropPattern.tsx
│       │   │   ├── GiftCardTile.tsx
│       │   │   ├── GiftDetailModal.tsx
│       │   │   ├── Icons.tsx
│       │   │   ├── IosLeftPane.tsx
│       │   │   ├── LiquidPrimitives.tsx
│       │   │   ├── LiquidToast.tsx
│       │   │   ├── LockScreen.tsx
│       │   │   ├── MediaAlbumGrid.tsx
│       │   │   ├── MediaLightbox.tsx
│       │   │   ├── MediaSendModal.tsx
│       │   │   ├── MessageContextMenu.tsx
│       │   │   ├── NotificationOverlayApp.tsx
│       │   │   ├── PanelErrorBoundary.tsx
│       │   │   ├── PremiumPromoModal.tsx
│       │   │   ├── ProfileColorEditorModal.tsx
│       │   │   ├── ProfileInspector.tsx
│       │   │   ├── ProfileMusicPlaylistModal.tsx
│       │   │   ├── ProfileShowcaseModal.tsx
│       │   │   ├── QrProfileModal.tsx
│       │   │   ├── ReactionsOverlayPortal.tsx
│       │   │   ├── RichEmojiComposer.tsx
│       │   │   ├── RoundVideoPlayer.tsx
│       │   │   ├── SendGiftModal.tsx
│       │   │   ├── SettingsView.tsx
│       │   │   ├── SpoilerOverlay.tsx
│       │   │   ├── StickerGifPicker.tsx
│       │   │   ├── StickerPackModal.tsx
│       │   │   ├── StickerPlayer.tsx
│       │   │   ├── StoryArchiveModal.tsx
│       │   │   ├── TitleBar.tsx
│       │   │   ├── TopMusicPlayer.tsx
│       │   │   └── VoiceNotePlayer.tsx
│       │   ├── styles
│       │   │   └── iosLiquidGlass.css
│       │   ├── types
│       │   │   └── mirage.ts
│       │   ├── utils
│       │   │   ├── appleEmojiMap.json
│       │   │   ├── dominantColor.ts
│       │   │   ├── i18n.ts
│       │   │   ├── notificationPolicy.ts
│       │   │   ├── openExternal.ts
│       │   │   ├── presenceStatus.ts
│       │   │   ├── scrollActivity.ts
│       │   │   ├── scrollDiag.ts
│       │   │   ├── soundPreviewManager.ts
│       │   │   ├── themeEngine.ts
│       │   │   ├── uiStores.ts
│       │   │   ├── useHorizontalDragScroll.ts
│       │   │   └── windowActivity.ts
│       │   ├── App.tsx
│       │   ├── main.tsx
│       │   └── vite-env.d.ts
│       ├── src-tauri
│       │   ├── capabilities
│       │   │   ├── default.json
│       │   │   └── notif.json
│       │   ├── gen
│       │   │   └── schemas
│       │   │       ├── acl-manifests.json
│       │   │       ├── capabilities.json
│       │   │       ├── desktop-schema.json
│       │   │       └── windows-schema.json
│       │   ├── icons
│       │   │   ├── 128x128.png
│       │   │   ├── 128x128@2x.png
│       │   │   ├── 32x32.png
│       │   │   ├── icon.ico
│       │   │   └── icon.png
│       │   ├── src
│       │   │   ├── lib.rs
│       │   │   └── main.rs
│       │   ├── build.rs
│       │   ├── Cargo.lock
│       │   ├── Cargo.toml
│       │   └── tauri.conf.json
│       ├── eslint.config.mjs
│       ├── index.html
│       ├── package-lock.json
│       ├── package.json
│       ├── tsconfig.json
│       ├── tsconfig.node.json
│       └── vite.config.ts
├── crates
│   ├── tg-audio
│   │   ├── src
│   │   │   ├── denoise.rs
│   │   │   ├── error.rs
│   │   │   ├── lib.rs
│   │   │   └── wav.rs
│   │   └── Cargo.toml
│   ├── tg-core
│   │   ├── src
│   │   │   ├── ipc.rs
│   │   │   ├── lib.rs
│   │   │   ├── metadata.rs
│   │   │   ├── models.rs
│   │   │   ├── premium.rs
│   │   │   └── settings.rs
│   │   └── Cargo.toml
│   ├── tg-daemon
│   │   ├── assets
│   │   │   └── tray_icon_32.rgba
│   │   ├── src
│   │   │   ├── accounts.rs
│   │   │   ├── calls.rs
│   │   │   ├── config.rs
│   │   │   ├── export.rs
│   │   │   ├── interceptor.rs
│   │   │   ├── ipc.rs
│   │   │   ├── main.rs
│   │   │   ├── memory.rs
│   │   │   ├── mtproto.rs
│   │   │   ├── notifications.rs
│   │   │   ├── outbound.rs
│   │   │   ├── srp.rs
│   │   │   └── tray.rs
│   │   └── Cargo.toml
│   └── tg-storage
│       ├── src
│       │   ├── error.rs
│       │   ├── lib.rs
│       │   ├── schema.rs
│       │   └── vault.rs
│       └── Cargo.toml
├── docs
│   ├── screenshots
│   │   ├── 01_channel.png
│   │   ├── 02_dm_chat.png
│   │   ├── 03_oled_group.png
│   │   ├── 04_onboarding_byok.png
│   │   └── mirage_demo.gif
│   ├── PROJECT_SNAPSHOT.md
│   └── TELEGRAM_OFFICIAL_REFERENCE.md
├── reports
│   ├── AUDIT_MASTER_REGISTRY.md
│   ├── PRE_RELEASE_AUDIT.md
│   ├── STEP_00_REPORT.md
│   ├── STEP_01_REPORT.md
│   ├── STEP_02_REPORT.md
│   ├── STEP_03_REPORT.md
│   ├── STEP_04_5_HOTFIX.md
│   ├── STEP_04_6_UI_REDESIGN.md
│   ├── STEP_04_REPORT.md
│   ├── STEP_05_REPORT.md
│   ├── STEP_06_REPORT.md
│   ├── STEP_07_REPORT.md
│   ├── STEP_08_SECURITY_AUDIT.md
│   ├── STEP_09_TELEGRAM_UI_MEDIA.md
│   ├── STEP_10_IOS27_LIQUID_GLASS_UI.md
│   ├── STEP_11_REPORT.md
│   ├── STEP_12_TELEGRAM_PARITY_FIX.md
│   ├── STEP_13_POLISH_MEDIA_GIFTS_UI.md
│   ├── STEP_14_CHAT_INTERACTIONS.md
│   ├── STEP_15_OFFICIAL_TG_REF_GIFTS_SCROLL.md
│   ├── STEP_16_TELEGRAM_PARITY_ALBUMS_PERF.md
│   ├── STEP_17_NATIVE_TDESKTOP_UI_AND_DISK_CACHE.md
│   ├── STEP_18_TDESKTOP_7_4_PIXEL_PARITY.md
│   ├── STEP_19_TDESKTOP_FULL_1_TO_1_PARITY.md
│   ├── STEP_20_TDESKTOP_GAPS_FIX.md
│   ├── STEP_21_TDESKTOP_LIVE_FEEDBACK_FIXES_REPORT.md
│   ├── STEP_22_FULL_PARITY_AND_PERF_REPORT.md
│   ├── STEP_23_REPORT.md
│   ├── STEP_24_REPORT.md
│   ├── STEP_25_REPORT.md
│   ├── STEP_26_REPORT.md
│   ├── STEP_27_REPORT.md
│   ├── STEP_28_REPORT.md
│   ├── STEP_29_REPORT.md
│   ├── STEP_30_REPORT.md
│   ├── STEP_31_REPORT.md
│   ├── STEP_32_REPORT.md
│   ├── STEP_33_REPORT.md
│   ├── STEP_34_REPORT.md
│   ├── STEP_35_REPORT.md
│   ├── STEP_36_REPORT.md
│   ├── STEP_37_REPORT.md
│   ├── STEP_38_REPORT.md
│   ├── STEP_39_REPORT.md
│   ├── STEP_40_REPORT.md
│   ├── STEP_41_REPORT.md
│   ├── STEP_42_REPORT.md
│   ├── STEP_43_REPORT.md
│   ├── STEP_44_REPORT.md
│   └── STEP_45_REPORT.md
├── tools
│   ├── audit_runtime.py
│   ├── build_release.py
│   ├── fetch_refs.ps1
│   ├── live_verify.py
│   ├── mirage_installer.iss
│   ├── process_icons.py
│   ├── snapshot.py
│   ├── verify_step0.py
│   ├── verify_step09.py
│   ├── verify_step1.py
│   ├── verify_step10.py
│   ├── verify_step11.py
│   ├── verify_step12.py
│   ├── verify_step13.py
│   ├── verify_step14.py
│   ├── verify_step15.py
│   ├── verify_step16.py
│   ├── verify_step17.py
│   ├── verify_step18.py
│   ├── verify_step19.py
│   ├── verify_step2.py
│   ├── verify_step20.py
│   ├── verify_step21.py
│   ├── verify_step22.py
│   ├── verify_step23.py
│   ├── verify_step24.py
│   ├── verify_step25.py
│   ├── verify_step26.py
│   ├── verify_step27.py
│   ├── verify_step28.py
│   ├── verify_step29.py
│   ├── verify_step3.py
│   ├── verify_step30.py
│   ├── verify_step31.py
│   ├── verify_step32.py
│   ├── verify_step33.py
│   ├── verify_step34.py
│   ├── verify_step35.py
│   ├── verify_step36.py
│   ├── verify_step37.py
│   ├── verify_step38.py
│   ├── verify_step39.py
│   ├── verify_step4.py
│   ├── verify_step40.py
│   ├── verify_step41.py
│   ├── verify_step42.py
│   ├── verify_step5.py
│   ├── verify_step6.py
│   └── verify_step7.py
├── .antigravityignore
├── .env.example
├── .gitignore
├── AGENT_PROTOCOL.md
├── AGENTS.md
├── Cargo.lock
├── Cargo.toml
├── LICENSE
├── PROJECT_STATE.md
└── README.md
```

## 2. Cargo.toml Configurations
### `Cargo.toml`
```toml
[workspace]
resolver = "2"
members = [
    "crates/tg-core",
    "crates/tg-storage",
    "crates/tg-daemon",
    "crates/tg-audio",
]

[workspace.package]
version = "1.0.1"
edition = "2021"
license = "MIT"
authors = ["Mirage Contributors"]
description = "Mirage Telegram Desktop Client & Background Daemon"

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
rusqlite = { version = "0.32", features = ["bundled"] }
tempfile = "3"
tokio = { version = "1", features = ["rt-multi-thread", "macros", "signal", "sync", "time", "fs", "net", "process"] }
dotenvy = "0.15"
anyhow = "1"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
grammers-client = { version = "0.12", features = ["proxy", "fs"] }
grammers-session = "0.12"
grammers-tl-types = "0.12"
axum = "0.8"
tower-http = { version = "0.6", features = ["cors"] }
tokio-stream = { version = "0.1", features = ["sync"] }
uuid = { version = "1", features = ["v4"] }
tray-icon = "0.19"
windows-sys = { version = "0.59", features = ["Win32_Foundation", "Win32_Security", "Win32_Security_Cryptography", "Win32_System_Diagnostics_ToolHelp", "Win32_System_ProcessStatus", "Win32_System_Threading", "Win32_UI_WindowsAndMessaging"] }
sha2 = "0.10"
sha1 = "0.11"
num-bigint = "0.5"
getrandom = "0.2"
nnnoiseless = "0.5.2"
base64 = "0.22"
aes = "0.8"
ctr = "0.9"
flate2 = "1"

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
debug = false
strip = "symbols"

```

### `crates/tg-audio/Cargo.toml`
```toml
[package]
name = "tg-audio"
version.workspace = true
edition.workspace = true
license.workspace = true
authors.workspace = true
description.workspace = true

[dependencies]
tg-core = { path = "../tg-core" }
nnnoiseless.workspace = true
thiserror.workspace = true
serde.workspace = true

```

### `crates/tg-core/Cargo.toml`
```toml
[package]
name = "tg-core"
version.workspace = true
edition.workspace = true
license.workspace = true
authors.workspace = true
description.workspace = true

[dependencies]
serde.workspace = true
base64.workspace = true
flate2.workspace = true
sha2.workspace = true

[dev-dependencies]
serde_json.workspace = true

```

### `crates/tg-daemon/Cargo.toml`
```toml
[package]
name = "tg-daemon"
version.workspace = true
edition.workspace = true
license.workspace = true
authors.workspace = true
description.workspace = true

[dependencies]
tg-core = { path = "../tg-core" }
tg-storage = { path = "../tg-storage" }
tg-audio = { path = "../tg-audio" }
serde.workspace = true
serde_json.workspace = true
base64.workspace = true
tokio.workspace = true
dotenvy.workspace = true
anyhow.workspace = true
tracing.workspace = true
tracing-subscriber.workspace = true
grammers-client.workspace = true
grammers-session.workspace = true
grammers-tl-types.workspace = true
num-bigint.workspace = true
sha1.workspace = true
sha2.workspace = true
getrandom.workspace = true
aes.workspace = true
ctr.workspace = true
flate2.workspace = true
jiff = "0.2"
axum.workspace = true
tower-http.workspace = true
tokio-stream.workspace = true
uuid.workspace = true

[target.'cfg(windows)'.dependencies]
tray-icon.workspace = true
windows-sys.workspace = true

[dev-dependencies]
tempfile.workspace = true
tower = { version = "0.5", features = ["util"] }
http-body-util = "0.1"

```

### `crates/tg-storage/Cargo.toml`
```toml
[package]
name = "tg-storage"
version.workspace = true
edition.workspace = true
license.workspace = true
authors.workspace = true
description.workspace = true

[dependencies]
tg-core = { path = "../tg-core" }
rusqlite.workspace = true
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true

[dev-dependencies]
tempfile.workspace = true

```

### `apps/tg-ui/src-tauri/Cargo.toml`
```toml
[package]
name = "tg-ui"
version = "1.0.1"
edition = "2021"
license = "MIT"
authors = ["Mirage Contributors"]
description = "Mirage Liquid Glass Desktop UI for Telegram"

[dependencies]
tg-core = { path = "../../../crates/tg-core" }
tauri = { version = "2", features = [] }
tokio = { version = "1", features = ["sync", "time"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
base64 = "0.22"

[build-dependencies]
tauri-build = { version = "2", features = [] }

[target.'cfg(windows)'.dependencies]
webview2-com = "0.39.1"
windows-core = "0.62.2"
windows-sys = { version = "0.59", features = [
    "Win32_Foundation",
    "Win32_Security",
    "Win32_System_Diagnostics_ToolHelp",
    "Win32_System_ProcessStatus",
    "Win32_System_Threading",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_UI_Shell",
    "Win32_UI_WindowsAndMessaging",
] }

[workspace]

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
debug = false
strip = "symbols"

```

## 3. PROJECT_STATE.md
# Mirage: Состояние проекта

**Текущий статус:** Этап 45 завершён (релиз `v1.0.1`) — выполнен комплексный автономный аудит 29 специализированными саб-агентами + контрольный Re-Audit 5 саб-агентами; устранены критические баги переключения аккаунтов (эпохи `account_generation`, отмена фоновых задач MTProto, защита кастомных имён контактов, атомарное завершение звонков `phone.discardCall` и подтверждение в UI), гарантирована реальная доставка сообщений в Telegram после включения VPN без фальшивого локального фоллбека, ускорена загрузка стикеров/эмодзи (`PhotoCachedSize` inline cache + 1-запросный `mirage-cache://doc/{id}` и `doc_thumb/{id}` + `thumb_sem`), внедрён строгий Telegram Premium гейтинг, добавлено авто-восстановление WebView2 `ProcessFailed`, удалён нерабочий Liquid Glass и выполнен компактный редизайн экрана настроек; пересобран и опубликован релиз `v1.0.1` на GitHub.
**Дата актуализации:** 2026-12-25

---

## 1. Архитектурный обзор
**Mirage** — Telegram-клиент и фоновый сервис на нативном Rust (`grammers` Layer 233 + `SQLite` FTS5 + `RNNoise`) и Tauri v2 desktop UI с визуальным и функциональным паритетом `tdesktop` / AyuGram:

- **Глубокий аудит, оптимизация RAM/WebView2/SQLite, стикеры/подарки и паритет Telegram Desktop (Этап 44 — `tg-daemon`, `tg-storage`, `tg-audio`, `apps/tg-ui`, `tools/`):**
  - **Безопасность, криптография и Ghost Mode (`srp.rs`, `calls.rs`, `config.rs`, `accounts.rs`, `ipc.rs`, `vault.rs`, `interceptor.rs`, `src-tauri/src/lib.rs`, `ChatView.tsx`):** `srp.rs` генерирует 256 байт `random_a` исключительно клиентским CSPRNG; `calls.rs` переведён на монотонное 64-битное replay-окно (`rx_max_seq` + `rx_window_mask` + unit-тест); `config.rs`/`accounts.rs`/`ipc.rs` используют атомарную запись `MoveFileExW` без окна потери файла, сброс `proxy_url` при очистке и восстановление при повреждённом `credentials.dpapi`; `run_curl_bytes` использует системный `curl.exe`, `-q`, `--max-redirs 0`, `socks5h://` (без DNS leak) и не обходит невалидный прокси; `reveal_path_in_explorer` блокирует секретные файлы (`.session`, `mirage_ipc.json`, `credentials.dpapi`, `.db`); в `mtproto.rs` добавлен авто-офлайн после `SendText`/`SendReaction` в Ghost Mode; исправлена фильтрация ботов при `UpdateDeleteMessages` (`chat_id = None`).
  - **Оптимизация WebView2, React и SQLite (`src-tauri/src/lib.rs`, `schema.rs`, `vault.rs`, `wav.rs`, `App.tsx`, `ChatView.tsx`, `IosLeftPane.tsx`, `sheet_apple_64.webp`):** убран `EmptyWorkingSet` на blur, починена гонка `TrySuspend`/`Resume` через generation counter, увеличены таймауты `SendMessageTimeoutW` (3000 мс) и `exit_app_cleanly` (2500 мс), `hide_main_window_to_tray` не блокирует async runtime; `sheet_apple_64.webp` уменьшен в 2× (`4092→2046`, **-50 МБ VRAM**); починен `areFeedRowPropsEqual` (убрано сравнение `prev.chat === next.chat`), `onForceMarkChatRead` без inline-обёртки, `translateY` вместо `translate3d`, ленивый `galleryItems`, дебаунс `localStorage` в `requestIdleCallback`, очистка `src` в `GifVideoLoop`; в SQLite включены `prepare_cached` (17 запросов), `cache_size = -8000`, `mmap_size = 64MB`, `busy_timeout(500ms)`, `spawn_blocking` для `list_chats_handler`; в `tg-audio` закрыт OOM в `resample_linear`, `checked_mul` и `WAVE_FORMAT_EXTENSIBLE` SubFormat GUID.
  - **Утечки и критические баги (`notifications.rs`, `vault.rs`, `mtproto.rs`, `VoiceNotePlayer.tsx`, `App.tsx`, `mediaCache.ts`, `oggOpusEncoder.ts`, `dominantColor.ts`, `webrtcCallEngine.ts`):** починена остановка фонового рингтона (единый MCI-поток + polling `status mode`); каскадное удаление в `delete_chat` (включая FTS5, `media_files` и папку `media_vault/<chat_id>`); фикс `register_existing_media` при `original_name IS NULL`; `ConnGuard::drop` шлёт `ConnectionStatusChanged(false)`, обработка `SESSION_REVOKED`/`USER_DEACTIVATED`, cap для `refreshed_sticker_sets`, ringing-таймаут 90с; фикс `scrubStartTimerRef` в `VoiceNotePlayer`, общий `AudioContext` уведомлений, полный сброс состояния при `AccountSwitched`, отвязка coalesced `mediaCache` от `AbortSignal` первого вызывающего, `try/finally` в `oggOpusEncoder`, LRU 128 в `dominantColor`, очистка колбэков/DataChannel в `WebRtcCallEngine`.
  - **Стикеры, Premium-эмодзи и визуалы подарков (`mtproto.rs`, `ipc.rs`, `StickerGifPicker.tsx`, `StickerPlayer.tsx`, `GiftBackdropPattern.tsx`, `GiftCardTile.tsx`, `iosLiquidGlass.css`):** лимиты загрузки паков увеличены до `200×200` (`Semaphore(12)`), фильтр `masks/emojis` перенесён до `.take`, приоритет установленных custom-эмодзи перед `featured`, HTTP-таймаут каталога `45s`, убрана обрезка `visiblePackCount = 6` на вкладке Эмодзи, `markScrollActivity()` в пикере, `MAX_OBJECT_URLS = 240`, `MAX_STATIC_FRAMES = 320`; для TGS `size >= 64` включён `renderer: 'svg'`, перебор непустого кадра в `renderLottieSnapshotUrl`, ожидание `DOMLoaded` в `GiftBackdropPattern`, запрет непрозрачного `Stripped` и `.tgs` на `/thumb`, градиент фона для обычных подарков.
  - **Паритет Telegram Desktop (`FormattedText.tsx`, `RichEmojiComposer.tsx`, `mtproto.rs`, `ChatView.tsx`, `ChatExportModal.tsx`, `SettingsView.tsx`, `App.tsx`, модалки):** `<pre>` с заголовком языка и кнопкой «Копировать», хоткеи форматирования `Ctrl+B/I/Shift+X/M/P` + парсер MTProto `MessageEntity` при отправке, массовая пересылка и копирование в `selectionMode`, экспорт до 50 000 сообщений, глобальные хоткеи `Ctrl+K` / `Ctrl+L`, подтверждение локального код-пароля, `Escape` с `stopPropagation()` в модалках, валидация создания группы и QR-ссылок.

- **Исправление архива, аватарок аккаунтов, старых стикеров, BYOK-входа и предрелизный аудит GitHub (Этап 43 — `tg-storage`, `tg-daemon`, `apps/tg-ui`, `tools/`, `reports/STEP_43_REPORT.md`):**
  - **Синхронизация архива и стабильность MTProto (`mtproto.rs`, `vault.rs`, `ipc.rs`):** в `sync_all_dialogs_background` добавлены `seen_main_ids`, `exclude_pinned: page > 0`, строгие фильтры `should_treat_as_archived_dialog` (`d.folder_id == Some(1) && !in_main`) и `should_advance_arch_cursor` (`!d.pinned && last_date.is_some()`), сохранение `photo_id`/`avatar_stripped_thumb`/`read_*_max_id`; в `handle_raw_update` добавлена обработка `Update::FolderPeers` и `Update::DialogPinned` (`update_chat_pinned`); в `cache_tl_peer_infos` заменены паникующие `Channel::from_raw`/`Group::from_raw` на `PeerInfo::from(ch)`; `archive_chat_handler` возвращает `AuthJsonErr` с понятным сообщением вместо сухого `503`.
  - **Аватарки неактивных аккаунтов (`ipc.rs`, `mirageClient.ts`, `mediaCache.ts`, `IosLeftPane.tsx`, `AccountMenuPopover.tsx`):** добавлен `GET /api/accounts/{id}/avatar` (`find_cached_account_avatar`, `get_account_avatar_handler`, поддержка `?token=` для `<img>`, ключ `account-avatar:` в `mediaCache.ts`), подключённый в боковом drawer и `AccountMenuPopover`.
  - **Обновление `file_reference` старых стикеров (`mtproto.rs`, `StickerGifPicker.tsx`):** добавлена `refreshed_sticker_sets` с cooldown 60 с; `refresh_expired_document_meta` обновляет весь пак через `messages::GetStickerSet` (`extract_input_stickerset` / `lookup_stickerset_from_catalog_cache`); в `download_document_thumb_concurrent` добавлен retry при `FILE_REFERENCE`; увеличены лимиты `load_sticker_sets_bounded` (60/120 и 24/60) и `CATALOG_SWR_KEY` (1000/800); в `PickerMediaCell` разделён fallback `fullSrc`/`thumbSrc` и авто-retry при `telegramConnected`.
  - **BYOK-вход и настройки API (`config.rs`, `main.rs`, `ipc.rs`, `mtproto.rs`, `mirageClient.ts`, `AuthScreen.tsx`, `SettingsView.tsx`):** `DaemonConfig::from_env` проверяет `validate_api_hash`; удалена дублирующая загрузка `.env` из `main.rs`; `needs_auth` требует `!has_api_credentials || !has_session || auth_in_progress`; `auth_config_handler` рассылает `AuthStateChanged`; в `SettingsView.tsx` добавлен блок «Telegram API (BYOK / DPAPI)»; в `verify_password` (`mtproto.rs`) при 2FA-входе всегда запрашивается свежий `account.getPassword` без переиспользования сгоревшего `srp_id` (и с авто-повтором при `SRP_ID_INVALID`).
  - **Подготовка к релизу на GitHub:** обезличены тесты, отчёты и `PROJECT_STATE.md`, исправлены исключения `tools/snapshot.py`, добавлен `--remap-path-prefix` и строгий бинарный аудит в `tools/build_release.py`, усилены `.gitignore`, `.env.example`, `README.md` и `tools/verify_step41.py`.

- **Честный Ghost Mode, Audio Preview, Глобальный поиск MTProto и скролл 60/120 FPS (Этап 42 — `tg-core`, `tg-storage`, `tg-daemon`, `apps/tg-ui`, `tools/verify_step42.py`, `reports/STEP_42_REPORT.md`):**
  - **Ghost Mode и Read Receipts:** расширен `GhostModeConfig` (`ghost_mode_enabled`, `dont_listen_voice`, `send_read_after_reply`, алиасы и `is_ghost_active()`), `GhostPolicy` (`should_send_read_contents`, `should_send_story_views`, `should_send_read_after_reply`); в SQLite добавлены `read_inbox_max_id` и `media_unread` (`update_chat_read_inbox`, `mark_messages_contents_read`). В `mtproto.rs`/`ipc.rs` добавлен роутинг `messages::ReadHistory`/`ReadMessageContents` vs `channels::ReadHistory`/`ReadMessageContents`, обработка `ReadMessagesContents`/`ChannelReadMessagesContents`, `POST /api/chats/{id}/read` (`force`, `max_id_str`, `blocked_by_ghost`), `POST /api/chats/{id}/read-contents` и SSE `MessagesContentsRead`. В UI (`SettingsView.tsx`, `ChatView.tsx`, `VoiceNotePlayer.tsx`, `RoundVideoPlayer.tsx`, `IosLeftPane.tsx`) — синхронизация мастер-тумблера и флагов, чтение по видимому `max_id` с дебаунсом 400 мс (только при `read_in_telegram`), сброс `media_unread` на входящих ГС/кружках и пункт ПКМ «Пометить прочитанным».
  - **Звуки в Настройках (`SoundPreviewManager`):** единый MCI-поток (`MciCommand`) и команды `preview_sound_file`/`stop_sound_preview` в `apps/tg-ui/src-tauri/src/lib.rs`, синглтон `apps/tg-ui/src/utils/soundPreviewManager.ts` (toggle, generation-токен, без `loop`), принудительная остановка при смене вкладки, unmount, `Esc`, `visibilitychange` и переключении тумблеров в `SettingsView.tsx`.
  - **Глобальный поиск MTProto:** таблица `peer_directory` в `tg-storage`, `parse_contacts_found`, `OutboundCommand::SearchGlobal`/`JoinChannel` в `mtproto.rs` (включая retry через username вместо немого `Ok(0)`), эндпоинт `GET /api/search/global` (кэш TTL 150 с, обработка `FLOOD_WAIT`, отмена in-flight запросов, порог 3 символов) и `POST /api/chats/{id}/join`. В `IosLeftPane.tsx` и `ChatView.tsx` — 3 секции поиска, `debounce(350ms)` + `AbortController`, виртуализированный список результатов, `previewChat` и кнопка подписки/присоединения к каналу.
  - **Скролл 60/120 FPS:** `SearchResultItem`/`AlbumCell`/`ProgressivePhoto`/`GifVideoLoop` в `React.memo`, предрасчёт высоты альбомов через `computeGroupedLayout`, `passive: true` + 250 мс debounce сохранения скролла, удаление `getBoundingClientRect`-циклов, `decoding="async"` на `<img>`, раздача распакованных `.tgs` как `lottie/{id}.json` (включая `media_vault`), задержка старта Lottie 100 мс и удаление тяжёлых `box-shadow`/`filter` в `iosLiquidGlass.css`.

- **Предрелизный аудит, BYOK/DPAPI, TL-паритет настроек, ESLint и харденинг релиза (Этап 41 — `reports/PRE_RELEASE_AUDIT.md`, `Cargo.toml`, `tg-core`, `tg-daemon`, `tg-storage`, `apps/tg-ui`, `tools/build_release.py`, `tools/verify_step41.py`):**
  - **Блок A (Zero-Config BYOK, DPAPI и Auth/Logout):** добавлен `Win32_Security_Cryptography` в `Cargo.toml`; `config.rs` шифрует `TG_API_ID`/`TG_API_HASH`/`TG_PROXY_URL` через Windows DPAPI (`credentials.dpapi`) с приоритетом над `.env` и безопасным `resolve_data_dir()`; `"run"` в `main.rs` стартует без `.env`; в `apps/tg-ui/src-tauri/src/lib.rs` поиск dev-каталогов ограничен `#[cfg(debug_assertions)]` и добавлен `DAEMON_SPAWN_LOCK`. В `ipc.rs`/`mtproto.rs` добавлены структурированные ошибки авторизации (`429` с `FLOOD_WAIT`), переиспользование QR-сессии и `POST /api/auth/logout` (`auth::LogOut`) с опциями очистки кэша/архивации Сейфа и SSE `AuthStateChanged`. В `AuthScreen.tsx` и `App.tsx` реализована валидация `api_id`/`api_hash`, аккордеон `my.telegram.org`, SVG QR, выбор страны, таймер повторной отправки/FLOOD_WAIT и глаз для 2FA.
  - **Блок B (Настройки, Приватность, Сеансы, Хранилище и Группы/Каналы):** создан `srp.rs` (SRP 2FA + PBKDF2-HMAC-SHA512), добавлены TL-команды и эндпоинты для 2FA (`POST /api/security/2fa`), Login Email (`send-code`/`verify`), завершения всех остальных сеансов (`DELETE /api/security/sessions/others`), сброса веб-сеансов (`DELETE /api/privacy/web-sessions`), строковых ID `hash_str`/`call_id_str`, правил приватности (`allow_peers`/`disallow_peers`), Account TTL (`/api/privacy/account-ttl`), статистики и выборочной очистки хранилища (`GET /api/storage/stats`, `POST /api/storage/clear` с защитой `mirage.db*` и `media_vault/`), а также реального создания групп и каналов (`/api/chats/{create-group,create-channel}`). Удалены мёртвые переключатели и неработающая вкладка `'passkeys'` в `SettingsView.tsx`.
  - **Блок C (ESLint, стабильность React, память и UX):** настроены `eslint` (`react-hooks/rules-of-hooks: "error"`) и `PanelErrorBoundary.tsx` вокруг `TopMusicPlayer`, `ChatView`, `ProfileInspector`, `StickerGifPicker`. Исправлены `playSeqRef` (`TopMusicPlayer.tsx`), cleanup аудио/таймеров (`VoiceNotePlayer.tsx`, `main.tsx`, `App.tsx` AudioContext), `loadMoreSharedTab` без side-effect в setter и виртуализация всех вкладок (`ProfileInspector.tsx`, `StickerPackModal.tsx`), `AbortSignal` в `handleLoadOlder`/`handleLoadNewer` и `mediaCache.ts`, `MAX_ACTIVE_LOTTIE = 8` и degrade по `mouseleave` (`StickerPlayer.tsx`), сброс `<canvas>` (`SpoilerOverlay.tsx`), cleanup всех rAF, резервация aspect-ratio (anti-CLS), валидация `web_page.url`, горячие клавиши `Ctrl+F` / `Escape` / `ArrowUp` (редактирование последнего сообщения) и `CustomScrollbar` в `ProfileMusicPlaylistModal.tsx`.
  - **Блок D (Tauri Security, ETag, RAM и Portable ZIP):** в `lib.rs` `mirage-cache://` строго ограничен `cache_root` (`data/cache`) и `media_vault_root`, `.json` разрешён только в `lottie/`, добавлены `ETag`/`If-None-Match` (`304`), `validate_external_url`, `--max-old-space-size=256 --lite-mode` (снижение активного `Mirage + WebView2` с `1174.13 MB` до `681.46 MB`). В `ipc.rs` добавлен fail-closed `Host` и `ETag` на `/api/media/*`; `tauri.conf.json` переведён на `app.mirage.client`; убраны персональные строки `<dev_user>` и тестовый номер телефона; `build_release.py` очищает и валидирует `Mirage_Portable.zip`.

- **Исправление React Error #310 и сжатие RAM WebView2 (Этап 40 — `TopMusicPlayer.tsx`, `StickerGifPicker.tsx`, `StickerPlayer.tsx`, `mediaCache.ts`, `apps/tg-ui/src-tauri/src/lib.rs`, `tools/verify_step40.py`):**
  - **Устранение `React Error #310`:** в `TopMusicPlayer.tsx` (`progressRectRef` перенесён выше `if (!track) return null;`) и `StickerGifPicker.tsx` (`handleCustomEmojiClick` перенесён выше `if (!isOpen) return null;`) устранены нарушения Rules of Hooks; проведён полный TypeScript AST-аудит всех `apps/tg-ui/src/**/*.{ts,tsx}` (0 нарушений), встроенный в `tools/verify_step40.py`.
  - **Снижение RAM WebView2:** в `StickerPlayer.tsx` снижен `MAX_CACHE_ENTRIES = 10` и внедрены `teardownAnim()` / `mountAnim()` через `observePlaybackVisibility` для всех режимов (`loop`, `hoverPlay`, `once`) с уничтожением offscreen-экземпляров `lottie-web` и обнулением `canvas.width = 0; canvas.height = 0;`; в `mediaCache.ts` снижены `MAX_OBJECT_URLS = 48`, `MAX_BYTES_ENTRIES = 6`, `MAX_RAW_BYTES_TOTAL = 1536 KB`; в `apps/tg-ui/src-tauri/src/lib.rs` добавлены `stories` и `album_art` в zero-copy `mirage-cache://` и включены `--js-flags="--max-old-space-size=512 --lite-mode"` + `TranslateUI`.

- **Исправление регрессий и оптимизация RAM/сна WebView2 (Этап 39 — `Cargo.toml`, `crates/tg-daemon`, `apps/tg-ui/src-tauri`, `apps/tg-ui/src`, `tools/verify_step39.py`):**
  - **Стабильность демона и паритет профилей/медиа (`Cargo.toml`, `apps/tg-ui/src-tauri/Cargo.toml`, `mtproto.rs`, `ipc.rs`, `mediaCache.ts`, `Avatar.tsx`, `StickerPlayer.tsx`, `GiftBackdropPattern.tsx`, `presenceStatus.ts`):** убрано `panic = "abort"` в release-профилях; в `cache_tl_peer_infos` добавлен безопасный классификатор `classify_tl_channel` / `CachedChannelClass` для выбора `Group::from_raw` vs `Channel::from_raw` без паники `grammers-client` на мегагруппах; в `mediaCache.ts` добавлен `extractApiPathWithSafeQuery` (сохранение `?size=big` и `?artist=&title=` в запросах) и ключ `album-art:`; в `iosLiquidGlass.css` выставлено `opacity: 1` на `.ios-avatar-thumb-blur`, а в `Avatar.tsx` добавлен fallback при `onError`. В `ipc.rs` добавлен диск-кэшируемый и проксируемый через `TG_PROXY_URL` эндпоинт `GET /api/music/album-art` (`curl.exe` с `CREATE_NO_WINDOW`, валидацией `https://*.mzstatic.com` и magic-bytes), к которому обращается `lookupFallbackAlbumArt`. В `StickerPlayer.tsx` и `GiftBackdropPattern.tsx` удалён detached `0×0` `container: document.createElement('div')` (обнулявший `CanvasRenderer` при снимках подарков), добавлены `dpr: 1`, проверка `getImageData` и `DOMLoaded` `goToAndStop(0, true)` для `playMode="once"`.
  - **«Избранное» (`ChatView.tsx`, `IosLeftPane.tsx`, `ProfileInspector.tsx`, `App.tsx`):** убраны `emoji_status`, `is_verified`, `is_premium` и `is_muted` у строки, шапки и инспектора «Избранного»; в `loadMessages` добавлен авто-retry с проверкой `ensure_daemon_running` при сбое связи с демоном.
  - **Управление RAM и сном WebView2 (`apps/tg-ui/src-tauri/src/lib.rs`, `tray.rs`, `App.tsx`, `mediaCache.ts`, `StickerPlayer.tsx`):** `WEBVIEW2_BROWSER_ARGS` настроены на `--js-flags=--max-old-space-size=512 --disk-cache-size=33554432 --media-cache-size=33554432` (без OOM), сжаты кэши (`MAX_OBJECT_URLS=96`, `MAX_DIRECT_URLS=400`, `MAX_CACHE_ENTRIES=16`, `MAX_STATIC_FRAMES=48`); добавлены `ICoreWebView2Controller::SetIsVisible` + `ICoreWebView2_3::TrySuspend`/`Resume` и `trim_ui_tree_working_set` (полный сон через ~3с после сворачивания при `!UI_CALL_ACTIVE && !UI_AUDIO_PLAYING` с сохранением воспроизведения музыки/звонков через `set_audio_playing`, частичный сон через 15с при потере фокуса без сворачивания); окно `mirage-notif` закрывается через 15с простоя; при скрытии в трей без активного звонка (`should_exit_ui_process_on_tray_hide`) UI корректно завершается (`exit_app_cleanly`, 0 МБ WebView2 в трее) с последующим запуском из `tg-daemon` (`open_or_launch_mirage_ui(Some(&data_dir))`).

- **Подготовка публичного релиза v1.0.0: безопасность, 240 FPS, устранение багов/заглушек и UI/UX-полировка (Этап 38 — `Cargo.toml`, `tg-core`, `tg-storage`, `tg-audio`, `tg-daemon`, `apps/tg-ui/src-tauri`, `apps/tg-ui/src`, `tools/build_release.py`, `tools/verify_step38.py`):**
  - **Безопасность (Rust, Tauri и LockScreen):** введён усиленный 100k-раундовый формат хэширования код-пароля `v2$` и rate limiting попыток разблокировки; устранена инъекция в PowerShell toast через `.env`; внедрены `OnceLock<RwLock<RuntimeEnvOverrides>>`, проверка 2048-битного DH-простого с `Drop`-занулением, выгрузка тяжёлых операций в `spawn_blocking`, усиление IPC (`Host`/CORS/токен только на GET/`nosniff`), атомарная запись `accounts.json` и crash-хуки. В Tauri добавлен строгий `csp` (`object-src 'none'`, `base-uri 'none'`, `frame-ancestors 'none'`), канонизация путей звуков, запуск внешних URL через `ShellExecuteW` с блокировкой UNC, удалено разрешение `.svg` для пользовательских иконок, безопасный drag `WebviewWindow` и атомарный кэш Lottie. На фронтенде `LockScreen` полностью изолирует workspace и модалки при блокировке (блокируя Tauri-события, zoom-хоткеи, SSE-уведомления и очищая чувствительный RAM/storage), добавлены `auto_lock_minutes`, клик-перехват `javascript|data|vbscript`, отключение внешней утечки треков в iTunes и `AppErrorBoundary` + `unhandledrejection` в `main.tsx`.
  - **Производительность 240 FPS и устранение утечек:** рендер стикеров (`StickerPlayer.tsx`, `GiftBackdropPattern.tsx`) переведён на offscreen `<canvas>` без невалидной опции `hideOnTransparent` и с отвязанным offscreen DOM-контейнером; изолированы частые тики и перерисовки в `ChatView.tsx` (`ChatHeaderInfoBlock`, `ChatComposerBar`, `ChatUploadDock`, `React.memo`), `IosLeftPane.tsx` (`RowAvatarWithPresence`, `rAF`-ресайз `--left-pane-width`, единичные store-подписки) и `ProfileInspector.tsx` (`React.memo`, кэш `Intl.DateTimeFormat`, кэш геометрии сетки подарков в ref, `globalAudioStore`). В `iosLiquidGlass.css` добавлены `contain: layout style paint` на строки/карточки, GPU `translate3d`-анимации (`shimmerSweep`, `tgUploadShimmer`), убран тяжёлый `filter: drop-shadow` на `.td-profile-floating-gift`, при этом строго сохранены инварианты `0 backdrop-filter:`, `0 content-visibility:`, `0 transition: all`.
  - **Исправление багов, утечек и удаление заглушек:** исправлены гонки при переключении чата/размонтировании (`ChatComposerBar`, `handleTranslateEntireChat`, контакты/звонки в `IosLeftPane.tsx`, каталог подарков в `SendGiftModal.tsx`, `searchGlobalPeers` в `CallsContactsModals.tsx`), устаревшее замыкание в `StoryArchiveModal.tsx` (`totalCountRef`), преждевременный `revokeObjectURL` в `MediaLightbox.tsx` (задержка 1000 мс), статические ID в `ConfirmDialog.tsx` (`useId()`), `photoPeerId !== 0` в `ProfileInspector.tsx`, очистка таймеров в `LiquidToast.tsx` и удаление завершённых загрузок `uploadsStore` в `uiStores.ts`. Удалены мёртвые файлы `DeletedVaultView.tsx` и `MirageIcon.tsx`, неиспользуемый проп `customIcons` в `TitleBar.tsx`, заглушка `passkeys` в `SettingsView.tsx`. Реализованы `auto_lock_minutes`, `shadow_ban_blocked_users`, расширенная локализация `i18n.ts` (`ru`/`en`/`uk`/`de`) и кликабельный `my.telegram.org` + `TG_PROXY_URL` в `AuthScreen.tsx`.
  - **UI/UX, светлая тема и доступность (a11y):** в `NotificationOverlayApp.tsx` убраны вложенные интерактивные кнопки (`.tg-notif-card-main`) и добавлена синхронизация темы с `mirage_theme_mode` / `prefers-color-scheme`; добавлены полные стили светлой темы для `.tg-notif-card`, ограничение ширины ленты `.ios-messages-inner { max-width: 960px }`, адаптивный drawer инспектора при `@media (max-width: 1160px)`, модальные атрибуты `role="dialog" aria-modal="true"` и `Escape`/`Arrow`-навигация в `MessageContextMenu.tsx`, `ProfileShowcaseModal.tsx`, `AccountMenuPopover.tsx`, `ForwardModal.tsx`, `MediaSendModal.tsx`, `GlassSwitch` в `SendGiftModal.tsx`.
  - **Сборка и документация релиза v1.0.0:** версии `Cargo.toml`, `apps/tg-ui/package.json`, `src-tauri/Cargo.toml` и `tauri.conf.json` подняты до `1.0.0`, добавлен `[profile.release]`, созданы `README.md` и `LICENSE` (MIT). `tools/build_release.py` переведён на `shell=False`, единый запуск сборки и изолированный каталог `dist_release/staging/Mirage` для гарантированно чистого `Mirage_Portable.zip`.

- **Стабильность, Anti-OOM, 240 FPS скролл, GUI-вход и полный Telegram-паритет (Этап 37 — `tg-core`, `tg-daemon`, `apps/tg-ui/src-tauri`, `apps/tg-ui/src`, `tools/build_release.py`):**
  - **Anti-OOM и 240 FPS скролл:** увеличен лимит кучи V8 (`--max-old-space-size=1024`), добавлен нативный `DecompressionStream('gzip')` + кэш статичных WebP-снимков `STATIC_FRAME_CACHE` (`StickerPlayer.tsx`), teardown канвасов `GiftBackdropPattern.tsx` вне экрана через общий `IntersectionObserver`, 3-колоночная виртуализация сетки подарков (`ProfileInspector.tsx`), фиксированные размеры списка чатов без `measureElement` (`IosLeftPane.tsx`), батч `Promise.allSettled` для `listMedia` и по-строчная изоляция `activeBurstSlug` + один `ReactionsOverlayPortal` без дублирующего Lottie в пилюле (`ChatView.tsx`).
  - **GUI-авторизация и чистая сборка:** в `tg-daemon` (`config.rs`, `mtproto.rs`, `ipc.rs`, `main.rs`) реализованы старт демона без `.env`/`.session` (`needs_auth`, `auth_notify`) и endpoints `/api/auth/*` (QR, телефон, код, 2FA, сохранение `TG_API_ID`/`TG_API_HASH`/`PROXY_URL` без хардкода); на фронтенде добавлен `AuthScreen.tsx`; `tools/build_release.py` собирает чистый `dist_release/Mirage_Portable.zip` (`18.84 MB`) без приватных `.env`/`data/`/`*.db`/`*.session`.
  - **UI/UX фиксы и аудио:** CSS `root.zoom` заменён на нативную команду `set_ui_zoom` в `lib.rs` (+ горячие клавиши `Ctrl+0`/`Ctrl+=`/`Ctrl+-` и мгновенный ползунок с быстрыми чипами); добавлен SSE push `ConnectionStatusChanged` и быстрый опрос статуса; починена читаемость светлой темы (`.lg-context-menu`, `.td-archive-row`, `.ios-bubble` в т.ч. при `has-per-chat-theme`, `.stg-notif-chat-list`); убрано пустое место в пузырях документов (`.ios-media-doc-card.is-inline-bubble`); исправлена неблокирующая остановка MCI-рингтона и утечка fallback `AudioContext`; реализован скраббинг с паузой на время удержания (`beginScrub`/`commitScrub`) и плавная анимация паузы кружков (`.round-pause-indicator`).
  - **Полный функционал Telegram:** расширенный пикер реакций и премиум-паки в `MessageContextMenu.tsx`; официальные 21 цвет имени (`help.getPeerColors`), 3-цветная полоса цитат (`buildReplyStripeBackground`), Личный канал и День рождения в `ProfileColorEditorModal.tsx`; полные разделы Безопасность, Конфиденциальность (12 правил), Режим шпиона (`save_bot_chats`), Другое и Язык + перевод сообщений в `SettingsView.tsx` / `ChatView.tsx`; отправка подарков за Stars и подарочного Premium (`SendGiftModal.tsx`, `ProfileInspector.tsx`).

- **Фикс чёрного экрана звонков, кружков, контекстного меню, трея и выравнивания настроек (Этап 36 — `apps/tg-ui/src`, `apps/tg-ui/src-tauri/src/lib.rs`, `crates/tg-daemon/src/{tray.rs,main.rs}`, `Cargo.toml`):**
  - **Чёрный экран при звонке (`CallOverlayModal.tsx`):** два `useEffect` (обработка `fullscreenchange` и автоскрытие контролов) перенесены до раннего `if (!call) return null;` (устранено исключение React при смене числа хуков). Крестик модалки звонка сворачивает Mirage и звонок в трей (`window_hide_to_tray`), не обрывая разговор.
  - **Кружки (`RoundVideoPlayer.tsx`, `presenceStatus.ts`, `ChatView.tsx`, `iosLiquidGlass.css`):** удалён преждевременный сброс `vid.removeAttribute('src'); vid.load();` при смене `isActiveAudio` (оставлен только на unmount), добавлена синхронизация с `globalAudioStore.getState()`, учёт `isBuffering`, пропуск `data-round-active="true"` в `pauseOtherMediaElements`, вынос `.round-video-badge` за пределы `clip-path: circle(50%)` в `.round-video-root`, симметричное позиционирование `.round-transcribe-btn` и времени, а при развёрнутой расшифровке кружка (`voiceTranscriptionState?.expanded`) время сдвигается вниз под текст.
  - **Контекстное меню (`MessageContextMenu.tsx`, `iosLiquidGlass.css`):** рендеринг вынесен через `createPortal(..., document.body)`, позиционирование считает `offsetWidth`/`offsetHeight` со smart-flip в пределах viewport и `max-height: calc(100vh - 20px); overflow-y: auto; z-index: 950;`.
  - **Трей, сворачивание и полный выход (`TitleBar.tsx`, `apps/tg-ui/src-tauri/src/lib.rs`, `crates/tg-daemon/src/{tray.rs,main.rs}`, `Cargo.toml`):** кнопка закрытия окна и `CloseRequested` скрывают окно в трей (`hide_main_window_to_tray` / `should_hide_to_tray_on_close`, без троттлинга во время активного звонка). В `tray.rs` добавлены открытие/восстановление скрытого окна по ЛКМ/двойному клику на иконке трея (`TrayIconEvent`, `EnumWindows` + `ShowWindow` + `SetForegroundWindow`), `terminate_all_mirage_ui_processes` (DFS-завершение дерева `Mirage.exe`/`tg-ui.exe` и дочерних WebView2 при `"quit"`) и таймаут + `std::process::exit(0)` в `main.rs`.
  - **Выравнивание в Настройках (`iosLiquidGlass.css`):** `.stg-notif-picker` (`padding: 12px 18px 16px`), `.stg-notif-banner` и `.stg-notif-search` выровнены с `18px` отступами строк карточки настроек.

- **Комплексные доработки UX, голосовых OGG/Opus, Ghost Mode, CS2-уведомлений/звонков и потокового медиа (Этап 35 — `tg-core`, `tg-daemon`, `apps/tg-ui/src-tauri`, `apps/tg-ui/src`):**
  - **Ghost Mode (AyuGram-паритет):** `hide_read_receipts`, `hide_online_status`, `hide_typing`, `hide_story_views` выключены по умолчанию (`false`; антиудаление остаётся `true`). В `mtproto.rs`, `ipc.rs`, `tray.rs` и `App.tsx` добавлена реальная отправка `messages::ReadHistory` / `channels::ReadHistory`, `account::UpdateStatus` (с 120с heartbeat и отслеживанием активности окна) и `messages::SetTyping`, строго управляемая `GhostPolicy`.
  - **Настоящие голосовые (OGG/Opus + 5-bit waveform):** создан `oggOpusEncoder.ts` (WebCodecs Opus + RFC 7845 `OggS`), добавлены `encode_waveform_5bit` / `compute_waveform_from_pcm16` в `tg-core`, в `mtproto.rs` `SendVoice` отправляет `InputMediaUploadedDocument` + `DocumentAttributeAudio { voice: true, waveform }` без `DocumentAttributeFilename` (внутри `ipc.rs` добавлен fallback перекодирования WAV -> OGG/Opus через `ffmpeg`).
  - **Входящие звонки, кастомный рингтон и защита CS2 + смены разрешения:** в `apps/tg-ui/src-tauri/src/lib.rs` добавлены `SHQueryUserNotificationState` (`is_fullscreen_game_active`), политика `should_notif_use_topmost`, живой опрос `SPI_GETWORKAREA` (`SystemParametersInfoW`), `compute_notif_rect_for_work_area`, `start_notif_display_watcher` (120 мс) и `reposition_notif_window_if_visible` на событиях окна, чтобы при возврате из CS2 (`1280×768` -> `1920×1080`) уведомление не оставалось по центру. В `NotificationOverlayApp.tsx`, `notifications.rs` (winmm MCI + Toast в трее), `SettingsView.tsx` и `App.tsx` добавлены карточка звонка и загрузка/громкость/прослушивание собственного рингтона (`/api/settings/call-ringtone`).
  - **UI-полировка и фиксы:** выровнен композер (`ChatView.tsx`, `iosLiquidGlass.css`), исправлен расчёт высоты в виртуальном списке чатов при тегах папок и добавлено боковое меню Drawer (`IosLeftPane.tsx`), убрано размытие текста в уведомлениях (`NotificationOverlayApp.tsx`), в голосовых время вынесено в компактную нижнюю строку, в настройках вынесен `show_seconds_in_time`.
  - **Кружки, 60 FPS демка и загрузка до 4 ГБ:** `RoundVideoPlayer.tsx` интегрирован с `TopMusicPlayer` (единый ползунок, скорость, ЛКМ-пауза, вынесены `round-video-badge` и `round-transcribe-btn`). В `webrtcCallEngine.ts` добавлены 60 FPS `getDisplayMedia`, `contentHint = 'motion'`, `maxBitrate = 5 Mbps` и `playoutDelayHint = 0.04`; в `CallOverlayModal.tsx` и CSS — автоскрытие контролов через 3с, полноэкранный режим и исправление `z-index` поповера устройств. Реализован потоковый upload до 4 ГБ (`DefaultBodyLimit::disable()` + `ProgressAsyncRead` + `DaemonPushEvent::UploadProgress` + `XMLHttpRequest.upload.onprogress` + `.td-upload-progress-dock`).
  - **Реакции и Premium-статусы:** лимит выбранных реакций 1/3 (обычный/Premium) в `ChatView.tsx` и `ipc.rs` / `mtproto.rs`, эффект реакции центрируется строго на пилюле через `data-reaction-pill`, и очищаются `emoji_status_doc_id_str` / `profile_backdrop` / `name_color` при `!is_premium`.

- **Надёжная расшифровка, плавные уведомления (макс. 2), тишина в «Избранном», фильтры/белые списки и анти-статтер для CS2/игр (Этап 33 — `settings.rs`, `vault.rs`, `ipc.rs`, `mtproto.rs`, `notifications.rs`, `memory.rs`, `main.rs`, `lib.rs`, `windowActivity.ts`, `notificationPolicy.ts`, `NotificationOverlayApp.tsx`, `SettingsView.tsx`, `App.tsx`, `iosLiquidGlass.css`):**
  - В `mtproto.rs` (`OutboundCommand::TranscribeAudio`, `spawn_transcription_poller`, `Update::TranscribedAudio`), `ipc.rs` (`transcription_pollers`) и `App.tsx` (`transcriptionFallbackTimersRef`) добавлен автополлер pending-расшифровок (до 14 шагов), защита от перезаписи готового текста и fallback-таймер 8с/35с.
  - В `AdvancedConfig` (`settings.rs`) добавлены `notification_mode` (`default` / `whitelist` / `mute_all`), `notification_whitelist_ids`, `notification_muted_ids`, `mute_new_private_chats`, `mute_new_groups`, `mute_new_channels` и единая функция `should_notify_message` (подавляет уведомления и непрочитанное для «Избранного» и собственных сообщений); в `vault.rs` / `ipc.rs` добавлен `POST /api/notifications/bulk-mute`; в `SettingsView.tsx` добавлен UI-пикер чатов, фильтры и переключатели для новых диалогов.
  - В `apps/tg-ui/src-tauri/src/lib.rs`, `index.html`, `NotificationOverlayApp.tsx` и `iosLiquidGlass.css` окно уведомлений ограничено 2 карточками (`MAX_DESKTOP_NOTIFS = 2`), не уничтожается (`SW_HIDE` вместо `close`), создаётся скрытым до `notif_overlay_ready`, позиционируется атомарно одним `SetWindowPos` с `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST` и использует единичный точный `setTimeout`.
  - Для исключения статтеров в CS2/играх в `memory.rs`, `main.rs` и `lib.rs` для `tg-daemon` и дерева процессов `Mirage.exe` / WebView2 применены Windows EcoQoS (`ProcessPowerThrottling`), `BELOW_NORMAL_PRIORITY_CLASS` и `MEMORY_PRIORITY_LOW` в фоне; убран `EmptyWorkingSet` на `Focused(false)`; добавлены `--enable-features=CalculateNativeWinOcclusion,IntensiveWakeUpThrottling` и `shrink_idle_memory_passive` (`PASSIVE` WAL checkpoint раз в 600с). На фронтенде `windowActivity.ts` ставит на паузу CSS-анимации (`.mirage-bg-idle`), Lottie/видео-стикеры, кружки, спойлеры, таймеры опроса и коалесцирует фоновые SSE-события без записи `localStorage` во время игры.
- **Step 33.1 — «Избранное» всегда исходящее, фикс OOM в пикере стикеров/эмодзи и плавный скролл (`vault.rs`, `mtproto.rs`, `apps/tg-ui/src-tauri/src/lib.rs`, `StickerGifPicker.tsx`, `StickerPlayer.tsx`, `IosLeftPane.tsx`, `mediaCache.ts`, `ChatView.tsx`, `App.tsx`):**
  - В `vault.rs` (`normalize_saved_messages_outgoing`), `mtproto.rs` (`normalize_self_message_outgoing` при старте и во всех входящих/исходящих точках), `ChatView.tsx` (`effectiveMessages`) и `App.tsx` сообщения в «Избранном» гарантированно выравниваются справа как исходящие.
  - В `lib.rs` V8 `--max-old-space-size=256`, убраны `--num-raster-threads=1`, `--disable-gpu-program-cache`, `--disable-software-rasterizer`, увеличен кэш `--disk-cache-size=16777216 --media-cache-size=16777216`.
  - В `StickerGifPicker.tsx` внедрена двунаправленная виртуализация ячеек `VirtualPickerCell` (`observePickerCellVisibility`) с размонтированием вне viewport и статические миниатюры `<CachedImg>` (анимация `<StickerPlayer>` только по ховеру); в `StickerPlayer.tsx` добавлена очередь загрузки `MAX_CONCURRENT_LOADS = 4`; в `IosLeftPane.tsx` 15px эмодзи-статусы переведены на `<CachedImg>`; в `mediaCache.ts` увеличен `MAX_DIRECT_URLS` до `512`.

- **Исправление воспроизведения ГС/музыки, zero-copy `mirage-cache`, снижение ОЗУ WebView2 <200 МБ, анти-фриз и single-instance (Этап 32 — `presenceStatus.ts`, `TopMusicPlayer.tsx`, `mediaCache.ts`, `CachedImg.tsx`, `apps/tg-ui/src-tauri/src/lib.rs`, `crates/tg-daemon/src/main.rs`, `tray.rs`, `App.tsx`, `iosLiquidGlass.css`):**
  - В `pauseOtherMediaElements` передаётся конкретный `exceptSrc` вместо `'__pause_all__'`, а `TopMusicPlayer.tsx` защищён флагом `pausingOthersRef` и повторно применяет `speed`/`volume` на `loadedmetadata`, `canplay` и `playing`.
  - В `lib.rs` добавлена `resolve_cached_file_exists` для `HEAD`-запросов по схеме `mirage-cache://`, а `mediaCache.ts` использует прямые URL без `Blob`/`ObjectURL` и без Chromium `CacheStorage` (`mirage-media-v1` удаляется, `MAX_OBJECT_URLS = 36`, `MAX_RAW_BYTES_TOTAL = 2 MB`, `StickerPlayer.tsx`: `MAX_CACHE_ENTRIES = 12`).
  - В `lib.rs` применяются `--in-process-gpu --js-flags=--max-old-space-size=72`, динамический `set_webview_memory_level` (`NORMAL` при фокусе, `LOW` при сворачивании/расфокусе), очистка процесса по `WEBVIEW2_BROWSER_PID` и только в фоне (`aggressive === true`).
  - В `Mirage.exe` (`acquire_ui_single_instance_or_focus`) проверяется отзывчивость окна через `EnumWindows` + `SendMessageTimeoutW`: живое окно выводится на передний план, зависший старый процесс завершается через `TerminateProcess`; в `tg-daemon` (`acquire_daemon_single_instance_mutex`) добавлен именованный мьютекс `Local\MirageDaemonSingleInstanceMutex_v1`.
- **Оптимизация ОЗУ (<200 МБ) и устранение зависаний окна (`apps/tg-ui/src-tauri/src/lib.rs`, `Cargo.toml`, `capabilities/default.json`, `TitleBar.tsx`, `mediaCache.ts`, `StickerPlayer.tsx`, `RoundVideoPlayer.tsx`, `App.tsx`):**
  - При старте UI выставляется `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (`--js-flags=--max-old-space-size=128 --renderer-process-limit=1 --disk-cache-size=16777216 --media-cache-size=12582912`, отключение лишних сервисов Chromium), а на `"main"` и `"mirage-notif"` включается `ICoreWebView2_19::SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)` без `TrySuspend` (чтобы не блокировать SSE и кнопки окна).
  - Все блокирующие и оконные команды (`get_ipc_connection`, `ensure_daemon_running`, `load_custom_icons`, `trim_ui_working_set`, `show_desktop_notification`, `dismiss_*`, `open_chat_from_notification`) переведены в `pub async fn`; добавлены `start_window_drag` (`start_dragging` + Win32 `ReleaseCapture` + `PostMessageW(WM_NCLBUTTONDOWN, HTCAPTION)`), `window_minimize`, `window_toggle_maximize` и `window_close_app` с 450мс сторожевым завершением процесса.
  - Сжаты кэши фронтенда (`mediaCache.ts`: `140` ObjectURL / `6 MB` raw без дублирования байтов, `StickerPlayer.tsx`: `24` элемента + сброс `src` видео при размонтировании, `RoundVideoPlayer.tsx`: сброс декодера видео при размонтировании, `App.tsx`: `16×120` сообщений, автосброс каждые 90с и через 1.5с при скрытии окна с событием `mirage:ram-trim`).
- **Уведомления от Mirage, фоновый трей и собственный звук (`crates/tg-core/src/settings.rs`, `crates/tg-daemon/src/notifications.rs`, `ipc.rs`, `main.rs`, `SettingsView.tsx`, `App.tsx`):**
  - В `AdvancedConfig` добавлены `notifications_enabled`, `notification_sound_enabled`, `notification_sound_volume`, `custom_notification_sound`, `custom_notification_sound_name`.
  - В `tg-daemon` добавлены маршруты `POST / GET / DELETE /api/settings/notification-sound` (`<data_dir>/sounds/custom_notif.<ext>`), подсчёт активных SSE-клиентов (`TrackedSseStream` / `active_sse_clients`) и фоновый модуль `notifications.rs` (нативные Windows Toast + воспроизведение звука через `winmm.dll` `mciSendStringW` при закрытом в трей UI).
  - В `SettingsView.tsx` («Уведомления и свой звук») добавлены переключатели, выбор угла экрана, регулятор громкости `0–100%`, загрузка аудиофайла, прослушивание, сброс и кнопка «Тест уведомления».
- **Единый верхний плеер музыки и ГС + официальная расшифровка (`globalAudioStore.ts`, `TopMusicPlayer.tsx`, `VoiceNotePlayer.tsx`, `ChatView.tsx`, `ProfileInspector.tsx`, `mtproto.rs`, `ipc.rs`):**
  - В `TopMusicPlayer.tsx` добавлены выпадающий вертикальный слайдер громкости под кнопкой динамика, выпадающее меню скорости Telegram Desktop (`0.5x–2.5x` + 6 пресетов), перемотка перетаскиванием по нижней полосе с захватом указателя (`setPointerCapture`) и поддержка голосовых сообщений с непрерывным воспроизведением при скролле и переключении чатов.
  - В `mtproto.rs` и `ipc.rs` реализована официальная расшифровка Telegram `messages.transcribeAudio` + `Update::TranscribedAudio` (`POST /api/chats/{chat_id}/messages/{message_id}/transcribe`, `DaemonPushEvent::VoiceTranscriptionUpdated`) с кэшем ответов и кнопкой `→A` / `^` на голосовых и кружках.
- **Исправление наведения на кружки (`iosLiquidGlass.css`):**
  - Для `.round-video-shell` добавлены `clip-path: circle(50% at 50% 50%)`, `isolation: isolate`, `contain: paint`; убран `transform: scale(...)` с `.voice-play-circle:hover` и `.td-msg-avatar-btn:hover`.

---

## 2. Структура Rust Workspace и модулей
- **`crates/tg-core`**: обновлены `ipc.rs` (`needs_auth`, `has_api_credentials`, `ConnectionStatusChanged`, DTO Privacy/Security, ExtendedProfile, GiftCatalog, PremiumPromo/OpenPremiumBot) и `settings.rs` (`save_bot_chats`, `ui_language`, `show_translate_button`, `translate_entire_chats`, `do_not_translate_langs`).
- **`crates/tg-audio` / `crates/tg-storage`**: штатные модули аудио и SQLite FTS5 Vault + `sqlite_session_has_authorized_user` в `tg-storage/src/lib.rs`.
- **`crates/tg-daemon`**: обновлены `config.rs` (`exe_dir/data/.env`), `interceptor.rs` (`is_bot_chat`), `outbound.rs`, `mtproto.rs` (`classify_tl_channel` / `CachedChannelClass` для безопасного кэширования мегагрупп без паники `Channel::from_raw`), `ipc.rs` (`GET /api/music/album-art` проксируемый диск-кэш, `auth_flow_active`, `session_unauthorized`), `tray.rs` (`open_or_launch_mirage_ui(Some(&data_dir))`), `main.rs`.
- **`apps/tg-ui`**: версии `package.json`, `src-tauri/Cargo.toml` и `tauri.conf.json` — `1.0.0`; в `src-tauri/src/lib.rs` обновлены WebView2 args (`--max-old-space-size=512 --lite-mode`, `TranslateUI`, `32 MB` cache), добавлены `stories`/`album_art` в `mirage-cache://`, `TrySuspend`/`Resume`/`SetIsVisible`, `trim_ui_tree_working_set`, закрытие idle `mirage-notif` через 15с и `exit_app_cleanly` в трее (`0 МБ`); на фронтенде исправлены React `#310` в `TopMusicPlayer.tsx` и `StickerGifPicker.tsx`, внедрён `teardownAnim()` и обнуление `<canvas>` в `StickerPlayer.tsx`, сжаты кэши `mediaCache.ts` (`MAX_OBJECT_URLS=48`), а также обновлены `Avatar.tsx`, `presenceStatus.ts`, `GiftBackdropPattern.tsx`, `ChatView.tsx`, `IosLeftPane.tsx`, `ProfileInspector.tsx`, `App.tsx`, `iosLiquidGlass.css`.
- **`Документация и релиз (v1.0.0)`**: добавлены `README.md`, `LICENSE` (MIT), `reports/PRE_RELEASE_AUDIT.md`, `reports/STEP_41_REPORT.md`, `reports/STEP_42_REPORT.md`, `tools/verify_step38.py`, `tools/verify_step39.py`, `tools/verify_step40.py`, `tools/verify_step41.py`, `tools/verify_step42.py`; обновлён `tools/build_release.py`. В `dist_release/Mirage/` собраны `tg-daemon.exe` (`23.12 MB`), `Mirage.exe` (`16.70 MB`), `my_icons/` (`10` иконок) и чистый архив `dist_release/Mirage_Portable.zip` (`18.75 MB`).

---

## 3. Результаты верификации (Step 44.5 — Deep 23-Agent Audit & Fixes)
- **Исправлено:** модалка «Удалить у всех» (`revoke_for_all` + `hard_delete_messages` + FTS5), контекстное меню стикера/медиа (`Посмотреть набор`, `Добавить в избранные` / `FaveSticker`, `Сохранить как…`, `Копировать изображение`, `Копировать ссылку`), сеть/VPN/прокси (35s heartbeat ping, таймауты на connect/download, `catch_up` на реконнект, баннер «Повторное подключение…», авто-догрузка чата и медиа, фикс `mediaRetryTick`), MTProto 100% CPU livelock + guest DC `SESSION_REVOKED` recovery с 60s cooldown, Ghost Mode (`maybe_force_offline_in_ghost` во всех отправках/редактировании/удалении, `mark_all_chats_read_handler`), OOM-бомбы (audio `sample_rate`, TGS size cap), SRP div-by-zero panic, `CLEARABLE_CACHE_BUCKETS`, IPC `Host`/SSE/passcode/Referrer-Policy, WebView2 `BG_QOS_GEN` + EcoQoS mutex + `dragDropEnabled: false`, MCI `\\?\` + `powershell.exe` rate-limit, утечки `ObjectURL`/WebRTC/видео-декодеров, кросс-чатовое отравление кэша и хоткеи в русской раскладке (`e.code`).
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**
- `cargo test --workspace`: **PASS (0 failed)**
- `npm run build` (`apps/tg-ui`): **0 errors** (`167` modules, `2.01s`)
- `python tools/build_release.py`: **SUCCESS** (`Mirage.exe` 12.71 MB, `tg-daemon.exe` 23.42 MB, `Mirage_Portable.zip` 14.83 MB, 0 privacy leaks)
- `python tools/verify_step42.py`: **STEP 42 VERIFICATION: PASS**
- `python tools/build_release.py`: собраны `dist_release/Mirage/` (`tg-daemon.exe`: `23.12 MB`, `Mirage.exe`: `16.70 MB`, `my_icons/`: `10` иконок) и проверенный чистый архив `dist_release/Mirage_Portable.zip` (`18.75 MB`)


## 4. Public Rust Contracts
### `crates/tg-audio/src/denoise.rs`
- `pub const TARGET_SAMPLE_RATE: u32 = 48_000;`
- `pub const RNNOISE_FRAME_SIZE: usize = 480;`
- `pub struct DenoiseStats {`
- `pub frames_processed: usize,`
- `pub input_rms: f32,`
- `pub output_rms: f32,`
- `pub avg_vad_prob: f32,`
- `pub fn denoise_pcm_48k_mono(`
- `pub fn denoise_wav_bytes(`

### `crates/tg-audio/src/error.rs`
- `pub enum AudioError {`

### `crates/tg-audio/src/lib.rs`
- `pub mod denoise;`
- `pub mod error;`
- `pub mod wav;`
- `pub use denoise::{`
- `pub use error::AudioError;`
- `pub use wav::{decode_wav_pcm16_mono, encode_wav_pcm16_mono, resample_linear};`

### `crates/tg-audio/src/wav.rs`
- `pub fn encode_wav_pcm16_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {`
- `pub fn decode_wav_pcm16_mono(wav_bytes: &[u8]) -> Result<(Vec<f32>, u32), AudioError> {`
- `pub fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {`

### `crates/tg-core/src/ipc.rs`
- `pub struct IpcConnectionInfo {`
- `pub host: String,`
- `pub port: u16,`
- `pub token: String,`
- `pub pid: u32,`
- `pub struct DaemonStatus {`
- `pub app_name: String,`
- `pub version: String,`
- `pub pid: u32,`
- `pub working_set_bytes: u64,`
- `pub ghost_mode_active: bool,`
- `pub telegram_connected: bool,`
- `pub needs_auth: bool,`
- `pub has_api_credentials: bool,`
- `pub struct TrimRamResponse {`
- `pub before_bytes: u64,`
- `pub after_bytes: u64,`
- `pub trimmed: bool,`
- `pub struct AddAccountRequest {`
- `pub display_name: String,`
- `pub username: Option<String>,`
- `pub background_sync_24_7: bool,`
- `pub struct UpdateAccountRequest {`
- `pub display_name: Option<String>,`
- `pub background_sync_24_7: Option<bool>,`
- `pub struct SetPasscodeRequest {`
- `pub current_passcode: Option<String>,`
- `pub new_passcode: Option<String>,`
- `pub struct UnlockRequest {`
- `pub passcode: String,`
- `pub struct LockStatusResponse {`
- `pub passcode_enabled: bool,`
- `pub locked: bool,`
- `pub enum DaemonPushEvent {`
- `pub struct CallConnectionInfo {`
- `pub id_str: String,`
- `pub ip: String,`
- `pub ipv6: String,`
- `pub port: i32,`
- `pub username: String,`
- `pub password: String,`
- `pub stun: bool,`
- `pub turn: bool,`
- `pub is_webrtc: bool,`
- `pub struct CallSessionInfo {`
- `pub call_id_str: String,`
- `pub access_hash_str: String,`
- `pub peer_id: i64,`
- `pub peer_title: String,`
- `pub is_outgoing: bool,`
- `pub is_video: bool,`
- `pub state: String,`
- `pub key_emojis: Option<[String; 4]>,`
- `pub connections: Vec<CallConnectionInfo>,`
- `pub p2p_allowed: bool,`
- `pub protocol_version: Option<String>,`
- `pub discard_reason: Option<String>,`
- `pub struct StartCallRequest {`
- `pub peer_id: i64,`
- `pub is_video: bool,`
- `pub struct AcceptCallRequest {`
- `pub call_id: i64,`
- `pub is_video: bool,`
- `pub struct DiscardCallRequest {`
- `pub call_id: i64,`
- `pub duration_secs: i32,`
- `pub reason: Option<String>,`
- `pub is_video: bool,`
- `pub struct SendCallSignalingRequest {`
- `pub call_id: i64,`
- `pub data_base64: String,`
- `pub struct SendMessageRequest {`
- `pub text: String,`
- `pub reply_to_msg_id: Option<i64>,`
- `pub custom_emoji_ids: Option<Vec<i64>>,`
- `pub sticker_document_id: Option<i64>,`
- `pub struct SendMessageResponse {`
- `pub message: MessageRecord,`
- `pub delivered_to_telegram: bool,`
- `pub used_local_premium_fallback: bool,`
- `pub struct StickerCatalogResponse {`
- `pub stickers: Vec<StickerItem>,`
- `pub custom_emojis: Vec<StickerItem>,`
- `pub gifs: Vec<GifItem>,`
- `pub effective_premium: bool,`
- `pub struct ProfileShowcaseResponse {`
- `pub profile_music: Option<MusicTrack>,`
- `pub gifts: Vec<StarGiftRecord>,`
- `pub tracks: Vec<MusicTrack>,`
- `pub bio: Option<String>,`
- `pub profile_backdrop: Option<crate::models::ProfileBackdropInfo>,`
- `pub name_color: Option<crate::models::ProfileBackdropInfo>,`
- `pub struct UpdateProfileColorRequest {`
- `pub for_profile: bool,`
- `pub color_id: Option<i32>,`
- `pub background_emoji_id: Option<i64>,`
- `pub collectible_id: Option<i64>,`
- `pub reset: bool,`
- `pub struct UpdateProfileInfoRequest {`
- `pub first_name: Option<String>,`
- `pub last_name: Option<String>,`
- `pub about: Option<String>,`
- `pub struct UpdateEmojiStatusRequest {`
- `pub document_id: Option<i64>,`
- `pub collectible_id: Option<i64>,`
- `pub clear: bool,`
- `pub struct AudioDenoiseRequest {`
- `pub wav_base64: String,`
- `pub level: Option<NoiseSuppressionLevel>,`
- `pub struct AudioDenoiseResponse {`
- `pub wav_base64: String,`
- `pub frames_processed: usize,`
- `pub input_rms: f32,`
- `pub output_rms: f32,`
- `pub avg_vad_prob: f32,`
- `pub struct SendVoiceRequest {`
- `pub wav_base64: String,`
- `pub ogg_base64: Option<String>,`
- `pub waveform_5bit_base64: Option<String>,`
- `pub duration_secs: i32,`
- `pub struct BatchDeleteRequest {`
- `pub message_ids: Vec<i64>,`
- `pub revoke_for_all: bool,`
- `pub struct FaveStickerRequest {`
- `pub document_id: i64,`
- `pub unfave: bool,`
- `pub struct BatchDeleteResponse {`
- `pub requested: usize,`
- `pub marked_local: usize,`
- `pub chunks_sent: usize,`
- `pub delivered_to_telegram: bool,`
- `pub struct SendDocumentRequest {`
- `pub document_id: i64,`
- `pub kind: MediaKind,`
- `pub emoji: Option<String>,`
- `pub mime_type: Option<String>,`
- `pub reply_to_msg_id: Option<i64>,`
- `pub struct EditMessageRequest {`
- `pub text: String,`
- `pub struct ForwardMessagesRequest {`
- `pub to_chat_id: i64,`
- `pub message_ids: Vec<i64>,`
- `pub struct ForwardMessagesResponse {`
- `pub messages: Vec<MessageRecord>,`
- `pub delivered_to_telegram: bool,`
- `pub struct PinMessageRequest {`
- `pub silent: bool,`
- `pub unpin: bool,`
- `pub struct SendReactionRequest {`
- `pub emoji: Option<String>,`
- `pub custom_emoji_id: Option<i64>,`
- `pub remove: bool,`
- `pub struct SendMediaRequest {`
- `pub caption: Option<String>,`
- `pub reply_to_id: Option<i64>,`
- `pub compress: bool,`
- `pub struct MessagesPageResponse {`
- `pub messages: Vec<MessageRecord>,`
- `pub has_more: bool,`
- `pub has_more_older: bool,`
- `pub has_more_newer: bool,`
- `pub struct SaveScrollStateRequest {`
- `pub anchor_message_id: Option<i64>,`
- `pub anchor_offset_px: f64,`
- `pub at_bottom: bool,`
- `pub struct MuteChatRequest {`
- `pub muted: bool,`
- `pub struct MuteChatResponse {`
- `pub chat_id: i64,`
- `pub is_muted: bool,`
- `pub delivered_to_telegram: bool,`
- `pub struct AvailableReactionsResponse {`
- `pub hash: i32,`
- `pub reactions: Vec<crate::models::AvailableReactionRecord>,`
- `pub struct StickerSetDetailsResponse {`
- `pub id: i64,`
- `pub id_str: String,`
- `pub access_hash: i64,`
- `pub access_hash_str: String,`
- `pub short_name: String,`
- `pub title: String,`
- `pub installed: bool,`
- `pub archived: bool,`
- `pub is_emoji: bool,`
- `pub count: i32,`
- `pub stickers: Vec<StickerItem>,`
- `pub struct StickerSetInstallRequest {`
- `pub id: i64,`
- `pub access_hash: i64,`
- `pub short_name: Option<String>,`
- `pub struct StickerSetInstallResponse {`
- `pub installed: bool,`
- `pub struct ChatExportRequest {`
- `pub include_photos: bool,`
- `pub include_videos: bool,`
- `pub include_voice: bool,`
- `pub include_round_videos: bool,`
- `pub include_stickers: bool,`
- `pub include_gifs: bool,`
- `pub include_files: bool,`
- `pub max_size_mb: u32,`
- `pub format: String,`
- `pub limit_messages: Option<usize>,`
- `pub struct ChatExportResponse {`
- `pub chat_id: i64,`
- `pub chat_title: String,`
- `pub export_dir: String,`
- `pub html_path: Option<String>,`
- `pub json_path: Option<String>,`
- `pub messages_exported: usize,`
- `pub media_exported: usize,`
- `pub media_files_exported: usize,`
- `pub total_bytes: u64,`
- `pub struct TranscribeAudioResponse {`
- `pub transcription_id: i64,`
- `pub text: String,`
- `pub pending: bool,`
- `pub trial_remains_num: Option<i32>,`
- `pub trial_remains_until_date: Option<i32>,`
- `pub struct UploadNotificationSoundRequest {`
- `pub file_name: String,`
- `pub data_base64: String,`
- `pub struct NotificationSoundUploadResponse {`
- `pub ok: bool,`
- `pub file_name: String,`
- `pub display_name: String,`
- `pub url: String,`
- `pub struct PrivacyExceptionPeer {`
- `pub id_str: String,`
- `pub name: String,`
- `pub kind: String,`
- `pub struct PrivacyRuleSummary {`
- `pub level: String,`
- `pub allow_count: usize,`
- `pub disallow_count: usize,`
- `pub allow_peers: Vec<PrivacyExceptionPeer>,`
- `pub disallow_peers: Vec<PrivacyExceptionPeer>,`
- `pub struct PrivacySecuritySummary {`
- `pub has_password: bool,`
- `pub password_hint: Option<String>,`
- `pub login_email_pattern: Option<String>,`
- `pub default_ttl_seconds: i32,`
- `pub account_ttl_days: i32,`
- `pub blocked_count: usize,`
- `pub web_auth_count: usize,`
- `pub active_sessions_count: usize,`
- `pub noncontact_require_premium: bool,`
- `pub struct PrivacySecurityOverviewResponse {`
- `pub security: PrivacySecuritySummary,`
- `pub rules: std::collections::HashMap<String, PrivacyRuleSummary>,`
- `pub struct BlockedPeerRecord {`
- `pub user_id: i64,`
- `pub full_name: String,`
- `pub username: Option<String>,`
- `pub struct WebAuthorizationRecord {`
- `pub hash_str: String,`
- `pub domain: String,`
- `pub browser: String,`
- `pub platform: String,`
- `pub ip: String,`
- `pub region: String,`
- `pub date_active: i32,`
- `pub struct BirthdayInfo {`
- `pub day: i32,`
- `pub month: i32,`
- `pub year: Option<i32>,`
- `pub struct ChannelSummaryItem {`
- `pub chat_id: i64,`
- `pub title: String,`
- `pub username: Option<String>,`
- `pub struct ProfileExtendedInfoResponse {`
- `pub birthday: Option<BirthdayInfo>,`
- `pub personal_channel_id: Option<i64>,`
- `pub personal_channel_title: Option<String>,`
- `pub admined_channels: Vec<ChannelSummaryItem>,`
- `pub struct GiftCatalogItem {`
- `pub id_str: String,`
- `pub title: String,`
- `pub stars: i64,`
- `pub convert_stars: i64,`
- `pub limited: bool,`
- `pub sold_out: bool,`
- `pub require_premium: bool,`
- `pub availability_remains: Option<i32>,`
- `pub availability_total: Option<i32>,`
- `pub sticker_doc_id_str: Option<String>,`
- `pub sticker_url: Option<String>,`
- `pub sticker_thumb_url: Option<String>,`
- `pub emoji: Option<String>,`
- `pub struct GiftCatalogResponse {`
- `pub stars_balance: i64,`
- `pub gifts: Vec<GiftCatalogItem>,`
- `pub struct PremiumSubscriptionOptionDto {`
- `pub months: i32,`
- `pub currency: String,`
- `pub amount: i64,`
- `pub bot_url: String,`
- `pub current: bool,`
- `pub can_purchase_upgrade: bool,`
- `pub struct PremiumPromoResponse {`
- `pub status_text: String,`
- `pub period_options: Vec<PremiumSubscriptionOptionDto>,`
- `pub struct OpenPremiumBotRequest {`
- `pub bot_url: Option<String>,`
- `pub struct OpenPremiumBotResponse {`
- `pub chat_id: i64,`
- `pub username: String,`
- `pub struct ToggleStarGiftVisibilityRequest {`
- `pub msg_id: Option<i32>,`
- `pub saved_id: Option<i64>,`
- `pub slug: Option<String>,`
- `pub peer_id: Option<i64>,`
- `pub unsave: bool,`
- `pub struct ToggleStarGiftVisibilityResponse {`
- `pub saved_to_profile: bool,`
- `pub struct BackgroundEmojiPack {`
- `pub id: String,`
- `pub title: String,`
- `pub short_name: Option<String>,`
- `pub icon_doc_id_str: Option<String>,`
- `pub emojis: Vec<StickerItem>,`
- `pub struct BackgroundEmojisResponse {`
- `pub default_emojis: Vec<StickerItem>,`
- `pub adaptive_packs: Vec<BackgroundEmojiPack>,`
- `pub struct CheckUsernameResponse {`
- `pub available: bool,`
- `pub error: Option<String>,`
- `pub struct UpdateUsernameRequest {`
- `pub username: String,`
- `pub struct UpdateUsernameResponse {`
- `pub username: Option<String>,`
- `pub struct StoriesListResponse {`
- `pub count: i32,`
- `pub stories: Vec<crate::models::StoryItemRecord>,`
- `pub struct ToggleStoryPinnedRequest {`
- `pub story_id: i32,`
- `pub pinned: bool,`
- `pub struct SharedTabResponse {`
- `pub items: Vec<MessageRecord>,`
- `pub total_count: Option<i32>,`
- `pub has_more: bool,`
- `pub next_offset_id: Option<i64>,`
- `pub struct LogoutRequest {`
- `pub clear_cache: bool,`
- `pub archive_vault: bool,`
- `pub struct LogoutResponse {`
- `pub ok: bool,`
- `pub freed_bytes: u64,`
- `pub archive_path: Option<String>,`
- `pub struct StorageCategoryStat {`
- `pub id: String,`
- `pub label: String,`
- `pub bytes: u64,`
- `pub files_count: u64,`
- `pub clearable: bool,`
- `pub struct StorageStatsResponse {`
- `pub total_bytes: u64,`
- `pub clearable_bytes: u64,`
- `pub vault_protected_bytes: u64,`
- `pub categories: Vec<StorageCategoryStat>,`
- `pub struct StorageClearRequest {`
- `pub categories: Vec<String>,`
- `pub struct StorageClearResponse {`
- `pub ok: bool,`
- `pub freed_bytes: u64,`
- `pub cleared_categories: Vec<String>,`

### `crates/tg-core/src/lib.rs`
- `pub mod ipc;`
- `pub mod metadata;`
- `pub mod models;`
- `pub mod premium;`
- `pub mod settings;`
- `pub const APP_NAME: &str = "Mirage";`
- `pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");`
- `pub fn health_check() -> &'static str {`
- `pub fn cache_avatar_prefix(peer_id: i64) -> String {`
- `pub fn normalize_avatar_size(size: &str) -> &'static str {`
- `pub fn cache_avatar_filename(peer_id: i64, photo_id: i64, size: &str) -> String {`
- `pub fn cache_avatar_rel_path(peer_id: i64, photo_id: i64, size: &str) -> String {`
- `pub fn stripped_thumb_to_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {`
- `pub fn stripped_thumb_to_data_uri(bytes: &[u8]) -> Option<String> {`
- `pub fn decode_waveform_5bit(bytes: &[u8]) -> Vec<u8> {`
- `pub fn resample_waveform(values: &[u8], target_bars: usize) -> Vec<u8> {`
- `pub fn encode_waveform_5bit(values: &[u8]) -> Vec<u8> {`
- `pub fn compute_waveform_from_pcm16(samples: &[i16], target_bars: usize) -> Vec<u8> {`
- `pub fn gunzip_tgs_to_json(bytes: &[u8]) -> Result<Vec<u8>, std::io::Error> {`
- `pub fn gzip_tgs_bytes(json_bytes: &[u8]) -> Result<Vec<u8>, std::io::Error> {`

### `crates/tg-core/src/metadata.rs`
- `pub struct AccountMetadata {`
- `pub chat_id: i64,`
- `pub estimated_created: String,`
- `pub is_exact: bool,`
- `pub fn estimate_account_creation(user_id: i64) -> AccountMetadata {`
- `pub fn strip_zalgo(input: &str) -> String {`
- `pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {`
- `pub fn hash_passcode(passcode: &str, salt: &str) -> String {`
- `pub fn needs_passcode_rehash(expected_hash: &str) -> bool {`
- `pub fn verify_passcode(passcode: &str, salt: &str, expected_hash: &str) -> bool {`

### `crates/tg-core/src/models.rs`
- `pub fn deserialize_i64_or_string<'de, D>(deserializer: D) -> Result<i64, D::Error>`
- `pub fn deserialize_opt_i64_or_string<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>`
- `pub struct ChatScrollState {`
- `pub chat_id: i64,`
- `pub anchor_message_id: Option<i64>,`
- `pub anchor_offset_px: f64,`
- `pub at_bottom: bool,`
- `pub updated_at: i64,`
- `pub enum ChatType {`
- `pub fn as_str(&self) -> &'static str {`
- `pub fn from_str_lossy(s: &str) -> Self {`
- `pub struct ChatRecord {`
- `pub chat_id: i64,`
- `pub chat_type: ChatType,`
- `pub title: String,`
- `pub username: Option<String>,`
- `pub unread_count: i32,`
- `pub last_message_id: Option<i64>,`
- `pub updated_at: i64,`
- `pub last_message_preview: Option<String>,`
- `pub last_message_date: Option<i64>,`
- `pub last_message_outgoing: bool,`
- `pub is_pinned: bool,`
- `pub is_archived: bool,`
- `pub is_muted: bool,`
- `pub last_message_sender: Option<String>,`
- `pub folder_tags: Vec<String>,`
- `pub is_bot: bool,`
- `pub is_contact: bool,`
- `pub participants_count: Option<i32>,`
- `pub can_send_messages: bool,`
- `pub scroll_anchor_id: Option<i64>,`
- `pub scroll_offset_px: i32,`
- `pub scroll_at_bottom: Option<bool>,`
- `pub photo_id: Option<i64>,`
- `pub photo_id_str: Option<String>,`
- `pub avatar_stripped_thumb: Option<String>,`
- `pub is_online: bool,`
- `pub last_seen_text: Option<String>,`
- `pub is_verified: bool,`
- `pub is_premium: bool,`
- `pub emoji_status_doc_id_str: Option<String>,`
- `pub profile_backdrop: Option<ProfileBackdropInfo>,`
- `pub read_outbox_max_id: Option<i64>,`
- `pub read_inbox_max_id: Option<i64>,`
- `pub is_member: Option<bool>,`
- `pub status_was_online_at: Option<i64>,`
- `pub status_online_expires_at: Option<i64>,`
- `pub type ChatSummary = ChatRecord;`
- `pub struct UnreadChatsSummary {`
- `pub total_unread_chats: usize,`
- `pub unmuted_unread_chats: usize,`
- `pub struct MessageEntityRecord {`
- `pub kind: String,`
- `pub offset: i32,`
- `pub length: i32,`
- `pub url: Option<String>,`
- `pub custom_emoji_id_str: Option<String>,`
- `pub struct MessageReactionRecord {`
- `pub emoji: String,`
- `pub custom_emoji_id: Option<i64>,`
- `pub custom_emoji_id_str: Option<String>,`
- `pub custom_emoji_url: Option<String>,`
- `pub count: i32,`
- `pub chosen: bool,`
- `pub struct MessageRecord {`
- `pub chat_id: i64,`
- `pub message_id: i64,`
- `pub sender_id: Option<i64>,`
- `pub sender_name: Option<String>,`
- `pub text: String,`
- `pub reply_to_msg_id: Option<i64>,`
- `pub sent_at: i64,`
- `pub edited_at: Option<i64>,`
- `pub is_outgoing: bool,`
- `pub is_deleted: bool,`
- `pub deleted_at: Option<i64>,`
- `pub has_media: bool,`
- `pub media_kind: Option<MediaKind>,`
- `pub media_file_name: Option<String>,`
- `pub media_duration_secs: Option<i32>,`
- `pub media_size_bytes: Option<i64>,`
- `pub reactions: Vec<MessageReactionRecord>,`
- `pub fwd_from_name: Option<String>,`
- `pub fwd_from_chat_id: Option<i64>,`
- `pub fwd_from_msg_id: Option<i64>,`
- `pub grouped_id: Option<i64>,`
- `pub grouped_id_str: Option<String>,`
- `pub views: Option<i32>,`
- `pub forwards: Option<i32>,`
- `pub post_author: Option<String>,`
- `pub media_width: Option<i32>,`
- `pub media_height: Option<i32>,`
- `pub entities: Vec<MessageEntityRecord>,`
- `pub has_media_spoiler: bool,`
- `pub voice_waveform: Option<Vec<u8>>,`
- `pub web_page: Option<WebPagePreviewRecord>,`
- `pub document_id_str: Option<String>,`
- `pub service_action: Option<ServiceActionRecord>,`
- `pub media_unread: bool,`
- `pub struct ServiceActionRecord {`
- `pub kind: String,`
- `pub call_id: Option<i64>,`
- `pub call_id_str: Option<String>,`
- `pub is_video: bool,`
- `pub is_missed: bool,`
- `pub is_busy: bool,`
- `pub duration_secs: Option<i32>,`
- `pub gift: Option<StarGiftRecord>,`
- `pub months_or_days: Option<i32>,`
- `pub stars: Option<i64>,`
- `pub struct WebPagePreviewRecord {`
- `pub url: String,`
- `pub site_name: Option<String>,`
- `pub title: Option<String>,`
- `pub description: Option<String>,`
- `pub page_type: Option<String>,`
- `pub is_small_media: bool,`
- `pub has_photo: bool,`
- `pub has_document: bool,`
- `pub photo_width: Option<i32>,`
- `pub photo_height: Option<i32>,`
- `pub media_url: Option<String>,`
- `pub stripped_thumb: Option<String>,`
- `pub struct AvailableReactionRecord {`
- `pub emoji: String,`
- `pub title: String,`
- `pub inactive: bool,`
- `pub premium: bool,`
- `pub static_icon_doc_id: Option<i64>,`
- `pub static_icon_doc_id_str: Option<String>,`
- `pub appear_doc_id: Option<i64>,`
- `pub appear_doc_id_str: Option<String>,`
- `pub select_doc_id: Option<i64>,`
- `pub select_doc_id_str: Option<String>,`
- `pub activate_doc_id: Option<i64>,`
- `pub activate_doc_id_str: Option<String>,`
- `pub effect_doc_id: Option<i64>,`
- `pub effect_doc_id_str: Option<String>,`
- `pub center_icon_doc_id: Option<i64>,`
- `pub center_icon_doc_id_str: Option<String>,`
- `pub around_doc_id: Option<i64>,`
- `pub around_doc_id_str: Option<String>,`
- `pub static_icon_url: Option<String>,`
- `pub appear_url: Option<String>,`
- `pub select_url: Option<String>,`
- `pub activate_url: Option<String>,`
- `pub effect_url: Option<String>,`
- `pub center_icon_url: Option<String>,`
- `pub around_url: Option<String>,`
- `pub struct PinnedMessageSummary {`
- `pub message_id: i64,`
- `pub sender_name: Option<String>,`
- `pub preview: String,`
- `pub has_media: bool,`
- `pub media_kind: Option<MediaKind>,`
- `pub sent_at: i64,`
- `pub struct MessageEditRecord {`
- `pub id: i64,`
- `pub chat_id: i64,`
- `pub message_id: i64,`
- `pub old_text: String,`
- `pub edited_at: i64,`
- `pub enum MediaKind {`
- `pub fn as_str(&self) -> &'static str {`
- `pub fn from_str_lossy(s: &str) -> Self {`
- `pub struct MediaRecord {`
- `pub id: i64,`
- `pub chat_id: i64,`
- `pub message_id: i64,`
- `pub kind: MediaKind,`
- `pub local_path: String,`
- `pub original_name: Option<String>,`
- `pub mime_type: Option<String>,`
- `pub size_bytes: i64,`
- `pub is_ttl: bool,`
- `pub saved_at: i64,`
- `pub duration_secs: Option<i32>,`
- `pub date: Option<i64>,`
- `pub stream_url: Option<String>,`
- `pub struct SearchHit {`
- `pub chat_id: i64,`
- `pub message_id: i64,`
- `pub snippet: String,`
- `pub is_deleted: bool,`
- `pub is_from_edit_history: bool,`
- `pub timestamp: i64,`
- `pub chat_id_str: String,`
- `pub message_id_str: String,`
- `pub chat_title: Option<String>,`
- `pub chat_username: Option<String>,`
- `pub chat_type: Option<ChatType>,`
- `pub sender_name: Option<String>,`
- `pub is_global: bool,`
- `pub struct GlobalSearchResponse {`
- `pub query: String,`
- `pub local_chats: Vec<ChatRecord>,`
- `pub my_results: Vec<ChatRecord>,`
- `pub global_results: Vec<ChatRecord>,`
- `pub local_messages: Vec<SearchHit>,`
- `pub global_messages: Vec<SearchHit>,`
- `pub from_cache: bool,`
- `pub flood_wait_secs: Option<u64>,`
- `pub remote_skipped: bool,`
- `pub struct AccountSlot {`
- `pub id: String,`
- `pub display_name: String,`
- `pub username: Option<String>,`
- `pub phone_masked: Option<String>,`
- `pub user_id: Option<i64>,`
- `pub dc_id: Option<i32>,`
- `pub is_premium: bool,`
- `pub background_sync_24_7: bool,`
- `pub is_active: bool,`
- `pub created_at: i64,`
- `pub struct ProfileBackdropInfo {`
- `pub color_id: Option<i32>,`
- `pub bg_colors: Vec<String>,`
- `pub accent_color: Option<String>,`
- `pub background_emoji_id_str: Option<String>,`
- `pub gift_emoji_id_str: Option<String>,`
- `pub struct GroupMemberRecord {`
- `pub user_id: i64,`
- `pub full_name: String,`
- `pub username: Option<String>,`
- `pub photo_id_str: Option<String>,`
- `pub is_online: bool,`
- `pub status_text: String,`
- `pub role: Option<String>,`
- `pub is_bot: bool,`
- `pub is_premium: bool,`
- `pub struct AccountProfile {`
- `pub account_id: String,`
- `pub user_id: i64,`
- `pub full_name: String,`
- `pub username: Option<String>,`
- `pub phone_masked: Option<String>,`
- `pub bio: Option<String>,`
- `pub dc_id: i32,`
- `pub dc_label: Option<String>,`
- `pub is_premium: bool,`
- `pub local_premium_enabled: bool,`
- `pub estimated_created: String,`
- `pub saved_messages_chat_id: i64,`
- `pub photo_id_str: Option<String>,`
- `pub avatar_stripped_thumb: Option<String>,`
- `pub emoji_status_doc_id_str: Option<String>,`
- `pub profile_backdrop: Option<ProfileBackdropInfo>,`
- `pub struct ChatFolderRecord {`
- `pub id: i32,`
- `pub title: String,`
- `pub icon: String,`
- `pub include_private: bool,`
- `pub include_groups: bool,`
- `pub include_channels: bool,`
- `pub include_bots: bool,`
- `pub include_contacts: bool,`
- `pub include_non_contacts: bool,`
- `pub exclude_muted: bool,`
- `pub exclude_read: bool,`
- `pub exclude_archived: bool,`
- `pub included_chat_ids: Vec<i64>,`
- `pub excluded_chat_ids: Vec<i64>,`
- `pub sort_order: i32,`
- `pub struct ActiveSessionRecord {`
- `pub hash: i64,`
- `pub hash_str: String,`
- `pub device_model: String,`
- `pub platform: String,`
- `pub system_version: String,`
- `pub app_name: String,`
- `pub ip: String,`
- `pub country: String,`
- `pub current: bool,`
- `pub date_active: i64,`
- `pub struct StickerItem {`
- `pub document_id: i64,`
- `pub document_id_str: String,`
- `pub emoji: String,`
- `pub pack_title: String,`
- `pub pack_short_name: Option<String>,`
- `pub format: String,`
- `pub is_premium: bool,`
- `pub preview_url: Option<String>,`
- `pub full_url: Option<String>,`
- `pub text_color: bool,`
- `pub struct GifItem {`
- `pub document_id: i64,`
- `pub document_id_str: String,`
- `pub title: String,`
- `pub mime_type: String,`
- `pub preview_url: Option<String>,`
- `pub struct MusicTrack {`
- `pub id: String,`
- `pub title: String,`
- `pub artist: String,`
- `pub duration_secs: u32,`
- `pub url: String,`
- `pub cover_url: Option<String>,`
- `pub chat_id: Option<i64>,`
- `pub message_id: Option<i64>,`
- `pub is_profile_track: bool,`
- `pub size_bytes: Option<u64>,`
- `pub struct WallpaperItem {`
- `pub id: String,`
- `pub name: String,`
- `pub url: String,`
- `pub size_bytes: u64,`
- `pub created_at: i64,`
- `pub struct StarGiftRecord {`
- `pub id: i64,`
- `pub id_str: Option<String>,`
- `pub title: String,`
- `pub emoji: String,`
- `pub stars_cost: i64,`
- `pub is_unique: bool,`
- `pub unique_number: Option<i32>,`
- `pub backdrop_color: String,`
- `pub from_name: Option<String>,`
- `pub received_at: i64,`
- `pub saved_to_profile: bool,`
- `pub slug: Option<String>,`
- `pub sticker_doc_id: Option<i64>,`
- `pub sticker_doc_id_str: Option<String>,`
- `pub sticker_url: Option<String>,`
- `pub sticker_mime: Option<String>,`
- `pub pattern_doc_id: Option<i64>,`
- `pub pattern_doc_id_str: Option<String>,`
- `pub pattern_url: Option<String>,`
- `pub model_name: Option<String>,`
- `pub model_rarity_permille: Option<i32>,`
- `pub pattern_name: Option<String>,`
- `pub pattern_rarity_permille: Option<i32>,`
- `pub backdrop_name: Option<String>,`
- `pub backdrop_rarity_permille: Option<i32>,`
- `pub backdrop_center_color: Option<String>,`
- `pub backdrop_edge_color: Option<String>,`
- `pub backdrop_pattern_color: Option<String>,`
- `pub backdrop_text_color: Option<String>,`
- `pub availability_issued: Option<i32>,`
- `pub availability_total: Option<i32>,`
- `pub owner_name: Option<String>,`
- `pub from_peer_id: Option<i64>,`
- `pub from_avatar_url: Option<String>,`
- `pub resell_stars: Option<i64>,`
- `pub message: Option<String>,`
- `pub pinned_to_top: bool,`
- `pub msg_id: Option<i32>,`
- `pub saved_id: Option<i64>,`
- `pub saved_id_str: Option<String>,`
- `pub struct VaultItemRecord {`
- `pub message: MessageRecord,`
- `pub chat_title: String,`
- `pub chat_username: Option<String>,`
- `pub chat_type: ChatType,`
- `pub struct ContactRecord {`
- `pub user_id: i64,`
- `pub full_name: String,`
- `pub username: Option<String>,`
- `pub phone: Option<String>,`
- `pub is_mutual: bool,`
- `pub is_bot: bool,`
- `pub is_premium: bool,`
- `pub status_text: String,`
- `pub is_online: bool,`
- `pub struct CallLogRecord {`
- `pub call_id: i64,`
- `pub call_id_str: String,`
- `pub chat_id: i64,`
- `pub message_id: i64,`
- `pub peer_title: String,`
- `pub peer_username: Option<String>,`
- `pub is_outgoing: bool,`
- `pub is_video: bool,`
- `pub missed: bool,`
- `pub duration_secs: Option<i32>,`
- `pub timestamp: i64,`
- `pub struct PeerInfoDetails {`
- `pub chat_id: i64,`
- `pub title: String,`
- `pub username: Option<String>,`
- `pub bio: Option<String>,`
- `pub phone: Option<String>,`
- `pub participants_count: Option<i32>,`
- `pub online_count: Option<i32>,`
- `pub verified: bool,`
- `pub is_bot: bool,`
- `pub common_chats_count: Option<i32>,`
- `pub last_seen_text: Option<String>,`
- `pub birthday: Option<String>,`
- `pub dc_id: Option<i32>,`
- `pub dc_label: Option<String>,`
- `pub personal_channel_id: Option<i64>,`
- `pub personal_channel_title: Option<String>,`
- `pub personal_channel_username: Option<String>,`
- `pub personal_channel_photo_id_str: Option<String>,`
- `pub personal_channel_subscribers: Option<i32>,`
- `pub personal_channel_last_post: Option<String>,`
- `pub profile_backdrop: Option<ProfileBackdropInfo>,`
- `pub profile_music: Option<MusicTrack>,`
- `pub pinned_message_id: Option<i64>,`
- `pub pinned_message_preview: Option<String>,`
- `pub pinned_messages: Vec<PinnedMessageSummary>,`
- `pub gifts_count: i32,`
- `pub is_online: bool,`
- `pub is_premium: bool,`
- `pub emoji_status_doc_id_str: Option<String>,`
- `pub status_was_online_at: Option<i64>,`
- `pub status_online_expires_at: Option<i64>,`
- `pub is_member: Option<bool>,`
- `pub struct PeerPhotoRecord {`
- `pub photo_id_str: String,`
- `pub date: i64,`
- `pub url: String,`
- `pub thumb_url: String,`
- `pub struct StoryItemRecord {`
- `pub id: i32,`
- `pub date: i64,`
- `pub expire_date: i64,`
- `pub pinned: bool,`
- `pub public: bool,`
- `pub close_friends: bool,`
- `pub contacts: bool,`
- `pub caption: Option<String>,`
- `pub media_kind: String,`
- `pub duration_secs: Option<i32>,`
- `pub views_count: Option<i32>,`
- `pub width: Option<i32>,`
- `pub height: Option<i32>,`
- `pub thumb_url: Option<String>,`
- `pub media_url: Option<String>,`

### `crates/tg-core/src/premium.rs`
- `pub struct LocalCustomEmojiSpan {`
- `pub document_id: i64,`
- `pub fallback_emoji: String,`
- `pub start: usize,`
- `pub end: usize,`
- `pub fn encode_local_premium_emoji(fallback_emoji: &str, document_id: i64) -> String {`
- `pub fn extract_local_premium_emojis(text: &str) -> Vec<LocalCustomEmojiSpan> {`

### `crates/tg-core/src/settings.rs`
- `pub enum NoiseSuppressionLevel {`
- `pub struct GhostModeConfig {`
- `pub ghost_mode_enabled: bool,`
- `pub hide_read_receipts: bool,`
- `pub hide_online_status: bool,`
- `pub hide_typing: bool,`
- `pub hide_story_views: bool,`
- `pub dont_listen_voice: bool,`
- `pub send_read_after_reply: bool,`
- `pub save_deleted_messages: bool,`
- `pub save_edit_history: bool,`
- `pub auto_save_ttl_media: bool,`
- `pub save_bot_chats: bool,`
- `pub fn is_ghost_active(&self) -> bool {`
- `pub struct AudioConfig {`
- `pub rnnoise_level: NoiseSuppressionLevel,`
- `pub high_bitrate_voice: bool,`
- `pub struct NetworkConfig {`
- `pub proxy_url: Option<String>,`
- `pub preload_media_on_scroll: bool,`
- `pub send_photos_uncompressed: bool,`
- `pub struct LiquidGlassConfig {`
- `pub opacity: f32,`
- `pub blur_radius: f32,`
- `pub refraction_strength: f32,`
- `pub water_ripple_enabled: bool,`
- `pub accent_color: String,`
- `pub font_family: String,`
- `pub custom_icons_dir: Option<String>,`
- `pub ui_scale_percent: u16,`
- `pub bubble_radius: u16,`
- `pub avatar_radius: u16,`
- `pub hide_bubble_tails: bool,`
- `pub translucent_deleted_messages: bool,`
- `pub deleted_label: String,`
- `pub edited_label: String,`
- `pub show_seconds_in_time: bool,`
- `pub show_chat_id: bool,`
- `pub hide_folder_badges: bool,`
- `pub hide_all_chats_folder: bool,`
- `pub local_telegram_premium: bool,`
- `pub theme_mode: String,`
- `pub show_folder_tags: bool,`
- `pub wallpaper_blur: f32,`
- `pub wallpaper_dim: f32,`
- `pub struct PrivacySecurityConfig {`
- `pub passcode_enabled: bool,`
- `pub passcode_salt: Option<String>,`
- `pub passcode_hash: Option<String>,`
- `pub auto_lock_minutes: u32,`
- `pub hide_sponsored_ads: bool,`
- `pub hide_similar_channels: bool,`
- `pub shadow_ban_blocked_users: bool,`
- `pub filter_zalgo_text: bool,`
- `pub struct AdvancedConfig {`
- `pub auto_download_private: bool,`
- `pub auto_download_groups: bool,`
- `pub auto_download_channels: bool,`
- `pub download_dir: Option<String>,`
- `pub power_saving_disable_animations: bool,`
- `pub show_tray_icon: bool,`
- `pub show_unread_in_title: bool,`
- `pub notification_corner: String,`
- `pub notify_all_accounts: bool,`
- `pub notifications_enabled: bool,`
- `pub notification_sound_enabled: bool,`
- `pub notification_sound_volume: u8,`
- `pub custom_notification_sound: Option<String>,`
- `pub custom_notification_sound_name: Option<String>,`
- `pub call_ringtone_enabled: bool,`
- `pub call_ringtone_volume: u8,`
- `pub custom_call_ringtone: Option<String>,`
- `pub custom_call_ringtone_name: Option<String>,`
- `pub preferred_mic_id: Option<String>,`
- `pub preferred_speaker_id: Option<String>,`
- `pub notification_mode: String,`
- `pub notification_whitelist_ids: Vec<i64>,`
- `pub notification_muted_ids: Vec<i64>,`
- `pub mute_new_private_chats: bool,`
- `pub mute_new_groups: bool,`
- `pub mute_new_channels: bool,`
- `pub ui_language: String,`
- `pub show_translate_button: bool,`
- `pub translate_entire_chats: bool,`
- `pub do_not_translate_langs: Vec<String>,`
- `pub fn normalized_notification_mode(&self) -> &str {`
- `pub fn should_mute_new_chat(&self, chat_type: crate::models::ChatType) -> bool {`
- `pub fn should_notify_message(`
- `pub fn should_notify_message_for_type(`
- `pub struct MirageSettings {`
- `pub ghost: GhostModeConfig,`
- `pub audio: AudioConfig,`
- `pub network: NetworkConfig,`
- `pub theme: LiquidGlassConfig,`
- `pub privacy: PrivacySecurityConfig,`
- `pub advanced: AdvancedConfig,`

### `crates/tg-daemon/src/accounts.rs`
- `pub struct AccountManager {`
- `pub data_dir: PathBuf,`
- `pub accounts: Vec<AccountSlot>,`
- `pub fn is_valid_account_id(id: &str) -> bool {`
- `pub fn load_or_init(data_dir: impl AsRef<Path>) -> anyhow::Result<Self> {`
- `pub fn save(&self) -> anyhow::Result<()> {`
- `pub fn list_accounts(&self) -> Vec<AccountSlot> {`
- `pub fn active_account(&self) -> AccountSlot {`
- `pub fn paths_for(&self, account_id: &str) -> (PathBuf, PathBuf, PathBuf) {`
- `pub fn add_account(&mut self, req: AddAccountRequest) -> anyhow::Result<AccountSlot> {`
- `pub fn activate_account(&mut self, account_id: &str) -> anyhow::Result<AccountSlot> {`
- `pub fn update_account(`
- `pub fn update_active_profile(`
- `pub fn update_account_profile_by_id(`
- `pub fn remove_account_entry(&mut self, account_id: &str) -> anyhow::Result<bool> {`
- `pub fn cleanup_removed_account_dir(&self, account_id: &str) {`
- `pub fn remove_account(&mut self, account_id: &str) -> anyhow::Result<bool> {`

### `crates/tg-daemon/src/calls.rs`
- `pub fn append_call_diag(msg: &str) {`
- `pub const SEQ_SINGLE_MESSAGE_BIT: u32 = 1 << 31; // 0x8000_0000`
- `pub const SEQ_REQUIRES_ACK_BIT: u32 = 1 << 30; // 0x4000_0000`
- `pub const SEQ_COUNTER_MASK: u32 = !(SEQ_SINGLE_MESSAGE_BIT | SEQ_REQUIRES_ACK_BIT);`
- `pub struct ActiveCallCryptoState {`
- `pub call_id: i64,`
- `pub access_hash: i64,`
- `pub peer_id: i64,`
- `pub peer_title: String,`
- `pub is_outgoing: bool,`
- `pub is_video: bool,`
- `pub dh_g: u32,`
- `pub dh_p: Vec<u8>,`
- `pub private_exp: Vec<u8>,`
- `pub g_a: Vec<u8>,`
- `pub g_a_hash: Vec<u8>,`
- `pub shared_key: Option<[u8; 256]>,`
- `pub key_fingerprint: Option<i64>,`
- `pub key_emojis: Option<[String; 4]>,`
- `pub seq_out: u32,`
- `pub pending_rx_signaling: Vec<Vec<u8>>,`
- `pub rx_seen_seqs: VecDeque<u32>,`
- `pub rx_max_seq: u32,`
- `pub rx_window_mask: u64,`
- `pub created_at_unix: i64,`
- `pub fn register_rx_seq(&mut self, seq: u32) -> bool {`
- `pub struct ActiveCallRegistry {`
- `pub fn insert(&mut self, state: ActiveCallCryptoState) {`
- `pub fn get(&self, call_id: i64) -> Option<&ActiveCallCryptoState> {`
- `pub fn get_mut(&mut self, call_id: i64) -> Option<&mut ActiveCallCryptoState> {`
- `pub fn remove(&mut self, call_id: i64) -> Option<ActiveCallCryptoState> {`
- `pub fn is_empty(&self) -> bool {`
- `pub fn snapshot_all(&self) -> Vec<ActiveCallCryptoState> {`
- `pub fn drain_all(&mut self) -> Vec<ActiveCallCryptoState> {`
- `pub fn prune_stale(&mut self, now_unix: i64, max_age_secs: i64) -> usize {`
- `pub fn random_bytes_256(server_random: &[u8]) -> Result<Vec<u8>> {`
- `pub fn random_call_id_i32() -> i32 {`
- `pub fn validate_dh_config(dh_g: i32, prime: &[u8]) -> Result<()> {`
- `pub fn dh_pow_mod(base: &[u8], exp: &[u8], prime: &[u8]) -> Result<Vec<u8>> {`
- `pub fn validate_dh_value(g_val: &[u8], prime: &[u8]) -> Result<()> {`
- `pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {`
- `pub fn compute_key_fingerprint(shared_key: &[u8; 256]) -> i64 {`
- `pub fn compute_call_emojis(shared_key: &[u8; 256], g_a: &[u8]) -> [String; 4] {`
- `pub fn is_gzip(data: &[u8]) -> bool {`
- `pub fn gzip_signaling_payload(plaintext: &[u8]) -> Result<Vec<u8>> {`
- `pub fn gunzip_signaling_payload(data: &[u8]) -> Result<Vec<u8>> {`
- `pub fn encrypt_signaling_data(`
- `pub fn encrypt_signaling_ack(`
- `pub struct DecryptedSignalingBatch {`
- `pub messages: Vec<(u32, Vec<u8>)>,`
- `pub acks_needed: Vec<u32>,`
- `pub fn decrypt_signaling_messages(`

### `crates/tg-daemon/src/config.rs`
- `pub fn read_env_or_override(key: &str) -> Option<String> {`
- `pub fn validate_api_id(api_id: i32) -> Result<i32> {`
- `pub fn validate_api_hash(raw: &str) -> Result<String> {`
- `pub fn validate_api_credentials(api_id: i32, api_hash: &str) -> Result<(i32, String)> {`
- `pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>> {`
- `pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>> {`
- `pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>> {`
- `pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>> {`
- `pub fn apply_dpapi_credentials_from_dir(data_dir: &Path) -> bool {`
- `pub struct DaemonConfig {`
- `pub api_id: i32,`
- `pub api_hash: String,`
- `pub proxy_url: Option<String>,`
- `pub data_dir: PathBuf,`
- `pub db_path: PathBuf,`
- `pub session_path: PathBuf,`
- `pub media_root: PathBuf,`
- `pub max_auto_media_bytes: u64,`
- `pub fn resolve_data_dir() -> PathBuf {`
- `pub fn from_pairs(`
- `pub fn load_env_if_needed() {`
- `pub fn from_env() -> Result<Self> {`
- `pub fn save_env_credentials(`
- `pub fn validate_proxy_url(raw: &str) -> Result<()> {`

### `crates/tg-daemon/src/export.rs`
- `pub fn sanitize_export_folder_name(title: &str, chat_id: i64) -> String {`
- `pub fn resolve_base_exports_dir(fallback_data_dir: &Path) -> PathBuf {`
- `pub fn should_include_media_kind(req: &ChatExportRequest, kind: Option<MediaKind>) -> bool {`
- `pub fn escape_html(raw: &str) -> String {`
- `pub fn render_standalone_export_html(`
- `pub fn write_export_bundle(`

### `crates/tg-daemon/src/interceptor.rs`
- `pub enum IncomingEvent {`
- `pub enum ProcessOutcome {`
- `pub struct GhostPolicy;`
- `pub fn should_send_read_receipt(settings: &MirageSettings) -> bool {`
- `pub fn should_send_read_contents(settings: &MirageSettings) -> bool {`
- `pub fn should_send_online(settings: &MirageSettings) -> bool {`
- `pub fn should_send_typing(settings: &MirageSettings) -> bool {`
- `pub fn should_send_story_views(settings: &MirageSettings) -> bool {`
- `pub fn should_send_read_after_reply(settings: &MirageSettings) -> bool {`
- `pub fn should_auto_save_media(`
- `pub fn is_bot_chat(vault: &Vault, chat_id: i64) -> bool {`
- `pub struct EventProcessor {`
- `pub fn new(vault: Vault, max_auto_media_bytes: u64) -> StorageResult<Self> {`
- `pub fn settings(&self) -> &MirageSettings {`
- `pub fn max_auto_media_bytes(&self) -> u64 {`
- `pub fn reload_settings(&mut self) -> StorageResult<()> {`
- `pub fn vault(&self) -> &Vault {`
- `pub fn vault_mut(&mut self) -> &mut Vault {`
- `pub fn handle_event(&mut self, event: IncomingEvent) -> StorageResult<ProcessOutcome> {`

### `crates/tg-daemon/src/ipc.rs`
- `pub struct PasscodeRateLimit {`
- `pub failures: u32,`
- `pub locked_until: Option<std::time::Instant>,`
- `pub fn check_locked(&self, now: std::time::Instant) -> Option<std::time::Duration> {`
- `pub fn record_failure(&mut self, now: std::time::Instant) -> std::time::Duration {`
- `pub fn reset(&mut self) {`
- `pub struct GlobalSearchCache {`
- `pub entries: HashMap<String, (std::time::Instant, GlobalSearchResponse)>,`
- `pub flood_wait_until: Option<std::time::Instant>,`
- `pub fn get_fresh(&mut self, key: &str, now: std::time::Instant) -> Option<GlobalSearchResponse> {`
- `pub fn insert(&mut self, key: String, resp: GlobalSearchResponse, now: std::time::Instant) {`
- `pub fn remaining_flood_wait(&mut self, now: std::time::Instant) -> Option<u64> {`
- `pub struct SharedDaemonState {`
- `pub processor: Mutex<EventProcessor>,`
- `pub events_tx: tokio::sync::broadcast::Sender<DaemonPushEvent>,`
- `pub token: String,`
- `pub telegram_connected: AtomicBool,`
- `pub accounts: Mutex<AccountManager>,`
- `pub is_locked: AtomicBool,`
- `pub outbound_tx: Mutex<Option<tokio::sync::mpsc::Sender<OutboundCommand>>>,`
- `pub tray_watch_tx: tokio::sync::watch::Sender<(bool, bool)>,`
- `pub tray_thread_id: AtomicU32,`
- `pub has_active_calls: AtomicBool,`
- `pub active_sse_clients: AtomicUsize,`
- `pub transcription_map: Mutex<HashMap<i64, (i64, i64)>>,`
- `pub transcription_cache: Mutex<HashMap<(i64, i64), TranscribeAudioResponse>>,`
- `pub transcription_pollers: Mutex<HashSet<(i64, i64)>>,`
- `pub auth_notify: Arc<tokio::sync::Notify>,`
- `pub auth_flow: tokio::sync::Mutex<Option<crate::mtproto::InteractiveAuthSession>>,`
- `pub session_unauthorized: AtomicBool,`
- `pub auth_flow_active: AtomicBool,`
- `pub media_roots_cache: Mutex<(PathBuf, PathBuf, Vec<PathBuf>)>,`
- `pub passcode_rate_limit: Mutex<PasscodeRateLimit>,`
- `pub has_authorized_session_cached: AtomicBool,`
- `pub has_api_credentials_cached: AtomicBool,`
- `pub global_search_cache: Mutex<GlobalSearchCache>,`
- `pub active_search_abort: Mutex<Option<tokio::task::AbortHandle>>,`
- `pub account_switch_lock: tokio::sync::Mutex<()>,`
- `pub account_generation: std::sync::atomic::AtomicU64,`
- `pub collector_cancel: Mutex<Option<tokio::sync::watch::Sender<bool>>>,`
- `pub connected_accounts: Mutex<HashSet<String>>,`
- `pub active_calls: Arc<Mutex<crate::calls::ActiveCallRegistry>>,`
- `pub reconnect_notify: Arc<tokio::sync::Notify>,`
- `pub outbound_ready_notify: Arc<tokio::sync::Notify>,`
- `pub allow_offline_mock_delivery: AtomicBool,`
- `pub passcode_verify_lock: tokio::sync::Mutex<()>,`
- `pub fn new(`
- `pub fn current_account_generation(&self) -> u64 {`
- `pub fn bump_account_generation(&self) -> u64 {`
- `pub fn cancel_active_collector(&self) {`
- `pub async fn reset_account_scoped_state(&self) {`
- `pub async fn discard_active_calls_before_switch(&self) {`
- `pub async fn wait_for_outbound(`
- `pub fn refresh_auth_flags(&self) {`
- `pub fn media_roots_snapshot(&self) -> (PathBuf, PathBuf, Vec<PathBuf>) {`
- `pub fn refresh_media_roots_from_vault(&self, vault: &tg_storage::Vault) {`
- `pub fn has_authorized_session(&self) -> bool {`
- `pub fn wake_tray_thread(&self) {`
- `pub fn notify_tray_settings(&self, settings: &MirageSettings) {`
- `pub fn lock_processor(&self) -> std::sync::MutexGuard<'_, EventProcessor> {`
- `pub fn lock_accounts(&self) -> std::sync::MutexGuard<'_, AccountManager> {`
- `pub fn lock_outbound(&self) -> std::sync::MutexGuard<'_, Option<tokio::sync::mpsc::Sender<OutboundCommand>>> {`
- `pub fn clone_outbound(&self) -> Option<tokio::sync::mpsc::Sender<OutboundCommand>> {`
- `pub fn set_has_active_calls(&self, active: bool) {`
- `pub fn generate_ipc_token() -> String {`
- `pub fn write_connection_info(data_dir: &Path, info: &IpcConnectionInfo) -> anyhow::Result<PathBuf> {`
- `pub struct ChatsQuery {`
- `pub limit: Option<usize>,`
- `pub struct MessagesQuery {`
- `pub limit: Option<usize>,`
- `pub offset: Option<usize>,`
- `pub offset_id: Option<i64>,`
- `pub before_id: Option<i64>,`
- `pub after_id: Option<i64>,`
- `pub around_id: Option<i64>,`
- `pub refresh: Option<bool>,`
- `pub fn parse_byte_range(range_header: Option<&str>, total_len: u64) -> Result<Option<(u64, u64)>, StatusCode> {`
- `pub struct AvatarSizeQuery {`
- `pub size: Option<String>,`
- `pub struct SearchQuery {`
- `pub q: Option<String>,`
- `pub chat_id: Option<i64>,`
- `pub include_deleted: Option<bool>,`
- `pub limit: Option<usize>,`
- `pub fn generate_demo_wav(track_id: &str) -> Vec<u8> {`
- `pub fn build_demo_sticker_catalog(effective_premium: bool) -> StickerCatalogResponse {`
- `pub fn build_demo_profile_showcase() -> ProfileShowcaseResponse {`
- `pub struct VaultItemsQuery {`
- `pub filter: Option<String>,`
- `pub limit: Option<usize>,`
- `pub struct ChatMediaQuery {`
- `pub kinds: Option<String>,`
- `pub limit: Option<usize>,`
- `pub struct GlobalPeerSearchQuery {`
- `pub q: Option<String>,`
- `pub limit: Option<usize>,`
- `pub struct GlobalSearchQuery {`
- `pub q: Option<String>,`
- `pub limit: Option<usize>,`
- `pub local_only: Option<bool>,`
- `pub include_messages: Option<bool>,`
- `pub struct CallsQuery {`
- `pub missed_only: Option<bool>,`
- `pub limit: Option<usize>,`
- `pub struct UploadMediaQuery {`
- `pub filename: Option<String>,`
- `pub mime: Option<String>,`
- `pub caption: Option<String>,`
- `pub reply_to_msg_id: Option<i64>,`
- `pub reply_to_id: Option<i64>,`
- `pub as_photo: Option<bool>,`
- `pub compress: Option<bool>,`
- `pub upload_id: Option<String>,`
- `pub fn apply_reaction_toggle(`
- `pub fn sanitize_album_art_query(`
- `pub fn validate_mzstatic_art_url(raw: &str) -> Option<String> {`
- `pub fn sanitize_wallpaper_filename(raw: &str) -> Option<String> {`
- `pub fn build_router(state: Arc<SharedDaemonState>) -> axum::Router {`
- `pub async fn run_ipc_server(`

### `crates/tg-daemon/src/main.rs`
- `pub mod accounts;`
- `pub mod calls;`
- `pub mod config;`
- `pub mod export;`
- `pub mod interceptor;`
- `pub mod ipc;`
- `pub mod memory;`
- `pub mod mtproto;`
- `pub mod notifications;`
- `pub mod outbound;`
- `pub mod srp;`
- `pub mod tray;`
- `pub use config::DaemonConfig;`
- `pub use interceptor::{EventProcessor, GhostPolicy, IncomingEvent, ProcessOutcome};`
- `pub fn seed_demo_data(processor: &mut interceptor::EventProcessor) -> anyhow::Result<()> {`

### `crates/tg-daemon/src/memory.rs`
- `pub fn get_working_set_bytes() -> u64 {`
- `pub fn get_working_set_bytes() -> u64 {`
- `pub fn trim_working_set() -> TrimRamResponse {`
- `pub fn format_mb(bytes: u64) -> String {`
- `pub fn apply_daemon_qos(background: bool) {`
- `pub fn apply_daemon_qos(_background: bool) {}`
- `pub fn apply_daemon_background_qos() {`

### `crates/tg-daemon/src/mtproto.rs`
- `pub const MAX_PEERS_CACHE_ENTRIES: usize = 8192;`
- `pub fn dc_location_label(dc_id: i32) -> String {`
- `pub fn rgb_i32_to_hex(color: i32) -> String {`
- `pub fn format_phone_human(raw: &str) -> String {`
- `pub fn extract_name_color(`
- `pub fn extract_effective_profile_backdrop(`
- `pub fn extract_profile_backdrop(`
- `pub fn rarity_to_permille(rarity: &tl::enums::StarGiftAttributeRarity) -> Option<i32> {`
- `pub fn format_birthday(b: &tl::types::Birthday) -> String {`
- `pub fn parse_tl_saved_star_gift(`
- `pub fn describe_service_action(action: &tl::enums::MessageAction) -> String {`
- `pub fn ensure_non_empty_message_record(mut rec: MessageRecord, has_fwd: bool, has_reactions: bool) -> MessageRecord {`
- `pub fn parse_tl_reactions(`
- `pub fn parse_tl_entities(`
- `pub fn parse_service_action_record(`
- `pub fn grammers_message_to_record(message: &grammers_client::message::Message) -> MessageRecord {`
- `pub fn insert_peer_cache(`
- `pub enum CachedStoryMedia {`
- `pub async fn run_auth(config: &DaemonConfig) -> Result<()> {`
- `pub struct AuthFlowPollResult {`
- `pub state: String,`
- `pub qr_url: Option<String>,`
- `pub expires: Option<i32>,`
- `pub expires_in_sec: Option<u32>,`
- `pub hint: Option<String>,`
- `pub error: Option<String>,`
- `pub error_code: Option<String>,`
- `pub wait_seconds: Option<u32>,`
- `pub struct AuthRpcError {`
- `pub code: Option<String>,`
- `pub wait_seconds: Option<u32>,`
- `pub message: String,`
- `pub fn classify_auth_rpc_error(err_text: &str) -> (Option<&'static str>, Option<u32>, String) {`
- `pub struct InteractiveAuthSession {`
- `pub session_path: PathBuf,`
- `pub api_id: i32,`
- `pub api_hash: String,`
- `pub proxy_url: Option<String>,`
- `pub async fn open(config: &DaemonConfig) -> Result<Self> {`
- `pub async fn start_or_poll_qr(&mut self) -> Result<AuthFlowPollResult> {`
- `pub async fn request_phone_code(&mut self, phone: &str) -> Result<AuthFlowPollResult> {`
- `pub async fn verify_phone_code(&mut self, code: &str) -> Result<AuthFlowPollResult> {`
- `pub async fn verify_password(&mut self, password: &str) -> Result<AuthFlowPollResult> {`
- `pub async fn run_collector(config: &DaemonConfig) -> Result<()> {`
- `pub async fn run_collector_shared(`
- `pub const PRIVACY_KEY_NAMES: &[&str] = &[`
- `pub fn map_privacy_key(name: &str) -> Option<tl::enums::InputPrivacyKey> {`
- `pub fn summarize_privacy_rules(rules: &[tl::enums::PrivacyRule]) -> PrivacyRuleSummary {`
- `pub fn summarize_privacy_rules_with_entities(`
- `pub fn build_input_saved_star_gift(`
- `pub fn validate_telegram_username(clean: &str) -> std::result::Result<(), String> {`
- `pub fn parse_tl_story_item(`

### `crates/tg-daemon/src/notifications.rs`
- `pub fn escape_xml(input: &str) -> String {`
- `pub fn format_notification_preview(`
- `pub fn play_sound_file_or_default(sound_path: Option<&Path>, volume_pct: u8) {`
- `pub fn is_safe_sound_filename(name: &str) -> bool {`
- `pub fn show_background_toast(title: &str, body: &str) {`
- `pub fn stop_background_ringtone() {`
- `pub fn start_background_ringtone(sound_path: Option<PathBuf>, volume_pct: u8) {`
- `pub fn spawn_background_notifier(`

### `crates/tg-daemon/src/outbound.rs`
- `pub struct GlobalSearchRemoteResult {`
- `pub my_results: Vec<ChatRecord>,`
- `pub global_results: Vec<ChatRecord>,`
- `pub global_messages: Vec<SearchHit>,`
- `pub flood_wait_secs: Option<u64>,`
- `pub enum OutboundCommand {`

### `crates/tg-daemon/src/srp.rs`
- `pub fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; 64] {`
- `pub fn pbkdf2_hmac_sha512_64(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 64] {`
- `pub fn ph2(password: &[u8], salt1: &[u8], salt2: &[u8]) -> [u8; 32] {`
- `pub fn check_p_len_and_g(p: &[u8], g: i32) -> bool {`
- `pub fn calculate_srp_m1_ga(`
- `pub fn build_input_check_password_srp(`
- `pub fn build_new_password_settings(`

### `crates/tg-daemon/src/tray.rs`
- `pub fn generate_mirage_icon_rgba() -> Vec<u8> {`
- `pub fn get_tray_icon_rgba() -> Vec<u8> {`
- `pub fn run_tray_loop(`
- `pub fn run_tray_loop(`
- `pub fn collect_descendant_pids(`

### `crates/tg-storage/src/error.rs`
- `pub enum StorageError {`
- `pub type StorageResult<T> = Result<T, StorageError>;`

### `crates/tg-storage/src/lib.rs`
- `pub mod error;`
- `pub mod schema;`
- `pub mod vault;`
- `pub use error::{StorageError, StorageResult};`
- `pub use vault::{chat_matches_folder, PeerDirectoryEntry, Vault};`
- `pub fn sqlite_session_has_authorized_user(path: &std::path::Path) -> bool {`
- `pub fn clear_guest_dc_auth_key(session_path: &std::path::Path, guest_dc_id: Option<i32>) -> bool {`
- `pub fn storage_ready() -> String {`

### `crates/tg-storage/src/vault.rs`
- `pub type PeerPhotoRow = (Option<i64>, Option<Vec<u8>>);`
- `pub struct PeerDirectoryEntry {`
- `pub chat_id: i64,`
- `pub chat_type: ChatType,`
- `pub title: String,`
- `pub username: Option<String>,`
- `pub access_hash: Option<i64>,`
- `pub participants_count: Option<i32>,`
- `pub is_verified: bool,`
- `pub is_premium: bool,`
- `pub is_bot: bool,`
- `pub can_send_messages: bool,`
- `pub photo_id: Option<i64>,`
- `pub stripped_thumb: Option<Vec<u8>>,`
- `pub updated_at: i64,`
- `pub struct Vault {`
- `pub fn open(db_path: impl AsRef<Path>, media_root: impl AsRef<Path>) -> StorageResult<Self> {`
- `pub fn media_root(&self) -> &Path {`
- `pub fn cache_root(&self) -> &Path {`
- `pub fn open_in_memory(media_root: impl AsRef<Path>) -> StorageResult<Self> {`
- `pub fn upsert_chat(&self, chat: &ChatRecord) -> StorageResult<()> {`
- `pub fn update_contact_chat_title(`
- `pub fn update_user_status_meta(`
- `pub fn update_user_status_meta_with_ts(`
- `pub fn update_chat_mute(&self, chat_id: i64, is_muted: bool) -> StorageResult<bool> {`
- `pub fn set_all_chats_muted(&self, is_muted: bool) -> StorageResult<usize> {`
- `pub fn normalize_saved_messages_outgoing(&self, me_user_id: i64) -> StorageResult<usize> {`
- `pub fn delete_chat(&self, chat_id: i64) -> StorageResult<bool> {`
- `pub fn update_chat_archived(&self, chat_id: i64, archived: bool) -> StorageResult<bool> {`
- `pub fn update_chat_pinned(&self, chat_id: i64, pinned: bool) -> StorageResult<bool> {`
- `pub fn update_chat_peer_meta(`
- `pub fn upsert_peer_info_cache(`
- `pub fn get_peer_info_cache(`
- `pub fn get_peer_info_cache_entry(&self, chat_id: i64) -> StorageResult<Option<(String, i64)>> {`
- `pub fn upsert_peer_gifts_cache(`
- `pub fn get_peer_gifts_cache(`
- `pub fn get_peer_gifts_cache_entry(&self, chat_id: i64) -> StorageResult<Option<(String, i64)>> {`
- `pub fn save_sticker_catalog_cache(`
- `pub fn get_sticker_catalog_cache(&self) -> StorageResult<Option<(String, i64)>> {`
- `pub fn unread_chats_summary(&self) -> StorageResult<UnreadChatsSummary> {`
- `pub fn chat_matches_folder(chat: &ChatRecord, folder: &ChatFolderRecord) -> bool {`
- `pub fn list_chats(&self, limit: usize) -> StorageResult<Vec<ChatRecord>> {`
- `pub fn get_chat(&self, chat_id: i64) -> StorageResult<Option<ChatRecord>> {`
- `pub fn list_local_call_logs(&self, missed_only: bool, limit: usize) -> StorageResult<Vec<CallLogRecord>> {`
- `pub fn save_message(&mut self, msg: &MessageRecord) -> StorageResult<()> {`
- `pub fn save_messages_batch(&mut self, msgs: &[MessageRecord]) -> StorageResult<usize> {`
- `pub fn get_message(&self, chat_id: i64, message_id: i64) -> StorageResult<Option<MessageRecord>> {`
- `pub fn list_messages(`
- `pub fn list_all_messages_chronological(`
- `pub fn list_messages_before(`
- `pub fn list_messages_after(`
- `pub fn list_messages_around(`
- `pub fn save_chat_scroll_state(`
- `pub fn get_chat_scroll_state(&self, chat_id: i64) -> StorageResult<ChatScrollState> {`
- `pub fn update_message_reactions(`
- `pub fn update_message_text(`
- `pub fn update_message_entities(`
- `pub fn hard_delete_messages(`
- `pub fn hard_delete_messages_global(&mut self, message_ids: &[i64]) -> StorageResult<usize> {`
- `pub fn record_message_edit(`
- `pub fn get_edit_history(`
- `pub fn mark_messages_deleted(`
- `pub fn mark_messages_deleted_global(`
- `pub fn mark_messages_deleted_global_filtered(`
- `pub fn sanitize_media_filename(original_name: Option<&str>) -> String {`
- `pub fn media_file_path(`
- `pub fn register_existing_media(`
- `pub fn save_media_bytes(`
- `pub fn list_media_for_message(`
- `pub fn list_media_for_messages(`
- `pub fn get_media_by_id(&self, media_id: i64) -> StorageResult<Option<MediaRecord>> {`
- `pub fn list_chat_media(`
- `pub fn list_vault_items(`
- `pub fn list_audio_tracks(&self, limit: usize) -> StorageResult<Vec<MusicTrack>> {`
- `pub fn search_messages(`
- `pub fn save_settings(&self, settings: &MirageSettings, updated_at: i64) -> StorageResult<()> {`
- `pub fn load_settings(&self) -> StorageResult<MirageSettings> {`
- `pub fn check_pragmas(&self) -> StorageResult<(String, i64)> {`
- `pub fn upsert_folder(&self, folder: &ChatFolderRecord) -> StorageResult<()> {`
- `pub fn replace_folders(&mut self, folders: &[ChatFolderRecord]) -> StorageResult<()> {`
- `pub fn recompute_all_folder_tags(&mut self) -> StorageResult<()> {`
- `pub fn upsert_doc_meta_batch(&mut self, items: &[(i64, Vec<u8>, i64)]) -> StorageResult<usize> {`
- `pub fn prune_stale_caches(&mut self, now_unix: i64) -> StorageResult<usize> {`
- `pub fn wal_checkpoint_truncate(&self) {`
- `pub fn upsert_doc_meta(&self, document_id: i64, raw_tl: &[u8], updated_at: i64) -> StorageResult<()> {`
- `pub fn get_doc_meta(&self, document_id: i64) -> StorageResult<Option<Vec<u8>>> {`
- `pub fn list_folders(&self) -> StorageResult<Vec<ChatFolderRecord>> {`
- `pub fn delete_folder(&self, folder_id: i32) -> StorageResult<bool> {`
- `pub fn mark_all_chats_read(&mut self) -> StorageResult<usize> {`
- `pub fn mark_chat_read_local(&self, chat_id: i64) -> StorageResult<bool> {`
- `pub fn increment_unread_count(&self, chat_id: i64) -> StorageResult<i32> {`
- `pub fn set_unread_count(&self, chat_id: i64, unread_count: i32) -> StorageResult<bool> {`
- `pub fn mark_chat_read_up_to(&self, chat_id: i64, max_id: i64) -> StorageResult<bool> {`
- `pub fn shrink_idle_memory(&self) {`
- `pub fn shrink_idle_memory_passive(&self) {`
- `pub fn update_chat_read_outbox(`
- `pub fn update_chat_read_inbox(`
- `pub fn mark_messages_contents_read(`
- `pub fn upsert_peer_directory_entry(&self, entry: &PeerDirectoryEntry) -> StorageResult<()> {`
- `pub fn get_peer_directory_entry(&self, chat_id: i64) -> StorageResult<Option<PeerDirectoryEntry>> {`
- `pub fn set_avatar_cache_state(`
- `pub fn has_recent_no_avatar(&self, peer_id: i64, ttl_secs: i64, now: i64) -> bool {`
- `pub fn cache_avatar_path(&self, peer_id: i64) -> PathBuf {`
- `pub fn cache_avatar_path_by_photo(&self, peer_id: i64, photo_id: i64, size: &str) -> PathBuf {`
- `pub fn find_cached_avatar_by_photo(`
- `pub fn find_cached_avatar(&self, peer_id: i64) -> Option<PathBuf> {`
- `pub fn upsert_peer_photo(`
- `pub fn get_peer_photo(&self, peer_id: i64) -> StorageResult<Option<PeerPhotoRow>> {`
- `pub fn cleanup_old_peer_avatars(&self, peer_id: i64, keep_photo_id: Option<i64>) -> usize {`
- `pub fn save_available_reactions(`
- `pub fn get_available_reactions(`
- `pub fn cache_lottie_path(&self, document_id: i64) -> PathBuf {`
- `pub fn find_or_unpack_lottie_json(&self, document_id: i64) -> Option<PathBuf> {`
- `pub fn cache_webpage_photo_path(&self, chat_id: i64, message_id: i64) -> PathBuf {`
- `pub fn find_cached_webpage_photo(&self, chat_id: i64, message_id: i64) -> Option<PathBuf> {`
- `pub fn cache_thumb_path(&self, chat_id: i64, message_id: i64) -> PathBuf {`
- `pub fn find_cached_message_thumb(&self, chat_id: i64, message_id: i64) -> Option<PathBuf> {`
- `pub fn cache_message_media_path(`
- `pub fn find_cached_message_media_file(`
- `pub fn find_cached_document(&self, document_id: i64) -> Option<(PathBuf, &'static str)> {`
- `pub fn find_cached_document_thumb(&self, document_id: i64) -> Option<(PathBuf, &'static str)> {`
- `pub fn find_cached_avatar_by_photo_in_root(`
- `pub fn find_cached_avatar_fallback_in_root(`
- `pub fn find_cached_webpage_photo_in_root(`
- `pub fn find_cached_message_thumb_in_root(`
- `pub fn find_cached_message_media_in_root(`
- `pub fn find_cached_document_in_root(`
- `pub fn find_cached_document_thumb_in_root(`
- `pub fn find_or_unpack_lottie_json_in_root(`

### `apps/tg-ui/src-tauri/src/lib.rs`
- `pub mod commands {`
- `pub fn resolve_data_dir() -> Option<PathBuf> {`
- `pub fn is_safe_sound_filename(name: &str) -> bool {`
- `pub enum ResolvedCacheTarget {`
- `pub fn resolve_cached_file_target_in(`
- `pub fn resolve_cached_file_head(`
- `pub fn resolve_cached_file_bytes_with_etag(`
- `pub fn set_ui_locked_state(window: tauri::WebviewWindow, locked: bool) -> Result<(), String> {`
- `pub fn reveal_path_in_explorer(window: tauri::WebviewWindow, path: String) -> Result<(), String> {`
- `pub fn validate_external_url(url: &str) -> Result<String, String> {`
- `pub fn open_external_url(url: String) -> Result<(), String> {`
- `pub async fn get_ipc_connection() -> Option<tg_core::ipc::IpcConnectionInfo> {`
- `pub async fn load_custom_icons(dir_path: String) -> Result<HashMap<String, String>, String> {`
- `pub fn should_hide_to_tray_on_close(force_quit: bool) -> bool {`
- `pub fn should_exit_ui_process_on_tray_hide(call_active: bool) -> bool {`
- `pub fn hide_main_window_to_tray(app: &tauri::AppHandle) {`
- `pub async fn window_hide_to_tray(app: tauri::AppHandle) {`
- `pub async fn close_ui_and_release_ram(app: tauri::AppHandle) {`
- `pub async fn window_close_app(app: tauri::AppHandle) {`
- `pub async fn start_window_drag(window: tauri::WebviewWindow) -> Result<(), String> {`
- `pub async fn set_call_active(window: tauri::WebviewWindow, active: bool) {`
- `pub async fn set_audio_playing(window: tauri::WebviewWindow, active: bool) {`
- `pub async fn set_ui_zoom(window: tauri::WebviewWindow, scale_percent: f64) -> Result<(), String> {`
- `pub async fn window_minimize(window: tauri::WebviewWindow) -> Result<(), String> {`
- `pub async fn window_toggle_maximize(window: tauri::WebviewWindow) -> Result<bool, String> {`
- `pub async fn trim_ui_working_set() {`
- `pub async fn append_scroll_diag(lines: Vec<String>) {`
- `pub async fn ensure_daemon_running() -> Result<bool, String> {`
- `pub fn ensure_daemon_running_sync() -> Result<bool, String> {`
- `pub struct DesktopNotificationItem {`
- `pub id: String,`
- `pub chat_id: i64,`
- `pub title: String,`
- `pub body: String,`
- `pub avatar_url: Option<String>,`
- `pub initials: Option<String>,`
- `pub avatar_seed: i64,`
- `pub corner: String,`
- `pub created_at_ms: i64,`
- `pub kind: Option<String>,`
- `pub call_id_str: Option<String>,`
- `pub is_video: Option<bool>,`
- `pub fn is_fullscreen_game_active() -> bool {`
- `pub fn reposition_notif_window_if_visible(app: &tauri::AppHandle) {`
- `pub async fn notif_overlay_ready(app: tauri::AppHandle) {`
- `pub async fn hide_desktop_notification_window(app: tauri::AppHandle) {`
- `pub async fn show_desktop_notification(app: tauri::AppHandle, item: DesktopNotificationItem) {`
- `pub async fn dismiss_incoming_call_notification(`
- `pub async fn respond_incoming_call_from_notification(`
- `pub async fn get_desktop_notifications() -> Vec<DesktopNotificationItem> {`
- `pub async fn dismiss_desktop_notification(app: tauri::AppHandle, id: String) {`
- `pub async fn dismiss_all_desktop_notifications(app: tauri::AppHandle) {`
- `pub async fn open_chat_from_notification(app: tauri::AppHandle, chat_id: i64) {`
- `pub fn stop_sound_preview_sync() {`
- `pub async fn preview_sound_file(`
- `pub async fn stop_sound_preview() -> Result<(), String> {`
- `pub async fn play_notification_sound(`
- `pub async fn start_call_ringtone(`
- `pub async fn stop_call_ringtone() -> Result<(), String> {`
- `pub use commands::{`
- `pub fn should_notif_use_topmost(has_call: bool, fullscreen_game: bool) -> bool {`
- `pub fn compute_notif_rect_for_work_area(`
- `pub fn normalize_ui_zoom_factor(scale_percent: f64) -> f64 {`
- `pub const WEBVIEW2_BROWSER_ARGS: &str = "--js-flags=\"--max-old-space-size=512\" --disk-cache-size=33554432 --media-cache-size=33554432 --enable-gpu-rasterization --enable-zero-copy --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --disable-default-apps --disable-extensions --no-pings --disable-breakpad --disable-crash-reporter --disable-metrics --disable-metrics-reporting --disable-speech-api --disable-print-preview --enable-features=CalculateNativeWinOcclusion --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,TranslateUI,AutofillServerCommunication,OptimizationHints,MediaRouter,BackForwardCache,Prerender2,InterestFeedContentSuggestions,PaintHolding";`
- `pub fn should_suspend_minimized_webview(`
- `pub fn should_allow_background_throttle(`
- `pub fn mark_window_interaction() {`
- `pub fn set_ui_audio_playing_state(window: &tauri::WebviewWindow, active: bool) {`
- `pub fn set_ui_call_active_state(window: &tauri::WebviewWindow, active: bool) {`
- `pub fn suspend_main_webview(window: &tauri::WebviewWindow, expected_gen: u64) {`
- `pub fn suspend_main_webview(window: &tauri::WebviewWindow, _expected_gen: u64) {`
- `pub fn resume_main_webview(window: &tauri::WebviewWindow) {`
- `pub fn resume_main_webview(window: &tauri::WebviewWindow) {`
- `pub fn set_webview_memory_level(window: &tauri::WebviewWindow, low: bool) {`
- `pub fn set_webview_memory_level(_window: &tauri::WebviewWindow, _low: bool) {}`
- `pub fn trim_ui_tree_working_set() {`
- `pub fn trim_ui_tree_working_set() {}`
- `pub fn trim_ui_working_set_impl() {`
- `pub fn apply_ui_tree_background_qos(background: bool) {`
- `pub fn apply_ui_tree_background_qos(_background: bool) {}`
- `pub fn log_diag(msg: &str) {`
- `pub fn run() {`

