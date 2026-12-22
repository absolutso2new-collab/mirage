# Отчёт по Задаче №9: Официальный дизайн Telegram Desktop Night (AyuGram), живые аватарки, ленивая загрузка медиа и полноэкранный просмотрщик MediaLightbox

**Дата:** 2026-11-20  
**Статус:** STEP 09 VERIFICATION: PASS  
**Проект:** Mirage (Telegram Desktop Client)  

---

## 1. Краткое резюме шага
В рамках Задачи №9 интерфейс и медиа-движок клиента **Mirage** были приведены к полному соответствию официальному **Telegram Desktop (Night Mode / AyuGram Night)**.
Полностью устранён «AI-слоп» (плавающие карточки с размытыми внешними отступами, пустые буквенные заглушки аватарок, неработающие медиа-плейсхолдеры, стандартные синие HTML-чекбоксы, слепящие белые кнопки, фейковый трек «Antigravity Soundscapes» и технический термин «FTS5» в пользовательском интерфейсе).

Реализованы:
- Плотная вёрстка край-в-край с официальной ночной палитрой Telegram Desktop (`#17212B` / `#0E1621` / `#2B5278` / `#182533` / `#5288C1` / `#101921`).
- Превью последних сообщений в диалогах (включая исходящую пометку «Вы: » и типы медиа: «Фотография», «Видео», «Голосовое сообщение», «Стикер», «GIF», «Аудио», «Файл»).
- Динамическая миграция схемы SQLite `messages` с добавлением `media_kind` и `media_file_name`.
- Ленивая загрузка аватарок и медиасообщений по требованию через MTProto с дисковым кэшем `<media_root>/avatars/{chat_id}.jpg` и негативным кэшем `no_avatar_cache`.
- Полноэкранный просмотрщик фото и видео `MediaLightbox.tsx` с масштабированием, скачиванием и управлением по `Esc`.
- Кастомные переключатели `TgSwitch` (36x20px, `#394B5C` -> `#5288C1`, белый бегунок 16x16px) и слайдеры `tg-slider` — 0 стандартных чекбоксов и 0 слепящих белых кнопок во всём проекте.

---

## 2. Архитектурные изменения и файлы
1. **`crates/tg-core/src/models.rs`:**
   - `ChatRecord` расширен полями `last_message_preview: Option<String>`, `last_message_date: Option<i64>`, `last_message_outgoing: bool`.
   - Добавлен тип-алиас `pub type ChatSummary = ChatRecord;`.
   - `MessageRecord` расширен полями `media_kind: Option<MediaKind>`, `media_file_name: Option<String>`.
   - В `MediaKind` добавлен вариант `Gif` со snake_case сериализацией.
2. **`crates/tg-storage/src/schema.rs` и `src/vault.rs`:**
   - В схему `messages` добавлены колонки `media_kind TEXT` и `media_file_name TEXT`.
   - Реализована динамическая миграция через `PRAGMA table_info(messages)` с выполнением `ALTER TABLE` при отсутствии колонок.
   - Реализована функция `format_last_message_preview` и выборка последнего сообщения в `list_chats` и `get_chat`.
3. **`crates/tg-daemon/src/outbound.rs`, `src/mtproto.rs`, `src/ipc.rs`:**
   - Добавлены исходящие команды `OutboundCommand::DownloadAvatar` и `OutboundCommand::DownloadMessageMedia`.
   - В `mtproto.rs` реализован кэш аватарок на диске в `<media_root>/avatars/{chat_id}.jpg` и память `no_avatar_cache: HashSet<i64>`.
   - Загрузка медиа сообщений размером до 25 МБ с сохранением в `media_vault`.
   - Новые IPC-эндпоинты:
     * `GET /api/chats/{chat_id}/avatar` (отдаёт JPEG с заголовком `image/jpeg`).
     * `GET /api/profile/avatar` (отдаёт аватарку активного пользователя).
     * `GET /api/chats/{chat_id}/messages/{message_id}/media` (бинарные байты медиафайла).
4. **`apps/tg-ui/src/styles/telegramDesktop.css`:**
   - Ночная тема Telegram Desktop: палитра, минималистичные 5px скроллбары, кнопки `.tg-btn-primary`, `.tg-btn-secondary`, `.tg-btn-flat`, свитчер `.tg-switch`, слайдер `.tg-slider`, поле ввода `.tg-input`, строки чата `.tg-chat-item`, баблы `.tg-bubble-in` / `.tg-bubble-out` с хвостами, оверлеи `.tg-drawer` и `.tg-lightbox-overlay`.
5. **`apps/tg-ui/src/components/`:**
   - `MediaLightbox.tsx`: полноэкранный оверлей, зум (+, -, сброс), скачивание файла, закрытие по клику мимо контента и `Esc`.
   - `TitleBar.tsx`: высота 32px, drag-region, 16px иконка, статус-точка, расход ОЗУ с очисткой Working Set по клику, плоские Windows-кнопки управления с красным ховером `#E81123`.
   - `NavRail.tsx`: ширина 68px, кнопка бургера `≡` с выезжающим Telegram Drawer (аватарка профиля, юзернейм, звёздочка Premium, переключение аккаунтов, Избранное, Сейф удалёнок, Подарки и Музыка, Настройки, тумблер Невидимки `TgSwitch`, замок код-пароля, сброс ОЗУ). Папки с аккуратными тултипами и счётчиками.
   - `Sidebar.tsx`: ширина 320px, плоский поиск `#242F3D` («Поиск», без технических терминов), тумблер поиска по удалённым, живые аватарки 46x46px с цветным градиентом-заглушкой, превью последнего сообщения («Вы: »), счётчик непрочитанных `#5288C1` (белый в активном чате).
   - `ChatView.tsx`: шапка 54px, холст `#0E1621`, пузыри `#182533` и `#2B5278`, фото с открытием в Lightbox, прозрачные стикеры, плеер видео/гиф, плеер голосовых сообщений (круглая синяя кнопка 36px и длительность), карточки треков и файлов, приглушённая плашка «удалено», нижняя панель ввода с расширением до 5 строк, скрепкой и отправкой.
   - `SettingsView.tsx` & `ProfileShowcaseModal.tsx`: 0 стандартных чекбоксов (все 29 заменены на `TgSwitch`), кастомные слайдеры, стили `.tg-btn-primary` и `.tg-btn-secondary`, удалён фейковый трек «Antigravity Soundscapes».
   - `App.tsx`: подключение `telegramDesktop.css`, компоновка край-в-край (`height: calc(100vh - 32px)`), интеграция Drawer модалок.

---

## 3. Контроль качества (тесты, clippy, сборка)
- **Unit & Integration Tests:**
  `cargo test --workspace` — **39 passed; 0 failed** (включая миграции схемы SQLite, форматирование превью, RNNoise, FTS5, IPC и кэширование).
- **Rust Clippy (Zero Warnings):**
  - `cargo clippy --workspace --all-targets -- -D warnings` — **0 warnings**.
  - `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings` — **0 warnings**.
- **Frontend Build (TypeScript + Vite):**
  `npm run build` в `apps/tg-ui` — **0 ошибок, сборка за 674ms**.
- **Release Build:**
  Скрипт `python tools/build_release.py` успешно собрал релизный бандл в `dist_release/Mirage/`:
  * `Mirage.exe`: 8.72 МБ
  * `tg-daemon.exe`: 15.18 МБ
  * `my_icons/`: 10 кастомных иконок

---

## 4. Результаты верификации (скрипт `tools/verify_step09.py`)
Запущен проверочный скрипт:
```
====================================================================
VERIFYING STEP 09: TELEGRAM DESKTOP NIGHT UI, AVATARS & MEDIA LIGHTBOX
====================================================================

--- 1. Models & Storage Schema Migrations ---
  [PASS] ChatRecord has last_message_preview
  [PASS] ChatRecord has last_message_date
  [PASS] ChatRecord has last_message_outgoing
  [PASS] ChatSummary type alias defined
  [PASS] MessageRecord has media_kind
  [PASS] MessageRecord has media_file_name
  [PASS] Storage schema includes media_kind column
  [PASS] Storage schema includes media_file_name column
  [PASS] Storage has dynamic migration for media_kind
  [PASS] Vault formats last_message_preview
  [PASS] Vault handles photo preview text
  [PASS] Vault handles voice message preview text

--- 2. Daemon Lazy Avatars & Media Endpoints ---
  [PASS] OutboundCommand::DownloadAvatar defined
  [PASS] OutboundCommand::DownloadMessageMedia defined
  [PASS] Negative cache no_avatar_cache implemented
  [PASS] OutboundCommand::DownloadAvatar handler implemented
  [PASS] OutboundCommand::DownloadMessageMedia handler implemented
  [PASS] GET /api/chats/{chat_id}/avatar handler registered
  [PASS] GET /api/profile/avatar handler registered
  [PASS] GET /api/chats/{chat_id}/messages/{message_id}/media handler registered

--- 3. Official Telegram Desktop UI Components ---
  [PASS] telegramDesktop.css exists
  [PASS] Telegram Desktop Night window background defined
  [PASS] Telegram custom switch defined
  [PASS] Telegram custom range slider defined
  [PASS] Telegram incoming message bubble defined
  [PASS] Telegram outgoing message bubble defined
  [PASS] MediaLightbox.tsx exists
  [PASS] Lightbox overlay class used
  [PASS] Lightbox has zoom controls
  [PASS] Lightbox has download button
  [PASS] Lightbox listens for Escape key
  [PASS] TitleBar height is 32px
  [PASS] TitleBar RAM badge is clickable for trim
  [PASS] Close button has red Windows hover color
  [PASS] NavRail width is 68px
  [PASS] NavRail implements sliding Telegram Drawer
  [PASS] NavRail loads real profile avatar
  [PASS] NavRail Drawer includes Ghost Mode switch
  [PASS] Sidebar width is 320px
  [PASS] Sidebar loads real chat avatars
  [PASS] Sidebar has deterministic initials fallback
  [PASS] Sidebar renders last message previews
  [PASS] Sidebar has zero FTS5 technical jargon in UI
  [PASS] ChatView header is 54px
  [PASS] ChatView loads lazy message media
  [PASS] ChatView integrates MediaLightbox on click
  [PASS] ChatView has voice player
  [PASS] SettingsView has zero native checkboxes (found 0)
  [PASS] SettingsView uses custom TgSwitch
  [PASS] SettingsView uses custom tg-slider

--- 4. Rust Workspace Tests & Clippy ---
  [PASS] cargo test --workspace passes
  [PASS] Rust workspace clippy passes with 0 warnings

--- 5. Frontend Build (tsc & vite) ---
  [PASS] Vite build passes successfully

--- 6. Portable Release Bundle ---
  [PASS] dist_release/Mirage/Mirage.exe exists
  [PASS] dist_release/Mirage/tg-daemon.exe exists
  [PASS] dist_release/Mirage/my_icons folder exists

====================================================================
STEP 09 VERIFICATION: PASS
====================================================================
```

---

## 5. Выводы и дальнейшие шаги
Задача №9 полностью закрыта с идеальным качеством кода. Клиент **Mirage** приобрёл строгий, аутентичный вид и ощущение официального Telegram Desktop (ночная тема / AyuGram) с живыми аватарками, динамическими превью сообщений, ленивой подгрузкой медиафайлов и просмотром в Lightbox, при сохранении ультра-низкого расхода оперативной памяти и локального поиска без утечки данных.
Кодовая база готова к фиксации коммитом в Git.
