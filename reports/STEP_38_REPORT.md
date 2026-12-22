# Отчёт по Этапу 38: Глубокий аудит, безопасность, 240+ FPS, устранение багов/заглушек, полировка UI и публичный релиз Mirage v1.0.0

## 1. Цель этапа
Подготовить клиент **Mirage** к публичному выпуску **v1.0.0**: устранить выявленные уязвимости безопасности в Rust-бэкенде, Tauri и UI, убрать узкие места производительности и утечки памяти/DOM ради плавной работы на 240+ FPS, исправить баги и состояния гонки, удалить мёртвый код и заглушки с завершением недостающих функций, доработать светлую тему, адаптивность и доступность (a11y), а также собрать чистый портативный релиз без приватных данных.

## 2. Выполненные изменения
- **Безопасность Rust-бэкенда и Tauri (`Cargo.toml`, `crates/tg-{core,storage,audio,daemon}`, `apps/tg-ui/src-tauri/{Cargo.toml,tauri.conf.json,capabilities/*.json,src/lib.rs}`):**
  - Введён формат хэширования код-пароля `v2$` (100k раундов + rate limiting), убрана подстановка переменных окружения в PowerShell toast (загрузка через `.env`), добавлены `OnceLock<RwLock<RuntimeEnvOverrides>>`, проверка 2048-битного DH-простого с `Drop`-занулением, выгрузка блокирующих операций в `spawn_blocking`, проверка `Host`/CORS/токена на GET/`X-Content-Type-Options: nosniff`, атомарная запись `accounts.json` и panic/crash-хуки.
  - В `src-tauri` усилен `csp` (`object-src 'none'`, `base-uri 'none'`, `frame-ancestors 'none'`), обновлены capabilities, введена канонизация путей звуков и запуск внешних URL через `ShellExecuteW` с блокировкой UNC-путей, убрано разрешение `.svg` для пользовательских иконок, реализованы безопасный drag `WebviewWindow`, атомарный кэш Lottie и GPU-флаги WebView2.
- **Изоляция LockScreen и клиентская безопасность (`App.tsx`, `main.tsx`, `AuthScreen.tsx`, `presenceStatus.ts`, `NotificationOverlayApp.tsx`):**
  - `LockScreen` переведён в режим жёсткого барьера (размонтирование workspace и модалок при блокировке, блокировка Tauri-событий, zoom-хоткеев и SSE-уведомлений, очистка чувствительных данных в RAM/storage), добавлен таймер неактивности `auto_lock_minutes`, клик-перехват `javascript|data|vbscript`, отключение внешней утечки прослушиваемых треков в iTunes API, глобальный обработчик `unhandledrejection` и `AppErrorBoundary` вокруг `NotificationOverlayApp`.
  - В `AuthScreen.tsx` подключены `openExternalUrl` для `my.telegram.org`, сохранение `TG_PROXY_URL`, пустой `phoneInput` по умолчанию, `pollInFlightRef` и i18n.
- **Производительность 240+ FPS и Anti-OOM (`uiStores.ts`, `StickerPlayer.tsx`, `GiftBackdropPattern.tsx`, `VoiceNotePlayer.tsx`, `ChatView.tsx`, `IosLeftPane.tsx`, `ProfileInspector.tsx`, `GiftCardTile.tsx`, `iosLiquidGlass.css`):**
  - В `StickerPlayer.tsx` и `GiftBackdropPattern.tsx` рендер переключён на offscreen `<canvas>` без невалидной опции `hideOnTransparent` и с отвязанным offscreen DOM-контейнером; `VoiceNotePlayer.tsx` обёрнут в `React.memo(VoiceNotePlayerInner)`.
  - Изолированы частые обновления статуса/печати/черновиков/загрузок в `ChatView.tsx` (`ChatHeaderInfoBlock`, `ChatComposerBar`, `ChatUploadDock`, `React.memo`), `IosLeftPane.tsx` (`RowAvatarWithPresence`, `rAF`-ресайз `--left-pane-width` с ограничением диапазона, подписки на `chatsSnapshot`/`blockedPeers` без проброса лишних пропсов) и `ProfileInspector.tsx` (`React.memo`, подписка `globalAudioStore`, кэш `Intl.DateTimeFormat`, кэш геометрии сетки подарков в ref).
  - В `iosLiquidGlass.css` применены `contain: layout style paint`, GPU-анимации `translate3d` (`shimmerSweep`, `tgUploadShimmer`), убран `filter: drop-shadow` на `.td-profile-floating-gift`, при полном сохранении CSS-инвариантов (`0 backdrop-filter:`, `0 content-visibility:`, `0 transition: all`).
- **Устранение багов, заглушек и мёртвого кода (`SettingsView.tsx`, `StoryArchiveModal.tsx`, `CallsContactsModals.tsx`, `MediaLightbox.tsx`, `ConfirmDialog.tsx`, `LiquidToast.tsx`, `TitleBar.tsx`, `i18n.ts`):**
  - Удалены мёртвые файлы `DeletedVaultView.tsx` и `MirageIcon.tsx`, неиспользуемый проп `customIcons` в `TitleBar.tsx` и заглушка `passkeys` в `SettingsView.tsx`.
  - Реализованы `auto_lock_minutes`, `shadow_ban_blocked_users` и доработан `i18n.ts` (`getIntlLocale`, `getCurrentUiLang`, `getCurrentUiLocale`, ключи RU/EN, языки `ru`/`en`/`uk`/`de`).
  - Исправлены гонки при смене чата/размонтировании (`ChatComposerBar`, `handleTranslateEntireChat`, `IosLeftPane.tsx`, `CallsContactsModals.tsx`, `SendGiftModal.tsx`), устаревшее замыкание в `StoryArchiveModal.tsx` (`totalCountRef`), преждевременный `revokeObjectURL` в `MediaLightbox.tsx`, дублирующие ID в `ConfirmDialog.tsx` (`useId()`), `photoPeerId !== 0` в `ProfileInspector.tsx`, очистка таймеров в `LiquidToast.tsx` и удаление завершённых загрузок в `uiStores.ts`.
- **UI/UX, светлая тема, адаптивность и релиз v1.0.0 (`iosLiquidGlass.css`, `NotificationOverlayApp.tsx`, модалки, `Cargo.toml`, `package.json`, `tauri.conf.json`, `README.md`, `LICENSE`, `tools/build_release.py`, `tools/verify_step38.py`):**
  - Исправлены вложенные кнопки в `NotificationOverlayApp.tsx` (`.tg-notif-card-main`) и добавлена синхронизация темы с `mirage_theme_mode` / `prefers-color-scheme`; добавлены стили светлой темы для `.tg-notif-card`, ограничение ширины сообщений `.ios-messages-inner { max-width: 960px }`, адаптивный drawer при `@media (max-width: 1160px)`, `role="dialog" aria-modal="true"` / `role="menu"` и клавиатурная навигация в модалках и `MessageContextMenu.tsx`, `<GlassSwitch>` в `SendGiftModal.tsx` и `.td-range-slider` в `ChatExportModal.tsx`.
  - Подняты версии до `1.0.0` и добавлен `[profile.release]`, созданы `README.md` и `LICENSE`, обновлён `tools/build_release.py` (изолированная сборка из `dist_release/staging/Mirage`, `shell=False`, единая сборка без двойного Vite-прогона).

## 3. Результаты верификации
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, `164` modules).
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **106 passed; 0 failed** (`tg-audio`: 5, `tg-core`: 19, `tg-daemon`: 57, `tg-storage`: 25).
- `cargo test --manifest-path apps/tg-ui/src-tauri/Cargo.toml --lib`: **8 passed; 0 failed**.
- `python tools/verify_step37.py --skip-build`: **PASS — `STEP 37 VERIFICATION: PASS`**.
- `python tools/build_release.py`: **SUCCESS** — `dist_release/Mirage/` (`tg-daemon.exe` `14.31 MB`, `Mirage.exe` `12.04 MB`, `my_icons/` `10` иконок) и чистый архив `dist_release/Mirage_Portable.zip` (`15.38 MB`).
- `python tools/verify_step38.py`: **PASS — `STEP 38 VERIFICATION: PASS`**.

## 4. Применённые практики и ограничения
- Соблюдены все правила `AGENTS.md`: отсутствуют захардкоженные `api_id`/`api_hash`, токены, номера и пути; `tempfile` только в `[dev-dependencies]`; `windows-sys` (`HWND` -> `std::ptr::null_mut()`).
- В `apps/tg-ui/src/styles/iosLiquidGlass.css` сохранены инварианты производительности (`0 backdrop-filter:`, `0 content-visibility:`, `0 transition: all`) наряду с `contain: layout style paint` и `translate3d`.
- Приватные файлы (`.env`, `data/`, `*.db`, `*.session`) полностью исключены из `Mirage_Portable.zip` и индекса Git.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`).
- Добавлен верификационный скрипт `tools/verify_step38.py` и сохранён отчёт `reports/STEP_38_REPORT.md`.
- Выполнена проверка `git status --short` и автокоммит изменений Этапа 38 (`step 38: public release v1.0.0 security, 240fps performance, bugfixes and UI polish`).
