# Отчёт по Задаче №13: Ровная геометрия чата без перекрытий, фикс Сейфа удалёнок, мгновенное переключение без телепортации, быстрые стикеры/Premium Emoji, реальные картинки подарков и фото в каналах

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №13 ВЫПОЛНЕНА (`STEP 13 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
1. **Ровная полноширинная геометрия чата (`ChatView.tsx`, `iosLiquidGlass.css`):** заменить плавающую пилюлю шапки, обрубок закреплённого сообщения и наезжающий композер на ровные полноширинные панели flex-столбца с чёткой иерархией `z-index` (`↓` на `z-index: 15`, палитра стикеров и поповеры на `z-index: 65+`).
2. **Фикс «Сейфа удалёнок» (`DeletedVaultView.tsx`):** убрать сжатие карточек во flex-контейнере, вывести полное тело сообщений, inline-дифф «Было / Стало» из `edit_history`, превью медиа и кнопки «Копировать» / «Открыть чат».
3. **Устранение телепортации и мигания чатов (`App.tsx`, `ChatView.tsx`):** добавить LRU-кэш сообщений на 20 чатов (`messagesCacheRef`), `AbortController` + `requestId`, умный merge по `message_id`, синхронный скролл вниз до отрисовки и анимацию только для свежеприбывших сообщений.
4. **Точные `folder_tags` и горизонтальный скролл (`tg-core`, `tg-storage`, `mtproto.rs`, `IosLeftPane.tsx`):** учитывать `exclude_peers`, `exclude_muted`, `exclude_read`, `exclude_archived`, строгие типы (`is_bot`, `is_contact`, `include_contacts`, `include_non_contacts`, `include_groups`, `include_channels`), `DialogFilter::Chatlist` и скролл папок колесом мыши (`onWheel`).
5. **Разделение GIF/Стикеров, ускорение и реальные Premium Emoji-паки (`mtproto.rs`, `ipc.rs`, `StickerGifPicker.tsx`):** выделить `Semaphore(12)` для документов и миниатюр, добавить `GET /api/documents/{doc_id}/thumb` с дисковым кэшем `doc_thumbs/` и `docs/`, загрузку наборов `GetEmojiStickers` и `GetAllStickers` через `JoinSet` и lazy-рендеринг сетки через `IntersectionObserver`.
6. **Реальные картинки подарков и полировка `GiftDetailModal.tsx` (`mtproto.rs`, `StickerPlayer.tsx`, `GiftDetailModal.tsx`):** добавить персистентную таблицу `doc_meta` в SQLite, автоопределение формата по magic bytes в `StickerPlayer` (`0x1f 0x8b` `.tgs`, `0x1a 0x45 0xdf 0xa3` `.webm`, `RIFF..WEBP`, PNG/JPEG/MP4) с очисткой Blob URL и ретраем, короткие бейджи `#номер` / `★`, круглую кнопку `×` и тёмную кнопку `ОК`.
7. **Фото в каналах и защита от пустых пузырей (`vault.rs`, `mtproto.rs`, `ChatView.tsx`):** улучшить `ON CONFLICT` в `save_message`, поддержать `Media::WebPage` в инспекторе/загрузчике и добавить `ProgressivePhoto` (мгновенный размытый `/thumb` -> плавное проявление оригинала) и `preload="none"` для нескачанных видео.

---

## 2. Выполненные работы и архитектурные изменения
1. **Модели и SQLite-хранилище (`crates/tg-core`, `crates/tg-storage`):**
   - `crates/tg-core/src/models.rs`: расширены `ChatRecord` (`is_bot`, `is_contact`) и `ChatFolderRecord` (`include_contacts`, `include_non_contacts`, `exclude_muted`, `exclude_read`, `exclude_archived` с `#[serde(default)]`).
   - `crates/tg-storage/src/schema.rs`: безопасные `ALTER TABLE`-миграции для `chats` и `chat_folders`, а также таблица `doc_meta (document_id PRIMARY KEY, raw_tl BLOB, updated_at INTEGER)` для сохранности метаданных стикеров подарков/эмодзи между перезапусками.
   - `crates/tg-storage/src/vault.rs`: обновлены `chat_matches_folder` (строгая проверка исключений, ботов, контактов/не-контактов, групп и каналов), `resolve_folder_tags` (без сохранения устаревших тегов при наличии папок), добавлены `replace_folders`, `recompute_all_folder_tags`, `upsert_doc_meta`, `get_doc_meta`, а `save_message` в `ON CONFLICT` сохраняет реальный `media_kind` выше `'other'`.

2. **MTProto-бэкенд и IPC API (`crates/tg-daemon`):**
   - `crates/tg-daemon/src/outbound.rs`: добавлена команда `DownloadDocumentThumb`.
   - `crates/tg-daemon/src/mtproto.rs`:
     - Введены раздельные семафоры `doc_sem` и `thumb_sem` по `12` слотов (`DOC_CONCURRENCY = 12`), а `cache_document`/`get_cached_document` подключены к `doc_meta`.
     - Реализованы `detect_mime_and_ext_from_bytes`, `extract_tl_dialog_folders` (`DialogFilter::Filter` + `DialogFilter::Chatlist`), ранняя синхронизация папок до фонового обхода диалогов с пересчётом `folder_tags`, поддержка `Media::WebPage` в `inspect_media`/`grammers_message_to_record`/`download_message_media_concurrent`/`download_message_thumb_concurrent`.
     - В `FetchStickersAndGifs` через `tokio::join!` и `JoinSet` параллельно загружаются наборы стикеров (`GetAllStickers` без MP4/GIF) и реальные кастомные эмодзи (`GetEmojiStickers`); `download_document_thumb_concurrent` кэширует превью в `media_root/doc_thumbs/` и полные файлы в `media_root/docs/`.
   - `crates/tg-daemon/src/ipc.rs`: добавлен маршрут `GET /api/documents/{document_id}/thumb` (`serve_document_thumb_handler`), проверка `docs/` и `documents/` в `serve_document_bytes_handler`, увеличены таймауты отдачи витрины/каталога и подарков.

3. **Десктопный UI (`apps/tg-ui/src/`):**
   - `components/ChatView.tsx`, `components/Icons.tsx`, `styles/iosLiquidGlass.css`: полноширинная шапка `.ios-chat-header` (56px), полноширинный закреп `.ios-pinned-bar` (44px), встроенная панель поиска `.ios-chat-search-bar`, `.ios-messages-viewport` с `.ios-scroll-bottom-btn` (`z-index: 15`) и нижняя панель `.ios-composer-bar`; синхронный скролл в `useLayoutEffect`, `.ios-bubble.is-fresh` только для новых сообщений и `ProgressivePhoto`.
   - `components/DeletedVaultView.tsx`: переведено на `.ios-vault-list` / `.ios-vault-card` (`flex-shrink: 0`), автозагрузка `getEditHistory` с диффом «Было / Стало», кнопками «Копировать» и «Открыть чат».
   - `App.tsx`: `messagesCacheRef` (LRU 20 чатов), `AbortController` + `requestId`, `mergeChatMessages` с сохранением ссылочной стабильности и двухфазной загрузкой (локальный SQLite -> фоновый MTProto).
   - `components/IosLeftPane.tsx`: точное совпадение `chatMatchesFolder` с логикой бэкенда и горизонтальный `onWheel` для `.ios-folder-bar`.
   - `components/StickerPlayer.tsx`, `components/StickerGifPicker.tsx`: magic-bytes парсер, ограниченный LRU-кэш в памяти и `URL.revokeObjectURL`, shimmer при загрузке, `IntersectionObserver` (`lazy`), непрозрачная подложка `.ios-picker-popover` (`z-index: 65`), реальные паки Premium Emoji + 6 категорий Unicode-эмодзи, чистое разделение «Эмодзи / Стикеры / GIF».
   - `components/GiftDetailModal.tsx`, `components/ProfileInspector.tsx`, `components/ProfileShowcaseModal.tsx`: круглый `×` (`.ios-gift-close-btn`), тёмная кнопка `ОК` (`.ios-gift-ok-btn`), короткие однострочные ленты `#номер` / `★` и `lazy`-подгрузка карточек подарков.

---

## 3. Результаты проверок и верификации
- **Визуальный аудит (изолированный демо-сервер `127.0.0.1:4173` / `17499` через headless-браузер):**
  - Подтверждена полноширинная геометрия шапки и композера чата без перекрытия сообщений, мгновенное переключение диалогов без мерцания, корректный рендер карточек и диффа «Было / Стало» в «Сейфе удалёнок», однострочные ленты подарков и модалка `GiftDetailModal` с круглым `×` и тёмной `ОК`, а также плотная непросвечивающая подложка `StickerGifPicker` без лишних серых квадратов и с зазором `max-width: calc(100% - 28px)` при узкой центральной колонке. Консоль браузера — `0` ошибок JS.
- **Скрипт верификации (`python tools/verify_step13.py`):** `STEP 13 VERIFICATION: PASS`
  - Гигиена UI: `0` нарушений (нет нативных чекбоксов, нестилизованных `range`, вызовов `alert()`, упоминаний `FTS5` и фейковых треков).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo test --workspace`:** **47 passed; 0 failed** (`tg-daemon`: `22 passed`, `tg-storage`: `12 passed`, `tg-core`: `9 passed`, `tg-audio`: `4 passed`), включая новые регрессионные тесты `test_save_message_on_conflict_updates_has_media_and_media_kind` и `test_folder_matching_strict_rules_and_regular_star_gift_doc`.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `111 modules transformed`, exit code `0`).

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite v6.4.6 production build, 111 модулей, 1.63s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-BUTsNVGD.css`: `44.69 kB` (`gzip: 8.83 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-gYrNQxsQ.js`: `717.52 kB` (`gzip: 196.04 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `17.51 MB`
  - `Mirage.exe`: `8.80 MB`
  - `my_icons/`: `10 icons copied`

---

## 5. Готовность к следующим шагам
- Обновлены `PROJECT_STATE.md`, снимок архитектуры `docs/PROJECT_SNAPSHOT.md`, скрипт проверки `tools/verify_step13.py` и отчёт `reports/STEP_13_POLISH_MEDIA_GIFTS_UI.md`; локальные `.env` и `data/` в `dist_release/Mirage/` сохранены без изменений.
