# Отчёт по Этапу 29: Аудит паритета `tdesktop`/`AyuGram`, 0% CPU и сжатие ОЗУ в фоне, исправление RNNoise в звонках и inline-отображение удалённых сообщений

## 1. Цель этапа
Провести комплексный сравнительный аудит клиента Mirage против официального Telegram Desktop / AyuGram, устранить обнаруженные баги, утечки дескрипторов и памяти, добиться минимального потребления ОЗУ и ~0% CPU в фоне и трее, починить работу шумоподавления RNNoise в звонках, привести отступы/выравнивание/слои интерфейса к единому стандарту, перенести отображение удалённых сообщений прямо внутрь чатов в виде обычных сообщений с компактной иконкой корзины рядом со временем и собрать финальный релиз в `dist_release/Mirage/`.

## 2. Выполненные изменения
- **Паритет протокола Telegram, безопасности и стабильности (`calls.rs`, `mtproto.rs`, `interceptor.rs`, `outbound.rs`, `ipc.rs`, `vault.rs`, `schema.rs`, `metadata.rs`, `settings.rs`):**
  - В `calls.rs` заменена таблица `CALL_EMOJI_TABLE` на точную официальную таблицу из 333 эмодзи (`tdesktop` `calls_emoji_fingerprint.cpp`), добавлена маска `& 0x7F` знакового бита в `compute_call_emojis`, усилена граница `validate_dh_value` (`2^(2048-64)`) и добавлен `ActiveCallRegistry::prune_stale`.
  - В `mtproto.rs` исправлено анти-удаление в каналах через `-100...` (`PeerId::channel(cid).bot_api_dialog_id()`), исправлено обновление текста при `save_edit_history == false` (`interceptor.rs`), добавлена синхронизация папок с Telegram (`messages::UpdateDialogFilter`), добавлены мониторинг `pool_task`, `watch::channel` + `InflightLeaderGuard` во всех 5 `inflight_*` коалескерах, ограничение кэшей и неблокирующие фоновые отправки.
  - В `schema.rs` и `vault.rs` добавлены `PRAGMA journal_size_limit = 8388608`, таблица `messages_fts_map` для O(log N) поиска rowid при индексации FTS5, `increment_unread_count`/`set_unread_count`/`mark_chat_read_up_to` и `shrink_idle_memory`.
  - В `metadata.rs` закрыты пограничные пробелы диапазонов оценки даты создания аккаунта; в `ipc.rs` усилена проверка CORS, вынесен `denoise_wav_bytes` в `spawn_blocking` и убрана демо-заглушка в `get_profile_showcase_handler`.
- **Потребление ОЗУ и 0% CPU в фоне/трее (`tray.rs`, `main.rs`, `apps/tg-ui/src-tauri/Cargo.toml` & `src/lib.rs`, `App.tsx`, `SpoilerOverlay.tsx`, `StickerPlayer.tsx`, `RoundVideoPlayer.tsx`, `TopMusicPlayer.tsx`, `presenceStatus.ts`, `mediaCache.ts`, `GiftBackdropPattern.tsx`, `TitleBar.tsx`):**
  - В `tray.rs` цикл ожидания сообщений трея переведён с 20 Гц `PeekMessageW` + `sleep(50ms)` на блокирующий `GetMessageW`, пробуждаемый через `PostThreadMessageW(WM_APP + 1)`, с фокусировкой существующего окна (`FindWindowW("Mirage")`). В `main.rs` добавлен экспоненциальный backoff переподключения в режиме `"tray"`, а периодический трим теперь очищает `vault.shrink_idle_memory()` перед `trim_working_set()` и не срабатывает на активных звонках.
  - В `apps/tg-ui/src-tauri` добавлены `windows-sys` (`EmptyWorkingSet`, Toolhelp32, одноэкземплярный мьютекс `Local\MirageUiSingleInstanceMutex`), команда `trim_ui_working_set` (сжимает рабочий набор и `Mirage.exe`, и дочерних процессов `msedgewebview2.exe`), автосжатие при сворачивании окна, `spawn_blocking` для `mirage-cache://` и отключение записи `tauri_diag.log` в релизе.
  - На фронтенде при скрытом окне (`document.hidden`) и вне области видимости полностью останавливаются интервалы опроса статуса/времени, анимации спойлеров (`SpoilerOverlay`), GIF `<video>`, `.webm`-стикеры и видеокружки; при сворачивании вызывается `runFullUiRamTrim(true)`.
- **Исправление шумоподавления RNNoise в звонках и аудио (`rnnoisePipeline.ts`, `webrtcCallEngine.ts`, `CallOverlayModal.tsx`, `App.tsx`, `denoise.rs`, `SettingsView.tsx`):**
  - В `rnnoisePipeline.ts` выровнена задержка dry-ветки до **992 сэмплов** (и `0` при `off`) после общего 80 Гц ФВЧ, включён явный моно-даунмикс, уменьшена доля нефильтрованного сигнала в `soft` с 35% до **6%** (`dry: 0.06, wet: 0.94`), добавлен `DynamicsCompressorNode` после RNNoise, валидация заголовка WASM и `onprocessorerror` fallback.
  - В `webrtcCallEngine.ts` отключён конфликтующий браузерный `autoGainControl` при включённом RNNoise, устранена гонка `prepareMediaPromise`, исправлена потеря видео при повторном включении камеры и убраны утечки `AudioContext`.
  - В `App.tsx` исправлено залипание `rnnoise_level` из замыкания SSE (`settingsRef.current.audio.rnnoise_level`), а `onCycleRnnoise` теперь сохраняет уровень в настройки и не вызывает побочных эффектов внутри updater'а. В `denoise.rs` добавлены 80 Гц Butterworth high-pass и компенсация 480 сэмплов для режима `Soft` (`0.90/0.10`).
- **Удалённые сообщения в чате и полировка UI (`Icons.tsx`, `ChatView.tsx`, `ProfileInspector.tsx`, `SettingsView.tsx`, `IosLeftPane.tsx`, `iosLiquidGlass.css`):**
  - Добавлен `IconDeletedMark`: удалённые сообщения отображаются в чатах обычными пузырями/стикерами (удалена полупрозрачная/красная рамка `.deleted-ghost`, по умолчанию `translucent_deleted_messages: false`), а прямо перед временем добавлена компактная иконка корзины (в тёмной пилюле `[🗑 08:23]` поверх стикеров/фото/GIF). Убран «Сейф удалёнок» из бокового меню настроек, шторки, меню чата и инспектора.
  - Выровнена высота заголовка чата (`54px`), заменены `margin-top` межгрупповых отступов на `padding-top` (без искажения виртуализатора, `estimateSize` `84/68`), нормализована шкала `z-index`, поднят порог docked-инспектора до `>= 1180px`, добавлены `overscroll-behavior: contain` и `@supports (text-box: trim-both cap alphabetic)`.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **77 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 14, `tg-daemon`: 34, `tg-storage`: 24).
- `npm run build` (`apps/tg-ui`): **0 errors** (`tsc --noEmit && vite build`, `152` modules).
- `python tools/verify_step28.py`: **10/10 PASS — `STEP 28 VERIFICATION: PASS`**.
- `python tools/verify_step29.py`: **PASS — `STEP 29 VERIFICATION: PASS`**.
- `python tools/build_release.py`: собран финальный портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `21.63 MB`, `Mirage.exe`: `15.90 MB`, `my_icons/`: `10` иконок).

## 4. Применённые практики и ограничения
- Применены стандарты `modern-web-guidance` (`css-layout`, `precise-text-alignment`): добавлено `overscroll-behavior: contain` для вложенных областей прокрутки без scroll chaining и прогрессивное улучшение `text-box: trim-both cap alphabetic` (`@supports`) для оптически ровного выравнивания бейджей и метки времени со значком корзины; в `iosLiquidGlass.css` сохранено 0 запрещённых `backdrop-filter:`, `content-visibility:` и `transition: all`.
- Ограничение по внешним WebRTC TURN: при `p2p_allowed = false` без `PhoneConnection::Webrtc` браузерный движок не может напрямую подключаться к проприетарным MTProto-рефлекторам с `peer_tag`.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), сохранён отчёт `reports/STEP_29_REPORT.md`, создан проверяющий скрипт `tools/verify_step29.py` и выполнен коммит `step 29: ...`.
