# Отчёт по Задаче №11: Глубокий аудит, устранение утечек и доработка медиа/UI (Hardening & Media Overhaul)

**Дата:** 2026-11-25  
**Статус:** ЗАДАЧА №11 ВЫПОЛНЕНА (`STEP 11 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
- Провести глубокий инженерный аудит всей кодовой базы **Mirage** (`crates/tg-core`, `crates/tg-storage`, `crates/tg-audio`, `crates/tg-daemon`, `apps/tg-ui`) на безопасность, утечки памяти, гонки потоков, N+1 запросы, заглушки (`alert()`, фиктивные данные, мёртвые контролы) и визуальные дефекты интерфейса.
- Снять искусственное ограничение на синхронизацию только 50 диалогов, обеспечить загрузку всех чатов, надёжную предзагрузку и отображение аватарок пользователей, чатов и отправителей в группах без отравления негативного кэша при транзиентных сбоях.
- Обеспечить полноценную работу внутричатовых медиа в дизайне **Telegram iOS 26/27 Liquid Glass (AMOLED Dark)**: фотографии и Lightbox, стриминг видео с HTTP `206 Partial Content`, видео-кружки (`round_video`), голосовые сообщения с формой волны и переключением скорости, `.webp`/`.tgs`/`.webm` стикеры, GIF, аудиозаписи, документы, drag-and-drop/загрузка файлов, ответы и история правок.
- Выполнить визуальный аудит рендера через живые скриншоты браузера и довести макет, отступы, сетки, типографику и прокрутку до релизного качества.

---

## 2. Выполненные работы и архитектурные изменения
1. **Контракты и хранилище (`crates/tg-core`, `crates/tg-storage`):**
   - `crates/tg-core/src/models.rs`: добавлены `#[serde(rename_all = "snake_case")]` и PascalCase-алиасы для `ChatType` (устранено расхождение регистра при сериализации между Rust и TypeScript для групп/супергрупп/каналов/папок); добавлены `include_bots` в `ChatFolderRecord`, `pack_short_name` в `StickerItem`, а также модели `VaultItemRecord`, `ContactRecord`, `CallLogRecord`, `PeerInfoDetails`.
   - `crates/tg-core/src/ipc.rs`: добавлена структура `SendDocumentRequest`.
   - `crates/tg-storage/src/schema.rs`: безопасная миграция колонки `chat_folders.include_bots`, добавлены индексы `idx_messages_deleted` и `idx_messages_edited`.
   - `crates/tg-storage/src/vault.rs`: сохранение флагов `is_deleted` и `edited_at` при повторном upsert в `save_message` и актуализация `chats.last_message_id`/`updated_at`; реализованы `list_messages_before`, `sanitize_media_filename`, `media_file_path`, дедупликация записи через `register_existing_media`/`save_media_bytes`, `list_chat_media`, single-query выборка `list_vault_items`, `list_audio_tracks` и сохранение `include_bots`.

2. **Многопоточный MTProto-клиент и HTTP Range стриминг (`crates/tg-daemon`):**
   - `crates/tg-daemon/src/outbound.rs`: добавлены команды `SendMediaFile`, `SendDocument`, `DownloadDocument`, `FetchChatInfo`, `FetchContacts`, `SearchGlobalPeers`, `FetchCallHistory`, `Reconnect` и поддержка `offset_id` в `FetchChatHistory`.
   - `crates/tg-daemon/src/mtproto.rs`: вся MTProto-синхронизация переведена на `MtprotoCtx`; снят лимит `synced >= 50` (быстрый начальный проход первых 40 диалогов и фоновая дозагрузка всех оставшихся диалогов с предзагрузкой 24 верхних аватарок); фоновое скачивание `DownloadAvatar` (лимит `Semaphore(6)`) и `DownloadMessageMedia`/`DownloadDocument` (`Semaphore(4)`) с `Notify`-дедупликацией, не блокирующее `tokio::select!`; поиск `SqliteSession::peer_ref` в `resolve_peer_ref` и 300-секундный TTL негативного кэша только при подтверждённом `Ok(None)`; единый классификатор медиа `inspect_tl_document`/`inspect_media` (`.tgs`/`video/webm`/`.webp` стикеры, `round_video`, `voice`, `gif`, `video`, `audio`, `document`, текстовые сводки для геопозиций/контактов/опросов); устранена двойная запись медиа и чтение целиком в RAM (`register_existing_media`); подключены реальные MTProto-запросы `Attribute::Voice`, `GetDialogFilters`, `GetStickerSet`, `GetSavedGifs`, `GetFullUser`/`GetFullChannel`/`GetFullChat`, `GetContacts`, `contacts::Search`, `messages::SearchGlobal` (`InputMessagesFilterPhoneCalls`).
   - `crates/tg-daemon/src/ipc.rs` и `crates/tg-daemon/src/main.rs`: добавлен `SharedDaemonState::clone_outbound` (сброс `MutexGuard` до `.await`); асинхронный чанковый стриминг файлов с поддержкой заголовка `Range` (`206 Partial Content` и `416 Range Not Satisfiable` через `stream_file_with_range` / `parse_byte_range`) для `/api/media/{id}`, `/api/chats/{cid}/messages/{mid}/media`, `/api/chats/{cid}/avatar` и `/api/documents/{doc_id}`; лимит `/api/chats` по умолчанию поднят до `2000`; добавлены эндпоинты `/api/vault/items`, `/api/chats/{cid}/media-all`, `/api/chats/{cid}/info`, `/api/contacts`, `/api/contacts/search`, `/api/calls`, `/api/chats/{cid}/media` (до 64 МБ), `/api/chats/{cid}/document`; подключены реальные `GetAuthorizations`/`ResetAuthorization`; удалена заглушка трека в пользу `"Mirage Audio"`; реализован цикл `Reconnect` при смене аккаунта.

3. **Фронтенд `apps/tg-ui/src/` и визуальный аудит (скриншоты):**
   - Созданы компоненты `Icons.tsx`, `LiquidToast.tsx`, `Avatar.tsx` (плавная проявка, повторная попытка загрузки при 404/переподключении, градиентные инициалы), `StickerPlayer.tsx` (`webp`, `.tgs` через `pako.ungzip` + `lottie-web`, `webm`), `VoiceNotePlayer.tsx` (22-полосная форма волны с перемоткой, `1x`/`1.5x`/`2x`, освобождение `<audio>` при размонтировании), `RoundVideoPlayer.tsx` (круг 212px с кольцом прогресса).
   - Обновлены `api/mirageClient.ts` (исправлен `listMedia` с бинарного `/media` на JSON `/media-records`, `limit=1000`, добавлены методы загрузки и разделов) и `types/mirage.ts`.
   - Доработаны `styles/iosLiquidGlass.css` (`@layer reset, tokens, base, components, utilities;`, живые переменные тем, контейнер прокрутки `.ios-messages-inner`, сетка инспектора `.ios-inspector-tabs-grid` 3×2, центрирование `select.ios-input`), `ChatView.tsx` (устранён цикл `fetchedMediaIdsRef`, утечка аудио, перекрытие нижнего сообщения полем ввода, добавлены drag-and-drop/загрузка с предпросмотром, аватарки и имена отправителей в группах, ответы, история правок, массовое удаление, поиск по чату), `DeletedVaultView.tsx` (единый SQL-запрос `listVaultItems`), `IosLeftPane.tsx`, `ProfileInspector.tsx`, `SettingsView.tsx`, `StickerGifPicker.tsx`, `TopMusicPlayer.tsx`, `QrProfileModal.tsx`, `AccountMenuPopover.tsx`, `ProfileShowcaseModal.tsx`, `MediaLightbox.tsx`, `TitleBar.tsx`, `LockScreen.tsx`, `LiquidPrimitives.tsx`, `App.tsx`, `main.tsx`.
   - Удалены устаревшие файлы: `NavRail.tsx`, `Sidebar.tsx`, `liquidGlass.css`, `telegramDesktop.css`.
   - В ходе 3 раундов скриншот-аудита (`final_step_12.png`, `final_step_24.png`, `final_step_32.png`) устранены: обрезка Lottie `.tgs` в `StickerPlayer`, схлопывание нижнего отступа скролла, артефакт прозрачности `iosMsgIn`, горизонтальный скролл вкладок инспектора, смещение текста в `select`, скрытие групповых аватарок из-за регистра `ChatType`, переполнение волны голосового в 3-колоночном режиме и отображение размера малых файлов (`31 B`).

---

## 3. Результаты проверок и верификации
- **Скрипт проверки шага (`python tools/verify_step11.py`):** `STEP 11 VERIFICATION: PASS`
  - Подтверждены все ключевые токены и слои `@layer` в `apps/tg-ui/src/styles/iosLiquidGlass.css`.
  - Подтверждено наличие всех 12 компонентов интерфейса и удаление 4 устаревших файлов.
  - Гигиена UI: `0` нарушений (нет нативных чекбоксов, нестилизованных `range`, вызовов `alert()`, упоминаний `FTS5` и `Antigravity Soundscapes`).
  - Сборка фронтенда (`npm --prefix apps/tg-ui run build`): успешно (`tsc --noEmit && vite build`, exit code `0`).
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
  - `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
  - `cargo test --workspace`: **42 passed; 0 failed** (`tg-daemon`: 19 passed, `tg-storage`: 10 passed, `tg-core`: 9 passed, `tg-audio`: 4 passed), включая новые тесты `test_vault_items_media_dedup_and_pagination`, `test_parse_byte_range_cases`, `test_http_range_206_vault_items_and_media_upload`.
  - Проверено наличие релизных файлов `dist_release\Mirage\Mirage.exe` и `dist_release\Mirage\tg-daemon.exe`.

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite production, 110 модулей, 1.52s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-FHx6KMsm.css`: `33.13 kB` (`gzip: 6.80 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-Eg166sTU.js`: `680.61 kB` (`gzip: 187.06 kB`)
- **Портативный релиз в `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `Mirage.exe`: `8.80 MB`
  - `tg-daemon.exe`: `16.29 MB`
  - `my_icons/`: `10 icons copied`

---

## 5. Готовность к следующим шагам
- Репозиторий и портативная сборка `dist_release/Mirage/` полностью актуализированы, протестированы (`42/42` Rust-теста, `0` предупреждений clippy, чистая Vite/TypeScript сборка) и визуально проверены на реальных сценариях отображения чатов, медиа, голосовых и инспектора профиля.
- Документация проекта (`PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`, `reports/STEP_11_REPORT.md`) готова к фиксации в Git-коммите `step 11`.
