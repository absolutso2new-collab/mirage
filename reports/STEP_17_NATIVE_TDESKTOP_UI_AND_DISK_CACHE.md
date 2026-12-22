# Отчёт по Задаче №17: Нативный десктопный дизайн `tdesktop` / AyuGram OLED Dark (1-в-1), постоянный дисковый кэш между перезапусками и плавные 60–144 FPS анимации

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №17 ВЫПОЛНЕНА (`STEP 17 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
1. **Постоянный дисковый и браузерный кэш с нулевой задержкой между перезапусками (`data/cache/`, `CacheStorage`, Tauri `mirage-cache://`):** устранить сброс WebView2-кэша из-за эфемерного `?token=` UUID и принудительного сброса `avatarRefreshKey` при подключении MTProto; отдавать закэшированные аватарки, фото, превью, документы и стикеры за `0–2 ms` с диска (с обратной совместимостью чтения legacy `media_vault/`), ввести SQLite-таблицу негативного кэша `avatar_cache_state` (TTL 30 минут), пер-DC `Semaphore(5)`, токенную авторизацию через заголовок `X-Mirage-Token` (и `resolveStreamUrl` для потоковых `<video>`/`<audio>`/`download`), а также убрать `getProfileShowcase()` из критического пути холодного старта и запоминать последний открытый чат (`mirage_last_chat_id_v1`).
2. **1-в-1 десктопный редизайн `tdesktop` / AyuGram OLED Dark с сохранением всех наработок Шага №16:** заменить мобильный нижний док и горизонтальные пилюли папок на нативную трёхколоночную десктопную архитектуру (тонкий `TitleBar` `32px`, вертикальный левый рельс папок `68px` с кнопкой меню `☰` и кнопкой `Ред.`, выдвижное меню навигации `.td-drawer`, сплошной `#000000` список чатов `62px` с растягиваемой шириной `240–420px`, центральное модальное окно профиля `.td-profile-modal` шириной `400px` поверх чата без его сжатия, компактный inline-футер времени у сообщений, чистые экраны Настроек и Сейфа удалёнок).
3. **60–144 FPS и живые эффекты реакций:** удалить все `backdrop-filter`, `transition: all` и `content-visibility: auto` (исключая скачки скролла вверх), фиксировать `aspectRatio` превью фотографий по `media_width`/`media_height`, анимировать только `transform`/`opacity` и добавить эффект нажатия реакций (`rxPop`) + разлёт частиц в отдельном оверлей-слое `.reactions-overlay-portal`.
4. **Полная верификация:** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings` (workspace + `src-tauri`), `vite build`, пересборка `dist_release/Mirage/`, тест холодного рестарта и визуальный аудит всех экранов строго в Ghost Mode, обновление `PROJECT_STATE.md`, `PROJECT_SNAPSHOT.md` и фиксация коммитом.

---

## 2. Выполненные работы и архитектурные изменения
1. **Постоянный дисковый кэш, IPC и Tauri-протокол (`tg-storage`, `tg-daemon`, `apps/tg-ui/src-tauri`):**
   - **`crates/tg-storage/src/schema.rs` & `vault.rs`:** добавлена таблица `avatar_cache_state (peer_id, has_avatar, checked_at)`, унифицированное хранилище `cache_root` (`db_dir/cache` с подкаталогами `avatars/`, `thumbs/`, `photos/`, `doc_thumbs/`, `docs/`, `videos/`, `voice/`), методы `set_avatar_cache_state`, `has_recent_no_avatar`, `find_cached_avatar`, `find_cached_message_thumb`, `cache_message_media_path`, `find_cached_message_media_file`, `find_cached_document`, `find_cached_document_thumb` (с автоматическим чтением legacy `media_vault/`).
   - **`crates/tg-daemon/src/config.rs`, `main.rs`, `mtproto.rs`, `ipc.rs`:** добавлен канонический `resolve_data_dir()`, негативный TTL увеличен до `1800` сек., добавлен пер-DC `Semaphore(5)` (`dc_semaphore`), атомарная запись кэша на диск, маршрут-алиас `/api/avatars/{peer_id}`, заголовки `Cache-Control: public, max-age=31536000, immutable` и мгновенный SQLite-путь `get_peer_info_cache` в `get_chat_info_handler`.
   - **`apps/tg-ui/src-tauri/src/lib.rs`:** зарегистрирован асинхронный протокол `register_asynchronous_uri_scheme_protocol("mirage-cache", ...)` с заголовками `Access-Control-Allow-Origin: *` и `immutable`, проброшена `MIRAGE_DATA_DIR` запускаемому демону.

2. **Токен-независимый кэш фронтенда (`mediaCache.ts`, `CachedImg.tsx`, `mirageClient.ts`, `App.tsx`):**
   - **`apps/tg-ui/src/api/mediaCache.ts` & `CachedImg.tsx`:** ключи кэша очищены от эфемерных `?token=` параметров (`toCacheKey`); введены синхронный `objectUrlCache` в RAM, постоянный `CacheStorage` (`mirage-media-v1`), прямой доступ через `http://mirage-cache.localhost/` в Tauri и coalesced `fetch` с `X-Mirage-Token`; `useCachedMediaUrl` возвращает `blob:`/`data:` URL синхронно в первом кадре.
   - **`apps/tg-ui/src/api/mirageClient.ts` & `App.tsx`:** ресурсные URL переведены на безтокенные пути `/api/avatars/...`, `/api/chats/.../thumb`, `/api/documents/...`, а `resolveStreamUrl()` оставлен строго для `<video>`, `<audio>` и `<a download>`. Убран сброс `avatarRefreshKey` при `telegram_connected` (вместо этого вызывается `clearMediaNegativeCache()`), `getProfileShowcase()` вынесен за пределы блокирующего старта, добавлено сохранение/восстановление `LAST_CHAT_STORAGE_KEY` (`mirage_last_chat_id_v1`).
   - Обновлены `Avatar.tsx`, `StickerPlayer.tsx`, `GiftBackdropPattern.tsx`, `GiftCardTile.tsx`, `MediaAlbumGrid.tsx`, `MediaLightbox.tsx`, `ChatView.tsx` (`ProgressivePhoto`, `CachedVideoPlayer`, `CachedRoundVideo`), `ProfileInspector.tsx` и `DeletedVaultView.tsx`.

3. **Десктопный 1-в-1 редизайн `tdesktop` / AyuGram OLED Dark и 60–144 FPS (`TitleBar.tsx`, `IosLeftPane.tsx`, `ChatView.tsx`, `ProfileInspector.tsx`, `SettingsView.tsx`, `iosLiquidGlass.css`):**
   - **`TitleBar.tsx`:** компактная верхняя панель `32px` (логотип, индикатор статуса/RAM-кнопка без крупных капсул и нативные кнопки окна).
   - **`IosLeftPane.tsx`:** левый вертикальный рельс папок `.td-folder-rail` (`68px`) с кнопкой меню `☰`, перечнем папок и нижней кнопкой `Ред.`; растягиваемая колонка `.td-dialog-pane` (`240–420px`, `#000000`, `62px` сплошные строки `.td-chat-row`, поиск + замок + `+` + мини-аватар); выдвижное меню `.td-drawer` с мультиаккаунтом, `Мой профиль`, `Сейф удалёнок`, `Контакты`, `Звонки`, `Избранное`, `Прочитать всё (локально)`, `Настройки`, переключателем `Режим призрака` и `Очистить ОЗУ`. `FloatingLiquidDock` и горизонтальная полоса папок удалены.
   - **`ProfileInspector.tsx`:** центральное модальное окно `.td-profile-modal` (`400px`, `max-height: 86vh`) в `.td-profile-backdrop` поверх открытого чата с плоскими подчёркнутыми вкладками `.td-profile-tabs` и полной изоляцией подарков.
   - **`ChatView.tsx` & `iosLiquidGlass.css`:** сохранены `MediaAlbumGrid`, `FormattedText`, Canvas `StickerPlayer` (`playMode="once"`), `POST /api/chats/{id}/mute`; добавлены inline-футер времени у текстовых сообщений (`.ios-bubble-footer-inline`), фиксированные размеры превью фото по `media_width`/`media_height`, анимация клика реакций `@keyframes rxPop` и портал частиц `.reactions-overlay-portal`; удалены все `backdrop-filter`, `content-visibility: auto` и `transition: all`.

---

## 3. Результаты проверок и верификации
- **Скрипт верификации (`python tools/verify_step17.py`):** `STEP 17 VERIFICATION: PASS` (все проверки бэкенда, фронтенда, UI-гигиены и бинарников пройдены).
- **`cargo test --workspace`:** **53 passed; 0 failed** (`tg-daemon`: `24 passed`, `tg-storage`: `16 passed` вкл. `test_persistent_cache_dir_and_no_avatar_ttl`, `tg-core`: `9 passed`, `tg-audio`: `4 passed`).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `120` модулей, `0` ошибок).
- **Живой аудит и тест холодного рестарта (строго Ghost Mode, `1280×800`):**
  - Бенчмарк холодного демона (`tg-daemon.exe ipc-only`, новый PID `12088`, токен `<ephemeral_token>`): `/api/chats?limit=1500` (188 чатов) — `4.95 ms`; `/api/avatars/<channel_id>` — `200 OK` (`3074` байт, `Cache-Control: public, max-age=31536000, immutable`).
  - После полного перезапуска `tg-daemon.exe` с новым портом/токеном фронтенд загрузился за `~1.1s` (первая навигация `domcontentloaded` — `85 ms`), все видимые аватарки и изображения в левой колонке и открытом чате отрисовались мгновенно без буквенных заглушек, спиннеров и при `0` консольных ошибках браузера.
  - Проверены экраны: ЛС (`Contact A`, `Contact B`), broadcast-канал `Public Channel` (альбомы `MediaAlbumGrid`, ссылки `FormattedText`, просмотры `257.3K`, реакции, кнопка быстрого репоста и `ВЫКЛ. УВЕДОМЛЕНИЯ`), выдвижное меню `.td-drawer`, центральный `.td-profile-modal` (без сжатия чата на фоне `912px` и без утечки подарков в канале), `Сейф удалёнок` (`250` записей) и `Настройки` (`Оформление и темы`).

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (Vite v6.4.6 production build, 120 модулей, ~1.88–2.00s):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-L52de71Y.css`: `59.55 kB` (`gzip: 11.20 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-ltJ4kF6i.js`: `787.78 kB` (`gzip: 215.54 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `18.33 MB`
  - `Mirage.exe`: `8.86 MB`
  - `my_icons/`: `10 icons copied`
  - Пользовательские `.env` и `dist_release/Mirage/data/` сохранены.

---

## 5. Готовность к следующим шагам
- Актуализированы [PROJECT_STATE.md](PROJECT_STATE.md), [PROJECT_SNAPSHOT.md](docs/PROJECT_SNAPSHOT.md), скрипт [verify_step17.py](tools/verify_step17.py) и отчёт [STEP_17_NATIVE_TDESKTOP_UI_AND_DISK_CACHE.md](reports/STEP_17_NATIVE_TDESKTOP_UI_AND_DISK_CACHE.md).
- Рабочее дерево проверено: `references/`, `data/`, `dist_release/`, `.env`, `*.db`, `*.session` не индексируются в Git; изменения подготовлены к чистому коммиту.
