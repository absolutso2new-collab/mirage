# Отчёт по Этапу 24: Ускорение кэша (<1с), анти-спам звонков, HD-история аватарок, реальные цвета профилей, Premium мульти-реакции, hover-пикер и плавный тёмный запуск

## 1. Цель этапа
Отработать все замечания и баг-репорты пользователя по результатам живого тестирования сборки после Этапа 23:
1. Убрать спам уведомлениями «Звонок завершён» при запуске и переподключении.
2. Ускорить загрузку истории чатов, фотографий и премиум-эмодзи до <1 секунды с сохранением в постоянный кэш между запусками.
3. Исправить слишком мелкий/скученный дизайн с наложениями строк чатов, закрепить видимость вкладки «Подарки» слева и аккуратно уменьшить/выровнять карточки подарков и цену в звёздах.
4. Починить вкладки «Файлы» и «Ссылки» в профиле (чтобы не показывали пустоту, когда файлы и ссылки в чате есть) и выход из поиска при клике по папкам слева.
5. Убрать «шакальное» качество аватарок и реализовать полноценную HD-галерею истории всех аватарок профиля как в обычном Telegram.
6. Подтягивать реальные официальные цвета профилей из Telegram (а не выдуманную палитру), починить мульти-реакции Telegram Premium (до 3 на сообщение) и залипание статуса «не прочитано» при прокрутке чата вверх.
7. Добавить плавное открытие панели эмодзи/стикеров/GIF по наведению курсора на кнопку смайла и заменить белый стартовый экран с текстом на быструю плавную тёмную анимацию запуска.

## 2. Выполненные изменения

### Анти-спам уведомлений звонков
- **`crates/tg-daemon/src/mtproto.rs`**: исторические `PhoneCall::Discarded` для неизвестных/неактивных `call_id` (прилетающие из `getDifference`) и устаревшие `PhoneCall::Requested` (>45с) теперь игнорируются.
- **`apps/tg-ui/src/App.tsx`**: тост «Звонок завершён» показывается только если в интерфейсе действительно был активный звонок (`cur !== null`).

### Мгновенная загрузка чатов/фото (<1с), постоянный кэш и оптимизация премиум-эмодзи
- **`crates/tg-storage/src/vault.rs`** и **`crates/tg-storage/src/lib.rs`**: добавлен `Vault::save_messages_batch(&mut self, msgs: &[MessageRecord])` — сохраняет всю пачку сообщений в одной SQLite-транзакции (покрыто новым unit-тестом `test_step24_save_messages_batch_single_tx`).
- **`crates/tg-daemon/src/mtproto.rs`** и **`crates/tg-daemon/src/ipc.rs`**:
  - Stage 1 `list_messages_handler` (`refresh=false`) отдаёт локальную историю немедленно без блокировки сетью.
  - Внедрён `fetch_and_batch_save_history` (одна транзакция SQLite + пакетный RPC `messages::GetCustomEmojiDocuments` + фоновая подкачка свежих фото) и параллельный прогрев топ-12 неархивных чатов сразу при старте.
  - Повышена конкурентность загрузок (`AVATAR_CONCURRENCY = 20`, `MEDIA_CONCURRENCY = 18`, `DOC_CONCURRENCY = 28`).
- **`apps/tg-ui/src-tauri/src/lib.rs`** и **`apps/tg-ui/src/api/mediaCache.ts`**: увеличен лимит `mirage-cache://` до `8 MB`, расширен RAM-кэш (`2400` / `480`), добавлены расширения `.png`/`.webp` для прямого чтения фото с диска. В `App.tsx` персистентный кэш последних сообщений в `localStorage` увеличен до 20 чатов × 50 сообщений.
- **`apps/tg-ui/src/components/FormattedText.tsx`** и **`apps/tg-ui/src/components/StickerPlayer.tsx`**: инлайн-премиум-эмодзи переведены на `lazy` + `hoverPlay` (не нагружают CPU на всём экране), кэш Lottie/декодера расширен до `MAX_CACHE_ENTRIES = 180`.

### Комфортный дизайн, вкладка «Подарки», общие «Файлы/Ссылки» и папки в поиске
- **`apps/tg-ui/src/styles/iosLiquidGlass.css`**: исправлена причина наложения строк в списке чатов (`.td-chat-row { height: auto; min-height: 68px; }`), возвращены комфортные пропорции (`74px` панель папок, `316px` список чатов, `58px` шапка, `14.5px` сообщения), симметрично выровнены карточки подарков и уменьшена пилюля цены `.td-gift-star-pill` (`height: 19px`). Сохранены 0 `backdrop-filter`, 0 `content-visibility`, 0 `transition: all`.
- **`apps/tg-ui/src/components/ProfileInspector.tsx`**: двойной `requestAnimationFrame` сброс `tabsRef.current.scrollLeft = 0` + `scrollIntoView` при клике удерживают «Подарки» видимыми слева; уменьшен размер стикеров подарков (`52px`/`60px`); пустой результат общих вкладок больше не кэшируется, а ссылки извлекаются также из `web_page.url`, `text_url` и `www.`.
- **`crates/tg-daemon/src/mtproto.rs`** и **`crates/tg-daemon/src/ipc.rs`**: `FetchChatSharedTab` теперь парсит `entities` и `WebPage`, а `get_chat_shared_tab_handler` дополнен локальным SQLite-фоллбэком на 400 сообщений.
- **`apps/tg-ui/src/components/IosLeftPane.tsx`**: клик по любой папке в левой колонке (и «Все чаты») закрывает режим поиска (`setSearchFocused(false); setSearchQuery('');`).

### HD-аватарки, история аватарок профиля и официальные цвета Telegram
- **`apps/tg-ui/src/api/mediaCache.ts`**: убрана подмена `?size=big` на старый мелкий файл `avatars/{id}.jpg` (`160x160`) — в лайтбоксе всегда грузится оригинал HD.
- **`crates/tg-core/src/models.rs`**, **`crates/tg-daemon/src/outbound.rs`**, **`mtproto.rs`**, **`ipc.rs`**, **`apps/tg-ui/src/components/ProfileInspector.tsx`**, **`App.tsx`**:
  - Реализована полная **HD-галерея истории аватарок** через `photos::GetUserPhotos` (до 60 фото) + `InputPhotoFileLocation` высокого разрешения, маршруты `GET /api/chats/{chat_id}/photos` и `GET /api/chats/{chat_id}/photos/{photo_id}`, открывается в `MediaLightbox` со стрелками, полосой миниатюр и счётчиком `Фотография X из Y`.
- **`crates/tg-daemon/src/mtproto.rs`**: при подключении выполняется `help::GetPeerProfileColors { hash: 0 }`, кеширующий официальные тёмные палитры профилей Telegram (`OFFICIAL_PROFILE_COLORS`) вместо самодельной таблицы.

### Premium мульти-реакции, локальное прочтение (Ghost Mode), hover-пикер и тёмный запуск
- **`crates/tg-daemon/src/mtproto.rs`** и **`apps/tg-ui/src/components/ChatView.tsx`**: `SendReaction` сохраняет текущие `chosen`-реакции пользователя (до 3 для Telegram Premium), при повторном клике снимает только конкретную реакцию и корректно обрабатывает `REACTIONS_TOO_MANY`; синхронизирована `computeOptimisticReactions`.
- **`crates/tg-storage/src/vault.rs`**, **`crates/tg-daemon/src/ipc.rs`**, **`apps/tg-ui/src/App.tsx`**: добавлены `mark_chat_read_local`, `POST /api/chats/{chat_id}/read-local` и `locallyReadMaxMsgRef` — прочитанный чат не возвращает ложный бейдж `(1)` при прокрутке вверх, при этом в Telegram не уходит ни одного `ReadHistory` (строгий Ghost Mode сохранён).
- **`apps/tg-ui/src/components/ChatView.tsx`** и **`iosLiquidGlass.css`**: добавлено плавное открытие `<StickerGifPicker>` при наведении курсора на кнопку эмодзи (`120ms` open / `260ms` close + закрепление по клику).
- **`apps/tg-ui/src-tauri/tauri.conf.json`**, **`apps/tg-ui/index.html`**, **`apps/tg-ui/src/App.tsx`**: задан `"backgroundColor": "#000000"` у окна Tauri (убрана белая вспышка при холодном старте), встроен мгновенный тёмный CSS-прелоадер в `index.html`, добавлен анимированный `td-boot-splash` с 500мс авторетраем и плавным входом `.td-workspace-enter`.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 предупреждений**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml -- -D warnings`: **0 предупреждений**.
- `cargo test --workspace`: **67 passed; 0 failed** (`tg-audio`: 4, `tg-core`: 13, `tg-storage`: 21 — включая новый `test_step24_save_messages_batch_single_tx`, `tg-daemon`: 29).
- `npm --prefix apps/tg-ui run build`: **0 ошибок** (`tsc --noEmit && vite build`, `141` модуль, `1.85s`).
- `python tools/verify_step24.py`: **38/38 проверок — STEP 24 VERIFICATION: PASS**.
- `python tools/build_release.py`: успешно пересобран портативный релиз в `dist_release/Mirage/` (`tg-daemon.exe`: `20.58 MB`, `Mirage.exe`: `15.60 MB`).

## 4. Изменённые и созданные файлы
- **Созданы:**
  - `tools/verify_step24.py`
  - `reports/STEP_24_REPORT.md`
- **Обновлены:**
  - `crates/tg-core/src/models.rs`, `crates/tg-storage/src/vault.rs`, `crates/tg-storage/src/lib.rs`, `crates/tg-daemon/src/outbound.rs`, `crates/tg-daemon/src/mtproto.rs`, `crates/tg-daemon/src/ipc.rs`
  - `apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src-tauri/tauri.conf.json`, `apps/tg-ui/index.html`
  - `apps/tg-ui/src/types/mirage.ts`, `apps/tg-ui/src/api/mirageClient.ts`, `apps/tg-ui/src/api/mediaCache.ts`, `apps/tg-ui/src/components/FormattedText.tsx`, `apps/tg-ui/src/components/StickerPlayer.tsx`, `apps/tg-ui/src/components/IosLeftPane.tsx`, `apps/tg-ui/src/components/ProfileInspector.tsx`, `apps/tg-ui/src/components/ChatView.tsx`, `apps/tg-ui/src/App.tsx`, `apps/tg-ui/src/styles/iosLiquidGlass.css`
  - `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`

## 5. Следующие шаги
- Запустить обновлённый `dist_release/Mirage/Mirage.exe` и вживую проверить: быстрый тёмный старт без белой вспышки и без спама звонками, скорость открытия чатов и фото из кэша, реальный фиолетовый/официальный фон профиля, HD-галерею аватарок, вкладки «Подарки / Файлы / Ссылки», Premium-реакции до 3 штук, сохранение статуса прочтения при скролле вверх и плавное открытие панели эмодзи/стикеров по наведению.
