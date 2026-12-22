# Отчёт по Задаче №15: Анализ официальных исходников `Telegram-iOS` и `tdesktop`, реальный рендер подарков (`Model` + `Pattern`), память позиции скролла, кнопка «В самый низ» и полировка UI/UX

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №15 ВЫПОЛНЕНА (`STEP 15 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
1. **Поверхностный клон и аудит официальных исходников (`references/Telegram-iOS/`, `references/tdesktop/`):** изучить архитектуру рендера подарков Telegram Stars (`StarGift.sticker`, `Model`, `Pattern`, `Backdrop`), Liquid Glass, сохранение/восстановление позиции чтения чата, кнопку перехода к концу ленты (`↓`) и группировку сообщений; зафиксировать инженерную выжимку в `docs/TELEGRAM_OFFICIAL_REFERENCE.md`.
2. **Устранить заглушку `🎁` на всех подарках (`Spiced Wine`, `Instant Ramen`, `Whip Cupcake`, обычные `#1615`, `#7525`, `#2756`, `#2958`) и реализовать узор `Pattern`:** найти точную причину падения загрузки `.tgs`, обеспечить передачу 64-bit `document.id` без округления в JavaScript, кэшировать `Pattern.document` и автообновлять устаревшие `file_reference` при `FILE_REFERENCE_EXPIRED`, а также отрисовать фон `Backdrop` + тонированный узор `Pattern` + анимированный `.tgs`/`.webp` + диагональную ленту + аватар отправителя.
3. **Персистентная позиция скролла и полный прыжок в конец чата (`↓`):** сохранять якорное сообщение и смещение для каждого чата в SQLite и `localStorage`, открывать чат в месте остановки через `?around_id=` / `?after_id=` и `useLayoutEffect`, а по клику на `↓` загружать свежий хвост истории и мгновенно доматывать до самого конца.
4. **Полировка UX/UI по эталонам `tdesktop` / `Telegram-iOS`:** уточнённая группировка баблов (`<= 600` сек., разрыв при смене даты), липкие капсулы дат, кликабельная шапка репоста из каналов/групп и отключение мешающего `overflow-anchor`.

---

## 2. Выполненные работы и архитектурные изменения
1. **Официальный референс и диагностика первопричины `🎁` (`docs/TELEGRAM_OFFICIAL_REFERENCE.md`):**
   - Клонированы shallow-срезы `TelegramMessenger/Telegram-iOS` и `telegramdesktop/tdesktop` в gitignored `references/` (`/` исключены из Git через `.gitignore`).
   - В живой БД `doc_meta` зафиксированы 64-bit `document.id` (например `5224509179334529299`), превышающие `Number.MAX_SAFE_INTEGER` (`9007199254740991`): при разборе JSON в JS младшие биты округлялись, что давало `404` на `/api/documents/{id}` и откат `StickerPlayer` в `🎁`.
   - Зафиксированы точные TL-конструкторы Layer 233 (`starGift#313a9547`, `starGiftAttributePattern#4e7085ea`, `starGiftAttributeBackdrop#9f2504e4`, `starGiftBackground#aff56398`, `messageFwdHeader#4e4df4bb`), координаты `PatternBgPoints` (`18` нормализованных точек в `tdesktop/Telegram/SourceFiles/ui/top_background_gradient.cpp`) и логика `ChatMemento` / `cornerButtonsDownShown`.

2. **Бэкенд: точные 64-bit URL/ID, `Pattern`, `FILE_REFERENCE` retry, `fwd_from_*` и `chat_scroll_state` (`tg-core`, `tg-storage`, `tg-daemon`):**
   - **`crates/tg-core/src/models.rs` & `ipc.rs`:** добавлены `deserialize_i64_or_string`, `deserialize_opt_i64_or_string`, структура `ChatScrollState`, поля прокрутки в `ChatRecord`, строковые `sticker_doc_id_str`, `sticker_url`, `pattern_doc_id`, `pattern_doc_id_str`, `pattern_url`, `backdrop_text_color`, `from_avatar_url` в `StarGiftRecord`, `document_id_str`/`full_url` в `StickerItem`/`GifItem`, `custom_emoji_id_str`/`custom_emoji_url` в `MessageReactionRecord`, `fwd_from_name`/`fwd_from_chat_id`/`fwd_from_msg_id` в `MessageRecord`, а также `SaveScrollStateRequest` и `has_more_older`/`has_more_newer` в `MessagesPageResponse`.
   - **`crates/tg-storage/src/schema.rs` & `vault.rs`:** создана таблица `chat_scroll_state`, добавлена безопасная миграция `ALTER TABLE messages ADD COLUMN fwd_from_*`, реализованы `save_chat_scroll_state`, `get_chat_scroll_state`, `list_messages_around`, `list_messages_after` и JOIN состояния прокрутки в `list_chats`/`get_chat`.
   - **`crates/tg-daemon/src/mtproto.rs` & `ipc.rs`:** `parse_tl_saved_star_gift` теперь кэширует `Pattern.document` и извлекает `backdrop_text_color` и `from_avatar_url`; `grammers_message_to_record` парсит `fwd_from_*`; `download_document_concurrent` пишет `tracing::warn!` при ошибках и вызывает `refresh_expired_document_meta` (`GetCustomEmojiDocuments` / повторный `fetch_peer_star_gifts`) при `FILE_REFERENCE` / отсутствии кэша. В `ipc.rs` добавлены `GET/PUT /api/chats/{chat_id}/scroll-state` (под `auth_middleware` и `lock_middleware` -> `423 Locked`) и обработчики `?around_id=` / `?after_id=`. Ghost Mode сохранён полностью.

3. **Фронтенд: узор `Pattern`, живые `.tgs` подарков, память скролла, полный прыжок `↓` и полировка ленты (`apps/tg-ui/src/`):**
   - **`GiftBackdropPattern.tsx` & `GiftCardTile.tsx` & `GiftDetailModal.tsx` & `ProfileInspector.tsx` & `ProfileShowcaseModal.tsx` & `StickerGifPicker.tsx`:** выделена единая карточка `GiftCardTile`, использующая точные `sticker_url` / `pattern_url` / `document_id_str`, `radial-gradient` фона `Backdrop`, Canvas-слой `GiftBackdropPattern` (растеризация первого кадра `.tgs`/`.webp` с `globalCompositeOperation = 'source-in'` в `backdrop_pattern_color` по 18 координатам `tdesktop`), наклонную ленточку `+42deg` и аватар отправителя.
   - **`App.tsx` & `ChatView.tsx` & `api/mirageClient.ts` & `types/mirage.ts` & `styles/iosLiquidGlass.css`:** реализованы `mirage_scroll_positions_v1` + `GET/PUT /scroll-state`, двунаправленная подгрузка (`listMessagesAround` / `listMessagesAfter`), синхронное восстановление скролла в `useLayoutEffect` по разнице `getBoundingClientRect()` с rAF-защитой `startScrollSettleGuard`, а также `jumpToBottomImmediate` для `↓` и отправки сообщений (сброс активного upward-запроса, догрузка свежего хвоста при `hasMoreNewer`, мгновенный `scrollTop = scrollHeight` и `overflow-anchor: none`). Добавлены группировка баблов (`group-first`, `group-mid`, `group-last`, `group-single`), липкие даты `position: sticky`, кликабельный репост `.ios-fwd-header` и рендер кастомных эмодзи.

---

## 3. Результаты проверок и верификации
- **Скрипт верификации (`python tools/verify_step15.py`):** `STEP 15 VERIFICATION: PASS` (проверено соответствие UI-гигиены: `0` нарушений).
- **`cargo test --workspace`:** **50 passed; 0 failed** (`tg-daemon`: `23 passed`, `tg-storage`: `14 passed`, `tg-core`: `9 passed`, `tg-audio`: `4 passed`), включая новые тесты `test_chat_scroll_state_and_list_messages_around` (`tg-storage`), расширенные `test_star_gift_parsing_colors_and_rarity` и `test_ipc_chat_interactions_and_lock_guard` (`tg-daemon`, проверены `/scroll-state`, `?around_id=`, `?after_id=` и `423 Locked`).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `116 modules transformed`).
- **Визуальная проверка в браузерном стенде:** подтверждено отображение реальных SVG Lottie-подарков и 18-точечного узора `Pattern` без fallback-заглушек `🎁` при точных 64-bit ID (`5224509179334529299` / `5224509179334529777`), сохранение позиции скролла после переключения чатов и `reload`, а также мгновенный доскролл до последнего сообщения #90 по клику на `↓`.

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite v6.4.6 production build, 116 модулей, 1.95s / 1.81s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-DA9OzFjN.css`: `49.69 kB` (`gzip: 9.61 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-IhHdlZFJ.js`: `751.71 kB` (`gzip: 205.60 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `18.09 MB` (`18971648` байт)
  - `Mirage.exe`: `8.81 MB` (`9241088` байт)
  - `my_icons/`: `10 icons copied`
  - Пользовательские `.env` (`82` байт) и каталог `data/` сохранены.

---

## 5. Готовность к следующим шагам
- Обновлены [PROJECT_STATE.md](PROJECT_STATE.md), [PROJECT_SNAPSHOT.md](docs/PROJECT_SNAPSHOT.md), [TELEGRAM_OFFICIAL_REFERENCE.md](docs/TELEGRAM_OFFICIAL_REFERENCE.md), скрипт [verify_step15.py](tools/verify_step15.py) и отчёт [STEP_15_OFFICIAL_TG_REF_GIFTS_SCROLL.md](reports/STEP_15_OFFICIAL_TG_REF_GIFTS_SCROLL.md).
- Папки `references/`, `data/`, `dist_release/` и файл `.env` исключены из индекса Git и готовы к безопасной фиксации коммитом.
