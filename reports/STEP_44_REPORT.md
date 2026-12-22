# Отчёт по Этапу 44: Глубокий аудит, оптимизация RAM/WebView2/SQLite, стикеры/подарки и паритет Telegram Desktop

## 1. Цель этапа
Провести комплексный технический аудит всех подсистем Mirage (`tg-daemon`, `tg-storage`, `tg-audio`, `src-tauri`, `apps/tg-ui`), сравнить архитектуру и UX с официальным `tdesktop` / `AyuGramDesktop`, устранить утечки памяти/диска/дескрипторов, причины вылетов и фризов WebView2, починить неполную загрузку и лаги стикерпаков/Premium-эмодзи, исправить сломанные визуалы подарков и расширить повседневный паритет с Telegram Desktop.

## 2. Выполненные изменения

### A. Безопасность, криптография и Ghost Mode
- `crates/tg-daemon/src/srp.rs`: генерация `random_a` (256 байт) переведена исключительно на клиентский CSPRNG (`getrandom`), исключено использование серверного `pwd.secure_random`.
- `crates/tg-daemon/src/calls.rs`: реализовано монотонное 64-битное sliding replay-окно (`rx_max_seq` + `rx_window_mask`) с unit-тестом `test_replay_window_rejects_old_and_duplicate_seqs`.
- `crates/tg-daemon/src/config.rs`, `accounts.rs`, `ipc.rs`: добавлена атомарная запись `atomic_write_file` (`MoveFileExW` с `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`) для `credentials.dpapi`, `accounts.json`, `mirage_ipc.json` и `album_art`; исправлен сброс `proxy_url` при очистке и восстановление при повреждённом `credentials.dpapi`; `run_curl_bytes` использует системный `curl.exe`, `-q`, `--max-redirs 0`, `socks5h://` (без DNS leak) и не обходит невалидный прокси.
- `apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src/components/ChatView.tsx`: `reveal_path_in_explorer` блокирует секретные файлы (`.session`, `mirage_ipc.json`, `credentials.dpapi`, `.env`, `.db`); экранирован URL в CSS `backgroundImage: url(...)`.
- `crates/tg-daemon/src/mtproto.rs`, `interceptor.rs`, `crates/tg-storage/src/vault.rs`: добавлен авто-офлайн после `SendText`/`SendReaction` при активном Ghost Mode (`maybe_force_offline_in_ghost`); исправлена фильтрация ботов при `UpdateDeleteMessages` с `chat_id = None` (`mark_messages_deleted_global_filtered`).

### B. Оптимизация WebView2, React, SQLite и аудио
- `apps/tg-ui/src-tauri/src/lib.rs`: удалён агрессивный `trim_ui_tree_working_set()` (`EmptyWorkingSet`) на blur; устранена гонка `TrySuspend`/`Resume` через `BG_QOS_GEN`; увеличены таймауты `SendMessageTimeoutW` (`600ms → 3000ms`) и `exit_app_cleanly` (`450ms → 2500ms`); `hide_main_window_to_tray` вынесен из блокировки async runtime.
- `apps/tg-ui/public/emoji/sheet_apple_64.webp`: уменьшен с `4092×4092` до `2046×2046` (**-50 МБ VRAM** при сохранении точных `%`-координат в `AppleEmoji.tsx`).
- `apps/tg-ui/src/components/ChatView.tsx`, `App.tsx`, `IosLeftPane.tsx`: исправлен `areFeedRowPropsEqual` (сравнение примитивов вместо `prev.chat === next.chat`), `onForceMarkChatRead` передаётся напрямую без inline-стрелки, `translate3d` заменён на `translateY` в виртуализаторах, `galleryItems` вычисляется только при открытом лайтбоксе, `ResizeObserver` не пересоздаётся на каждое сообщение, `localStorage` (`RECENT_MSGS_STORAGE_KEY`, `SCROLL_STORAGE_KEY`) дебаунсится в `requestIdleCallback` с in-memory кэшем; в `GifVideoLoop` добавлена очистка `removeAttribute('src'); load()`.
- `crates/tg-storage/src/{schema.rs, vault.rs, lib.rs}`, `crates/tg-daemon/src/ipc.rs`: `PRAGMA cache_size = -8000`, `PRAGMA mmap_size = 67108864`, `prepare_cached` для 17 горячих запросов, `busy_timeout(500ms)` в `sqlite_session_has_authorized_user`, `list_chats_handler` вынесен в `spawn_blocking`.
- `crates/tg-audio/src/wav.rs`: закрыт OOM-краш в `resample_linear` (лимит `48_000 * 600`), добавлены `saturating_mul`/`saturating_add` в `encode_wav_pcm16_mono` и проверка `KSDATAFORMAT_SUBTYPE_PCM` GUID для `WAVE_FORMAT_EXTENSIBLE`.

### C. Утечки памяти/диска и критические баги
- `crates/tg-daemon/src/notifications.rs`: починена остановка фонового рингтона (единый MCI-поток с polling `status mode`, без thread-affinity ошибки) и атомарный `compare_exchange` для `LAST_BG_SOUND_MS`.
- `crates/tg-storage/src/vault.rs`: каскадное удаление всех связанных таблиц и `media_vault/<chat_id>` в `delete_chat`; исправлен `register_existing_media` при `original_name IS NULL`.
- `crates/tg-daemon/src/mtproto.rs`: `ConnGuard::drop` шлёт `ConnectionStatusChanged(false)`, обработка `AUTH_KEY_UNREGISTERED`/`SESSION_REVOKED`/`USER_DEACTIVATED`, cap 512 + TTL для `refreshed_sticker_sets`, ringing-таймаут звонков `90s`.
- `apps/tg-ui/src/`: исправлена отмена `scrubStartTimerRef` в `VoiceNotePlayer.tsx`, общий переиспользуемый `AudioContext` уведомлений и полный сброс состояния при `AccountSwitched` в `App.tsx`, отвязка coalesced-запросов `mediaCache.ts` от `AbortSignal` первого вызывающего, `try/finally` в `oggOpusEncoder.ts`, LRU 128 в `dominantColor.ts`, очистка таймеров/rAF/колбэков в `ChatView.tsx`, `LiquidPrimitives.tsx`, `webrtcCallEngine.ts`.

### D. Стикеры, Premium-эмодзи и визуалы подарков
- `crates/tg-daemon/src/mtproto.rs`, `ipc.rs`: лимиты `load_sticker_sets_bounded` подняты до `200×200` (`Semaphore(12)`), фильтр `masks/emojis` перенесён до `.take`, установленные custom-эмодзи загружаются раньше `featured`, таймаут каталога поднят до `45s`.
- `apps/tg-ui/src/components/StickerGifPicker.tsx`, `mediaCache.ts`, `StickerPlayer.tsx`, `iosLiquidGlass.css`: убрана обрезка `visiblePackCount = 6` на вкладке Эмодзи, подключён `markScrollActivity()`, увеличены кэши (`MAX_OBJECT_URLS = 240`, `MAX_STATIC_FRAMES = 320`, `MAX_ACTIVE_LOTTIE = 12`), убран `will-change: transform` с `.ios-sticker-shimmer::after`.
- `StickerPlayer.tsx`, `GiftBackdropPattern.tsx`, `GiftCardTile.tsx`, `mtproto.rs`: для TGS `size >= 64` включён `renderer: 'svg'`, перебор непустого кадра в `renderLottieSnapshotUrl`, ожидание `DOMLoaded` в `GiftBackdropPattern`, запрет непрозрачного `PhotoSize::Stripped` и `.tgs` на `/thumb`, разрешён refresh `file_reference` подарков после рестарта, градиент фона для обычных подарков.

### E. Паритет с официальным Telegram Desktop
- `FormattedText.tsx`, `RichEmojiComposer.tsx`, `mtproto.rs`: блоки `<pre>` с заголовком языка и кнопкой «Копировать», хоткеи форматирования `Ctrl+B/I/Shift+X/M/P` и парсер `parse_markdown_to_mtproto_entities` для отправки настоящих MTProto `MessageEntity`.
- `ChatView.tsx`, `ChatExportModal.tsx`, `SettingsView.tsx`, `App.tsx`, модалки: массовая пересылка и копирование в `selectionMode`, экспорт до 50 000 сообщений, глобальные хоткеи `Ctrl+K` / `Ctrl+L`, подтверждение локального код-пароля, `Escape` с `stopPropagation()` в модалках, валидация создания группы и QR-ссылок.

## 3. Верификация и живые замеры
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS (0 warnings)**
- `cargo test --workspace`: **PASS**
- `cargo check --manifest-path apps/tg-ui/src-tauri/Cargo.toml`: **PASS**
- `npm run build` (`tsc --noEmit && vite build`): **PASS**
- `python tools/build_release.py`: **PASS** (`Mirage_Portable.zip` 14.79 MB, 0 privacy leaks)
- Живой запуск `dist_release/Mirage/Mirage.exe` рядом с официальным `Telegram Desktop 7.5.3` (`tools/live_verify.py`):
  - Подключение: `telegram_connected: true`, `chats_loaded: 278`
  - Каталог: **4 599 стикеров (61 пак)**, **1 305 custom-эмодзи (27 паков)**, **33 GIF**
  - Память (PrivateBytes): **Mirage 414.75 MB** (`tg-daemon` 48.51 MB + `Mirage.exe` 6.77 MB + `WebView2` 359.47 MB) vs **Telegram Desktop 488.15 MB** (**Mirage потребляет на 73.4 MB меньше PrivateBytes**).

## 4. Изменённые файлы
- `crates/tg-daemon/src/{srp.rs, calls.rs, config.rs, accounts.rs, ipc.rs, interceptor.rs, mtproto.rs, notifications.rs}`
- `crates/tg-storage/src/{lib.rs, schema.rs, vault.rs}`
- `crates/tg-audio/src/wav.rs`
- `apps/tg-ui/src-tauri/src/lib.rs`
- `apps/tg-ui/public/emoji/sheet_apple_64.webp`
- `apps/tg-ui/src/{App.tsx, api/mediaCache.ts, audio/oggOpusEncoder.ts, calls/webrtcCallEngine.ts, utils/dominantColor.ts, styles/iosLiquidGlass.css}`
- `apps/tg-ui/src/components/{ChatView.tsx, IosLeftPane.tsx, VoiceNotePlayer.tsx, StickerGifPicker.tsx, StickerPlayer.tsx, GiftBackdropPattern.tsx, GiftCardTile.tsx, FormattedText.tsx, RichEmojiComposer.tsx, ChatExportModal.tsx, SendGiftModal.tsx, MediaSendModal.tsx, ForwardModal.tsx, MessageContextMenu.tsx, QrProfileModal.tsx, LiquidPrimitives.tsx, SettingsView.tsx}`
- `tools/{audit_runtime.py, live_verify.py}`, `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`, `reports/STEP_44_REPORT.md`

## 5. Итог и 2-й контрольный аудит
- Проведён повторный глубокий аудит (Rust + UI) после первых правок и закрыты все найденные дефекты:
  - **Стикеры и Premium-эмодзи (100% коллекция + 60 FPS):** убрана обрезка `localStorage` SWR и `visiblePackCount = 24`, добавлен `/stickers/catalog` в `isHeavyTransfer` (60с), лимиты `load_sticker_sets_bounded` подняты до `500×250` с ретраем при `FLOOD_WAIT`/таймауте, добавлена паковая виртуализация `VirtualPackSection` (123–163 секции вместо 15 903 `<button>` в DOM), `IntersectionObserver` привязан к `scrollRef`, добавлен rollback cooldown и ожидание sibling-рефреша в `refresh_expired_document_meta`.
  - **Подарки и `StickerPlayer`:** `cloneLottieData` исключает мутацию общего `animationData` в `ASSET_CACHE` одинаковыми подарками `★ 50`; fast-path `/thumb` до ховера (0ms, 0 Lottie CPU); `MAX_ACTIVE_LOTTIE = 36` + гарантированный fallback без пустых `container.innerHTML = ''`; hover-промоушн работает и для TGS, и для WebM, и при быстром ховере; `renderer: 'svg'` для `size >= 40`.
  - **Rust / Tauri / UX:** закрыта гонка `TrySuspend` ↔ `Resume` с принудительным `Resume()` в колбэке, мгновенный `win.hide()` в `hide_main_window_to_tray`, retry `MoveFileExW` в `atomic_write_file`, полное удаление правок FTS5 в `delete_chat` без глотания ошибок, fenced ```` ```lang ```` и `EditMessage` в `parse_markdown_to_mtproto_entities`, синхронный flush `localStorage` в `beforeunload`.
- **Финальные живые замеры (`tools/live_verify.py`):**
  - `telegram_connected: true`, `chats_loaded: 278`
  - **163 стикерпака (12 414 стикеров)**, **123 пака Premium-эмодзи (15 903 эмодзи)**, **33 GIF**
  - `cargo test --workspace`: **123 passed, 0 failed**; `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**
  - **Mirage PrivateBytes: 427.34 MB** (`tg-daemon` 45.50 MB) vs **Telegram Desktop 7.5.3: 488.15 MB** (**-60.8 MB**).
