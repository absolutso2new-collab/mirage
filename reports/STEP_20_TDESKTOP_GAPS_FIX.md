# Отчёт по Шагу №20: Устранение всех 14 расхождений с Telegram Desktop 7.4.x / AyuGram (живой аудит и верификация со скриншотами)

## 1. Выполнение задачи
По итогам прямого сравнения Mirage с официальным Telegram Desktop / AyuGram на живом аккаунте `@<dev_user>` выполнены и визуально проверены все 14 исправлений (при строгом сохранении Ghost Mode — запрет `account::UpdateStatus`, `messages::ReadHistory`, `channels::ReadHistory`):

1. **Прокрутка вверх по клику на «Все чаты» (и папки):** клик по «Все чаты» или любой папке в `IosLeftPane.tsx` плавно возвращает список диалогов в самый верх (`scrollTo({ top: 0, behavior: 'smooth' })`).
2. **Панель эмодзи / стикеров / GIF v2 и закрытие по клику в пустое место:** в `StickerGifPicker.tsx` добавлен light-dismiss (`mousedown` вне панели и кнопки `[data-picker-toggle]` + `Escape`), верхние вкладки с подчёркиванием `Эмодзи | Стикеры | GIF`, быстрые фильтры эмоций, 7-колоночная сетка эмодзи с премиум-паками сразу под `Недавние`, 4-колоночная сетка крупных стикеров (`Избранные`, `Недавние`, паки) с ускоренной загрузкой миниатюр видеостикеров и нижняя горизонтальная полоса паков.
3. **Входящие и исходящие стикеры + фотоальбомы без схлопывания:** в `mtproto.rs` добавлен `cache_message_documents` во всех точках загрузки/отправки истории, в `ChatView.tsx` фолбэк стикеров направлен на `mediaUrl` (`/api/chats/{id}/messages/{mid}/media`), а в `MediaAlbumGrid.tsx` исправлено схлопывание фотоальбомов без подписи (`width: Math.min(380, totalWidth)` вместо `width: '100%'`).
4. **Премиум-эмодзи и избранные/недавние стикеры:** `FetchStickersAndGifs` теперь параллельно запрашивает `GetFavedStickers`, `GetRecentStickers`, до 24 наборов стикеров и до 32 наборов премиум-эмодзи (`GetEmojiStickers`).
5. **Наполнение пользовательских папок и теги папок AyuGram:** в `vault.rs` и `IosLeftPane.tsx` фильтрация папок переведена на полную выборку чатов (включая архивные, как в `tdesktop`), приоритет `included_chat_ids` выставлен до фильтров исключения, в `mtproto.rs` добавлена пагинация архива (`folder_id = Some(1)`, до 10 страниц), а в строках чатов отображаются опциональные теги папок (`ЖИЗНЬ 🎬`, `ТРЕНДЫ, ИНФА`).
6. **Ускорение старта и загрузки медиа/фото/GIF:** устранён ботлнек `refresh_expired_document_meta` (убран 7-пировый обход `fetch_peer_star_gifts` для произвольных некэшированных документов при `old_ref.is_none()`), увеличена конкурентность загрузок (`AVATAR=12`, `MEDIA=10`, `DOC=16`, `PER_DC=8`), GIF получили `poster` и `preload="auto"`, сокращён TTL негативного кэша.
7. **Музыка: обложка, буферизация и статус воспроизведения:** в `MusicTrack` добавлен `cover_url`, исправлен `download_document_thumb_concurrent`/`serve_document_thumb_handler` (чтобы MP3 не возвращался вместо обложки), а `TopMusicPlayer.tsx` и `ProfileInspector.tsx` отображают обложку, спиннер буферизации, активный статус «Воспроизводится», кнопку Пауза и анимированный эквалайзер.
8. **QR-код поверх профиля и привязка к собеседнику:** `QrProfileModal.tsx` поднят на `z-index: 360` (поверх `td-profile-backdrop` `210`) и принимает `QrPeerTarget`, показывая `@username`/ID открытого собеседника (а не всегда `@<dev_user>`).
9. **Увеличенные Star Gifts:** размер стикеров подарков в `GiftCardTile.tsx` и `ProfileInspector.tsx` увеличен до `76px–84px` с подгонкой пропорций карточек.
10. **Реально работающие настройки Liquid Glass:** ползунки `Плотность панелей`, `Размытие обоев и стекла`, `Затемнение обоев`, `Скругление пузырей`, `Форма аватарок` и `Масштаб интерфейса` в реальном времени управляют CSS-переменными (`--glass-opacity`, `--wp-blur`, `--wp-dim`, `--bubble-radius`, `--avatar-radius`, `zoom`, `data-glass="on"` с `color-mix(in oklab, ...)` и нулём `backdrop-filter`).
11. **6 встроенных тем + импорт `.tdesktop-theme` / `.attheme` / `.json`:** создан `apps/tg-ui/src/utils/themeEngine.ts` (включая распаковку ZIP `.tdesktop-theme` с обоями через `pako.inflateRaw`, светлую тему `Day Classic`, `Night Blue`, `Tinted Dark`, `Graphite Mono`, `AyuGram Rose Noir`, `OLED Pure Black`).
12. **Галерея обоев с ПК:** добавлен дисковый REST API `/api/wallpapers` (`GET`/`POST`/`DELETE` в `data/wallpapers/` с проверкой magic bytes и санитизацией имён) и полноценная галерея сохранённых обоев в `SettingsView.tsx`.
13. **Типографика:** переведена на чёткий Windows-стек `Segoe UI` / `Open Sans` (400/600 вместо тяжёлых 700/800), добавлен выбор шрифтов `Segoe UI`, `Open Sans`, `Inter`, `Roboto`, `SF Pro Display`, `JetBrains Mono`.
14. **Живой цикл проверки со скриншотами:** проведено 2 прогона живого браузерного аудита на `@<dev_user>` (10 скриншотов); по итогам первого прогона дополнительно обнаружены и исправлены схлопывание фотоальбома `00:07`, тяжёлая загрузка превью видеостикеров в `Избранные`, асимметричная сетка акцентов и контраст светлой темы `Day Classic`.

## 2. Изменённые и добавленные файлы
- **Rust Workspace:**
  - `crates/tg-core/src/models.rs` — `MusicTrack.cover_url`, `WallpaperItem`.
  - `crates/tg-core/src/settings.rs` — `show_folder_tags`, `wallpaper_blur`, `wallpaper_dim`, дефолтный шрифт `Segoe UI` и метка `изменено`.
  - `crates/tg-storage/src/vault.rs` — исправлены `chat_matches_folder`, `resolve_folder_tags`, `list_audio_tracks` (`cover_url`), добавлен unit-тест `archived_chat_explicitly_included_in_folder_always_matches`.
  - `crates/tg-daemon/src/mtproto.rs` — `cache_message_documents`, пагинация архива, `GetFavedStickers`/`GetRecentStickers`/32 пака эмодзи, ускорение `refresh_expired_document_meta`, фикс `download_document_thumb_concurrent`, повышенная конкурентность.
  - `crates/tg-daemon/src/ipc.rs` — `/api/wallpapers` CRUD с санитизацией, фикс `serve_document_thumb_handler` и `send_document_handler`, unit-тест `wallpaper_gallery_upload_list_serve_and_delete`.
- **Frontend (`apps/tg-ui`):**
  - `apps/tg-ui/src/utils/themeEngine.ts` *(новый)* — 6 встроенных тем + парсер `.tdesktop-theme` (ZIP/текст), `.attheme`, `.json`.
  - `apps/tg-ui/src/App.tsx`, `apps/tg-ui/src/components/SettingsView.tsx`, `apps/tg-ui/src/components/IosLeftPane.tsx`, `apps/tg-ui/src/components/StickerGifPicker.tsx`, `apps/tg-ui/src/components/ChatView.tsx`, `apps/tg-ui/src/components/MediaAlbumGrid.tsx`, `apps/tg-ui/src/components/QrProfileModal.tsx`, `apps/tg-ui/src/components/ProfileInspector.tsx`, `apps/tg-ui/src/components/TopMusicPlayer.tsx`, `apps/tg-ui/src/components/GiftCardTile.tsx`, `apps/tg-ui/src/api/mirageClient.ts`, `apps/tg-ui/src/api/mediaCache.ts`, `apps/tg-ui/src/types/mirage.ts`, `apps/tg-ui/src/styles/iosLiquidGlass.css`, `apps/tg-ui/index.html`.
- **Верификация и документация:**
  - `tools/verify_step20.py` *(новый)*, `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`, `reports/STEP_20_TDESKTOP_GAPS_FIX.md`.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings` — **0 предупреждений**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings` — **0 предупреждений**.
- `cargo test --workspace` — **62/62 passed** (`tg-daemon`: 26, `tg-storage`: 19, `tg-core`: 13, `tg-audio`: 4).
- `npm --prefix apps/tg-ui run build` — **0 ошибок** (`tsc --noEmit && vite build`).
- `python tools/build_release.py` — портативный релиз `dist_release/Mirage/` (`tg-daemon.exe` + `Mirage.exe`) успешно пересобран.
- `python tools/verify_step20.py` — **STEP 20 VERIFICATION: PASS**.
- **Живой визуальный аудит (`http://localhost:4173`, `@<dev_user>`, Ghost Mode):** проверено 10 скриншотов — все папки наполнены (`Стримеры,YT: 3`, `Дизайн, обои: 5`, `18+?: 5`, `боты: 1`, `Тренды, Инфа: 67`), прокрутка вверх по «Все чаты» работает, стикеры и 4-фото альбом `00:07` (`335×380 px`) отображаются без ошибок, 10/10 стикеров `Избранные` + премиум-эмодзи загружены и закрываются кликом вне пикера, QR-код `@example_user` открывается поверх профиля, `4:30 — MAYOT` играет с обложкой и эквалайзером, `Подарки 16` увеличены, 6 тем (вкл. `Day Classic`) и Liquid Glass работают в реальном времени.

## 4. Обнаруженные и устранённые нюансы
- В первом прогоне живого аудита обнаружено, что 4-фото альбом `00:07` в чате без подписи схлопывался до `0×0`, оставляя на левом краю обрезанную метку времени: причина — `width: '100%'` на контейнере с `position: absolute` детьми внутри shrink-to-fit `.album-bubble`; исправлено на `width: Math.min(380, totalWidth)` с `maxWidth: '100%'`.
- В `StickerGifPicker` миниатюры видеостикеров `.webm` в `Избранные` изначально загружали полный видеопоток вместо миниатюры; переключение `webm`-плиток пикера на `thumbSrc` с фолбэком на `fullSrc` ускорило загрузку 10/10 стикеров до мгновенного отклика.
- В светлой теме `Day Classic` исправлен контраст заголовка `< Настройки`, активного пункта бокового меню и дорожек слайдеров `GlassSlider`, а сетка акцентов выровнена в 3×2.

## 5. Следующие шаги
- Релиз готов к использованию из `dist_release/Mirage/Mirage.exe` (пересобраны оба бинарника с сохранением локальной сессии и кэша).
- При желании можно импортировать любые сохранённые на ПК файлы `.tdesktop-theme` / `.attheme` и обои в разделе «Настройки → Оформление и темы».
