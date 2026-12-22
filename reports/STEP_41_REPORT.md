# Отчёт по Этапу 41: Предрелизный аудит и комплексное доведение Mirage до публичного релиза

## 1. Статус и краткое резюме
Этап 41 полностью выполнен. На основе четырёхстороннего предрелизного аудита ([reports/PRE_RELEASE_AUDIT.md](reports/PRE_RELEASE_AUDIT.md)) реализованы все запланированные исправления по четырём блокам:
- **Блок A:** Zero-Config BYOK-онбординг с шифрованием ключей через Windows DPAPI, полный цикл входа/ошибок и полноценный выход из аккаунта (`auth::LogOut`).
- **Блок B:** Реальный TL-паритет настроек, безопасности (SRP 2FA, Login Email, Active/Web-сеансы, Account TTL), приватности (exceptions allow/disallow, ЧС), выборочной очистки кэша с защитой Сейфа и создания групп/каналов; удаление мёртвых заглушек.
- **Блок C:** Интеграция ESLint (`react-hooks/rules-of-hooks: error`), `PanelErrorBoundary`, устранение гонок/утечек в плеере и инспекторе, виртуализация вкладок через `@tanstack/react-virtual`, ограничение активных Lottie (`MAX_ACTIVE_LOTTIE = 8`), rAF/AudioContext cleanup, anti-CLS и горячие клавиши.
- **Блок D:** Харденинг `mirage-cache://`, HTTP `Host` и `validate_external_url`, добавление `ETag`/`If-None-Match` (`304`), снижение RAM WebView2 (`-42.0%` на активном окне) и автоматическая валидация чистоты `Mirage_Portable.zip`.

---

## 2. Реализованные изменения (Блоки A–D)

### Блок A — Zero-Config BYOK-онбординг, DPAPI и Logout
- **`Cargo.toml`, `crates/tg-daemon/src/config.rs`, `main.rs`:** добавлена feature `Win32_Security_Cryptography`; реализовано шифрование `dpapi_protect` / `dpapi_unprotect` в `<data_dir>/credentials.dpapi` с приоритетом загрузки над `.env`; `validate_api_credentials` проверяет `api_id > 0` и 32-символьный hex `api_hash`; команда `"run"` стартует в standby без `.env` и `.session`; удалены тестовые секреты из `data/.env`.
- **`apps/tg-ui/src-tauri/src/lib.rs`:** поиск родительских dev-каталогов `data` ограничен `#[cfg(debug_assertions)]`, запуск `tg-daemon.exe` защищён `DAEMON_SPAWN_LOCK` с ожиданием IPC до 6 с.
- **`crates/tg-daemon/src/{outbound.rs,mtproto.rs,ipc.rs}`:** структурированные ошибки авторизации (`429` с `retry_after_sec` для `FLOOD_WAIT`), переиспользование QR-сессии, `POST /api/auth/logout` (`auth::LogOut`) с опциями очистки кэша/архивации Сейфа и SSE `AuthStateChanged`.
- **`apps/tg-ui/src/components/AuthScreen.tsx`, `App.tsx`:** валидация `api_id`/`api_hash`, аккордеон инструкции `my.telegram.org`, кнопка «Сменить API-ключи», SVG QR (`QRCode.create`) по `expires_in_sec`, выбор кода страны + таймеры повторной отправки/FLOOD_WAIT, переключатель видимости 2FA; в `App.tsx` отложенная загрузка workspace при `needs_auth` и экспоненциальный backoff подключения.

### Блок B — Настройки, Приватность, Сеансы, Хранилище и Чаты
- **`crates/tg-daemon/src/srp.rs` (новый):** чистая реализация SRP 2FA и PBKDF2-HMAC-SHA512 с проверкой по официальному вектору `grammers-crypto`.
- **`crates/tg-core/src/{ipc.rs,models.rs,settings.rs}`, `crates/tg-daemon/src/{mtproto.rs,ipc.rs}`, `crates/tg-storage/src/vault.rs`:**
  - Реализованы `POST /api/security/2fa` (`account.updatePasswordSettings`), `POST /api/security/email/{send-code,verify}`, `DELETE /api/security/sessions/others` (`auth.resetAuthorizations`), `DELETE /api/privacy/web-sessions` (`account.resetWebAuthorizations`), `POST /api/privacy/account-ttl`, обновление правил приватности с сохранением и редактированием `allow_peers`/`disallow_peers`.
  - Внедрены строковые 64-битные поля `hash_str` (`ActiveSessionRecord`) и `call_id_str` (`CallLogRecord`), маршруты `GET /api/storage/stats` и `POST /api/storage/clear` (сохраняющий `mirage.db*` и `media_vault/`), а также `POST /api/chats/{create-group,create-channel}`.
- **`apps/tg-ui/src/components/{SettingsView.tsx,IosLeftPane.tsx,AccountMenuPopover.tsx}`, `apps/tg-ui/src/api/mirageClient.ts`, `types/mirage.ts`:** добавлены формы 2FA, Login Email, Account TTL, исключения приватности, пикер ЧС, кнопка завершения всех других сеансов/веб-сессий, карточка статистики/очистки хранилища, диалог выхода из аккаунта, реальные модалки создания группы и канала, виртуальный список для контактов и звонков, удаление мёртвой вкладки `'passkeys'` и нерабочих переключателей.

### Блок C — ESLint, стабильность React, память WebView2 и UX
- **`apps/tg-ui/package.json`, `eslint.config.mjs`:** подключён `eslint` + `eslint-plugin-react-hooks` (`"react-hooks/rules-of-hooks": "error"`).
- **`apps/tg-ui/src/components/PanelErrorBoundary.tsx` (новый):** изолированный ErrorBoundary с `resetKey`, подключённый в `App.tsx` (вокруг `TopMusicPlayer`, `ChatView`, `ProfileInspector`) и в `ChatView.tsx` (вокруг `StickerGifPicker`).
- **Исправления гонок и утечек:**
  - `TopMusicPlayer.tsx`: `playSeqRef` отменяет устаревшие `.play()` промисы.
  - `VoiceNotePlayer.tsx`, `main.tsx`, `App.tsx`: очистка слушателей `<audio>`, таймеров скраббинга/буфера и `AudioContext` при ошибке.
  - `ProfileInspector.tsx`: исправлен side effect внутри `setSharedTabItems` (`sharedTabItemsRef` + `loadMoreAbortRef`), уточнён guard `Escape` при открытых модалках/редакторах, все вкладки (`members`, `media`, `gifts`, `files`, `music`, `voice`, `links`) переведены на единый `useVirtualizer`.
  - `StickerPackModal.tsx`: виртуализация рядов стикеров через `useVirtualizer`.
  - `App.tsx`: `AbortSignal` и проверка `messagesReqIdRef` в `handleLoadOlder`/`handleLoadNewer`, сравнение `custom_emoji_id_str` в `reactionsEqual`.
  - `StickerPlayer.tsx`: глобальный пул `MAX_ACTIVE_LOTTIE = 8`, degrade на `'image'` после 350 мс ухода курсора (при сохранении `MAX_CACHE_ENTRIES = 10`).
  - `SpoilerOverlay.tsx`: обнуление `<canvas>` при уходе с экрана и размонтировании.
  - `mediaCache.ts`: проброс `AbortSignal` и 500 мс grace revoke для `ObjectURL` (`MAX_OBJECT_URLS = 48`).
  - `ChatView.tsx`, `RichEmojiComposer.tsx`, `StickerGifPicker.tsx`, `ProfileMusicPlaylistModal.tsx`, `iosLiquidGlass.css`: cleanup всех нетрекнутых rAF, резервация `aspectRatio` (anti-CLS) для фото/видео/GIF/баннеров ссылок, `ellipsis` на fallback-документе, проверка URL предпросмотра через `normalizeExternalUrl`/`isAllowedExternalUrl`, `CustomScrollbar` в плейлисте и горячие клавиши `Ctrl+F` / `Escape` / `ArrowUp` (редактирование последнего исходящего сообщения).

### Блок D — Безопасность Tauri, ETag и чистая Portable-сборка
- **`apps/tg-ui/src-tauri/src/lib.rs`, `crates/tg-daemon/src/ipc.rs`:**
  - `mirage-cache://` строго проверяет `canon.starts_with(&cache_root)` (`data/cache`) и `vault_root` (`data/media_vault`), `.json` разрешён только в `lottie/`, добавлены заголовки `ETag`/`If-None-Match` (`304`) как в `lib.rs`, так и в `ipc.rs`.
  - В `lib.rs` добавлен `validate_external_url` (блокировка UNC, пробелов, спецсимволов и не-HTTP/TG/mailto схем); в `ipc.rs` сделан fail-closed `Host` и канонизация пути удаления обоев.
  - В `WEBVIEW2_BROWSER_ARGS` установлен лимит `--max-old-space-size=256 --lite-mode`.
- **Удаление персональных данных и упаковка (`tauri.conf.json`, `ProfileColorEditorModal.tsx`, `mtproto.rs`, `tools/build_release.py`):**
  - Идентификатор Tauri изменён на `"app.mirage.client"`, удалены все вхождения `<dev_user>` и личного номера из исходников, `tools/build_release.py` исключает `data/`, `.env`, `*.dpapi`, `*.db*`, `*.session`, `*.log` и проверяет итоговый ZIP функцией `verify_portable_zip`.

---

## 3. Замер ОЗУ (Было / Стало) и живая проверка (Mode 1 / Mode 2)

| Метрика памяти (Private Memory, MB) | Было (Шаг 40) | Стало (Шаг 41) | Разница |
| --- | ---: | ---: | ---: |
| `Mirage.exe` (оболочка Tauri UI) | 51.86 MB | 9.75 MB | -42.11 MB (-81.2%) |
| `tg-daemon.exe` (Rust MTProto + SQLite) | 18.76 MB | 18.97 MB | +0.21 MB |
| `msedgewebview2.exe` (сумма всех процессов) | 1122.27 MB | 671.71 MB | -450.56 MB (-40.1%) |
| `msedgewebview2.exe` (главный renderer) | 891.98 MB | 495.34 MB | -396.64 MB (-44.5%) |
| **Итого UI (`Mirage.exe + WebView2`)** | **1174.13 MB** | **681.46 MB** | **-492.67 MB (-42.0%)** |

### Результаты живых проверок
- **Mode 1 (чистая распаковка `Mirage_Portable.zip` в `%TEMP%\mirage_clean_test`, без `.env` и `data/`):**
  - `Mirage.exe` и `tg-daemon.exe` успешно стартовали, создав локальный `Mirage/data/mirage_ipc.json` (без утечки в сторонний каталог).
  - `GET /api/status` вернул `"needs_auth": true, "has_api_credentials": false`; `GET /api/auth/state` вернул `"has_api_credentials": false, "has_session": false, "needs_auth": true`.
  - Визуально по скриншоту окна (`1228×785`) подтверждён корректный рендер карточки «Вход в Mirage» с аккордеоном инструкции `my.telegram.org`, полями `TG_API_ID`, `TG_API_HASH` и `TG_PROXY_URL`.
- **Mode 2 (живой стенд `dist_release/Mirage/Mirage.exe`, строго Ghost Mode):**
  - Подтверждено подключение к Telegram (`"telegram_connected": true, "needs_auth": false`), работа `GET /api/storage/stats` (`59.50 MB` очищаемого кэша и `12.20 MB` защищённого Сейфа).
  - Визуально по скриншоту рабочего окна (`1228×785`) подтверждён штатный рендер списка чатов, кружочка (`round_video`), стикера (`StickerPlayer`) и пузырей без React `#310` и сбоев интерфейса (в `data/crash.log` новых записей при тесте не появилось; присутствовали только прежние записи от более раннего запуска).

---

## 4. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**
- `cargo test --workspace`: **111 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 19, `tg-daemon`: 62, `tg-storage`: 25)
- `cargo test --manifest-path apps/tg-ui/src-tauri/Cargo.toml --lib`: **10 passed; 0 failed**
- `npm --prefix apps/tg-ui run lint`: **0 errors** (`eslint src`)
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `165` modules)
- `python tools/build_release.py`: собраны `dist_release/Mirage/` (`tg-daemon.exe` `22.80 MB`, `Mirage.exe` `16.65 MB`, `my_icons/` `10` иконок) и проверенный чистый архив `dist_release/Mirage_Portable.zip` (`18.63 MB`)
- `python tools/verify_step40.py --skip-build`: **STEP 40 VERIFICATION: PASS**
- `python tools/verify_step41.py`: **STEP 41 VERIFICATION: PASS**

---

## 5. Изменённые файлы и статус коммита
- **Новые файлы:** `reports/PRE_RELEASE_AUDIT.md`, `reports/STEP_41_REPORT.md`, `crates/tg-daemon/src/srp.rs`, `apps/tg-ui/eslint.config.mjs`, `apps/tg-ui/src/components/PanelErrorBoundary.tsx`, `tools/verify_step41.py`.
- **Обновлённые файлы:** `Cargo.toml`, `PROJECT_STATE.md`, `docs/PROJECT_SNAPSHOT.md`, `crates/tg-core/src/{ipc.rs,models.rs,settings.rs}`, `crates/tg-storage/src/vault.rs`, `crates/tg-daemon/src/{config.rs,main.rs,outbound.rs,mtproto.rs,ipc.rs}`, `apps/tg-ui/package.json`, `apps/tg-ui/package-lock.json`, `apps/tg-ui/src-tauri/src/lib.rs`, `apps/tg-ui/src-tauri/tauri.conf.json`, `apps/tg-ui/src/{App.tsx,main.tsx}`, `apps/tg-ui/src/api/{mirageClient.ts,mediaCache.ts}`, `apps/tg-ui/src/types/mirage.ts`, `apps/tg-ui/src/styles/iosLiquidGlass.css`, `apps/tg-ui/src/components/{AuthScreen.tsx,AccountMenuPopover.tsx,CallsContactsModals.tsx,ChatView.tsx,IosLeftPane.tsx,ProfileColorEditorModal.tsx,ProfileInspector.tsx,ProfileMusicPlaylistModal.tsx,RichEmojiComposer.tsx,SettingsView.tsx,SpoilerOverlay.tsx,StickerGifPicker.tsx,StickerPackModal.tsx,StickerPlayer.tsx,TopMusicPlayer.tsx,VoiceNotePlayer.tsx}`, `tools/build_release.py`.
- **Статус коммита:** подготовлен к коммиту в ветке `main` (без `.env`, `data/`, `*.db`, `*.session`, `references/` и `dist_release/`).
