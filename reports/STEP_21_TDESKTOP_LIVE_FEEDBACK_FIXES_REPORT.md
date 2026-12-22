# Отчёт по Шагу 21: Устранение визуальных и функциональных расхождений по итогам живой проверки пользователя (Apple iOS эмодзи, SVG Lottie, профиль Telegram Premium, модалка наборов стикеров, переходы к закрепам и фикс реакций)

## 1. Цель шага
Закрыть все 14 точечных замечаний пользователя по итогам сравнения Mirage с официальным Telegram Desktop на живом аккаунте `@<dev_user>`:
1. Выровнять скругление сгруппированных пузырей сообщений.
2. Исправить переход к закреплённым сообщениям (включая находящиеся за пределами последних 60 сообщений).
3. Отображать реальную аватарку личного канала в профиле собеседника.
4. Извлекать доминантный цвет обложки для фона музыкальной плашки профиля и убрать чёрные рамки у квадратной обложки.
5. Показывать полный номер телефона без цензуры `***` и полный лейбл дата-центра (`DC2, Amsterdam, NL`).
6. Устранить белые артефакты Lottie на подарках (сердце `★ 15`, кольцо `★ 100`) и добавить индикатор скрытых подарков (перечёркнутый глаз).
7. Открывать чужую и свою аватарку в полноэкранном Lightbox + добавить загрузку нового фото своего профиля.
8. Закрывать выпадающее меню `Ещё` в профиле по клику вне меню, по `Escape` и при смене вкладок.
9. Реализовать цветной фон шапки профиля Telegram Premium, фоновый узор и парящие коллекционные подарки вокруг аватарки.
10. По клику на любой стикер в чате открывать модалку набора стикеров с сеткой и кнопками «Добавить стикеры» / «Удалить стикеры».
11. Убрать увеличение стикеров при наведении курсора в чате.
12. Гармонизировать фон строки поиска `.td-search-box` под цвет текущей темы и Liquid Glass.
13. Устранить двойное проигрывание анимации реакции через 1–2 секунды и обесцвечивание эмодзи (`❤` -> белый символ).
14. Заменить системные Windows-эмодзи на настоящие эмодзи **Apple iOS 18** во всём интерфейсе и выстроить палитру эмодзи по схеме официального TG («Недавние -> Смайлы и люди -> Премиум-паки снизу») с мгновенной фоновой предзагрузкой.

---

## 2. Выполненные изменения

### Бэкенд (`crates/tg-core`, `crates/tg-daemon`)
- **`crates/tg-core/src/models.rs` & `crates/tg-core/src/ipc.rs`:**
  - Добавлена структура `ProfileBackdropInfo`, поля `dc_label` и `profile_backdrop` в `AccountProfile`, поля `personal_channel_photo_id_str` и `profile_backdrop` в `PeerInfoDetails`, поля `bio` и `profile_backdrop` в `ProfileShowcaseResponse`.
  - Добавлены типы `StickerSetDetailsResponse`, `StickerSetInstallRequest`, `StickerSetInstallResponse`.
- **`crates/tg-daemon/src/outbound.rs` & `crates/tg-daemon/src/mtproto.rs`:**
  - Добавлены команды `UploadProfilePhoto`, `FetchStickerSetByDoc`, `SetStickerSetInstalled`.
  - Реализован `format_phone_human` (`+7 999 000 1234`, без звёздочек `***`), `extract_profile_backdrop` (поддержка `PeerColor::Color` и `PeerColor::Collectible`), `precache_custom_emoji_docs` и `extract_input_stickerset`.
  - В `FetchChatInfo` добавлено кэширование `personal_channel_photo_id_str` и `PeerRef` личного канала.
  - Реализована загрузка нового аватара через `client.upload_file` + `photos::UploadProfilePhoto` с обновлением `peer_photos` и рассылкой `PeerPhotoUpdated`.
  - Реализованы `messages::GetStickerSet`, `messages::InstallStickerSet`, `messages::UninstallStickerSet` с резервной подгрузкой сообщения по `(chat_id, message_id)` при отсутствии документа в RAM-кэше.
  - Добавлен unit-тест `test_step21_phone_format_and_profile_backdrop`.
- **`crates/tg-daemon/src/ipc.rs`:**
  - Подключены маршруты `POST /api/profile/avatar` (до 16 MB), `GET /api/stickers/set-by-doc/{document_id}`, `POST /api/stickers/set/install`, `POST /api/stickers/set/uninstall`.

### Фронтенд (`apps/tg-ui`)
- **Apple iOS 18 Эмодзи:** сгенерированы локальные ассеты `public/emoji/sheet_apple_64.webp` и `src/utils/appleEmojiMap.json` (4 940 записей, включая варианты без `\uFE0F` вроде `2764`), создан компонент `src/components/AppleEmoji.tsx` (`<AppleEmoji>` + `renderTextWithAppleEmojis`) и внедрён в `FormattedText.tsx`, `ChatView.tsx`, `MessageContextMenu.tsx`, `IosLeftPane.tsx`, `StickerGifPicker.tsx`, `StickerPackModal.tsx`, `StickerPlayer.tsx`, `ProfileInspector.tsx`.
- **SVG Lottie и стабильные реакции (`StickerPlayer.tsx`, `ChatView.tsx`):**
  - В `StickerPlayer.tsx` рендерер Lottie переключён с `'canvas'` на `'svg'` (устранены белые артефакты масок на подарках), а `onComplete` сохранён в `onCompleteRef` и исключён из зависимостей `useEffect` (анимация больше не перезапускается на SSE/перерендерах).
  - Пилюли реакций переведены на `<AppleEmoji>` (исключено отображение монохромного белого сердца `♥`).
- **Модалка набора стикеров (`StickerPackModal.tsx`, `ChatView.tsx`):**
  - Реализован нативный `<dialog closedby="any">` с `showModal()` и JS-фолбэком light-dismiss, заголовком набора, 5-колоночной сеткой и кнопкой «Добавить стикеры (N)» / «Удалить стикеры (N)». Клик по стикеру в чате открывает эту модалку.
- **Переходы к закреплённым сообщениям (`App.tsx`, `ChatView.tsx`):**
  - Добавлен `handleJumpToMessage` через `listMessagesAround(chatId, messageId, 44)` + `pendingJumpRef` в `ChatView.tsx`, обеспечивающий переход и вспышку-подсветку даже к старым закреплённым сообщениям.
- **Профиль, подарки и музыка (`ProfileInspector.tsx`, `GiftCardTile.tsx`, `GiftDetailModal.tsx`, `utils/dominantColor.ts`, `Icons.tsx`):**
  - Добавлены градиентный фон шапки профиля Telegram Premium, узор `GiftBackdropPattern` и парящие кликабельные коллекционные подарки вокруг аватарки.
  - Создан `dominantColor.ts` для вычисления доминантного цвета обложки трека с безопасной контрастностью (`contrast-color()` + фолбэк) и полным кропом обложки без чёрных рамок.
  - В блоке личного канала рендерится реальный `<Avatar>` канала; клик по аватарке открывает `MediaLightbox`; на своём профиле доступна кнопка камеры и пункт меню для загрузки нового фото.
  - Добавлен light-dismiss для меню `Ещё` (`mousedown` outside + `Escape` + смена вкладки).
  - На `GiftCardTile` добавлен бейдж `IconEyeOff` для скрытых подарков (`!saved_to_profile`) и статус «Скрыт из профиля» в `GiftDetailModal`.
- **Стили (`styles/iosLiquidGlass.css`):**
  - Выровнено скругление сгруппированных пузырей, удалён `scale(1.04)` при наведении на стикер, гармонизирован `.td-search-box` под цвет темы/Liquid Glass, сохранена гигиена производительности (0 `backdrop-filter`, 0 `content-visibility`, 0 `transition: all`).

---

## 3. Результаты тестирования и верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **63 passed; 0 failed** (`tg-daemon`: 27, `tg-storage`: 19, `tg-core`: 13, `tg-audio`: 4).
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`, 136 модулей).
- `python tools/build_release.py`: релиз пересобран в `dist_release/Mirage/` (`tg-daemon.exe` 19.37 MB, `Mirage.exe` 15.57 MB).
- `python tools/verify_step21.py`: **STEP 21 VERIFICATION: PASS** (33/33 проверок).
- Живая проверка в браузере (read-only Ghost Mode) подтвердила Apple iOS 18 эмодзи в чатах и превью, гармонизированный поиск, ровные скругления пузырей, переход по закрепу `#1` в историю и открытие модалки стикерпака `актуалочка @example_pack` (`Удалить стикеры 113`) по клику на стикер.

---

## 4. Известные ограничения и заметки
- В живом браузерном прогоне пользователь остановил автоаудит (`BROWSER_USER_TAKEOVER`), чтобы самостоятельно протестировать открытую вкладку `http://localhost:4173/`; `tg-daemon.exe` и `vite preview` оставлены активными для удобства ручной проверки.
- Извлечение доминантного цвета обложки выполняется через offscreen `<canvas>` с `crossOrigin = 'anonymous'`, с автоматическим фолбэком на акцент темы при отсутствии обложки.

---

## 5. Следующие шаги
- Собрать обратную связь пользователя по открытой живой сборке (включая экран собственного профиля `@<dev_user>`, скрытые подарки и палитру эмодзи) и при необходимости внести финальную доводку.
