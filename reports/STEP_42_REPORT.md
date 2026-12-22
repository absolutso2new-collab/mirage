# Отчёт по Этапу 42: Ghost Mode/Read Receipts, SoundPreviewManager, глобальный поиск MTProto, скролл 60/120 FPS

## 1. Статус и краткое резюме
Реализованы все 4 блока промта (`Ghost Mode / Read Receipts`, `SoundPreviewManager`, глобальный поиск MTProto, скролл 60/120 FPS), пройдены автотесты, линтеры, `verify_step42` и пересобран итоговый портативный релиз (`dist_release/Mirage/` и `dist_release/Mirage_Portable.zip`). Живая проверка через авторизованный UI/аккаунт НЕ выполнялась — см. раздел 3.

## 2. Реализованные изменения
- **Ghost Mode:** `GhostModeConfig` (`ghost_mode_enabled`, `dont_listen_voice`, `send_read_after_reply`, алиасы, `is_ghost_active`); `GhostPolicy` (+`should_send_read_contents/story_views/read_after_reply`); колонки `read_inbox_max_id`, `media_unread`; `update_chat_read_inbox`, `mark_messages_contents_read`; роутинг `messages::` vs `channels::` ReadHistory/ReadMessageContents; обработка `ReadMessagesContents`/`ChannelReadMessagesContents`; `POST /api/chats/{id}/read` (`force`, `max_id_str`, `blocked_by_ghost`), `POST /api/chats/{id}/read-contents`; SSE `MessagesContentsRead`. UI: мастер-тумблер и гранулярные флаги, чтение по реально видимому `max_id` с дебаунсом 400 мс, фиксация только после `read_in_telegram`, не сбрасывается `unread` при Ghost ON, точка непрослушанного ГС/кружка, пункт ПКМ «Пометить прочитанным».
- **Звуки:** единый MCI-поток (`MciCommand`) в Tauri, `preview_sound_file`/`stop_sound_preview`; синглтон `soundPreviewManager.ts` (toggle, generation-токен, без loop), остановка при смене раздела/unmount/Esc/visibilitychange/тумблерах.
- **Глобальный поиск:** `peer_directory`, `parse_contacts_found`, `OutboundCommand::SearchGlobal/JoinChannel`, `GET /api/search/global` (TTL 150 с, FLOOD_WAIT, отмена in-flight, порог 3 символов), `POST /api/chats/{id}/join`; UI: 3 секции, debounce 350 мс + AbortController, виртуализация, `previewChat`, кнопка «Подписаться/Присоединиться»; retry через username вместо немого `Ok(0)`.
- **Скролл:** виртуализированный поиск, `SearchResultItem`/`AlbumCell`/`ProgressivePhoto`/`GifVideoLoop` в `React.memo`, оценка высоты альбома через `computeGroupedLayout`, passive scroll + 250 мс debounce, снапшот без `getBoundingClientRect`-циклов, `decoding="async"`, `.tgs`→`lottie/{id}.json` (в т.ч. из `media_vault`), 100 мс задержка старта Lottie, снятие тяжёлых `box-shadow`/`filter` в CSS.

## 3. Живая проверка
Не выполнялась: нет автоматизированного доступа к авторизованному UI/аккаунту. Не измерялись Long Tasks, не проверялись реальные ReadHistory/ГС/поиск каналов. Покрыто unit-тестами (роутинг, парсинг `contacts.found`, GhostPolicy, vault, ipc read/read-contents/search).

## 4. Верификация
- `cargo test --workspace`: **116 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 20, `tg-daemon`: 65, `tg-storage`: 26)
- `cargo test --manifest-path apps/tg-ui/src-tauri/Cargo.toml --lib`: **10 passed; 0 failed**
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**
- `npm --prefix apps/tg-ui run lint`: **0 errors** (`eslint src`)
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `166` modules)
- `python tools/snapshot.py`: OK (`docs/PROJECT_SNAPSHOT.md`, 4966 lines)
- `python tools/verify_step42.py`: **STEP 42 VERIFICATION: PASS**
- `python tools/build_release.py`: `[SUCCESS] Portable release assembled successfully in dist_release/Mirage/!` (`tg-daemon.exe`: `23.12 MB`, `Mirage.exe`: `16.70 MB`, `my_icons/`: `10` иконок, `Mirage_Portable.zip`: `18.75 MB`, `Verified Portable ZIP integrity & privacy (0 leaks, clean bundle)`, `.env` и `dist_release/Mirage/data/` сохранены)

## 5. Файлы
- **Rust:** `crates/tg-core/src/{settings,models,ipc}.rs`, `crates/tg-storage/src/{schema,vault,lib}.rs`, `crates/tg-daemon/src/{interceptor,tray,outbound,mtproto,ipc}.rs`, `apps/tg-ui/src-tauri/src/lib.rs`
- **UI:** `apps/tg-ui/src/{App.tsx,api/mediaCache.ts,api/mirageClient.ts,types/mirage.ts,utils/soundPreviewManager.ts,styles/iosLiquidGlass.css}`, `apps/tg-ui/src/components/{ChatView,IosLeftPane,SettingsView,VoiceNotePlayer,RoundVideoPlayer,MediaAlbumGrid,StickerPlayer,MediaSendModal,QrProfileModal,StoryArchiveModal}.tsx`
- **Документация, снапшот и скрипты:** `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`, `reports/STEP_42_REPORT.md`, `tools/verify_step42.py`
