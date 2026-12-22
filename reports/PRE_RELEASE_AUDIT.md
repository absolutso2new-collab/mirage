# Пре-релизный технический аудит Mirage (`.`)

Дата: 2026-12-02  
Базовый коммит: `3b98db1` (`step 40`)

---

## 1. Заглушки и «мёртвые» кнопки в UI и API

### Сводная таблица по экранам и функциям

| Экран / Функция | Статус | Доказательство (`file:line`) | План доработки |
| :--- | :--- | :--- | :--- |
| **2FA-пароль (облачный пароль)** | **Частично** (только чтение статуса) | `apps/tg-ui/src/components/SettingsView.tsx:1648-1689` (read-only инфо-панель); `crates/tg-daemon/src/mtproto.rs:10160-10165` (`account::GetPassword` без `UpdatePasswordSettings`). | Реализовать `POST /api/security/2fa` + SRP (`account::UpdatePasswordSettings`) для установки/смены/отключения пароля, заменить read-only drawer на интерактивную форму. |
| **Почта для входа (Login Email)** | **Частично** (только чтение маски) | `apps/tg-ui/src/components/SettingsView.tsx:1752-1780` (read-only `login_email_pattern`); в `crates/tg-daemon` отсутствуют `account::SendVerifyEmailCode` и `account::VerifyEmail`. | Реализовать `POST /api/security/email/send-code` и `POST /api/security/email/verify` с TL-вызовами и 2-шаговой формой в drawer. |
| **Активные сессии / устройства** | **Сломано / Частично** | `crates/tg-core/src/models.rs:621` (`ActiveSessionRecord.hash: i64` без `hash_str` теряет точность в JS > `2^53`); `apps/tg-ui/src/components/SettingsView.tsx:492,2287-2301`; `crates/tg-daemon/src/ipc.rs:3005-3049`; отсутствует `auth::ResetAuthorizations`. | Добавить `hash_str: String` в `ActiveSessionRecord`, принимать `String` в `DELETE /api/security/sessions/{hash}`, добавить `DELETE /api/security/sessions/others` (`auth::ResetAuthorizations`) и кнопку в UI. |
| **Веб-сессии (Web Authorizations)** | **Работает** (нет массового сброса) | `apps/tg-ui/src/components/SettingsView.tsx:1854-1927`; `crates/tg-daemon/src/ipc.rs:629-664`; `crates/tg-daemon/src/mtproto.rs:10355-10394` (`hash_str`). | Добавить `DELETE /api/privacy/web-sessions` (`account::ResetWebAuthorizations`) при необходимости. |
| **Чёрный список (Blocked Peers)** | **Работает** (нет добавления из настроек) | `crates/tg-daemon/src/ipc.rs:593-627`; `crates/tg-daemon/src/mtproto.rs:10282-10354`; `apps/tg-ui/src/components/SettingsView.tsx:1782-1852`; `apps/tg-ui/src/components/ProfileInspector.tsx:1276-1287`. | Добавить пикер «Заблокировать пользователя» внутри drawer ЧС в `SettingsView.tsx`. |
| **Правила приватности + исключения** | **Сломано** (стирает исключения) | `crates/tg-daemon/src/mtproto.rs:10201-10244` (`SetPrivacyRule` шлёт `rules: vec![rule]`, стирая `AllowUsers`/`DisallowUsers` на сервере); `apps/tg-ui/src/components/SettingsView.tsx:2038-2050`; мёртвые поля в `crates/tg-core/src/settings.rs:270-274`. | Возвращать `allow_peers`/`disallow_peers` из `GetPrivacy`, передавать и сохранять исключения в `SetPrivacyRule`, добавить редактор исключений в `SettingsView.tsx`, удалить мёртвые поля в `settings.rs`. |
| **Автоудаление аккаунта (Account TTL)** | **Заглушка / Отсутствует** | `apps/tg-ui/src/components/SettingsView.tsx:1691-1725` (есть только `messages::GetDefaultHistoryTtl`); `account::GetAccountTtl` / `SetAccountTtl` отсутствуют в `crates/tg-daemon`. | Добавить `account_ttl_days` в `PrivacySecuritySummary`, `POST /api/privacy/account-ttl` (`account::SetAccountTtl`) и селект в `SettingsView.tsx`. |
| **Очистка кэша / Хранилище (`data/`)** | **Заглушка / Отсутствует** | `apps/tg-ui/src/components/SettingsView.tsx:3184-3295` (только `POST /api/system/trim-ram` в `crates/tg-daemon/src/ipc.rs:2585-2611`); нет подсчёта `data/` и очистки кэша. | Добавить `GET /api/storage/stats` и `POST /api/storage/clear` (строго в `cache/`, не трогая `mirage.db*`, `mirage.session*`, `media_vault/`), UI карточку в `SettingsView.tsx`. |
| **Выход из аккаунта (Log Out)** | **Заглушка / Отсутствует** | Отсутствует `tl::functions::auth::LogOut` в `crates/tg-daemon`; нет `/api/auth/logout` в `ipc.rs`; `mirageClient.ts:583` (`removeAccount`) не вызван в UI. | Реализовать `POST /api/auth/logout` (`auth::LogOut` + очистка/архивация кэша с сохранением/архивацией Vault) и UI в `SettingsView.tsx` / `AccountMenuPopover.tsx`. |
| **«Создать группу» / «Создать канал»** | **Заглушка (подмена)** | `apps/tg-ui/src/components/IosLeftPane.tsx:2029-2051` открывает обычный поиск пользователей (`IosLeftPane.tsx:2192-2263`); в `ipc.rs`/`mtproto.rs` нет `messages::CreateChat` и `channels::CreateChannel`. | Добавить `POST /api/chats/create-group` и `POST /api/chats/create-channel` и реальные модалки создания в `IosLeftPane.tsx`. |
| **No-op тумблеры и мёртвые поля** | **Заглушка** | `AccountMenuPopover.tsx:114-118` (`background_sync_24_7`); `SettingsView.tsx:2086,2155-2179` (`hide_story_views`, `hide_sponsored_ads`, `hide_similar_channels`); `SettingsView.tsx:280` (`'passkeys'`); `settings.rs:270-274,304,314`; `AccountMenuPopover.tsx:189` (неверная подпись); `i18n.ts:402-445` (неполные `uk`/`de`). | Убрать фиктивные тумблеры (`hide_sponsored_ads`, `hide_similar_channels`, `background_sync_24_7`) и `'passkeys'`, поправить подпись `AccountMenuPopover.tsx:189`. |
| **Поиск `TODO`/`FIXME`/`unimplemented!`/`onClick={() => {}}`** | **Чисто** | 0 совпадений в `crates/` и `apps/tg-ui/src/`. | Поддерживать чистоту. |

---

## 2. Баги React, Rules of Hooks (#310), гонки, 64-bit ID, ESLint, Error Boundaries

- **Rules of Hooks (`#310`):** в Step 40 устранены нарушения в `TopMusicPlayer.tsx` и `StickerGifPicker.tsx` (AST-аудит `tools/verify_step40.py` даёт 0 нарушений), но в `apps/tg-ui/package.json:6-31` отсутствуют `eslint`, `eslint-plugin-react-hooks` и скрипт `lint`.
- **Гонка `el.play()`:** `apps/tg-ui/src/components/TopMusicPlayer.tsx:273-303, 436-446` — промис `el.play().then/catch` не имеет флага `cancelled`, при быстром переключении треков старый abort перетирает статус нового трека.
- **Побочный эффект в state updater:** `apps/tg-ui/src/components/ProfileInspector.tsx:519-546` — присваивание `computedNextEntry` внутри `setSharedTabItems(prev => ...)` и чтение на `:540`.
- **Пропущенный `AbortSignal`:**
  - `apps/tg-ui/src/App.tsx:1775, 1816` (`handleLoadOlder`, `handleLoadNewer` без `AbortSignal` и без проверки `messagesReqIdRef`).
  - `apps/tg-ui/src/components/ProfileInspector.tsx:515` (`loadMoreSharedTab` без `AbortController`).
  - `apps/tg-ui/src/api/mediaCache.ts:445, 517-519` (`acquireMediaBytes`/`acquireMediaUrl` игнорируют `options.signal`).
- **Таймеры и слушатели аудио:** `apps/tg-ui/src/components/VoiceNotePlayer.tsx:135-161, 233, 278` — `new Audio(src)` не снимает 4 `addEventListener` при cleanup, а `setTimeout` не очищается при unmount.
- **Потеря точности `Number` на 64-bit ID:**
  - `apps/tg-ui/src/App.tsx:1457` (`reactionsEqual` сравнивает `custom_emoji_id` без `custom_emoji_id_str`).
  - `apps/tg-ui/src/components/ChatView.tsx:542, 4177-4236` + `apps/tg-ui/src/api/mirageClient.ts:411, 419` (передача числового `custom_emoji_id`).
  - `apps/tg-ui/src/components/IosLeftPane.tsx:474` (при поиске не копируется `photo_id_str`), `:1628` и `CallsContactsModals.tsx:509` (`call.call_id` в `key` без `call_id_str`).
- **Error Boundaries:** `apps/tg-ui/src/main.tsx:16-194, 207` — только один корневой `AppErrorBoundary`, нет изоляции панелей (`ChatView`, `ProfileInspector`, `TopMusicPlayer`, `StickerGifPicker`), `setTimeout` в `main.tsx:59` не очищается на unmount.

---

## 3. Память WebView2 (<150–200 МБ) и утечки

- **Кэширование и `ObjectURL` (`apps/tg-ui/src/api/mediaCache.ts`):** `CacheStorage` отключён (`:72-78`), но в `mediaCache.ts:228-237, 267-275` при LRU-вытеснении вызывается немедленный `URL.revokeObjectURL(oldUrl)` без ref-count / grace delay.
- **Lottie и Canvas:**
  - `apps/tg-ui/src/components/StickerPlayer.tsx:560-621, 715-736`: `teardownAnim()` обнуляет canvas при уходе из viewport и unmount, но **нет глобального лимита активных Lottie-инстансов**, и режим `hoverPlay` после первого hover не возвращается в статичный WebP при `mouseleave`.
  - `apps/tg-ui/src/components/SpoilerOverlay.tsx:89-156`: `<canvas 180x140>` никогда не обнуляет `width = 0; height = 0` при уходе из viewport и при unmount (а `reducedMotion` выходит без cleanup).
- **`rAF` и `AudioContext`:**
  - Неотменяемые `requestAnimationFrame` на unmount: `ChatView.tsx:2241, 2247, 3793, 3830, 3944, 4224`, `StickerGifPicker.tsx:904, 959`.
  - Риск утечки `AudioContext` при исключении: `SettingsView.tsx:593-620`, `App.tsx:343-360`.
- **Виртуализация (`@tanstack/react-virtual`):**
  - `ProfileInspector.tsx`: отсутствует виртуализация во вкладках `media` (`:1716`), `files` (`:1873`), `music` (`:2014`), `voice` (`:2099`), `links` (`:2192`), `members` (`:1652`); `gifts` (`:1800`) использует ручное окно.
  - `StickerPackModal.tsx:188-227`: рендерит весь стикерпак без виртуализации.
  - `IosLeftPane.tsx:1554, 1612`: вкладки `contacts` и `calls` не виртуализированы.
- **WebView2 & Tauri (`apps/tg-ui/src-tauri/src/lib.rs`):**
  - `ICoreWebView2_19::SetMemoryUsageTargetLevel` реализован (`lib.rs:1848-1907`), но в `WEBVIEW2_BROWSER_ARGS` (`lib.rs:1688`) установлен `--max-old-space-size=512` (высокий потолок V8).
  - `mirage-cache://` (`lib.rs:2436-2503`) и `stream_file_with_range` (`ipc.rs:1493-1618`) не отдают `ETag` и не обрабатывают `If-None-Match` → `304`.

---

## 4. Безопасность и изоляция данных

- **[High] Symlink escape в `mirage-cache://`:** `apps/tg-ui/src-tauri/src/lib.rs:101, 120, 131, 171, 192` — проверяет `canon.starts_with(&data_dir)` вместо `data_dir/cache` и `data_dir/media_vault`, при этом `.json` разрешён глобально (риск чтения `mirage_ipc.json`/`accounts.json` через симлинк).
- **[High] Отсутствует Windows DPAPI:** `crates/tg-daemon/src/config.rs:196-269` сохраняет `TG_API_ID`, `TG_API_HASH`, `TG_PROXY_URL` открытым текстом в `data/.env`.
- **[Medium] Личные данные в репозитории:**
  - `crates/tg-daemon/src/mtproto.rs:12814-12815` — номер телефона `<test_phone>` / `+<test_phone>` в тесте.
  - `apps/tg-ui/src/components/ProfileColorEditorModal.tsx:615, 951, 956, 989, 997, 1021` — fallback `'<dev_user>'` попадает в production-бинарник.
  - `apps/tg-ui/src-tauri/tauri.conf.json:5` — `"identifier": "dev.<dev_user>.mirage"`.
- **[Medium] URL-валидация и XSS-поверхность:**
  - `apps/tg-ui/src/components/ChatView.tsx:1809` — `<a href={msg.web_page.url} ...>` без `isAllowedExternalUrl`.
  - `apps/tg-ui/src/utils/openExternal.ts:3-9` — `normalizeExternalUrl` пропускает `\\server\share` и `//server/share`, дописывая `https://`.
  - `apps/tg-ui/src-tauri/src/lib.rs:329-367` — `open_external_url` не использует строгий разбор схемы/хоста и не блокирует `\`, пробелы, кавычки.
- **[Low] IPC и сборка:**
  - `crates/tg-daemon/src/ipc.rs:345-352` — пустой/отсутствующий заголовок `Host` проходит проверку.
  - `crates/tg-daemon/src/ipc.rs:7523-7524` — CORS `allow_methods(Any)` и `allow_headers(Any)`.
  - `crates/tg-daemon/src/ipc.rs:7015-7032` — `delete_wallpaper_handler` без `canonicalize` + `starts_with`.
  - `apps/tg-ui/src/api/mirageClient.ts:179-210` — принимает `host` из query-параметров без проверки `127.0.0.1`/`localhost`.
  - `tools/build_release.py:203-209` — неполный deny-list (`mirage_ipc.json`, `accounts.json`, `data/`, `.env.*`) и нет post-build проверки `Mirage_Portable.zip`.

---

## 5. Первый запуск без `.env` и `data/` (Zero-Config Onboarding)

- `crates/tg-daemon/src/main.rs:219-226`: режим `run` падает с `Err("Missing TG_API_ID...")` при отсутствии `.env` (в отличие от `tray`).
- `crates/tg-daemon/src/config.rs:88-102`: `resolve_data_dir()` без `.env` привязывается к CWD вместо `<exe_dir>/data`.
- `crates/tg-daemon/src/config.rs:130-154`: `exe_dir/.env` загружается раньше `data/.env` и перекрывает ключи, сохранённые через UI; проверка идёт только по `TG_API_ID`.
- `apps/tg-ui/src-tauri/src/lib.rs:24-31`: release-билд ищет `../data`, `../../data`, `../../../data` до `<exe_dir>/data`, захватывая чужую папку при запуске рядом.
- `apps/tg-ui/src-tauri/src/lib.rs:801-806, 2519-2522`: гонка двойного спавна `tg-daemon.exe` и короткий таймаут ожидания `2с`.
- `crates/tg-daemon/src/ipc.rs:927`: `auth_qr_start_handler` передаёт `force_reset = true`, убивая `InteractiveAuthSession` при каждом обновлении QR.
- `crates/tg-daemon/src/mtproto.rs:4387-4393, 4635-4679`: нет структурированной классификации ошибок `FLOOD_WAIT_X`, `PHONE_NUMBER_INVALID`, `PHONE_CODE_EXPIRED` и поля `expires_in_sec`.
- `apps/tg-ui/src/components/AuthScreen.tsx`:
  - нет проверки целочисленного `i32` для `api_id` и 32-hex для `api_hash` (`:193-222`);
  - нет аккордеона-инструкции `my.telegram.org` (`:293-304`) и явной кнопки «Сменить API-ключи»;
  - неточная фраза про «MTProto прокси» (`:302`);
  - QR рендерится как PNG `<img src={qrDataUrl}>` вместо SVG (`:141-148, 462`), а автообновление (`:183-191`) опирается на локальные часы и не проверяет `!showSettings`;
  - нет выбора кода страны, кнопки/таймера повторной отправки кода, обратного отсчёта `FLOOD_WAIT_X` и глазка видимости пароля 2FA (`:367`);
  - ошибки отображаются с префиксом `API error 400:` (`mirageClient.ts:273`).
- `apps/tg-ui/src/App.tsx:1410-1445`: при `needs_auth: true` запускается лишний `loadWorkspaceData(client)`, а при недоступности демона 500ms loop без backoff вызывает мигание ошибки.

---

## 6. Дизайн и UX-аудит (паритет с tdesktop / AyuGram OLED)

- **CLS при подгрузке медиа:** `CachedVideoPlayer` (`ChatView.tsx:644-666`) и `GifVideoLoop` (`ChatView.tsx:717-768`) не задают `aspectRatio`; `ProgressivePhoto` (`ChatView.tsx:580`) без размеров не имеет fallback `aspectRatio`; `.tg-webpage-banner` (`ChatView.tsx:1849-1875`, `iosLiquidGlass.css:2303-2316`) схлопывается в `0px` до загрузки изображения.
- **Время в пузырях:** рассинхрон `.msg-meta-spacer` (`11px`, `iosLiquidGlass.css:1792`) vs `.msg-meta` (`11.5px`, `:7705`), а при отображении перевода `.msg-meta.is-inline-abs` наезжает на `.ios-msg-translation` (`ChatView.tsx:1158-1165`).
- **Конфликт `Escape`:** `ProfileInspector.tsx:239-257` проверяет только `!selectedGift` и закрывает инспектор поверх открытых `playlistOpen` / `sendGiftModalOpen` / `storyArchiveOpen` / `editorView`.
- **Skeleton / `stripped_thumb`:** `ProgressivePhoto` и `MediaAlbumGrid` не рендерят `stripped_thumb` до прихода полного фото.
- **Хоткеи:** отсутствуют `Ctrl+F` (поиск в чате), `Escape` (закрытие поиска в чате / выход из `selectionMode`) и `ArrowUp` в пустом композере для редактирования последнего своего сообщения (`RichEmojiComposer.tsx:368-378`).
- **Скроллбар и обрезка:** нет `CustomScrollbar` в `ProfileMusicPlaylistModal.tsx:216` и нет `text-overflow: ellipsis` в `ProfileInspector.tsx:1737` и `ChatView.tsx:1737`.
