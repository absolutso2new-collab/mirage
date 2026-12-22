# Отчёт по Этапу 34: Комплексная стабилизация Mirage во время звонков и перетаскивания окна

## 1. Цель этапа
Устранить зависания и фризы Mirage при перетаскивании окна, потере фокуса и во время активных VoIP-звонков, убрать агрессивную постоянную очистку рабочего набора памяти (`EmptyWorkingSet`) и принудительный троттлинг GPU/процессов во время работы, провести нагрузочное тестирование с временным логированием, удалить отладочное логирование и пересобрать релизную сборку.

## 2. Выполненные изменения
- **Устранение дедлоков WebView2 и зависаний при перетаскивании окна (`apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src/components/TitleBar.tsx`):**
  - В `WEBVIEW2_BROWSER_ARGS` (`lib.rs`) удалены нестабильные флаги `--in-process-gpu` (дедлок D3D11/композитора с модальным циклом перемещения Win32), `--renderer-process-limit=1` (объединение окон в один renderer) и `IntensiveWakeUpThrottling` (торможение JS-таймеров WebRTC в свёрнутом/перекрытом окне).
  - В `TitleBar.tsx` удалены дублирующиеся атрибуты `data-tauri-drag-region` (конкурировавшие с `onMouseDown`), добавлен `dragInFlightRef` и debounce 120 мс на `onResized`.
  - В `lib.rs` `start_window_drag` переведён на неблокирующий `PostMessageW(WM_NCLBUTTONDOWN, HTCAPTION)` через `window.run_on_main_thread(...)`, исключающий синхронную блокировку IPC.
- **Защита от агрессивной очистки памяти и троттлинга во время звонка (`apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src/App.tsx`, `apps/tg-ui/src/api/mediaCache.ts`):**
  - В `lib.rs` добавлена команда `set_call_active` (`UI_CALL_ACTIVE`), дедупликация `set_webview_memory_level` и `apply_ui_tree_background_qos`, cooldown 3с после `Moved`/`Resized` (`should_allow_background_throttle`) и поколенческая отмена отложенных задач (`BG_QOS_GEN`).
  - Полностью убран вызов `EmptyWorkingSet` по дочерним процессам WebView2 (`trim_ui_working_set_impl` выполняет только мягкий `SetProcessWorkingSetSize` для хост-процесса и только при явной ручной команде без активного звонка).
  - В `App.tsx` добавлена синхронизация `set_call_active`, автоматический `runFullUiRamTrim` на `blur` убран, на `document.hidden` переведён на мягкий режим с задержкой 15с без `trim_ui_working_set` / `apiClient.trimRam()`, а в `mediaCache.ts` увеличен `keepLimit` (`12` / `32`).
- **Стабилизация аудио, сигналинга и IPC при звонках (`apps/tg-ui/src/components/CallOverlayModal.tsx`, `apps/tg-ui/src/audio/rnnoisePipeline.ts`, `apps/tg-ui/src/calls/webrtcCallEngine.ts`, `apps/tg-ui/src/api/mirageClient.ts`):**
  - В `CallOverlayModal.tsx` `useEffect` для `remoteAudioRef` изолирован с зависимостью только от `[remoteStream]`, чтобы сворачивание/разворачивание оверлея не сбрасывало звук.
  - В `rnnoisePipeline.ts` добавлен watchdog `ensureRunning()`, в `webrtcCallEngine.ts` — защита `statsInFlight` и 8с cooldown на ICE-restart.
  - В `mirageClient.ts` добавлен `AbortController`-таймаут на `fetch` (15с / 60с для тяжёлых медиа) и opt-in gate `mirage_call_diag` для `logCallDiag`.
- **Оптимизация демона (`crates/tg-daemon/src/memory.rs`, `ipc.rs`, `calls.rs`, `main.rs`, `mtproto.rs`, `tray.rs`):**
  - Добавлена двунаправленная `apply_daemon_qos(background: bool)`: на время активного звонка (`set_has_active_calls(true)`) демон выходит из EcoQoS в `NORMAL_PRIORITY_CLASS`; добавлен RAII-guard `ResetCallFlagOnDrop` в `mtproto.rs`.
  - В `ipc.rs` и `tray.rs` заблокированы `trim_working_set` и `shrink_idle_memory` при активном звонке; `call_diag_handler` вынесен в `spawn_blocking`, а `append_call_diag` в `calls.rs` отключён в release без `MIRAGE_CALL_DIAG`/`MIRAGE_DIAG`.
  - Пул Tokio в `main.rs` расширен до `.worker_threads(4)`, периодический трим переведён в `spawn_blocking` и ограничен без UI-клиентов при превышении 96 МБ.

## 3. Результаты верификации
- Диагностический прогон с `MIRAGE_DIAG=1` и `MIRAGE_CALL_DIAG=1` (`python tools/verify_step34.py --diag-stress --skip-build-checks`): `Window probes=25 hung=0 peak_ipc=87.7ms`, чистый `tauri_diag.log`, **PASS**.
- После удаления временного логирования и пересборки `python tools/build_release.py`:
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
  - `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
  - `cargo test --workspace`: **88 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 16, `tg-daemon`: 43, `tg-storage`: 24).
  - `cargo test --manifest-path apps/tg-ui/src-tauri/Cargo.toml --lib`: **2 passed; 0 failed**.
  - `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `156` modules).
  - `python tools/verify_step34.py`: **PASS — `STEP 34 VERIFICATION: PASS`** (`Window probes=25 hung=0 peak_ipc=72.9ms diag=False`, проверено отсутствие `.log` файлов в релизе).
  - `python tools/build_release.py`: собран портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `21.83 MB`, `Mirage.exe`: `16.65 MB`).

## 4. Применённые практики и ограничения
- Сохранены требования CSS-гигиены: `0` запрещённых `backdrop-filter:`, `content-visibility:` и `transition: all`.
- Строгий **Ghost Mode** полностью сохранён (`account::UpdateStatus`, `messages::ReadHistory`, `channels::ReadHistory` отсутствуют в `mtproto.rs`).
- Все временные диагностические логи удалены, `call_diag.log` и `tauri_diag.log` не создаются при обычном релизном запуске.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), сохранён отчёт `reports/STEP_34_REPORT.md`, добавлен проверяющий скрипт `tools/verify_step34.py` и выполнен коммит `step 34: stabilize calls and window drag, disable aggressive WebView2 RAM trimming, add tests`.
