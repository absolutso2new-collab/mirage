# Отчёт по Задаче №16: Паритет дизайна с официальным Telegram (альбомы `grouped_id`, ссылки `MessageEntity`, шапка/подвал/просмотры каналов), одноразовые анимации подарков, фикс протечки подарков и оптимизация до 60+ FPS

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №16 ВЫПОЛНЕНА (`STEP 16 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
1. **Сверка алгоритмов с официальными исходниками `references/tdesktop` и `references/Telegram-iOS`:** изучить `grouped_layout.cpp` (`LayoutMediaGroup` для мозаики 1–10 фото/видео), `history/view/` и `history_widget.cpp` (вёрстка постов каналов, просмотры, реакции, быстрый репост, нижняя кнопка уведомлений, правый край исходящих пузырей), а также `GiftAnimationComponent.swift` (`loopCount: 1`) и `info_peer_gifts_*`.
2. **Бэкенд-поддержка альбомов, сущностей текста и метаданных каналов (`tg-core`, `tg-storage`, `tg-daemon`):** добавить `grouped_id_str`, `views`, `forwards`, `post_author`, `media_width`, `media_height`, `entities` (`MessageEntityRecord`), `participants_count`, `can_send_messages`, TTL-кэш `peer_info_cache`, `POST /api/chats/{chat_id}/mute` (`account::UpdateNotifySettings`), строгий `from_avatar_url` в подарках (только при `s.from_id.is_some()` и `!s.name_hidden`) и backfill метаданных каналов при загрузке сохранённого окна.
3. **Одноразовые Canvas-анимации подарков, устранение протечки подарков между чатами и 60+ FPS (`StickerPlayer.tsx`, `ProfileInspector.tsx`, `ChatView.tsx`, `IosLeftPane.tsx`, `iosLiquidGlass.css`):** перевести `lottie-web` на `renderer: 'canvas'` (`dpr <= 2`) с `playMode: 'once'` на подарках, синхронно сбрасывать состояние инспектора профиля с `AbortController` и `activePeerIdRef`, убрать `backdrop-filter` со скроллящихся элементов, мемоизировать списки/ленту и исправить геометрию/группировку дат.
4. **Живой визуальный аудит на аккаунте `@<dev_user>` (строго Ghost Mode)** и сборка портативного релиза.

---

## 2. Выполненные работы и архитектурные изменения
1. **Контракты, SQLite-миграции, MTProto и IPC (`crates/tg-core`, `crates/tg-storage`, `crates/tg-daemon`):**
   - **`crates/tg-core/src/models.rs` & `ipc.rs`:** добавлена структура `MessageEntityRecord` (`entity_type`, `offset`, `length`, `url`, `user_id`, `language`, `document_id`, `document_id_str`), поля `grouped_id_str`, `views`, `forwards`, `post_author`, `media_width`, `media_height`, `entities` в `MessageRecord`, поля `participants_count` и `can_send_messages` в `ChatRecord`, а также DTO `MuteChatRequest` и `MuteChatResponse`.
   - **`crates/tg-storage/src/schema.rs` & `vault.rs`:** добавлена таблица `peer_info_cache`, безопасные `ALTER TABLE` миграции колонок `chats` и `messages`, методы `update_chat_mute`, `update_chat_peer_meta`, `upsert_peer_info_cache`, `get_peer_info_cache`, а также обновление новых полей при `ON CONFLICT(chat_id, message_id)` в `save_message`.
   - **`crates/tg-daemon/src/outbound.rs`, `mtproto.rs`, `ipc.rs`:** реализован парсер `parse_tl_entities`, определение `raw_channel_can_send` / `raw_chat_can_send`, извлечение `extract_photo_dimensions` и размеров документов, TTL-кэширование `GetFullChannel`/`GetFullChat` (600 сек.), команда `OutboundCommand::MuteChat` и маршрут `POST /api/chats/{chat_id}/mute` (под `auth_middleware` и `lock_middleware`), строгий расчёт `from_avatar_url` и автообновление `missing_channel_meta` при `?around_id=`. Ghost Mode сохранён полностью.

2. **Изоляция подарков, Canvas + 60+ FPS (`ProfileInspector.tsx`, `StickerPlayer.tsx`, `GiftCardTile.tsx`, `GiftDetailModal.tsx`, `IosLeftPane.tsx`, `iosLiquidGlass.css`):**
   - **`StickerPlayer.tsx`:** переход на `renderer: 'canvas'` (`dpr <= 2`), единый singleton `IntersectionObserver`, LRU-кэш на 120 записей, проп `playMode?: 'once' | 'loop'` с остановкой на финальном кадре и повтором по клику (`GiftCardTile` и `GiftDetailModal` используют `playMode="once"`).
   - **`ProfileInspector.tsx`:** при смене `chat.chat_id` выполняются синхронный сброс `peerInfo`/`peerGifts`/`chatMedia`/`activeTab` и отмена прежних запросов (`AbortController` + проверка `activePeerIdRef`); удалён фоллбэк на подарки владельца аккаунта для чужих чатов/каналов; вкладка `Подарки` скрывается, если `!isSelfProfile && displayGifts.length === 0`.
   - **Оптимизация рендера:** добавлены `React.memo` (`ChatListRow`, `MessagesStream`, `StickerPlayer`, `GiftCardTile`), `contain: layout style`, убран `backdrop-filter` со скроллящихся элементов, обработчик `handleScroll` переведён на `requestAnimationFrame` + debounce.

3. **Альбомы `LayoutMediaGroup`, форматированный текст и паритет каналов (`MediaAlbumGrid.tsx`, `FormattedText.tsx`, `ChatView.tsx`, `App.tsx`, `iosLiquidGlass.css`):**
   - **`MediaAlbumGrid.tsx`:** порт алгоритма `Ui::LayoutMediaGroup` (`grouped_layout.cpp`) для объединения 1–10 фото/видео с общим `grouped_id_str` в адаптивную мозаику внутри единого пузыря с подписью снизу и бейджем/длительностью видео.
   - **`FormattedText.tsx`:** точный разбор UTF-16 `MessageEntity` (`url`, `text_url` с tooltip, `mention`, `hashtag`, `bold`, `italic`, `underline`, `strike`, `code`, `pre`, `spoiler` по клику, `blockquote`, `custom_emoji`).
   - **`ChatView.tsx` & `iosLiquidGlass.css`:** в broadcast-каналах отображаются число подписчиков в шапке (`pluralizeRu`), заголовок поста, просмотры `👁`, реакции, `post_author`, кнопка быстрого репоста `↪` справа и полноширинная кнопка `ВКЛ. УВЕДОМЛЕНИЯ` / `ВЫКЛ. УВЕДОМЛЕНИЯ` при `!can_send_messages`. Выровнен правый край исходящих пузырей (`14 px` до `.ios-messages-inner`) и исправлена группировка `.ios-day-section` (`last.dayId !== dayId`), исключающая дублирование капсул дат.

---

## 3. Результаты проверок и верификации
- **Скрипт верификации (`python tools/verify_step16.py`):** `STEP 16 VERIFICATION: PASS` (проверены контракты, миграции, компоненты и UI-гигиена: `0` нарушений).
- **`cargo test --workspace`:** **52 passed; 0 failed** (`tg-daemon`: `24 passed`, `tg-storage`: `15 passed`, `tg-core`: `9 passed`, `tg-audio`: `4 passed`), включая новые тесты `test_channel_parity_and_album_entities_migration` (`tg-storage`), `test_message_entities_and_gift_from_id_strictness` и расширенный `test_ipc_chat_interactions_and_lock_guard` (`tg-daemon`, маршрут `/api/chats/{chat_id}/mute` и `423 Locked`).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `118` модулей).
- **Живой визуальный аудит на `@<dev_user>` (строго Ghost Mode, 1440×900):**
  - В ЛС `Contact A`: ровно 1 капсула даты `"Сегодня"`, правый отступ исходящих пузырей `14 px`, 80 подарков (вкл. `Spiced Wine`, `Instant Ramen`, `Whip Cupcake`) рендерятся через `<canvas>` (`0` `<svg>`) и спокойно останавливаются после 1 цикла (`GiftDetailModal` — аналогично).
  - В broadcast-канале `Public Channel`: шапка `"1 214 372 подписчика"`, 6 дневных секций (по 1 на день), 5 сгруппированных мозаичных альбомов (`MediaAlbumGrid`, вкл. 4-элементный пост с видео+фото), `48` счётчиков просмотров `👁`, `49` кликабельных ссылок, реакции, кнопки быстрого репоста `↪` и нижняя панель `ВЫКЛ. УВЕДОМЛЕНИЯ`; активная вкладка инспектора сбрасывается на `Медиа`.
  - В broadcast-канале без подарков (`Новости GTA`, `3 761 подписчик`): мозаичный 3-фото альбом, ссылки и просмотры отображаются корректно, вкладка `Подарки` скрыта (`0` карточек подарков), консольных ошибок в браузере: `0`.

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite v6.4.6 production build, 118 модулей, 1.94s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-Co3LrqYV.css`: `52.77 kB` (`gzip: 10.20 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-DWpTpTIc.js`: `772.27 kB` (`gzip: 211.97 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `18.23 MB`
  - `Mirage.exe`: `8.82 MB`
  - `my_icons/`: `10 icons copied`
  - Пользовательские `.env` и каталог `data/` сохранены.

---

## 5. Готовность к следующим шагам
- Обновлены [PROJECT_STATE.md](PROJECT_STATE.md), [PROJECT_SNAPSHOT.md](docs/PROJECT_SNAPSHOT.md), скрипт [verify_step16.py](tools/verify_step16.py) и отчёт [STEP_16_TELEGRAM_PARITY_ALBUMS_PERF.md](reports/STEP_16_TELEGRAM_PARITY_ALBUMS_PERF.md).
- Служебные каталоги `references/`, `data/`, `dist_release/` и файл `.env` исключены из индекса Git и готовы к чистой фиксации коммитом.
