# Отчёт по Этапу 35: Доработки UX, голосовые OGG/Opus, реальный Ghost Mode, CS2-безопасные звонки/уведомления, кружки, 60 FPS демка, потоковые загрузки до 4 ГБ и лимиты реакций

## 1. Цель этапа
Устранить выявленные UX- и протокольные дефекты: выровнять строку ввода, список чатов с тегами папок и типографику уведомлений; сделать уведомления о входящих звонках и сообщений безопасными для полноэкранных игр (CS2, включая смену разрешения `1280×768 → 1920×1080`) с загрузкой кастомного рингтона; выключить режим призрака по умолчанию и реализовать реальную синхронизацию прочтения/онлайна/набора при его отключении; перевести голосовые сообщения на нативный формат Telegram OGG/Opus с waveform; доработать кружки, 60 FPS демонстрацию экрана, потоковую отправку крупных файлов до 4 ГБ с индикацией прогресса, привязку анимации и лимитов реакций (1/3), а также очистку визуальных атрибутов при истечении Telegram Premium.

## 2. Выполненные изменения
- **Режим призрака по умолчанию OFF и реальная синхронизация (`crates/tg-core/src/settings.rs`, `crates/tg-daemon/src/{outbound.rs,mtproto.rs,ipc.rs,tray.rs}`, `apps/tg-ui/src/App.tsx`, `ChatView.tsx`, `mirageClient.ts`):**
  - В `GhostModeConfig` и `DEFAULT_SETTINGS.ghost` флаги `hide_read_receipts`, `hide_online_status`, `hide_typing` и `hide_story_views` переведены в `false` (антиудаление/история правок/TTL остались `true`).
  - Добавлены маршруты `/api/chats/{chat_id}/read`, `/api/chats/{chat_id}/typing`, `/api/account/presence` и команды `MarkChatRead` (`channels::ReadHistory` / `messages::ReadHistory`), `UpdateOnlineStatus` (`account::UpdateStatus`), `SendTyping` (`messages::SetTyping`), защищённые проверкой `GhostPolicy`.
- **Голосовые сообщения OGG/Opus + 5-bit waveform (`crates/tg-core/src/{lib.rs,ipc.rs}`, `apps/tg-ui/src/audio/oggOpusEncoder.ts`, `crates/tg-daemon/src/{ipc.rs,mtproto.rs}`):**
  - Реализовано кодирование микрофона в OGG/Opus (`WebCodecs` + RFC 7845 `OggS` + `ffmpeg` fallback на сервере) и расчёт 5-битного `waveform`.
  - В `mtproto.rs` `SendVoice` отправляет `InputMediaUploadedDocument` (`audio/ogg`) с `DocumentAttributeAudio { voice: true, duration, waveform }` без `DocumentAttributeFilename`, благодаря чему сообщения отображаются как нативные голосовые с волной.
- **Уведомления CS2-safe, смена разрешения, карточка и рингтон звонка (`apps/tg-ui/src-tauri/src/lib.rs`, `crates/tg-core/src/settings.rs`, `crates/tg-daemon/src/{ipc.rs,notifications.rs}`, `apps/tg-ui/src/components/{NotificationOverlayApp.tsx,SettingsView.tsx}`, `App.tsx`):**
  - Добавлена проверка полноэкранного Direct3D (`SHQueryUserNotificationState`), политика `should_notif_use_topmost`, живой запрос `SPI_GETWORKAREA` (`SystemParametersInfoW`), `compute_notif_rect_for_work_area`, наблюдатель `start_notif_display_watcher` и `reposition_notif_window_if_visible`, пересчитывающие угол окна при изменении разрешения (`1280×768` → `1920×1080` после Alt+Tab).
  - Добавлены карточка входящего звонка в оверлее без кражи фокуса, фоновый Toast + MCI-рингтон в трее (`notifications.rs`) и API/UI загрузки кастомной мелодии звонка (`/api/settings/call-ringtone`).
- **Верстка, Drawer, кружки, звонки 60 FPS, загрузки до 4 ГБ, реакции и Premium (`IosLeftPane.tsx`, `SettingsView.tsx`, `VoiceNotePlayer.tsx`, `RoundVideoPlayer.tsx`, `TopMusicPlayer.tsx`, `CallOverlayModal.tsx`, `webrtcCallEngine.ts`, `ChatView.tsx`, `ProfileInspector.tsx`, `iosLiquidGlass.css`):**
  - Убран верхний пустой зазор композера; в `IosLeftPane.tsx` исправлена высота строк с тегами папок и добавлено левое меню Drawer; в `NotificationOverlayApp.tsx` убрано размытие текста; в `VoiceNotePlayer.tsx` время перенесено на компактную общую строку; в `SettingsView.tsx` добавлен переключатель секунд `show_seconds_in_time`.
  - `RoundVideoPlayer.tsx` подключён к верхнему `TopMusicPlayer` (единое время/скорость/пауза), добавлена пауза по ЛКМ, разведены бейдж времени и кнопка расшифровки.
  - В `webrtcCallEngine.ts` включена 60 FPS демонстрация экрана (`frameRate: { ideal: 60, max: 60 }`, `contentHint = 'motion'`, `maxBitrate = 5 Mbps`, `playoutDelayHint = 0.04`); в `CallOverlayModal.tsx` добавлены автоскрытие контролов через 3с, полноэкранный режим и исправлен `z-index` поповера устройств.
  - Реализована потоковая отправка файлов/фото до 4 ГБ (`DefaultBodyLimit::disable()`, `ProgressAsyncRead`, `UploadProgress` SSE, `XMLHttpRequest.upload.onprogress` + панель `.td-upload-progress-dock` с процентами и `MB/s`).
  - Ограничено число выбранных реакций (`1` без Premium / `3` с Premium) на клиенте и сервере, анимация центрируется на нажатой пилюле (`data-reaction-pill`), а при `!is_premium` сбрасываются `emoji_status_doc_id_str`, `profile_backdrop` и `name_color`.

## 3. Результаты верификации
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `157` modules).
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **95 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 18, `tg-daemon`: 48, `tg-storage`: 24).
- `cargo test --manifest-path apps/tg-ui/src-tauri/Cargo.toml --lib`: **4 passed; 0 failed** (включая `test_step35_notif_topmost_policy_cs2_safe` и `test_step35_notif_reposition_on_resolution_change`).
- `python tools/verify_step35.py`: **PASS — `STEP 35 VERIFICATION: PASS`**.
- `python tools/build_release.py`: собран портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `22.22 MB`, `Mirage.exe`: `16.79 MB`).

## 4. Применённые практики и ограничения
- Соблюдены все CSS-инварианты (`0` `backdrop-filter:`, `0` `content-visibility:`, `0` `transition: all`).
- `tempfile` используется строго только в `[dev-dependencies]`; крупные загрузки пишутся потоково напрямую в `vault.media_file_path` и до 4 ГБ без буферизации в ОЗУ.
- Отправка сетевых событий присутствия и прочтения строго подчинена политике `GhostPolicy` (при включённом режиме призрака не выполняется).

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), добавлен скрипт `tools/verify_step35.py`, сохранён отчёт `reports/STEP_35_REPORT.md` и выполнен коммит `step 35: ...`.
