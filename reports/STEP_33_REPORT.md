# Отчёт по Этапу 33: Надёжная расшифровка ГС, плавные уведомления (макс. 2), тишина в «Избранном», фильтры/белые списки и оптимизация CPU/RAM без статтеров в CS2 и играх

## 1. Цель этапа
Устранить зависание расшифровки голосовых и кружков на статусе «Расшифровка аудио...», убрать дёрганое поведение и вспышку пребута у всплывающих уведомлений (ограничив их 2 плавными карточками), полностью отключить уведомления от собственных сообщений в «Избранном», добавить гибкую настройку уведомлений (белый список, заглушение/включение звука для всех, авто-мут новых личных чатов, групп и каналов), а также оптимизировать потребление CPU/ОЗУ и устранить статтеры и рост задержки памяти во время игр (CS2).

## 2. Выполненные изменения
- **Надёжная расшифровка голосовых и кружков (`crates/tg-daemon/src/mtproto.rs`, `ipc.rs`, `apps/tg-ui/src/App.tsx`):**
  - В `mtproto.rs` добавлен дедуплицированный фоновый поллер `spawn_transcription_poller` (до 14 опросов с адаптивными паузами 1.2–3.0с), который доводит `pending: true` транскрипцию до результата и пушит `DaemonPushEvent::VoiceTranscriptionUpdated` даже если сервер Telegram не прислал push-обновление `Update::TranscribedAudio`.
  - В `ipc.rs` (`transcription_pollers` и `transcribe_audio_handler`) и `mtproto.rs` добавлена защита кэша от перезаписи завершённого текста устаревшим `pending: true` ответом.
  - В `App.tsx` (`handleToggleTranscribe`, `VoiceTranscriptionUpdated`) добавлены защитный повторный запрос на 8с, таймаут-сброс на 35с (`transcriptionFallbackTimersRef`) и защита от гонок.
- **Плавные всплывающие уведомления (макс. 2) без дёргания и мигания (`apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/index.html`, `NotificationOverlayApp.tsx`, `iosLiquidGlass.css`):**
  - Очередь уведомлений ограничена `MAX_DESKTOP_NOTIFS = 2`; окно `"mirage-notif"` создаётся один раз скрытым (`.visible(false)`) и переиспользуется через `SW_HIDE` вместо `win.close()`.
  - Добавлен handshake `notif_overlay_ready` + `hide_desktop_notification_window`, стили `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST` (окно никогда не перехватывает фокус из игры), и единичный атомарный `SetWindowPos` вместо двухшагового `set_size` + `set_position`.
  - В `index.html` скрыт `.mirage-preboot` внутри окна уведомлений; в `NotificationOverlayApp.tsx` 450мс `setInterval` заменён на один точный `setTimeout`; в `iosLiquidGlass.css` добавлены плавные GPU-анимации `@keyframes tgNotifIn` / `tgNotifOut` и убраны обрезанные тени.
- **Тишина в «Избранном», белые списки, массовый мут/анмут и правила для новых чатов (`crates/tg-core/src/settings.rs`, `lib.rs`, `crates/tg-storage/src/vault.rs`, `crates/tg-daemon/src/ipc.rs`, `mtproto.rs`, `notifications.rs`, `apps/tg-ui/src/utils/notificationPolicy.ts`, `SettingsView.tsx`, `App.tsx`, `mirage.ts`, `mirageClient.ts`):**
  - В `AdvancedConfig` добавлены `notification_mode` (`default` / `whitelist` / `mute_all`), `notification_whitelist_ids`, `notification_muted_ids`, `mute_new_private_chats`, `mute_new_groups`, `mute_new_channels` и единая функция `should_notify_message`, которая гарантированно подавляет уведомления и счётчик непрочитанных для «Избранного» (`chat_id == me` / `sender_id == me`).
  - В `mtproto.rs` (`handle_new_message`) новые диалоги автоматически получают `is_muted` согласно `should_mute_new_chat(chat_type)`.
  - В `vault.rs` (`set_all_chats_muted`) и `ipc.rs` (`POST /api/notifications/bulk-mute`) реализован массовый мут/анмут всех чатов; в `SettingsView.tsx` добавлен блок с переключателями режимов, кнопками «Выключить звук всем» / «Включить звук всем», фильтрами для новых чатов и поиском по контактам/группам/каналам.
- **Оптимизация CPU/ОЗУ и защита от статтеров в CS2 и играх (`crates/tg-daemon/src/memory.rs`, `main.rs`, `mtproto.rs`, `crates/tg-storage/src/vault.rs`, `apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src/utils/windowActivity.ts`, `App.tsx`, `StickerPlayer.tsx`, `RoundVideoPlayer.tsx`, `SpoilerOverlay.tsx`, `presenceStatus.ts`, `iosLiquidGlass.css`):**
  - В `memory.rs` (`apply_daemon_background_qos`) и `lib.rs` (`apply_ui_tree_background_qos`) применены `BELOW_NORMAL_PRIORITY_CLASS`, Windows EcoQoS (`ProcessPowerThrottling` -> `EXECUTION_SPEED`) и `MEMORY_PRIORITY_LOW` для `tg-daemon` и всего дерева `Mirage.exe` + WebView2 при расфокусе/сворачивании (с мгновенным восстановлением `NORMAL` при фокусе).
  - Убран вызов `EmptyWorkingSet` (`trim_ui_working_set_impl`) при `Focused(false)` во избежание шторма page-faults и скачков латенси ОЗУ во время игры; периодический трим демона переведён на 600с с `shrink_idle_memory_passive` (`PRAGMA wal_checkpoint(PASSIVE)`) и порогом >24 МБ; `pts_sync_interval` увеличен до 300с.
  - В WebView2 добавлены `--disk-cache-size=4194304 --media-cache-size=4194304 --disable-gpu-program-cache --disable-software-rasterizer --enable-features=CalculateNativeWinOcclusion,IntensiveWakeUpThrottling`.
  - На фронтенде `windowActivity.ts` отслеживает активность окна (`!document.hidden && document.hasFocus()`): при потере фокуса ставятся на паузу CSS-анимации (`.mirage-bg-idle`), Lottie/webm-стикеры, кружки, canvas-спойлеры, таймер присутствия, опрос статуса и запись `localStorage`, а SSE-обновления чатов/сообщений коалесцируются до возврата фокуса (сохраняя мгновенную обработку всплывающих уведомлений).

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **84 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 16, `tg-daemon`: 39, `tg-storage`: 24).
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `156` modules).
- `python tools/verify_step32.py`: **PASS — `STEP 32 VERIFICATION: PASS`**.
- `python tools/verify_step33.py`: **PASS — `STEP 33 VERIFICATION: PASS`**.
- `python tools/build_release.py`: собран портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `21.78 MB`, `Mirage.exe`: `16.55 MB`, `my_icons/`: `10` иконок).

## 4. Применённые практики и ограничения
- Сохранены требования CSS-гигиены: `0` запрещённых `backdrop-filter:`, `content-visibility:` и `transition: all`.
- Строгий **Ghost Mode** полностью сохранён (`account::UpdateStatus`, `messages::ReadHistory`, `channels::ReadHistory` отсутствуют в `mtproto.rs`).
- `TrySuspend` в `lib.rs` не используется, чтобы не блокировать SSE-доставку уведомлений и оконные команды.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), сохранён отчёт `reports/STEP_33_REPORT.md`, добавлен проверяющий скрипт `tools/verify_step33.py` и выполнен коммит `step 33: fix transcription poller, smooth max-2 notifications, silence Saved Messages, add whitelist/mute rules and gaming EcoQoS`.

---

## Дополнение 33.1: Выравнивание «Избранного», фикс WebView2 OOM и плавный скроллинг
- **«Избранное» всегда исходящее:** в `crates/tg-storage/src/vault.rs` (`normalize_saved_messages_outgoing`), `crates/tg-daemon/src/mtproto.rs` (`normalize_self_message_outgoing` при старте и во всех путях чтения/приёма/отправки), `apps/tg-ui/src/components/ChatView.tsx` (`effectiveMessages`) и `apps/tg-ui/src/App.tsx` все сообщения в «Избранном» принудительно помечаются `is_outgoing = true`.
- **Устранение WebView2 OOM и фризов скроллинга:**
  - В `apps/tg-ui/src-tauri/src/lib.rs` лимит V8 heap повышен до `--max-old-space-size=256`, убраны `--num-raster-threads=1`, `--disable-gpu-program-cache` и `--disable-software-rasterizer`, кэши диска/медиа увеличены до `16777216` (16 МБ) при сохранении `--in-process-gpu`, `--renderer-process-limit=1`, EcoQoS и occlusion/wake-up throttling.
  - В `apps/tg-ui/src/components/StickerGifPicker.tsx` добавлена двунаправленная виртуализация ячеек `VirtualPickerCell` (`observePickerCellVisibility` с размонтированием вне viewport и дебаунсом 45 мс), по умолчанию рендерятся статические миниатюры `<CachedImg>`, а `<StickerPlayer>` монтируется только при наведении на ячейку.
  - В `apps/tg-ui/src/components/StickerPlayer.tsx` введена очередь загрузки `MAX_CONCURRENT_LOADS = 4` и очистка `lottieData` при размонтировании; в `IosLeftPane.tsx` 15px эмодзи-статусы в списке чатов переведены на `<CachedImg>`; в `mediaCache.ts` увеличен `MAX_DIRECT_URLS` до `512`.
- **Верификация 33.1:**
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
  - `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
  - `cargo test --workspace`: **85 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 16, `tg-daemon`: 40, `tg-storage`: 24).
  - `python tools/verify_step32.py`: **STEP 32 VERIFICATION: PASS**.
  - `python tools/verify_step33.py`: **STEP 33 VERIFICATION: PASS**.
  - `python tools/build_release.py`: `dist_release/Mirage/` (`tg-daemon.exe`: `21.79 MB`, `Mirage.exe`: `16.56 MB`).
