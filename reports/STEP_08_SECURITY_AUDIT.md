# Отчёт: Аудит безопасности, утечек памяти, гонок и стабильности (Hardening v1.0)

**Проект:** Mirage v1.0 (Telegram Desktop & Background Daemon)  
**Дата:** 2026-11-19  
**Статус проверки:** PASS (0 warnings, 37/37 tests passing, portable release compiled)

---

## 1. Таблица найденных и устранённых проблем

| # | Severity | Файл : строка | Суть проблемы | Как исправлено |
|---|---|---|---|---|
| 1 | **CRITICAL** | `crates/tg-daemon/src/ipc.rs:60` | **Lock Bypass уязвимость:** при `is_locked == true` проверка замка проводилась только в отправке сообщений; маршруты чтения данных (`/api/chats`, `/api/messages`, `/api/search`, `/api/media`, `/api/accounts`, `/api/folders`, `/api/profile`, `/api/settings`) не проверяли замок и отдавали данные в обход экрана блокировки. | Добавлен глобальный `lock_middleware`: при `is_locked == true` все защищённые маршруты отклоняются статусом `423 Locked`. Разрешены только `/health`, `/api/security/lock-status` и `/api/security/unlock`. Написан регрессионный тест `test_security_ipc_blocks_data_when_locked`. |
| 2 | **HIGH** | `crates/tg-daemon/src/ipc.rs:308` | **Утечка криптографических секретов:** `GET /api/settings` возвращал полную структуру `MirageSettings`, включая `passcode_hash` и `passcode_salt`. При последующем сохранении настроек с фронтенда существовал риск затирания хэша. | В `get_settings_handler` и в SSE-событии `SettingsUpdated` поля `passcode_hash` и `passcode_salt` принудительно обнуляются (`None`). В `update_settings_handler` добавлено автоматическое сохранение существующих хэшей из хранилища, если клиент передал `None`. |
| 3 | **HIGH** | `crates/tg-daemon/src/ipc.rs:1402` | **Чрезмерно открытый CORS (`AllowOrigin::Any`):** любой сайт, открытый в браузере пользователя, мог отправлять кросс-доменные запросы к `http://127.0.0.1:<port>`. | `AllowOrigin` ограничен предикатом доверенных локальных источников: `tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`, `http://localhost:*`, `http://127.0.0.1:*`. Также в `auth_middleware` поддержан стандартный заголовок `Authorization: Bearer <token>`. |
| 4 | **HIGH** | `crates/tg-daemon/src/accounts.rs:77`, `crates/tg-daemon/src/ipc.rs:241` | **Потенциальный Path Traversal:** `account_id` в путях `data/accounts/<id>` не проверялся на `..` и спецсимволы; раздача медиафайлов в `serve_media_bytes_handler` не проверяла принадлежность пути целевой директории `media_vault`. | Добавлена функция `is_valid_account_id` (разрешены только `[a-zA-Z0-9_-]`, запрещены `..`, `/`, `\`). В `serve_media_bytes_handler` добавлена канонизация пути (`canonicalize()`) с обязательной проверкой `starts_with(&canonical_media_root)`, иначе `403 Forbidden`. В `load_custom_icons` Tauri добавлена проверка выхода за пределы директории. |
| 5 | **MEDIUM** | `crates/tg-daemon/src/main.rs:70`, `main.rs:125` | **Гонка и дублирование процессов демона:** при повторном запуске демона (или гонке `ensure_daemon_running`) новый процесс мог занять динамический порт и конфликтовать за сессию и БД. | Добавлена функция `check_single_instance`: при наличии живого слушателя на порту из `mirage_ipc.json` новый процесс логирует статус и чисто завершается без порождения зомби-процессов. |
| 6 | **MEDIUM** | `crates/tg-daemon/src/mtproto.rs:161` | **Неограниченный рост кэша пиров `peers_cache`:** при длительной работе демона 24/7 словарь пиров мог бесконечно расти в ОЗУ. | Введена константа `MAX_PEERS_CACHE_ENTRIES = 4096` и функция `insert_peer_cache` с автоматическим вытеснением старых записей. |
| 7 | **MEDIUM** | `crates/tg-daemon/src/ipc.rs:1100`, `crates/tg-audio/src/denoise.rs:122` | **Потенциальный OOM при обработке звука:** декодирование неограниченных WAV-данных в `POST /api/audio/denoise` и `/api/chats/{id}/voice` могло вызвать переполнение памяти. | Установлен жесткий лимит 10 МБ на входной WAV/base64 и лимит длительности 120 секунд. Запросы сверх лимита отклоняются с `413 Payload Too Large` или `AudioError`. |
| 8 | **MEDIUM** | `crates/tg-audio/src/wav.rs:75`, `wav.rs:138` | **Риск паники в аудиопарсере и ресемплере:** в разборе `fmt ` чанка использовался `.try_into().unwrap()`; в `resample_linear` при `from_rate == 0 || to_rate == 0` происходило деление на ноль (NaN/panic). | Заменён `unwrap()` на безопасный разбор байтов из фиксированных срезов; в `resample_linear` добавлена проверка на нулевую частоту с безопасным возвратом исходных сэмплов; проверен `block_align > 0`. Написан тест `test_audio_malformed_and_zero_rate_wav_safe`. |
| 9 | **MEDIUM** | `crates/tg-daemon/src/ipc.rs:97` | **Poisoned Mutex Panic:** при потенциальной панике одного потока все последующие вызовы `.lock().unwrap()` приводили к каскадному падению других хендлеров. | Добавлены методы `state.lock_processor()`, `state.lock_accounts()`, `state.lock_outbound()` с автоматическим восстановлением через `.unwrap_or_else(|p| p.into_inner())`. |
| 10 | **LOW** | `apps/tg-ui/src/audio/wavRecorder.ts:95`, `SettingsView.tsx:330`, `ChatView.tsx:199` | **Утечки дескрипторов аудио и Blob URL во фронтенде:** `URL.createObjectURL` не освобождались через `revokeObjectURL`; при отмене записи микрофона чанки оставались в памяти; `activeRecording` не отменялся при размонтировании `ChatView`. | В `wavRecorder.ts` добавлены `recorderNode.onaudioprocess = null`, очистка `chunks`, `audioCtx.close().catch(...)`; в `SettingsView.tsx` и `ChatView.tsx` гарантирован вызов `URL.revokeObjectURL` и отмена активной записи при unmount. |
| 11 | **LOW** | `tools/build_release.py:73` | **Удаление пользовательских файлов сборщиком:** при повторной сборке релизной папки `shutil.rmtree` удалял локальные `.env` и базу данных `data/`. | Заменено на обновление исполняемых файлов и ассетов без удаления существующей папки `data/` и пользовательского `.env`. |

---

## 2. Результаты аудита памяти и Ghost Mode

### Аудит утечек памяти
- **Rust Backend:**
  - Кэш MTProto пиров строго ограничен: `peers_cache.len() <= 4096`.
  - Потребление рабочего набора памяти (`working_set_bytes`) после сброса WinAPI `K32EmptyWorkingSet` сохраняется на уровне **~0.06 МБ**.
  - Исключены утечки дескрипторов файлов через безопасное закрытие и канонизацию.
- **Frontend (WebView2 / React 18):**
  - Микрофон и `AudioContext`: после остановки записи вызываются `track.stop()` на всех треках `MediaStream`, контекст закрывается с обработкой промиса.
  - Blob URLs: все сгенерированные ссылки (`origUrl`, `denoisedUrl`, `res.blobUrl`) явно освобождаются через `URL.revokeObjectURL`.
  - Все таймеры (`setInterval`) и слушатели окон очищаются в функциях cleanup хуков `useEffect`.

### Аудит Ghost Mode
- Все вызовы `grammers` в `crates/tg-daemon/src/mtproto.rs` проверены построчно:
  - Ни один обработчик не вызывает чтение сообщений (`mark_as_read` отсутствует в кодовой базе).
  - Ни один метод не отправляет статус присутствия `online` (отсутствует `account::UpdateStatus(offline = false)`).
  - Исходящие сообщения, голосовые и массовые удаления передаются напрямую через MTProto без побочной отметки входящих прочитанными.

---

## 3. Результаты тестов, проверки кода и сборки

1. **Rust Workspace Tests (`cargo test --workspace`):**
   - **`tg-audio`:** 4 passed (`test_rnnoise_off_is_passthrough`, `test_audio_malformed_and_zero_rate_wav_safe`, `test_wav_encode_decode_roundtrip`, `test_rnnoise_reduces_stationary_noise`).
   - **`tg-core`:** 9 passed.
   - **`tg-storage`:** 8 passed (включая `test_security_fts5_special_chars_no_crash`).
   - **`tg-daemon`:** 16 passed (включая `test_security_ipc_blocks_data_when_locked`, `test_security_path_traversal_rejected`, `test_ipc_batch_delete_over_100_chunks`, `test_ipc_audio_denoise_and_voice_message`).
   - **Итого:** **37 passed, 0 failed**.
2. **Clippy проверки:**
   - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
   - `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
3. **Frontend Build & TypeScript:**
   - `npm run build` (`tsc --noEmit && vite build`): **0 ошибок TypeScript**, бандл собран (329.59 kB).
4. **Верификатор этапа 7:**
   - `python tools/verify_step7.py`: **STEP 7 VERIFICATION: PASS**.
5. **Сборка портативного релиза `dist_release/Mirage/`:**
   - `Mirage.exe`: 8.69 MB
   - `tg-daemon.exe`: 14.81 MB
   - `my_icons/`: 10 PNG иконок
   - `.env.example`
   - `README_LAUNCH.txt`
   - Пользовательские конфигурации и база данных `data/` бережно сохранены.

---

## 4. Ссылки на модифицированные файлы
- [crates/tg-daemon/src/ipc.rs](crates/tg-daemon/src/ipc.rs) — `lock_middleware`, санитизация секретов, CORS-предикат, лимиты аудио.
- [crates/tg-daemon/src/accounts.rs](crates/tg-daemon/src/accounts.rs) — `is_valid_account_id` и защита от Path Traversal.
- [crates/tg-daemon/src/mtproto.rs](crates/tg-daemon/src/mtproto.rs) — `MAX_PEERS_CACHE_ENTRIES` и безопасная обработка треков.
- [crates/tg-daemon/src/main.rs](crates/tg-daemon/src/main.rs) — `check_single_instance`, тесты безопасности.
- [crates/tg-storage/src/vault.rs](crates/tg-storage/src/vault.rs) — санитизация FTS5 и путей медиа.
- [crates/tg-storage/src/lib.rs](crates/tg-storage/src/lib.rs) — тест FTS5 инъекций.
- [crates/tg-audio/src/wav.rs](crates/tg-audio/src/wav.rs) — паникобезопасный WAV-парсер и ресемплер.
- [crates/tg-audio/src/denoise.rs](crates/tg-audio/src/denoise.rs) — лимит длительности аудио 120с.
- [crates/tg-audio/src/lib.rs](crates/tg-audio/src/lib.rs) — тест `test_audio_malformed_and_zero_rate_wav_safe`.
- [apps/tg-ui/src-tauri/src/lib.rs](apps/tg-ui/src-tauri/src/lib.rs) — канонизация путей иконок.
- [apps/tg-ui/src/audio/wavRecorder.ts](apps/tg-ui/src/audio/wavRecorder.ts) — очистка ресурсов микрофона.
- [apps/tg-ui/src/components/SettingsView.tsx](apps/tg-ui/src/components/SettingsView.tsx) — освобождение Blob URL и интервалов.
- [apps/tg-ui/src/components/ChatView.tsx](apps/tg-ui/src/components/ChatView.tsx) — освобождение Blob URL и очистка записи.
- [apps/tg-ui/src/components/TopMusicPlayer.tsx](apps/tg-ui/src/components/TopMusicPlayer.tsx) — остановка аудио при unmount.
- [tools/build_release.py](tools/build_release.py) — бережная сборка без удаления `.env` и `data/`.
