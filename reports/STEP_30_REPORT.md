# Отчёт по Этапу 30: Плавающие desktop-уведомления в стиле Telegram, усиленное шумоподавление в звонках и защита долгих звонков от утечек

## 1. Цель этапа
Добавить системные всплывающие уведомления о новых сообщениях поверх экрана в стиле Telegram Desktop, объективно проверить и доработать реальное шумоподавление в звонках (`RNNoise + WebRTC NS2 + сглаженный голосовой гейт`), устранить возможные утечки памяти и лишнюю нагрузку на процессор при длительных звонках, а также пересобрать финальный портативный релиз Mirage.

## 2. Выполненные изменения
- **Плавающие desktop-уведомления Telegram-стиля (`apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src/components/NotificationOverlayApp.tsx`, `main.tsx`, `index.html`, `App.tsx`, `iosLiquidGlass.css`):**
  - В Tauri (`lib.rs`) реализованы потокобезопасная очередь `NOTIF_QUEUE` (максимум 4 карточки) и команды `show_desktop_notification`, `get_desktop_notifications`, `dismiss_desktop_notification`, `dismiss_all_desktop_notifications`, `open_chat_from_notification`.
  - Отдельное прозрачное always-on-top окно `"mirage-notif"` создаётся только при появлении уведомлений (0 МБ ОЗУ и 0% CPU в покое), позиционируется относительно `work_area()` над панелью задач с отступом `12px`, закрывается при очистке стека, а клик по карточке раскрывает окно `main` и открывает нужный чат (`mirage://open-chat`).
  - Добавлен маршрут `?mode=notifications` (`NotificationOverlayApp.tsx` + стили `.tg-notif-*`): тёмные карточки с круглым аватаром/инициалами, строкой вида `Отправитель → Аккаунт`, 2 строками текста с Apple Emoji и плашкой «Скрыть все» при >=2 карточках; при `NewMessage` в `App.tsx` добавлены дедупликация, пропуск заглушённых чатов и уже открытого активного окна чата, а также лёгкий звуковой сигнал без утечки `AudioContext`.
- **Реальное шумоподавление в звонках и телеметрия (`apps/tg-ui/src/audio/rnnoisePipeline.ts`, `apps/tg-ui/src/calls/webrtcCallEngine.ts`):**
  - Замером реального `rnnoise_simd.wasm` в Node выявлено, что чистая модель 2018 года хорошо давит шум кулера (`44.3 dB`), но слабо режет ВЧ-шипение и короткие клики/дыхание в паузах (`3.6–4.9 dB`), а в `webrtcCallEngine.ts` при этом был принудительно отключён браузерный WebRTC NS2.
  - В `rnnoisePipeline.ts` добавлены: моно-ФВЧ `90 Гц`, голосовой ФНЧ (`11500 Гц` для `soft`, `10000 Гц` для `max`), встроенный zero-allocation AudioWorklet `mirage-speech-gate` с плавной огибающей (`5/170/90 мс`, `-46 dB / 0.28` для `soft`, `-40 dB / 0.04` для `max`, bypass в `off`), pre-allocated замеры `measureNoiseReduction()` без выделения памяти на тике и вывод `RNNoise(level=..., in=...dB, out=...dB, cut=...dB)` в `call_diag.log`.
  - В `webrtcCallEngine.ts` включены аппаратные/браузерные `noiseSuppression` (NS2) и `autoGainControl` при активном RNNoise, убран дублирующийся вызов `setRnnoiseLevel`.
- **Защита долгих звонков от утечек ОЗУ и нагрузки на ЦП (`webrtcCallEngine.ts`, `CallOverlayModal.tsx`, `App.tsx`, `crates/tg-daemon/src/calls.rs`):**
  - Удалено состояние `callAudioLevel` из корня `App.tsx` (ранее вызывало 15.4 перерисовки всего дерева в секунду); заменено на прямую подписку `setAudioLevelListener` и мутацию DOM `outerRingRef`/`innerRingRef` в `CallOverlayModal.tsx` только при видимом экране аудиозвонка (`setMeterActive`).
  - Ограничены размеры очередей `pendingIce` (64), `pendingSignals` (64), `supersededOfferExchangeIds` (64), `remoteNegotiateQueue` (32), добавлена очистка `ended`-треков на `pc.ontrack`, при `destroy()` обнуляются все обработчики `RTCPeerConnection` и `RTCDataChannel`, при `document.hidden` останавливаются интервалы статистики/уровня и 1-сек таймеры длительности, а `useEffect` в `CallOverlayModal.tsx` сбрасывают `srcObject = null`.
  - В `calls.rs` обновлён `ActiveCallRegistry::prune_stale`: активные установленные звонки (`shared_key.is_some()`) сохраняются до 24 часов вместо обрыва через 4 часа; добавлен unit-тест `test_step30_prune_stale_preserves_long_established_call`.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **78 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 14, `tg-daemon`: 35, `tg-storage`: 24).
- `npm run build` (`apps/tg-ui`): **0 errors** (`tsc --noEmit && vite build`, `153` modules).
- Node DSP benchmark на собранных `rnnoise_simd.wasm` + `mirage-speech-gate`:
  - `hiss 8kHz (max)`: `-31.4 -> -109.1 dB` (**`77.7 dB`** подавления)
  - `fan pink (max)`: `-32.2 -> -104.2 dB` (**`72.0 dB`** подавления)
  - `white -25dB (max)`: `-24.8 -> -41.4 dB` (**`16.7 dB`** подавления)
  - `speech+noise`: паузы `-18.7 dB` (`soft`: `-18.4 dB`), полезная речь `-18.7 -> -19.1 dB` (без срезки голоса).
- `python tools/verify_step28.py`: **10/10 PASS — `STEP 28 VERIFICATION: PASS`**.
- `python tools/verify_step29.py`: **PASS — `STEP 29 VERIFICATION: PASS`**.
- `python tools/verify_step30.py`: **PASS — `STEP 30 VERIFICATION: PASS`**.
- `python tools/build_release.py`: собран финальный портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `21.63 MB`, `Mirage.exe`: `15.95 MB`, `my_icons/`: `10` иконок).

## 4. Применённые практики и ограничения
- Сохранены все требования `modern-web-guidance` и CSS-гигиены: `0` запрещённых `backdrop-filter:`, `content-visibility:` и `transition: all`; прогрессивное улучшение `text-box: trim-both cap alphabetic` и `overscroll-behavior: contain` сохранены.
- Строгий **Ghost Mode** полностью сохранён (`account::UpdateStatus`, `messages::ReadHistory`, `channels::ReadHistory` не вызываются).
- Уведомления работают без сторонних плагинов за счёт отдельного лёгкого Tauri `WebviewWindow` (`mirage-notif`), который полностью выгружается из памяти при отсутствии активных уведомлений.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), сохранён отчёт `reports/STEP_30_REPORT.md`, добавлен проверяющий скрипт `tools/verify_step30.py` и выполнен коммит `step 30: ...`.
