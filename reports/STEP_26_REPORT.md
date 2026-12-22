# Отчёт по Этапу 26: Хвостовая история чатов и центр-якорь, фикс скролла вверх, галочки `✓`/`✓✓`, плейлист профиля, живой статус, обложки, чистый звук видео и оптимизация под 240+ FPS

## 1. Цель этапа
Отработать все замечания пользователя по итогам живого тестирования сборки после Этапа 25:
1. Убрать загрузку истории чатов «сверху вниз»: чат должен мгновенно открываться на последнем сообщении (до 200–500 текстовых сообщений в памяти/SQLite, а фото/GIF догружаются лениво по мере видимости), подгружая раннюю историю вверх по мере прокрутки, и восстанавливать позицию в центре переписки (с подгрузкой вверх и вниз) при перезапуске, если пользователь остановился в середине чата.
2. Починить блокировку прокрутки вверх после установки фиолетовой темы / открытия чата.
3. Исправить устаревший аватар в Настройках («Профиль и аккаунт» рядом с QR-кодом).
4. Отображать обложки треков в профилях других пользователей (не только в своём).
5. Добавить прокрутку горизонтальных полос (паки эмодзи/стикеров в панели, вкладки «Подарки / Медиа / Файлы / Ссылки / Музыка / Голос» в профиле и карточки тем) как колёсиком мыши, так и перетаскиванием зажатой ЛКМ.
6. Добавить модальное окно плейлиста профиля («Ваш плейлист» / «Плейлист пользователя») при клике на трек в профиле — со всеми сохранёнными треками профиля, длительностью и размером файла, как в официальном Telegram.
7. Исправить галочки прочтения исходящих сообщений: показывать одну галочку `✓`, пока собеседник не прочитал сообщение, и две `✓✓` после прочтения.
8. Исправить точное отображение статуса «в сети» / «был(а) N минут назад» в реальном времени и убрать зелёный индикатор «в сети» у служебного аккаунта `Telegram` (`777000`).
9. Улучшить совместимость VoIP-сигналинга с официальным `tgcalls` (зависание на «обмен ключами шифрования...»).
10. Устранить лагание/заикание звука при открытии видео.
11. Глубоко оптимизировать интерфейс под 240+ FPS и минимальное потребление CPU, GPU и ОЗУ — особенно при открытии и выборе эмодзи/стикеров/GIF.

## 2. Выполненные изменения

### Хвостовая история чата, восстановление центрального якоря и фикс блокировки скролла вверх
- **`crates/tg-daemon/src/mtproto.rs`** (фикс корневой причины телепортации/пролистывания сверху вниз, подтверждённый живым логом `scroll_diag.log` на `dist_release/Mirage`):
  - `client.stream_updates` переведён с `catch_up: true` на `catch_up: false` с вызовом `updates_stream.sync_update_state().await` при старте, каждые 60 с и при завершении/переподключении — устранено проигрывание тысяч старых сообщений с застрявшего `pts` (ID `628158..629433`) как живых `DaemonPushEvent::NewMessage` через 1–2 с после открытия чата.
  - В `handle_new_message` добавлена защита `is_stale_historical_update(prev_last_msg_id, message_id)` + unit-тест `test_step26_stale_historical_update_guard`: исторические дубликаты тихо сохраняются в SQLite без накрутки `unread_count`, без рассылки `NewMessage`/`ChatUpdated` и без автоскачивания медиа.
- **`apps/tg-ui/src/App.tsx`**, **`ChatView.tsx`**, **`utils/scrollDiag.ts`**, **`src-tauri/src/lib.rs`**:
  - В `App.tsx` добавлена хронологическая защита `mergeLiveIncomingMessage` (отсекает сообщения старше окна и сохраняет строгую сортировку вместо слепого `[...prev, msg]`), кэш переведён на `mirage_recent_msgs_cache_v3` (сброс отравленного кэша старых ID) и добавлена проверка свежести хвоста против `chatMeta.last_message_id`.
  - В `ChatView.tsx` отключён конфликтующий `virtualizer.shouldAdjustScrollPositionOnItemSizeChange` при фиксации внизу (`stickToBottomRef && !userScrolledUpRef && !hasMoreNewer`), а диагностическое логирование (`scrollDiag.ts` + Tauri-команда `append_scroll_diag`) переведено в opt-in режим (`localStorage.mirage_scroll_diag === '1'`) для 0% оверхеда.
- **`crates/tg-daemon/src/ipc.rs`**: повышен лимит выдачи `list_messages_handler` с `200` до `500` сообщений для мгновенного чтения глубокого хвоста из локального SQLite.
- **`apps/tg-ui/src/App.tsx`**:
  - Stage 1 (SQLite) загружает до `200` последних сообщений мгновенно, Stage 2 (тихая MTProto-сверка) — `60` последних; LRU-кэш расширен до `120` чатов × `500` сообщений в RAM и `45` чатов × `120` сообщений в `localStorage`.
  - Восстановление осознанного центрального якоря (`resolveInitialScrollTarget`) работает между перезапусками через `listMessagesAround(chatId, anchorId, 80)` (40 вверх + 40 вниз, с активными `hasMoreOlder` и `hasMoreNewer`).
- **`apps/tg-ui/src/components/ChatView.tsx`** и **`CustomScrollbar.tsx`**:
  - Исправлена причина блокировки скролла вверх и резкой телепортации наверх через 1–2 секунды после входа в чат:
    1. Убрано ложное срабатывание `deltaTop < -1` в `handleScroll` при измерении строк виртуализатором (`userScrolledUpRef` теперь ставится **только** от реального действия пользователя: колесо мыши вверх, перетаскивание `CustomScrollbar`, `touchmove`, `PageUp`/`ArrowUp`/`Home`).
    2. В `useLayoutEffect` при активной фиксации внизу (`stickToBottomRef && !userScrolledUpRef && !hasMoreNewer`) лента гарантированно остаётся приклеенной к последнему сообщению даже когда Stage 2 MTProto подгружает 50+ более ранних сообщений сверху с тем же `latestMsgId`.
    3. Ключ сохранения скролла обновлён на `mirage_scroll_positions_v3` без чтения устаревших битых якорей `scroll_at_bottom` из прошлых версий SQLite.
  - `computeScrollSnapshot` сохраняет `at_bottom: false` только при осознанном скролле вверх `> 240px` и выбирает центральное видимое сообщение; само сохранение отложено до события `scrollend` (с фоллбэком для окружений без `onscrollend`).
  - Запрос метаданных `listMedia` переведён с перебора от `messages[0]` (сверху вниз) на обход **только видимых строк виртуализатора снизу вверх** (`for (let i = endIdx; i >= startIdx; i--)`) — устранена иллюзия загрузки переписки сверху вниз.

### Галочки прочтения `✓` vs `✓✓`, живой статус и исключение `Telegram` (`777000`)
- **`crates/tg-core/src/models.rs`**, **`crates/tg-core/src/ipc.rs`**, **`crates/tg-storage/src/vault.rs`**:
  - Добавлены поля `read_outbox_max_id`, `status_was_online_at`, `status_online_expires_at` в `ChatRecord` (и `PeerInfoDetails` / `DaemonPushEvent::UserStatusUpdated`), с сохранением в `peer_status_json` и монотонным обновлением `Vault::update_chat_read_outbox` + `update_user_status_meta_with_ts`.
  - Служебные аккаунты `777000`, `42777`, `333000` санитизируются прямо в `map_chat_row` и `update_user_status_meta_with_ts` (`is_online = false`, `last_seen_text = "служебные уведомления"`).
- **`crates/tg-daemon/src/mtproto.rs`**:
  - Извлекается `d.read_outbox_max_id` при синхронизации диалогов и обрабатываются живые `Update::ReadHistoryOutbox` / `Update::ReadChannelOutbox` (строгий Ghost Mode сохранён: никаких исходящих `ReadHistory` / `UpdateStatus`).
  - Добавлены `is_service_peer_id` и `extract_user_status_timestamps` в `upsert_synced_dialog`, `FetchChatInfo` и `Update::UserStatus`.
- **`apps/tg-ui/src/utils/presenceStatus.ts`**, **`ChatView.tsx`**, **`IosLeftPane.tsx`**, **`ProfileInspector.tsx`**:
  - Единая функция `computeLivePresence` + лёгкий 30-секундный таймер `usePresenceClock` (тикает только при видимом окне) автоматически переводят истёкший `online_expires_at` в «был(а) только что» -> «был(а) 4 минуты назад» и гарантируют отсутствие зелёной точки у `Telegram` (`777000`) и ботов.
  - В пузырях `ChatView` и строках `IosLeftPane` рендерится `<IconDoubleCheck />` только при `isSaved || msg.message_id <= chat.read_outbox_max_id`, иначе `<IconCheck />`.

### Плейлист профиля «Ваш плейлист», обложки треков, аватар в Настройках и drag-скролл полос
- **`crates/tg-core/src/models.rs`**, **`outbound.rs`**, **`mtproto.rs`**, **`ipc.rs`**:
  - Добавлено поле `MusicTrack.size_bytes`, команда `OutboundCommand::FetchPeerSavedMusic` (`tl::functions::users::GetSavedMusic`) и маршрут `GET /api/chats/{chat_id}/music`; при получении `saved_music` и треков плейлиста автоматически запускается фоновая загрузка обложек `download_document_thumb_concurrent`.
  - `get_profile_avatar_handler` и `SettingsView.tsx` переведены на актуальный `photo_id_str` пользователя (исправлен устаревший аватар рядом с QR).
- **`apps/tg-ui/src/components/ProfileMusicPlaylistModal.tsx`** и **`ProfileInspector.tsx`**:
  - Создано модальное окно плейлиста на базе нативного `<dialog closedby="any">` (`showModal()` + фоллбэк клика вне области диалога) со списком всех треков профиля, обложками, длительностью, размером (`MM:SS, 796.6 KB`) и мгновенным запуском в плеере.
  - В `ProfileInspector.tsx` убран `negativeOn404` у обложки трека и добавлен кэшируемый фоллбэк обложек через iTunes Search API (`lookupFallbackAlbumArt`, кэш `mirage_album_art_v1`) с расчётом доминантного цвета подложки для профилей других пользователей.
- **`apps/tg-ui/src/utils/useHorizontalDragScroll.ts`**, **`StickerGifPicker.tsx`**, **`ProfileInspector.tsx`**, **`ChatThemeWallpaperDrawer.tsx`**:
  - Реализован универсальный хук горизонтального скролла колёсиком (`passive: false`) и перетаскиванием ЛКМ (с порогом `5px`, не ломающим обычные клики) и подключён ко всем горизонтальным полосам паков эмодзи/стикеров, вкладок профиля и карточек тем.

### VoIP-сигналинг, чистый звук видео и оптимизация под 240+ FPS / минимум CPU-RAM-GPU
- **`crates/tg-daemon/src/calls.rs`**, **`mtproto.rs`**, **`apps/tg-ui/src/calls/webrtcCallEngine.ts`**:
  - Основное смещение AES-256-IGE сигналинга переведено на официальный `tgcalls::EncryptedConnection::Type::Signaling` (`x = 128` исходящий / `136` входящий с фоллбэком `0` / `8`), добавлен парсер `extract_balanced_json_slice` для пакетов без 4-байтного `payload_len`, список версий протокола обновлён под JSON WebRTC v2 (`4.1.2`..`3.0.0`), а в `webrtcCallEngine.ts` добавлена отправка/обработка `NegotiateChannels` (`exchangeId`, `contents` Opus).
  - *Примечание по совместимости:* полная 100% совместимость со всеми версиями официального Telegram Desktop/iOS (который использует нативную C++ библиотеку `libtgcalls`) на уровне P2P-транспорта требует нативного биндинга `libtgcalls`, при этом наш Rust+WebRTC мост теперь корректно шифрует/расшифровывает и парсит `tgcalls`-сигналинг.
- **Звук при открытии видео (`ipc.rs`, `MediaLightbox.tsx`, `ChatView.tsx`):**
  - В `stream_file_with_range` буфер чтения и канал увеличены с `64 KB` × `4` (256 KB) до `256 KB` × `16` (4 MB read-ahead) — устранены HTTP Range просадки при декодировании видео/аудио.
  - `pauseOtherMediaElements` автоматически ставит на паузу встроенные `<video>` и прочие `<audio>` при открытии видео в лайтбоксе или запуске другого ролика (устранено наложение двух аудиопотоков и заикание звука), а событие `mirage:media-focus` приостанавливает фоновые анимации стикеров на время воспроизведения видео.
- **240+ FPS и низкое потребление CPU/GPU/RAM (`StickerPlayer.tsx`, `StickerGifPicker.tsx`, `mediaCache.ts`, `App.tsx`, `iosLiquidGlass.css`):**
  - `StickerPlayer.tsx`: Lottie переведён с `renderer: 'svg'` на аппаратно-лёгкий `renderer: 'canvas'`, для `.webm` стикеров строго учитывается `hoverPlay` (не крутятся в фоне десятками одновременно), все анимации ставятся на паузу при `document.hidden` и `mirage:media-focus`, кэш ограничен `120` элементами (`trimStickerAssetCache`).
  - `StickerGifPicker.tsx`: все ячейки делят один общий `IntersectionObserver` (`PICKER_CELL_IO`), эмодзи и стикеры рендерятся в статичном первом кадре и анимируются только при наведении (`hoverPlay`), GIF-плитки показывают лёгкий постер `<CachedImg>` и запускают `<video>` только при наведении мыши (1 декодер вместо 30!), добавлена прогрессивная подгрузка паков (`visiblePackCount`).
  - `mediaCache.ts` и `App.tsx`: уменьшены лимиты RAM-кэша (`MAX_OBJECT_URLS = 600`, `MAX_BYTES_ENTRIES = 120`, лимит `32 MB`), убраны лишние перерендеры при опросе `getStatus`, добавлена тихая авто-очистка ОЗУ (`trimMediaRamCaches`, `trimStickerAssetCache`, `apiClient.trimRam()`) при сворачивании окна и каждые 5 минут простоя.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 предупреждений**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml -- -D warnings`: **0 предупреждений**.
- `cargo test --workspace`: **72 passed; 0 failed** (`tg-audio`: 4, `tg-core`: 13, `tg-storage`: 23 — включая `test_step26_read_outbox_status_timestamps_and_service_peer`, `tg-daemon`: 32 — включая `test_step26_extract_balanced_json_tgcalls_signaling` и `test_step26_stale_historical_update_guard`).
- `npm run build` (`apps/tg-ui`): **0 ошибок** (`tsc --noEmit && vite build`, `147` модулей).
- `python tools/verify_step26.py`: **30/30 проверок — STEP 26 VERIFICATION: PASS**.
- Живой тест на `dist_release\Mirage\Mirage.exe` (`scroll_diag.log`): **792 строки телепортации -> 15 чистых строк**, мгновенное открытие на последних 200 сообщениях (`632666..633080`, `dist: 0`, `vRange: 184..199`), 0 прыжков и 0 древних `NewMessage`.
- `dist_release/Mirage/`: пересобран портативный релиз (`tg-daemon.exe`: `21.30 MB`, `Mirage.exe`: `15.61 MB`).

## 4. Изменённые и созданные файлы
- **Созданы:**
  - `apps/tg-ui/src/utils/useHorizontalDragScroll.ts`
  - `apps/tg-ui/src/utils/presenceStatus.ts`
  - `apps/tg-ui/src/components/ProfileMusicPlaylistModal.tsx`
  - `tools/verify_step26.py`
  - `reports/STEP_26_REPORT.md`
- **Обновлены:**
  - `crates/tg-core/src/models.rs`, `crates/tg-core/src/ipc.rs`
  - `crates/tg-storage/src/vault.rs`, `crates/tg-storage/src/lib.rs`
  - `crates/tg-daemon/src/calls.rs`, `crates/tg-daemon/src/outbound.rs`, `crates/tg-daemon/src/mtproto.rs`, `crates/tg-daemon/src/ipc.rs`
  - `apps/tg-ui/src/types/mirage.ts`, `apps/tg-ui/src/api/mirageClient.ts`, `apps/tg-ui/src/api/mediaCache.ts`, `apps/tg-ui/src/calls/webrtcCallEngine.ts`, `apps/tg-ui/src/components/SettingsView.tsx`, `apps/tg-ui/src/components/IosLeftPane.tsx`, `apps/tg-ui/src/components/ChatView.tsx`, `apps/tg-ui/src/components/ProfileInspector.tsx`, `apps/tg-ui/src/components/StickerGifPicker.tsx`, `apps/tg-ui/src/components/StickerPlayer.tsx`, `apps/tg-ui/src/components/ChatThemeWallpaperDrawer.tsx`, `apps/tg-ui/src/components/MediaLightbox.tsx`, `apps/tg-ui/src/App.tsx`, `apps/tg-ui/src/styles/iosLiquidGlass.css`
  - `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`

## 5. Следующие шаги
- Запустить обновлённый `dist_release/Mirage/Mirage.exe` и проверить вживую:
  1. Открытие чатов сразу с последнего сообщения (и восстановление середины переписки после перезапуска), свободную прокрутку вверх с фиолетовой темой, и подгрузку медиа только в видимой зоне.
  2. Галочки `✓` vs `✓✓` на непрочитанных/прочитанных исходящих сообщениях, живой статус «в сети» / «был(а) N минут назад» и отсутствие зелёной точки у `Telegram`.
  3. Обложки треков у других пользователей, клик по треку в профиле -> окно «Ваш плейлист» / «Плейлист», актуальный аватар рядом с QR в Настройках.
  4. Прокрутку полос эмодзи/стикеров и вкладок профиля колёсиком и зажатой ЛКМ, плавность 240+ FPS и чистый звук при открытии видео.
