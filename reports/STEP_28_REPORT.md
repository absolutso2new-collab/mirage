# Отчёт по Этапу 28: Двусторонние VoIP-звонки `tgcalls` v2, реальный RNNoise 48 кГц, устранение заглушек и редизайн настроек

## 1. Цель этапа
Устранить одностороннюю слышимость в VoIP-звонках (когда собеседник слышит вас, а вы его — нет), реализовать полноценное шумоподавление Xiph RNNoise 48 кГц в реальном времени по спецификации Telegram (`tgcalls` / WebRTC APM), исправить выявленные заглушки, расхождения контрактов и узкие места производительности, а также полностью переработать дизайн, отступы и UX раздела настроек.

## 2. Выполненные изменения
- **Исправление двустороннего звука в VoIP (`apps/tg-ui/src/calls/webrtcCallEngine.ts`, `CallOverlayModal.tsx`, `presenceStatus.ts`, `TopMusicPlayer.tsx`, `crates/tg-daemon/src/calls.rs`, `mtproto.rs`):**
  - В `webrtcCallEngine.ts` реализован официальный протокол однонаправленных каналов `tgcalls` v2 (`InstanceV2Impl` 7.0.0–9.0.0): локальные дорожки добавляются как `sendonly`-трансиверы; входящий `NegotiateChannels` с `exchangeId` собеседника обрабатывается как удалённый OFFER (добавляются `sendonly`-секции с реальным `ssrc` собеседника, срабатывает `pc.ontrack` и отправляется `NegotiateChannels` ANSWER с тем же `exchangeId`), а при входящем звонке локальный offer запускается строго после ответа на первый offer звонящего.
  - Из локального и удалённого SDP удаляются расширения `urn:ietf:params:rtp-hdrext:sdes:mid`, `rtp-stream-id` и `repaired-rtp-stream-id`, мешавшие RTP-демультиплексированию Chromium; фиксируется DTLS-роль (`caller` = client / удалённый `setup: passive`, `callee` = server / удалённый `setup: active`) и открывается SCTP `"data"` канал (`port 5000`, `max-message-size: 262144`).
  - В `mtproto.rs` добавлен `call_signaling_tx_lock` (`tokio::sync::Mutex`) для строго последовательной отправки `seq_out` (без обгона `seq=2` перед `seq=1`), а в `calls.rs` — `CALL_DIAG_LOCK` для атомарной записи `call_diag.log`.
  - В `CallOverlayModal.tsx` единый `<audio data-call-media="true">` вынесен в корень фрагмента и не размонтируется при сворачивании/разворачивании окна звонка; в `presenceStatus.ts` (`pauseOtherMediaElements`) добавлено исключение для `el.dataset.callMedia === 'true'`, а `TopMusicPlayer.tsx` останавливает прочие медиа через `pauseOtherMediaElements`.
- **Реальное шумоподавление RNNoise 48 кГц и serde-исправление (`crates/tg-core/src/settings.rs`, `lib.rs`, `apps/tg-ui/src/audio/rnnoisePipeline.ts`, `wavRecorder.ts`, `App.tsx`):**
  - `NoiseSuppressionLevel` аннотирован `#[serde(rename_all = "lowercase")]` с legacy-алиасами `#[serde(alias = "Off"|"Soft"|"Max")]` — устранены ошибки HTTP 422 при сохранении настроек и тесте `/api/audio/denoise`, добавлен тест `test_step28_noise_suppression_serde_compat`.
  - Установлен `@sapphi-red/web-noise-suppressor` и создан `RnnoiseCallPipeline` (`AudioWorklet` + `rnnoise_simd.wasm` / `rnnoise.wasm`, 80 Гц high-pass, 480-sample delay-aligned микс 65%/35% для `soft` и 100% для `max`, живое переключение `setRnnoiseLevel` без разрыва звонка).
  - `wavRecorder.ts` переведён с `ScriptProcessorNode` на off-main-thread `AudioWorklet` (`mirage-pcm-capture`, 48 кГц) с нулевым выходным гейном (`gain = 0`), выбором `preferred_mic_id` и отключением браузерного NS перед Rust `nnnoiseless`.
- **Устранение заглушек и оптимизация производительности (`main.rs`, `tray.rs`, `IosLeftPane.tsx`, `ChatView.tsx`, `StickerPlayer.tsx`, `mediaCache.ts`, `ConfirmDialog.tsx`):**
  - `network.proxy_url` подключён в циклах коллектора `main.rs`; `advanced.show_tray_icon` управляет видимостью трея при запуске и в реальном времени через `DaemonPushEvent::SettingsUpdated` в `tray.rs`; `network.preload_media_on_scroll` подключён в `ChatView.tsx`.
  - Список чатов в `IosLeftPane.tsx` виртуализирован через `useVirtualizer` с мемоизацией `folderUnreadMap`, `folderTagsByChatId` и `handleChatContextMenu`; `StickerPlayer.tsx` использует общий `SHARED_PLAYBACK_OBSERVER`; в `mediaCache.ts` и `StickerPlayer.tsx` убрано лишнее копирование массивов; `window.confirm` заменён на нативный `<dialog>` (`ConfirmDialog.tsx`).
- **Редизайн настроек и отступов (`SettingsView.tsx`, `IosLeftPane.tsx`, `iosLiquidGlass.css`, `App.tsx`):**
  - В левой панели настроек добавлены цветные иконочные бейджи и переименована вкладка «Звук, Звонки и Сеть»; расширен `.td-folder-rail` (`76px`), обновлены переключатели `.lg-switch` (`42×24px` с цветом `--tg-accent`) и добавлены контуры `:focus-visible`.
  - Полностью переработан `SettingsView.tsx`: индивидуальные заголовки и подзаголовки секций, автосохранение со статус-пилюлей, карточки `.stg-card`, создание и редактирование папок чатов, выбор микрофона и динамиков (`setSinkId` + тест звука), A/B-тест микрофона «До / После RNNoise», светлая и тёмная темы без `backdrop-filter`, `content-visibility` и `transition: all`.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **73 passed; 0 failed** (`tg-core`: 14, `tg-daemon`: 32, `tg-storage`: 23, `tg-audio`: 4).
- `npm run build` (`apps/tg-ui`): **0 errors** (`tsc --noEmit && vite build`, 153 modules, включая `rnnoise.wasm`, `rnnoise_simd.wasm`, `workletProcessor.js`).
- `python tools/verify_step27.py`: **13/13 PASS — `STEP 27 VERIFICATION: PASS`**.
- `python tools/verify_step28.py`: **10/10 PASS — `STEP 28 VERIFICATION: PASS`**.
- `python tools/build_release.py`: собран портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `21.41 MB`, `Mirage.exe`: `15.85 MB`).

## 4. Применённые практики и ограничения
- Применены стандарты `modern-web-guidance` (`css-layout`, `natural-interactions`, `accessibility`): адаптивная CSS Grid раскладка, нативный `<dialog>.showModal()`, явные `<label for>` + `aria-describedby` и доступные `:focus-visible` индикаторы.
- Как и прежде, классические UDP-рефлекторы Telegram (`PhoneConnection::Connection` с 16-байтным `peer_tag` без WebRTC TURN при `p2p_allowed = false`) остаются вне возможностей браузерного WebRTC и требуют P2P или `PhoneConnection::Webrtc` STUN/TURN.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), сохранён отчёт `reports/STEP_28_REPORT.md`, выполнен чистый коммит `step 28: fix two-way VoIP calls, real-time RNNoise, stubs/perf and redesign settings`.
