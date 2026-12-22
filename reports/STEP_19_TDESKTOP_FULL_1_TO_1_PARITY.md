# Отчёт по Шагу №19: Полный живой аудит и переработка Mirage 1-в-1 под официальный Telegram Desktop (`tdesktop`)

## 1. Цель и контекст
По итогам живого визуального аудита Mirage на аккаунте `@<dev_user>` (8 скриншотов «до») и сверки со свежими локальными исходниками официального Telegram Desktop (`references/tdesktop/Telegram/SourceFiles/`: `dialogs.style`, `window.style`, `calls.style`, `calls_box_controller.cpp`, `calls_top_bar.cpp`, `chat_helpers.style`, `chat.style`, `media_player.style`, `info.style`, `history_view_top_bar_widget.cpp`) требовалось полностью перевести дизайн, анимации, плашки, звонки, онлайн-/тайпинг-статусы, профиль, подарки, стикеры и эмодзи в **1-в-1 соответствие официальному Telegram Desktop (`tdesktop`)** при безусловном сохранении Ghost Mode и всех наработок Шагов №16–18.

---

## 2. Выполненные изменения

### 2.1. Бэкенд Rust (`tg-core`, `tg-storage`, `tg-daemon`, `src-tauri`)
- **`crates/tg-core/src/models.rs` & `ipc.rs`:**
  - Добавлены поля `is_online`, `last_seen_text`, `is_verified`, `is_premium`, `emoji_status_doc_id_str` в `ChatRecord` и `PeerInfoDetails`; `photo_id_str`, `avatar_stripped_thumb`, `emoji_status_doc_id_str` в `AccountProfile`; `message`, `pinned_to_top` в `StarGiftRecord`; `ServiceActionRecord`, `document_id_str` и `service_action` в `MessageRecord`.
  - Добавлены SSE-события `DaemonPushEvent::UserStatusUpdated` и `DaemonPushEvent::PeerTyping`.
- **`crates/tg-storage/src/schema.rs`, `vault.rs`, `lib.rs`:**
  - Добавлена миграция `chats.peer_status_json`, методы `update_user_status_meta` и `list_local_call_logs`, сохранение `document_id_str` и `service_action` в `media_meta_json`.
  - Добавлен unit-тест `test_peer_status_persistence_service_calls_and_doc_id_roundtrip`.
- **`crates/tg-daemon/src/mtproto.rs` & `ipc.rs`:**
  - Убраны `:SS` секунды из `format_exact_seen_time` (`"был(а) только что"`, `"был(а) N мин. назад"`, `"был(а) сегодня в HH:MM"`, `"был(а) вчера в HH:MM"`).
  - Реализовано извлечение `is_online`, `last_seen_text`, `is_verified`, `is_premium`, `emoji_status_doc_id_str`, обработка живых `Update::UserStatus`, `UserTyping`, `ChatUserTyping`, `ChannelUserTyping`, парсинг сервисных действий (`PhoneCall`, `GroupCall`, `PinMessage`, `StarGift`, `StarGiftUnique`, `GiftPremium`, `GiftStars`) и `document_id_str`.
  - Исправлен `list_calls`: заменён неподдерживаемый `messages::SearchGlobal` на официальный `messages::Search(peer: InputPeer::Empty, filter: InputMessagesFilterPhoneCalls)` с фолбэком на `vault().list_local_call_logs`.
  - Обогащён `get_profile_handler` полями `photo_id_str`, `avatar_stripped_thumb`, `emoji_status_doc_id_str`.
  - Добавлен unit-тест `test_step19_seen_time_without_seconds_and_call_action_parsing`.
  - Ghost Mode сохранён полностью: вызовы `account::UpdateStatus`, `messages::ReadHistory` и `channels::ReadHistory` отсутствуют.
- **`apps/tg-ui/src-tauri/src/lib.rs`:** добавлена раздача `video/webm` для видеостикеров и кастомных эмодзи через `mirage-cache://`.

### 2.2. Фронтенд 1-в-1 `tdesktop` (`apps/tg-ui/src/`)
- **Звонки и контакты (`CallOverlayModal.tsx`, `CallsContactsModals.tsx`):**
  - Созданы центрированные `tdesktop`-окна `ContactsModal` (сортировка «По времени входа» / «По имени», онлайн-точки, поиск) и `CallsModal` (подчёркнутые вкладки `Все` | `Пропущенные`, направления/длительность вызовов, кнопки быстрого перезвона).
  - Созданы `CallOverlayModal` (`720×520`: пульсирующие кольца голоса вокруг аватара, 4-эмодзи E2EE-ключ с подсказкой, `Камера`/`Экран`/`RNNoise`/`Микрофон`/`Завершить`, безопасный локальный контур Ghost Mode) и верхняя `36px` плашка `ActiveCallBar` при сворачивании звонка.
- **Левый каркас, список чатов и шторка (`TitleBar.tsx`, `Avatar.tsx`, `IosLeftPane.tsx`):**
  - `TitleBar` приведён к `28px` со счётчиком непрочитанных и Windows-контролами.
  - В `Avatar.tsx` введена внешняя обёртка `.ios-avatar-wrap` (`overflow: visible`), благодаря чему зелёная точка онлайна больше не обрезается.
  - В `IosLeftPane.tsx`: `72px` рейл папок с левой `3px` полосой активной папки; `54px` шапка поиска; `62px` двухстрочные диалоги без лишних тегов папок, с онлайн-точками, `IconVerifiedBadge`, анимированными эмодзи-статусами, синим «печатает...», красным `Черновик:` и ПКМ-меню чата; в шторке `280px` добавлены реальная аватарка профиля и верхний правый переключатель `OLED <-> Night Blue`.
- **Лента чата, пикеры и верхний плеер (`ChatView.tsx`, `StickerGifPicker.tsx`, `TopMusicPlayer.tsx`):**
  - Исправлено наложение «изменено HH:MM» на текст: `ios-badge-edited` стал плоским инлайн-текстом, а `.msg-meta-spacer` содержит невидимую копию `{footerContent}` — ширина резервируется пиксель-в-пиксель.
  - Исправлены стикеры в ленте (`document_id_str` fast-path) и кастомные эмодзи в `StickerGifPicker` (`src={fullSrc}` с `fallbackSrc={thumbSrc}`); добавлены jumbo-эмодзи (1–3 шт.), приоритет стандартных Unicode-эмодзи, полоса паков, 5-колоночная сетка стикеров и нижняя панель `Эмодзи | Стикеры | GIF`.
  - Фото и видео в каналах расширены edge-to-edge до `408px` (`width: 100%`), добавлены сервисные карточки звонков и подарков, `📞` и `⋮` в шапке чата, миниатюра `32×32` в `PinnedBar`, бейдж непрочитанных на кнопке `↓`, сохранение черновиков и плоский `38px` верхний плеер `TopMusicPlayer`.
- **3-я колонка профиля и подарки (`ProfileInspector.tsx`, `GiftCardTile.tsx`, `GiftDetailModal.tsx`, `App.tsx`, `iosLiquidGlass.css`):**
  - `ProfileInspector` на широких экранах (`>= 980px`) закрепляется как 3-я правая колонка `336px` (`mode="column"`), сохраняя модальный режим (`mode="modal"`) для «Мой профиль» и узких окон. Исправлена аватарка «Мой профиль» (реальное фото `@<dev_user>`, не иконка «Избранное»).
  - Обычные подарки показывают золотые плашки `★ 50`, `GiftDetailModal` отображает поздравление `gift.message`, синюю кнопку `ОК` и перехватывает `Escape` в capture-фазе без закрытия профиля.
  - Тосты перенесены вниз по центру (`bottom: 64px` как `Ui::Toast` в `tdesktop`), чтобы не перекрывать `ActiveCallBar`, а вкладки `.td-profile-tabs` выровнены без обрезки справа.

---

## 3. Верификация и тестирование
- `npm --prefix apps/tg-ui run build`: **0 errors** (`tsc --noEmit && vite build`).
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **60 passed; 0 failed** (`tg-daemon`: 25, `tg-storage`: 18, `tg-core`: 13, `tg-audio`: 4).
- `python tools/build_release.py`: успешно пересобран портативный релиз в `dist_release/Mirage/` (`tg-daemon.exe` + `Mirage.exe`).
- `python tools/verify_step19.py`: **STEP 19 VERIFICATION: PASS** (включая гигиену CSS: 0 `backdrop-filter`, 0 `content-visibility`, 0 `transition: all`, и целостность Ghost Mode).

---

## 4. Живая визуальная проверка (`@<dev_user>`, `1280×800`, строго read-only Ghost Mode)
Проведена полная проверка с 10 контрольными скриншотами после редизайна:
1. Главный 3-колоночный экран (`72px` рейл + `304px` список с зелёной точкой онлайна + `568px` чат с чёткими стикерами и кнопкой `📞` + `336px` закреплённый `ProfileInspector`).
2. `StickerGifPicker` (`Эмодзи`: Unicode категории + кастомные эмодзи `TRNDX.`; `Стикеры`: верхняя полоса паков + 5-колоночная сетка).
3. Канал «Public Channel»: полноразмерные фото edge-to-edge, неперекрываемые `👁 255.5K изменено 09:54`, быстрая пересылка, нижняя кнопка `ВЫКЛ. УВЕДОМЛЕНИЯ` и кнопка `↓` с бейджем `2`.
4. Шторка и переключение тем `OLED Pure Black <-> Night Blue` по кнопке Луны/Солнца.
5. «Мой профиль» с реальной аватаркой `@<dev_user>`, синим «в сети» и подарками (коллекционный Snoop Dogg `#39 736` + обычные `★ 50`).
6. `GiftDetailModal` с сообщением `«💋💋»`, синей кнопкой `ОК` и проверкой `Escape` (`dialogsBeforeEsc=2 -> dialogsAfterEsc=1`).
7. `CallsModal` с 50 реальными записями звонков, `CallOverlayModal` (`720×520`, `00:00 · HD Opus`, 4-эмодзи E2EE, `RNNoise`) и свёрнутой `36px` верхней плашкой `ActiveCallBar`.

---

## 5. Итог и фиксация шага
- Обновлён `PROJECT_STATE.md`, пересобран снимок `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`).
- Все автоматические и визуальные проверки пройдены; изменения готовы к фиксации чистым Git-коммитом `step 19: ...` без `.env`, `data/`, `*.db`, `*.session`, `references/` и `dist_release/`.
