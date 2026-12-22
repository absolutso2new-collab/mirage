# Отчёт по Задаче №14: Ежедневный комфорт в чатах — `Ctrl+V` отправка с предпросмотром, ПКМ-меню (редактирование, пересылка, закреп, реакции) и бесконечный скролл истории вверх

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №14 ВЫПОЛНЕНА (`STEP 14 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
1. **Контракты и хранение реакций (`crates/tg-core`, `crates/tg-storage`):** добавить `MessageReactionRecord`, поле `MessageRecord::reactions`, безопасную `ALTER TABLE`-миграцию `reactions_json TEXT` для сохранения боевой БД `data/mirage.db`, а также DTO для редактирования, пересылки, закрепления/открепления, реакций, пагинации (`MessagesPageResponse`) и `SendMediaRequest` (`caption`, `reply_to_id`, `compress`).
2. **MTProto и защищённые IPC-маршруты (`crates/tg-daemon`):** реализовать `EditMessage`, `ForwardMessages` (строго без `mark_as_read`), `PinMessage`, `SendReaction` (`ReactionEmoji` и `ReactionCustomEmoji`), парсинг `tl::types::MessageReactions`, live-обновления `Update::MessageReactions`/`UpdatePinnedMessages`, подгрузку старой истории `FetchOlderHistory` (`iter_messages().offset_id(...)`), корректную отправку фото сжатo (`InputMessage::photo`) / без сжатия (`InputMessage::document`), новые маршруты и `GET /api/chats/{chat_id}/messages?before_id=...`.
3. **Фронтенд в стиле OLED Carbon Dark + Liquid Glass (`apps/tg-ui/src/`):**
   - `Ctrl+V` (глобально и в композере) + многофайловый Drag&Drop -> модалка предпросмотра `MediaSendModal.tsx` с `URL.revokeObjectURL` cleanup, `GlassSwitch` «Сжать изображения» и подписью.
   - Парящее контекстное меню `.lg-context-menu` (`MessageContextMenu.tsx`, `z-index: 75`) с полоской быстрых реакций (`❤️ 🔥 👍 😂 👎 😭 🎉`), пунктами «Ответить», «Редактировать» (композер переходит в режим правки), «Переслать» (`ForwardModal.tsx`), «Закрепить / Открепить», «Копировать текст», «Выбрать», «Удалить» и рендером капсул реакций `.ios-reaction-pill` под сообщениями.
   - Бесконечный скролл истории вверх при `scrollTop < 140` с сохранением позиции скролла в `useLayoutEffect` и обновлением `messagesCacheRef`.

---

## 2. Выполненные работы и архитектурные изменения
1. **Модели, DTO и SQLite-хранилище (`crates/tg-core`, `crates/tg-storage`):**
   - `crates/tg-core/src/models.rs`: добавлен `MessageReactionRecord { emoji, custom_emoji_id, count, chosen }` и `reactions: Vec<MessageReactionRecord>` в `MessageRecord`.
   - `crates/tg-core/src/ipc.rs`: добавлены `EditMessageRequest`, `ForwardMessagesRequest`, `ForwardMessagesResponse`, `PinMessageRequest`, `SendReactionRequest`, `SendMediaRequest`, `MessagesPageResponse`, а также SSE-события `DaemonPushEvent::MessageReactionsUpdated` и `MessagePinned`.
   - `crates/tg-storage/src/schema.rs`: безопасная `ALTER TABLE messages ADD COLUMN reactions_json TEXT NOT NULL DEFAULT '[]'`.
   - `crates/tg-storage/src/vault.rs`: чтение/запись `reactions_json` во всех выборках `messages` и `list_vault_items`, методы `update_message_reactions` и `update_message_text`.

2. **MTProto и REST IPC (`crates/tg-daemon`):**
   - `crates/tg-daemon/src/outbound.rs`: добавлены варианты `EditMessage`, `ForwardMessages`, `PinMessage`, `SendReaction`, `FetchOlderHistory`.
   - `crates/tg-daemon/src/mtproto.rs`: реализованы `parse_tl_reactions`, `handle_raw_update` (`Update::MessageReactions`, `Update::PinnedMessages`, `Update::PinnedChannelMessages`) и обработчики всех новых MTProto-команд с сохранением Ghost Mode (без `mark_as_read` и `UpdateStatus`).
   - `crates/tg-daemon/src/ipc.rs`: зарегистрированы `PATCH /api/chats/{chat_id}/messages/{message_id}`, `POST /api/chats/{chat_id}/messages/forward`, `POST /api/chats/{chat_id}/messages/{message_id}/pin`, `POST /api/chats/{chat_id}/messages/{message_id}/reaction`, поддержан `before_id` + `has_more` в `list_messages_handler`, `compress` / `reply_to_id` в `upload_media_handler` и общий хелпер `apply_reaction_toggle`. Все маршруты закрыты `auth_middleware` и `lock_middleware` (`423 Locked`).

3. **Интерфейс (`apps/tg-ui/src/`):**
   - `types/mirage.ts`, `api/mirageClient.ts`, `components/Icons.tsx`: добавлены типы реакций/пагинации, методы `editMessage`, `forwardMessages`, `pinMessage`, `sendReaction`, `listMessagesBefore`, `sendMedia` и иконка `IconForward`.
   - `components/MediaSendModal.tsx`: предпросмотр фото/документов (1 или сетка нескольких файлов, удаление/добавление, безопасная очистка `URL.revokeObjectURL`), `GlassSwitch` «Сжать изображения», подпись по `Enter` и отмена по `Esc`.
   - `components/MessageContextMenu.tsx` & `components/ForwardModal.tsx`: контекстное меню `.lg-context-menu` (`z-index: 75`) с автозажимом в границах экрана, анимацией быстрых реакций, полным списком действий и модалкой пересылки с поиском чатов и реальными аватарками.
   - `components/ChatView.tsx`, `App.tsx`, `styles/iosLiquidGlass.css`: глобальный перехват `Ctrl+V` и многофайловый Drag&Drop, режим редактирования сообщения в композере, кликабельные капсулы реакций `.ios-reaction-pill` с оптимистичным обновлением, живой обработкой SSE и бесконечный скролл вверх (`scrollTop < 140` + `el.scrollHeight - prevScrollHeightRef.current`).

---

## 3. Результаты проверок и верификации
- **Скрипт верификации (`python tools/verify_step14.py`):** `STEP 14 VERIFICATION: PASS`
  - Гигиена UI: `0` нарушений (без нативных чекбоксов, нестилизованных `range`, `alert()`, упоминаний `FTS5`).
- **`cargo test --workspace`:** **49 passed; 0 failed** (`tg-daemon`: `23 passed`, `tg-storage`: `13 passed`, `tg-core`: `9 passed`, `tg-audio`: `4 passed`), включая новые тесты `test_reactions_migration_roundtrip_and_list_messages_before` (`tg-storage`) и `test_ipc_chat_interactions_and_lock_guard` (`tg-daemon`, включая проверку `423 Locked` на всех новых маршрутах).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `114 modules transformed`, exit code `0`).

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite v6.4.6 production build, 114 модулей, 1.67s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-DtEbzx9H.css`: `48.05 kB` (`gzip: 9.38 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-vw-ZZbBd.js`: `736.38 kB` (`gzip: 200.63 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `17.91 MB`
  - `Mirage.exe`: `8.81 MB`
  - `my_icons/`: `10 icons copied`

---

## 5. Готовность к следующим шагам
- Обновлены `PROJECT_STATE.md`, снимок `docs/PROJECT_SNAPSHOT.md`, скрипт верификации `tools/verify_step14.py` и отчёт `reports/STEP_14_CHAT_INTERACTIONS.md`.
- Локальные файлы `.env` и `data/` в `dist_release/Mirage/` полностью сохранены; изменения готовы и зафиксированы в Git.
