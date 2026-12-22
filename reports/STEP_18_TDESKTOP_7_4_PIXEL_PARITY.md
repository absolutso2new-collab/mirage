# Отчёт по Задаче №18: Пиксельный паритет с `tdesktop` 7.4.x / AyuGram, виртуализация ленты `@tanstack/react-virtual`, иммутабельный кэш `photo_id`, `206` стриминг и реальные `.tgs`-реакции

**Дата:** 2026-11-26  
**Статус:** ЗАДАЧА №18 ВЫПОЛНЕНА (`STEP 18 VERIFICATION: PASS`)

---

## 1. Цели и задачи шага
1. **Раздельная доставка медиа и иммутабельный `photo_id`-кэш:** хранить `photo_id` и `stripped_thumb` в SQLite, раскладывать файлы аватарок в `data/cache/avatars/{prefix}/{peer_id}_{photo_id}_{small|big}.jpg`, удалять устаревшие версии при смене фото (`PeerPhotoUpdated`), показывать мгновенные `stripped_thumb`-плейсхолдеры до загрузки JPEG, ограничить `mirage-cache://` статикой до `2 MB`, а видео и аудио отдавать через локальный `axum` с поддержкой `HTTP 206 Partial Content`.
2. **Официальные `.tgs`-реакции и портал эффектов:** получать и кэшировать `messages::GetAvailableReactions`, распаковывать `.tgs` в Lottie JSON (`cache/lottie/{id}.json`, `/api/lottie/{id}`), проигрывать `center_icon` в пилюле и одноразовый 160x160 `around_url`-эффект в едином `ReactionsOverlayPortal` над лентой с синхронизацией к скроллу через `translate3d`.
3. **Пиксельная сетка `tdesktop` 7.4.x, переключатель тем `OLED` <-> `Night` и векторные обои:** пузыри шириной до `430px` (`padding: 7px 10px 6px`, `15px`/`4px`), единый инлайновый `.msg-meta-spacer` и `.msg-meta`, анимация отправки `160ms`, палитры `OLED` (`#000000`/`#0A0A0A`/`#121212`/`#1E354D`) и `Night` (`#0E1621`/`#17212B`/`#182533`/`#2B5278`), а также статичный SVG-паттерн `420px` с `contain: strict` (`0.045` / `0.10`).
4. **Виртуализация `@tanstack/react-virtual` и оверлей `CustomScrollbar`:** виртуализировать поток сообщений (`overscan: 10`), сохранять якорь при подгрузке вверх (`overflow-anchor: none`), скрыть системные полосы прокрутки и добавить собственный оверлей-ползунок (`4px` списки / `6px` лента с автоскрытием `1000ms` и drag).
5. **Нативные контролы `tdesktop` 7.4.x:** полноэкранный `MediaLightbox` (зум `1x–8x`, панорамирование, поворот `90°`, скачивание/пересылка/удаление, автоскрытие стрелок и нижняя лента альбома), авторасширение ввода `46–220px`, `Mic` <-> `VideoNote` (`180ms` удержание / клик), циклический `46px` `PinnedBar`, `Reply`-блок `40–72px` (`3px` полоса + превью `32x32` + `1400ms` вспышка перехода), `WebPage`-карточки, `VoiceNotePlayer` (`40px`, 5-битный waveform `2px`+`1px`), кружки `240px` и `<canvas>`-спойлер (`250ms` рассеивание) при незыблемом Ghost Mode.

---

## 2. Выполненные работы и архитектурные изменения
1. **Бэкенд и Tauri (`tg-core`, `tg-storage`, `tg-daemon`, `apps/tg-ui/src-tauri`):**
   - **`crates/tg-core`:** добавлены `cache_avatar_rel_path`, `stripped_thumb_to_jpeg` / `stripped_thumb_to_data_uri`, `decode_waveform_5bit`, `resample_waveform`, `gunzip_tgs_to_json`; расширены контракты в `models.rs`, `ipc.rs` и `settings.rs` (`AvailableReactionRecord`, `WebPagePreviewRecord`, `PinnedMessageSummary`, `PeerPhotoUpdated`, `theme_mode`).
   - **`crates/tg-storage`:** миграции и таблицы `peer_photos`, `available_reactions_cache`, `chats.{photo_id, stripped_thumb}`, `messages.media_meta_json`, подпапка `cache/lottie/`, методы `cleanup_old_peer_avatars`, `find_or_unpack_lottie_json`, `save/get_available_reactions`.
   - **`crates/tg-daemon` (`outbound.rs`, `interceptor.rs`, `mtproto.rs`, `ipc.rs`):** обработка `DownloadAvatar { photo_id }`, `FetchAvailableReactions`, парсинг спойлеров, `voice_waveform`, `WebPagePreviewRecord` и списка закрепов, эндпоинты `/api/avatars/{peer_id}/{photo_id}`, `/api/reactions/available`, `/api/lottie/{document_id}` и потоковая отдача `206 Partial Content`. Ghost Mode сохранён (`UpdateStatus` и `ReadHistory` не вызываются).
   - **`apps/tg-ui/src-tauri/src/lib.rs`:** добавлен лимит статики `MAX_STATIC_CACHE_BYTES` (`2 MB`) и маршруты `mirage-cache://localhost/avatar/{peer_id}/{photo_id}` и `/lottie/{doc_id}.json`.
2. **Фронтенд (`apps/tg-ui/src`):**
   - Новые компоненты: [CustomScrollbar.tsx](apps/tg-ui/src/components/CustomScrollbar.tsx), [ReactionsOverlayPortal.tsx](apps/tg-ui/src/components/ReactionsOverlayPortal.tsx), [SpoilerOverlay.tsx](apps/tg-ui/src/components/SpoilerOverlay.tsx).
   - Обновлены [ChatView.tsx](apps/tg-ui/src/components/ChatView.tsx), [MediaLightbox.tsx](apps/tg-ui/src/components/MediaLightbox.tsx), [VoiceNotePlayer.tsx](apps/tg-ui/src/components/VoiceNotePlayer.tsx), [RoundVideoPlayer.tsx](apps/tg-ui/src/components/RoundVideoPlayer.tsx), [IosLeftPane.tsx](apps/tg-ui/src/components/IosLeftPane.tsx), [ProfileInspector.tsx](apps/tg-ui/src/components/ProfileInspector.tsx), [DeletedVaultView.tsx](apps/tg-ui/src/components/DeletedVaultView.tsx), [SettingsView.tsx](apps/tg-ui/src/components/SettingsView.tsx), [Avatar.tsx](apps/tg-ui/src/components/Avatar.tsx), [StickerPlayer.tsx](apps/tg-ui/src/components/StickerPlayer.tsx), [App.tsx](apps/tg-ui/src/App.tsx), [mirageClient.ts](apps/tg-ui/src/api/mirageClient.ts), [mediaCache.ts](apps/tg-ui/src/api/mediaCache.ts), [mirage.ts](apps/tg-ui/src/types/mirage.ts) и [iosLiquidGlass.css](apps/tg-ui/src/styles/iosLiquidGlass.css).

---

## 3. Результаты проверок и верификации
- **Скрипт верификации (`python tools/verify_step18.py`):** `STEP 18 VERIFICATION: PASS` (прошёл после всех правок и финальной пересборки).
- **`cargo test --workspace`:** **58 passed; 0 failed** (`tg-daemon`: `24 passed`, `tg-storage`: `17 passed`, `tg-core`: `13 passed`, `tg-audio`: `4 passed`).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** `0` предупреждений.
- **`cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`:** `0` предупреждений.
- **`npm --prefix apps/tg-ui run build`:** успешно (`tsc --noEmit && vite build`, `130 modules transformed`, `1.81s`).
- **Живой тест на `@<dev_user>` (строго Ghost Mode, `1280×800`):**
  - HTTP-проверка эндпоинтов: `188` чатов (`157` с `photo_id` и `stripped_thumb`); `/api/avatars/{peer_id}/{photo_id}?size=small` -> `200 OK` (`Cache-Control: public, max-age=31536000, immutable`, `11077` байт); `/api/reactions/available` -> `74` реакции с `around_url` и `center_icon_url`; `/api/lottie/5098582486267462019` -> `200 OK` валидный JSON (`7500` байт); `/api/media/1668` с `Range: bytes=0-1023` -> `206 Partial Content` (`Content-Range: bytes 0-1023/60589`, `Accept-Ranges: bytes`).
  - Браузерная проверка на `http://127.0.0.1:4179`: на первом прогоне выявлено автооткрытие `MediaLightbox` из-за непустого `items` при `mediaUrl === null` и синхронные уведомления `ResizeObserver` в `CustomScrollbar`; оба места исправлены и перепроверены. Повторный аудит подтвердил корректный OLED 3-колоночный экран, подгрузку аватарок и обоев, циклический `PinnedBar`, одноразовый клик по `button[aria-label="В конец диалога"]` с мгновенным возвратом в конец, открытие/закрытие `MediaLightbox` по `Escape` и переключение `OLED -> Night -> OLED` (снимок хоста `final_step_77.png`).

---

## 4. Метрики производительности и размера
- **Сборка фронтенда (`Vite v6.4.6`, `130` модулей, `1.81s`):**
  - `dist/index.html`: `0.39 kB` (`gzip: 0.26 kB`)
  - `dist/assets/index-Czxx30p8.css`: `71.59 kB` (`gzip: 13.37 kB`)
  - `dist/assets/core-BUhCcD2K.js`: `2.70 kB` (`gzip: 1.11 kB`)
  - `dist/assets/window-B-3I7AGf.js`: `15.60 kB` (`gzip: 3.92 kB`)
  - `dist/assets/index-CaoCv_MQ.js`: `855.55 kB` (`gzip: 235.24 kB`)
- **Портативный релиз `dist_release/Mirage/` (`python tools/build_release.py`):**
  - `tg-daemon.exe`: `18.69 MB`
  - `Mirage.exe`: `8.93 MB`
  - `my_icons/`: `10 icons copied`
  - Пользовательские `.env` и `dist_release/Mirage/data/` сохранены без перезаписи.

---

## 5. Готовность к следующим шагам
- Обновлены [PROJECT_STATE.md](PROJECT_STATE.md), снимок [PROJECT_SNAPSHOT.md](docs/PROJECT_SNAPSHOT.md), скрипт [verify_step18.py](tools/verify_step18.py) и отчёт [STEP_18_TDESKTOP_7_4_PIXEL_PARITY.md](reports/STEP_18_TDESKTOP_7_4_PIXEL_PARITY.md).
- Рабочее дерево подготовлено к чистому коммиту (без `references/`, `data/`, `dist_release/`, `.env`, `*.db`, `*.session`).
