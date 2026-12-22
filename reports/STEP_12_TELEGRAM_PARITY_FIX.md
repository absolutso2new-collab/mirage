# Отчёт по Задаче №12: Фикс кружочков и пустых баблов, реальные подарки с модалкой редкости, полный профиль, счётчики непрочитанных чатов и OLED-дизайн

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №12 ВЫПОЛНЕНА (`STEP 12 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
- Устранить 7 критических расхождений с официальным клиентом Telegram Desktop / iOS 26:
  1. Заменить абсурдные суммарные счётчики сообщений (вида `250233` в каналах) на **количество непрочитанных чатов** с раздельным отображением заглушённых (`#3A3A3D`) и активных чатов, а также добавить поддержку закреплённых чатов, архива, префикса отправителя в группах и мини-тегов папок.
  2. Исправить чёрные видео-кружки `RoundVideo` с `0:00`: добавить ленивую загрузку миниатюр (`GET /api/chats/{chat_id}/messages/{message_id}/thumb`), нормализацию MIME-типов и извлечение реальной длительности/размера из TL-атрибутов, исключить кэширование 0-байтных файлов.
  3. Устранить пустые пузыри `[20:25 ✓✓]` за счёт обработки `Message::Service` (`PinMessage`, `PhoneCall`, `StarGift`, `GiftPremium`, `ChatEditTitle`, и др.) и редких `MessageMedia` (`Game`, `Invoice`, `Poll`, `Story`, `Giveaway`, `PaidMedia`, `ToDo`, `VideoStream`, и др.).
  4. Реализовать полный разбор **Telegram Star Gifts** (`StarGift::Unique` и `StarGift::Gift`) со стикером (`sticker_doc_id`), цветами фона, редкостью (`permille`), тиражом и ценой перепродажи, добавить эндпоинт `/api/chats/{chat_id}/gifts`, 3-колоночную витрину и модалку редкости `GiftDetailModal.tsx`.
  5. Расширить инспектор профиля `ProfileInspector.tsx`: `last_seen_text`, `birthday`, `dc_id`/`dc_label`, личный канал (`personal_channel_*`), музыку профиля (`saved_music`), закреплённое сообщение (`pinned_message_*`), миниатюры `/thumb` во вкладке «Медиа» и встроенный плеер `VoiceNotePlayer` во вкладке «Голос».
  6. Перевести интерфейс на палитру **OLED Carbon Dark (`mono`)** по умолчанию без кислотно-синего (`#0a84ff`), добавить тёмные обои окна чата (4 встроенных пресета + загрузка изображения с ПК) и сгруппировать стикеры по пакам в `StickerGifPicker.tsx`.

---

## 2. Выполненные работы и архитектурные изменения
1. **Модели, настройки и SQLite-миграции (`crates/tg-core`, `crates/tg-storage`):**
   - `crates/tg-core/src/models.rs`: расширены `ChatRecord` (`is_pinned`, `is_archived`, `is_muted`, `last_message_sender`, `folder_tags`), `MessageRecord` (`media_duration_secs`, `media_size_bytes`), `MediaRecord` (`duration_secs`, `date`, `stream_url`), `StarGiftRecord` (`slug`, `sticker_doc_id`, `sticker_mime`, `model_*`, `pattern_*`, `backdrop_*`, `availability_*`, `owner_name`, `from_peer_id`, `resell_stars`), `PeerInfoDetails` (`last_seen_text`, `birthday`, `dc_id`, `dc_label`, `personal_channel_*`, `profile_music`, `pinned_message_*`, `gifts_count`), добавлена структура `UnreadChatsSummary`.
   - `crates/tg-core/src/settings.rs`: цвет акцента по умолчанию обновлён на `#8E8E93`.
   - `crates/tg-storage/src/schema.rs` и `crates/tg-storage/src/vault.rs`: добавлены безопасные `ALTER TABLE`-миграции, сортировка чатов `is_pinned DESC, updated_at DESC`, метод `unread_chats_summary` и объединение локально кэшированных файлов с синхронизированной медиа-историей в `list_chat_media`.

2. **MTProto Layer 233, миниатюры и Star Gifts (`crates/tg-daemon`):**
   - `crates/tg-daemon/Cargo.toml` и `crates/tg-daemon/src/outbound.rs`: добавлен `jiff = "0.2"` и команды `DownloadMessageThumb`, `FetchPeerGifts`.
   - `crates/tg-daemon/src/mtproto.rs`:
     - В `sync_all_dialogs_background` добавлен отдельный обход архива (`folder_id: Some(1)`) с пропуском `Dialog::Folder`, а `upsert_synced_dialog` сохраняет `is_pinned`, `is_archived`, `is_muted`, `last_message_sender`.
     - Реализованы `parse_tl_saved_star_gift`, `doc_to_music_track`, `fetch_peer_star_gifts`, `download_message_thumb_concurrent` (с `inflight_thumbs`-дедупликацией), `describe_service_action`, `ensure_non_empty_message_record`, `format_last_seen_detailed`, `format_birthday`, `dc_location_label` и расширенный `FetchChatInfo`/`FetchProfileShowcase` (включая `GetFullUser { id: InputUser::UserSelf }` для `saved_music`).
   - `crates/tg-daemon/src/ipc.rs`: добавлены `get_message_thumb_handler` (`/api/chats/{chat_id}/messages/{message_id}/thumb`), `get_peer_gifts_handler` (`/api/chats/{chat_id}/gifts`), `effective_media_mime`, защита от 0-байтных файлов и определение расширений аудио/документов в `serve_document_bytes_handler`.

3. **OLED Carbon Dark интерфейс, плееры и модалка подарков (`apps/tg-ui/src/`):**
   - Создан компонент `GiftDetailModal.tsx` с радиальным градиентом подложки, анимацией стикера через `StickerPlayer`, таблицей характеристик (`От кого`/`Владелец`, `Модель`, `Узор`, `Фон`, `Наличие`, `Цена`/`Ценность`, `Получен`) и кнопкой `ОК`.
   - Обновлены `styles/iosLiquidGlass.css` (палитра `mono` OLED по умолчанию, сдержанные графитовые баблы, значки `#E5E5EA`/`#3A3A3D`, классы обоев `.wp-obsidian`/`.wp-doodle`/`.wp-mesh`/`.wp-grid`/`.wp-custom`, `.ios-pinned-banner`, `.ios-archive-row`, `.ios-gift-grid`, `.ios-gift-ribbon`), `App.tsx` (ключ `mirage_accent_v2` со значением `mono`, подсчёт непрочитанных чатов `!c.is_archived && c.unread_count > 0`, сортировка закрепов).
   - Обновлены `IosLeftPane.tsx` (строка «Архив» и переход внутрь архива, иконки `IconPin`/`IconBellOff`, префиксы отправителей в группах, мини-теги папок), `ChatView.tsx` (баннер закреплённого сообщения, слой обоев, `poster` миниатюр на видео/кружках и защита пустых пузырей), `RoundVideoPlayer.tsx` (`220px`, `poster`, `#t=0.1`, `IntersectionObserver`, фоллбэк длительности), `VoiceNotePlayer.tsx` (`durationSecs`, размер файла), `ProfileInspector.tsx` (4 экшен-тайла, музыка профиля, личный канал, структурированный блок данных, `/thumb`-сетка медиа, рабочий список `VoiceNotePlayer` во вкладке «Голос», 3-колоночная сетка подарков), `ProfileShowcaseModal.tsx`, `StickerGifPicker.tsx` (группировка по `pack_title`), `SettingsView.tsx` (пресеты обоев и выбор файла с ПК), `QrProfileModal.tsx`, `AccountMenuPopover.tsx`, `Icons.tsx`, `types/mirage.ts`, `api/mirageClient.ts`.

---

## 3. Результаты проверок и верификации
- **Скрипт верификации (`python tools/verify_step12.py`):** `STEP 12 VERIFICATION: PASS`
  - Проверено наличие всех новых CSS-токенов, компонентов (`GiftDetailModal.tsx`, `RoundVideoPlayer.tsx`, `VoiceNotePlayer.tsx`, `ProfileInspector.tsx`, и др.), логики подсчёта непрочитанных чатов и палитры `mono` по умолчанию.
  - Гигиена UI: `0` нарушений (нет нативных чекбоксов, нестилизованных `range`, вызовов `alert()`, упоминаний `FTS5` и фейковых треков).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo test --workspace`:** **45 passed; 0 failed** (`tg-daemon`: `21 passed`, `tg-storage`: `11 passed`, `tg-core`: `9 passed`, `tg-audio`: `4 passed`), включая новые/расширенные тесты `test_unread_chats_count_and_chat_flags_migration`, `test_star_gift_parsing_colors_and_rarity`, `test_service_and_empty_bubble_fallback` и проверки `/thumb` + `/media-all` в `test_http_range_206_vault_items_and_media_upload`.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `111 modules transformed`, exit code `0`).

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite v6.4.6 production build, 111 модулей, 1.54s–1.63s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-B9lqrmlM.css`: `40.21 kB` (`gzip: 8.10 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-C6MlLcz8.js`: `704.01 kB` (`gzip: 192.22 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `17.18 MB`
  - `Mirage.exe`: `8.80 MB`
  - `my_icons/`: `10 icons copied`

---

## 5. Готовность к следующим шагам
- Снимок архитектуры `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), состояние проекта `PROJECT_STATE.md` и отчёт `reports/STEP_12_TELEGRAM_PARITY_FIX.md` полностью обновлены и готовы к фиксации в Git-коммите с сохранением локальных `.env` и `data/` в `dist_release/Mirage/`.
