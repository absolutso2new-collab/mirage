# Отчёт по Этапу 25: Реальные стикеры/GIF/премиум-эмодзи без заглушек, безрывочный скролл и кэш истории, рабочие звонки, темы/обои, экспорт чата, мгновенный профиль и выход из медиа

## 1. Цель этапа
Отработать все замечания и пожелания пользователя по результатам живого тестирования сборки после Этапа 24:
1. Полностью убрать фейковые заглушки стикеров/GIF/премиум-эмодзи («Mirage Liquid Glass», «Liquid Waves», «Glass Sphere», «Neon Pulse», «Cyber Rain») и загружать реальные наборы Telegram, официальные премиум-эмодзи и GIF (включая поиск).
2. Исправить постоянную телепортацию на старые дни при входе в чат, убрать дёрганье переписки и обеспечить надёжное сохранение актуальных сообщений в локальном кэше.
3. Починить реальные голосовые и видеозвонки Telegram (убрать проблему «50/50 визуальный») и улучшить дизайн окна звонка (добавить переключение аудио/видео устройств и аккуратную компоновку).
4. Сделать экран запуска приложения более спокойным, мягким и плавным.
5. Добавить выбор тем и загрузку пользовательских обоев чата как в официальном Telegram / AyuGram (пункт `Установить обои` -> шторка «Выбрать тему» -> галерея «Выбрать обои»).
6. Добавить экспорт истории чата (пункт `Экспорт истории чата` -> «Настройки экспорта» с фильтрами медиа, лимитом размера, выбором формата `HTML / JSON / HTML + JSON` и кнопкой «Показать в папке»).
7. Убрать задержку в 1–2 секунды при открытии профиля, чтобы фон профиля, музыка, подарки и информация отображались мгновенно.
8. Устранить «ловушку» при клике на фото, файл или ссылку (когда окно открывало голую картинку без возможности выйти) и гарантировать всегда видимый крестик `✕` + выход по `Esc`, `Backspace` и боковой кнопке мыши.

## 2. Выполненные изменения

### Реальные стикеры, премиум-эмодзи и GIF (0 заглушек)
- **`crates/tg-storage/src/schema.rs`**, **`crates/tg-storage/src/vault.rs`**: добавлена таблица `sticker_catalog_cache` и методы `save_sticker_catalog_cache` / `get_sticker_catalog_cache`.
- **`crates/tg-daemon/src/mtproto.rs`**, **`outbound.rs`**, **`ipc.rs`**:
  - Полностью убран фоллбэк на фейковые наборы `build_demo_sticker_catalog` в `get_stickers_catalog_handler`.
  - Реализован `fetch_and_cache_sticker_catalog`: параллельная загрузка установленных, избранных, недавних стикеров (включая `.webp`, `.tgs`, `.webm`) через ограниченный семафор `load_sticker_sets_bounded`, загрузка установленных и официальных `messages::GetFeaturedEmojiStickers` премиум-эмодзи, сохранённых GIF и фоновый прогрев каталога через 1.2с после подключения к Telegram.
  - Добавлен живой поиск GIF через встроенного бота `@gif` (`OutboundCommand::SearchGifs` + маршрут `GET /api/gifs/search`).
- **`apps/tg-ui/src/components/StickerGifPicker.tsx`**: автоматическая переподгрузка каталога при подключении Telegram (`telegramConnected`), локальный SWR-кэш `mirage_sticker_catalog_swr_v2` с фильтрацией старых заглушек, живой поиск GIF (`client.searchGifs`) и нативный рендер `.webm`/`.tgs`/`.webp` через `StickerPlayer`.

### Устойчивый кэш истории и скролл без рывков и телепортаций
- **`crates/tg-daemon/src/mtproto.rs`** и **`ipc.rs`**: стартовый прогрев топ-16 чатов обнаруживает разрыв >8 часов между новым `last_message` и кэшированной историей и подтягивает цельный хвост из 50 сообщений; ветка `?after_id=...` в `list_messages_handler` догружает новые сообщения из MTProto при исчерпании локального SQLite.
- **`apps/tg-ui/src/App.tsx`**:
  - Версии ключей сброшены на `mirage_scroll_positions_v2` и `mirage_recent_msgs_cache_v2` (очистка старых битых якорей); кэш расширен до 100 чатов в RAM и 35 чатов × 60 сообщений в `localStorage` с немедленным сохранением на `visibilitychange`/`beforeunload` и фоновой предзагрузкой топ-8 чатов из SQLite.
  - Первый вход в чат в рамках сессии (`sessionVisitedChatsRef`) всегда открывает актуальные последние сообщения (`at_bottom: true`).
  - `mergeChatMessages` сохраняет более старые сообщения только при непрерывном пересечении (`hasContiguousOverlap`), исключая разрывы и двойные скачки высоты.
- **`apps/tg-ui/src/components/ChatView.tsx`**: внедрены `stickToBottomRef`, `userScrolledUpRef` и `ResizeObserver` на `virtualBoxRef`, синхронно удерживающие низ ленты при измерении виртуальных строк и загрузке фото; `at_bottom: false` фиксируется исключительно после реального ручного скролла вверх (`wheel`, scrollbar `pointerdown`, `touchmove`, `PageUp`/`ArrowUp`/`Home`).

### Реальные звонки Telegram и обновлённый дизайн окна звонка
- **`crates/tg-daemon/src/calls.rs`**: исправлены смещения ключевого материала AES-256-IGE сигналинга на официальные `x = 0` (исходящий) и `x = 8` (входящий) согласно спецификации `core.telegram.org/api/end-to-end/voice-calls`, с резервной проверкой при расшифровке.
- **`apps/tg-ui/src/calls/webrtcCallEngine.ts`**: добавлены извлечение/синтез полей `tgcalls` (`ufrag`, `pwd`, `fingerprints`, `CandidatesList`) поверх SDP, очередь раннего сигналинга, авто-ICE restart при кратковременном обрыве, живой замер задержки RTT (`getStats`) и переключение микрофона/камеры (`listCallMediaDevices`, `switchAudioInput`, `switchVideoInput`).
- **`apps/tg-ui/src/components/CallOverlayModal.tsx`** и **`App.tsx`**: обновлён спокойный дизайн окна (`.td-call-window-v2`, индикатор сигнала `.td-call-signal-chip`, док управления `.td-call-dock`, всплывающее меню выбора микрофона/динамиков/камеры `.td-call-devices-popover`).

### Спокойный запуск, темы/обои и экспорт истории чата
- **`apps/tg-ui/index.html`**, **`App.tsx`**, **`iosLiquidGlass.css`**: экран запуска переведён на мягкое дыхание эмблемы и тонкий индикатор (`.mirage-preboot-emblem`, `.td-boot-calm-emblem`), без резкого крутящегося спиннера.
- **`apps/tg-ui/src/components/ChatThemeWallpaperDrawer.tsx`** и **`ChatView.tsx`**: добавлен пункт `Установить обои` в меню `⋮` -> открывает нижнюю шторку **«Выбрать тему»** (8 карточек тем с предпросмотром пузырей и кнопкой **«Изменить обои»**) -> открывает модальное окно **«Выбрать обои»** (3-колоночная сетка, загрузка фото с ПК через `/api/wallpapers`, белая галочка `✓` на активных обоях, переключатель «Только этот чат / Все чаты»).
- **`crates/tg-core/src/ipc.rs`**, **`crates/tg-daemon/src/export.rs`**, **`mtproto.rs`**, **`ipc.rs`**, **`apps/tg-ui/src-tauri/src/lib.rs`**, **`apps/tg-ui/src/components/ChatExportModal.tsx`**: реализован полный экспорт истории чата (`Экспорт истории чата` в меню `⋮`) в автономный тёмный HTML и/или JSON с 7 фильтрами медиа, слайдером лимита размера, экранированием HTML (XSS-защита) и открытием итоговой папки в Проводнике Windows через `reveal_path_in_explorer`.

### Мгновенный профиль (0 мс) и устранение ловушки WebView2 при клике на медиа/ссылки
- **`crates/tg-core/src/models.rs`**, **`crates/tg-storage/src/vault.rs`**, **`crates/tg-daemon/src/mtproto.rs`**, **`ipc.rs`**: `profile_backdrop` сохраняется на `ChatRecord` уже при `GetDialogs`; добавлена таблица `peer_gifts_cache`; `FetchChatInfo` (`PeerKind::User`) распараллелен через `tokio::join!` и пишет кэш в `peer_info_cache`; оба обработчика работают в режиме 1 мс Stale-While-Revalidate.
- **`apps/tg-ui/src/api/mirageClient.ts`**, **`ProfileInspector.tsx`**, **`ChatView.tsx`**: добавлен клиентский SWR-кэш (`peekCachedChatInfo`, `peekCachedPeerGifts`, `prefetchPeerProfile`); при открытии чата профиль и подарки прогреваются заранее, а `ProfileInspector` синхронно стартует с кэшированными данными и `chat?.profile_backdrop` (0 мс).
- **`apps/tg-ui/src/utils/openExternal.ts`**, **`ChatView.tsx`**, **`ProfileInspector.tsx`**, **`App.tsx`**, **`MediaLightbox.tsx`**: добавлен `downloadMediaFileSafe` (Blob-скачивание без навигации WebView2), заменены все сырые `<a download>` на кнопки, добавлен глобальный capture-перехватчик ссылок и drag&drop в `App.tsx`, а в `MediaLightbox` крестик `✕` (`.td-lightbox-pinned-close`) сделан постоянно видимым и кликабельным + добавлен выход по `Esc`, `Backspace`, `Alt+←` и боковой кнопке мыши (`e.button === 3`).

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 предупреждений**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml -- -D warnings`: **0 предупреждений**.
- `cargo test --workspace`: **69 passed; 0 failed** (`tg-audio`: 4, `tg-core`: 13, `tg-storage`: 22 — включая новый `test_step25_catalog_gifts_backdrop_and_chronological_export`, `tg-daemon`: 30 — включая новый `test_step25_export_html_and_json_bundle_escapes_xss_and_copies_media`).
- `npm --prefix apps/tg-ui run build`: **0 ошибок** (`tsc --noEmit && vite build`, `143` модуля, `1.68s`).
- `python tools/verify_step25.py`: **37/37 проверок — STEP 25 VERIFICATION: PASS**.
- `python tools/build_release.py`: успешно пересобран портативный релиз в `dist_release/Mirage/` (`tg-daemon.exe`: `21.16 MB`, `Mirage.exe`: `15.61 MB`).

## 4. Изменённые и созданные файлы
- **Созданы:**
  - `crates/tg-daemon/src/export.rs`
  - `apps/tg-ui/src/components/ChatThemeWallpaperDrawer.tsx`
  - `apps/tg-ui/src/components/ChatExportModal.tsx`
  - `tools/verify_step25.py`
  - `reports/STEP_25_REPORT.md`
- **Обновлены:**
  - `crates/tg-core/src/models.rs`, `crates/tg-core/src/ipc.rs`
  - `crates/tg-storage/src/schema.rs`, `crates/tg-storage/src/vault.rs`, `crates/tg-storage/src/lib.rs`
  - `crates/tg-daemon/src/calls.rs`, `crates/tg-daemon/src/outbound.rs`, `crates/tg-daemon/src/mtproto.rs`, `crates/tg-daemon/src/ipc.rs`, `crates/tg-daemon/src/main.rs`
  - `apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/index.html`
  - `apps/tg-ui/src/types/mirage.ts`, `apps/tg-ui/src/utils/openExternal.ts`, `apps/tg-ui/src/api/mirageClient.ts`, `apps/tg-ui/src/calls/webrtcCallEngine.ts`, `apps/tg-ui/src/components/StickerGifPicker.tsx`, `apps/tg-ui/src/components/MediaLightbox.tsx`, `apps/tg-ui/src/components/ProfileInspector.tsx`, `apps/tg-ui/src/components/CallOverlayModal.tsx`, `apps/tg-ui/src/components/ChatView.tsx`, `apps/tg-ui/src/App.tsx`, `apps/tg-ui/src/styles/iosLiquidGlass.css`
  - `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`

## 5. Следующие шаги
- Запустить обновлённый `dist_release/Mirage/Mirage.exe` и вживую проверить:
  1. Реальные стикеры, премиум-эмодзи и поиск GIF в панели эмодзи без единой заглушки.
  2. Мгновенное открытие чатов на последних сообщениях без рывков и телепортаций на старые дни.
  3. Голосовой/видеозвонок с проверкой звука, выбора устройств и обновлённого окна звонка.
  4. Спокойный экран запуска, меню `⋮` -> «Установить обои» («Выбрать тему» / «Выбрать обои» + загрузка фото с ПК) и «Экспорт истории чата».
  5. Мгновенное отображение фона, музыки и подарков при открытии профиля, а также безопасное открытие/скачивание фото и файлов с постоянным крестиком `✕` и выходом по `Esc` / боковой кнопке мыши.
