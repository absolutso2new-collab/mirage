# Отчёт по Этапу 37: Оптимизация 240 FPS/Anti-OOM, GUI-авторизация, скраббинг, светлая тема, приватность, язык и отправка подарков

## 1. Цель этапа
Подготовить максимально стабильный, быстрый и самодостаточный портативный релиз Mirage для распространения и устранить все выявленные проблемы: утечки и WebView2 OOM на сетке подарков и в длинных чатах, фризы скролла списков и чатов, микрофризы при клике по реакциям, невозможность входа без ручной консоли на новом ПК, поломку масштабирования через CSS `zoom`, нечитаемые элементы светлой темы, пустое место в пузырях документов, незатухающий рингтон, ложное «Ожидание сети...», логику перемотки/анимации паузы аудио и кружков — а также добавить расширенный пикер реакций, трёхцветные акценты ответов, личный канал/день рождения профиля, полные настройки Безопасности, Конфиденциальности, Режима шпиона, Языка/перевода и отправки подарков.

## 2. Выполненные изменения
- **Стабильность, Anti-OOM и 240 FPS скролл (`apps/tg-ui/src-tauri/src/lib.rs`, `mediaCache.ts`, `StickerPlayer.tsx`, `GiftBackdropPattern.tsx`, `ProfileInspector.tsx`, `IosLeftPane.tsx`, `ChatView.tsx`, `ReactionsOverlayPortal.tsx`):**
  - Увеличен `--max-old-space-size=1024`, расширен кэш URL (`MAX_OBJECT_URLS = 180`, `MAX_DIRECT_URLS = 1024`, семафор `withMediaUrlSlot`).
  - В `StickerPlayer.tsx` распаковка `.tgs` переведена на потоковый off-thread `DecompressionStream('gzip')` (fallback `ungzip`), добавлен кэш WebP-снимков `STATIC_FRAME_CACHE` (при `hoverPlay` в покое рендерится `<img>`, Lottie — только при наведении), а `GiftBackdropPattern.tsx` освобождает canvas вне экрана через общий `IntersectionObserver` без per-card `ResizeObserver`.
  - Виртуализирована 3-колоночная сетка подарков в `ProfileInspector.tsx`, убран `measureElement` в `IosLeftPane.tsx` (фиксированные высоты строк), в `ChatView.tsx` батчингом выполняется `listMedia` (`Promise.allSettled`), изолирован `activeBurstSlug` на одну строку и удалён дублирующий `<StickerPlayer>` внутри пилюли реакции.
- **GUI-авторизация и чистая портативная сборка (`crates/tg-daemon/src/{config.rs,mtproto.rs,ipc.rs,main.rs}`, `crates/tg-core/src/ipc.rs`, `apps/tg-ui/src/components/AuthScreen.tsx`, `App.tsx`, `tools/build_release.py`):**
  - Демон может запускаться без `.env` и `.session` (`needs_auth`, `auth_notify`), предоставляя endpoints `/api/auth/{state,config,qr/start,qr/poll,phone/code,phone/verify,password}`.
  - Создан экран `AuthScreen.tsx` (QR «Сканируйте с телефона», номер телефона + код, 2FA пароль, настройки `TG_API_ID`/`TG_API_HASH`/`PROXY_URL` без хардкода).
  - `tools/build_release.py` формирует чистый `dist_release/Mirage_Portable.zip` без приватных `.env`, `data/`, `*.db` и `*.session`.
- **Масштабирование, рингтон, сеть, светлая тема и документы (`apps/tg-ui/src-tauri/src/lib.rs`, `App.tsx`, `LiquidPrimitives.tsx`, `SettingsView.tsx`, `ChatView.tsx`, `iosLiquidGlass.css`):**
  - Удалён `root.zoom`, реализован нативный `set_ui_zoom` + горячие клавиши `Ctrl+0`/`Ctrl+=`/`Ctrl+-`, мгновенная цифра `pendingScalePct` и чипы `90%|100%|110%|120%`.
  - В `lib.rs` исправлена неблокирующая остановка MCI (`mci_status_mode`), в `SettingsView.tsx` добавлено закрытие fallback `AudioContext` (`ringtonePreviewCtxRef`) и стоп при смене раздела/уходе.
  - В `mtproto.rs` / `App.tsx` добавлено SSE-событие `ConnectionStatusChanged` и быстрый опрос статуса `1500ms` в офлайне.
  - В `ChatView.tsx` метаданные файлов встроены в `.ios-media-doc-card.is-inline-bubble` (`.msg-meta.is-doc-inline`), в `iosLiquidGlass.css` починены стили светлой темы для `.lg-context-menu`, `.td-archive-row`, `.ios-bubble` (с сохранением `has-per-chat-theme`), `.stg-notif-chat-list` и `.stg-notif-search`.
- **Скраббинг и кружки (`globalAudioStore.ts`, `TopMusicPlayer.tsx`, `VoiceNotePlayer.tsx`, `RoundVideoPlayer.tsx`):**
  - Добавлен scrub-and-commit цикл (`beginScrub` / `updateScrub` / `commitScrub` / `cancelScrub`) с паузой на время перетаскивания, стартом звука с новой позиции при отпускании ЛКМ и плавным подъёмом громкости, а также плавная анимация паузы на кружках (`.round-pause-indicator`, `.td-play-morph`).
- **Расширенные реакции, цвета имени/профиля, Конфиденциальность, Шпион, Язык и Подарки (`MessageContextMenu.tsx`, `ProfileColorEditorModal.tsx`, `SendGiftModal.tsx`, `SettingsView.tsx`, `ProfileInspector.tsx`, `ChatView.tsx`, `mtproto.rs`, `interceptor.rs`):**
  - В `MessageContextMenu.tsx` добавлен раскрываемый список всех стандартных реакций Telegram, поиск, паки кастомных эмодзи и пункт «Перевести» (`messages.translateText`).
  - В `ProfileColorEditorModal.tsx` и `ChatView.tsx` подключены 21 цвет имени (`help.getPeerColors`), 3-цветная диагональная полоса ответов (`buildReplyStripeBackground`), настройка Личного канала и Дня рождения.
  - В `SettingsView.tsx` и `tg-daemon` добавлены Безопасность, Конфиденциальность (12 правил), Режим шпиона (`save_bot_chats`), Другое и раздел Язык; в `ProfileInspector.tsx` и `SendGiftModal.tsx` — отправка подарков Stars и Telegram Premium.

## 3. Результаты верификации
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `159` modules).
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **99 passed; 0 failed** (7 suites).
- `cargo test --manifest-path apps/tg-ui/src-tauri/Cargo.toml --lib`: **6 passed; 0 failed** (включая `test_step37_ui_zoom_factor_clamped`).
- `python tools/verify_step37.py`: **PASS — `STEP 37 VERIFICATION: PASS`** (в т.ч. CSS-инварианты: 0 `backdrop-filter:`, 0 `content-visibility:`, 0 `transition: all`, и проверка чистоты `Mirage_Portable.zip`).
- `python tools/build_release.py`: **SUCCESS** — `dist_release/Mirage/` (`tg-daemon.exe` `23.39 MB`, `Mirage.exe` `16.88 MB`, `my_icons/` `10` иконок) и `dist_release/Mirage_Portable.zip` (`18.84 MB`).

## 4. Применённые практики и ограничения
- Соблюдены все архитектурные правила (`AGENTS.md`): нет захардкоженных `api_id`/`api_hash`, токенов, телефонов и путей; `tempfile` используется только в `[dev-dependencies]`; `windows-sys` (`HWND` -> `std::ptr::null_mut()`).
- В `apps/tg-ui/src/styles/iosLiquidGlass.css` сохранены строгие CSS-инварианты производительности (`0` `backdrop-filter:`, `0` `content-visibility:`, `0` `transition: all`).
- Приватные данные (`.env`, `data/`, `*.db`, `*.session`) исключены из переносимого архива `Mirage_Portable.zip` и из индекса Git.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`).
- Добавлен верификационный скрипт `tools/verify_step37.py` и сохранён отчёт `reports/STEP_37_REPORT.md`.
- Выполнена проверка `git status --short` и коммит изменений Этапа 37 (`step 37: ...`).
