# Отчёт по шагу 22: Полный паритет Telegram Desktop, 240+ FPS оптимизация и исправление 19 замечаний с живых скриншотов

## 1. Цель шага
Закрыть все 19 функциональных, визуальных и производительных замечаний из серии живых скриншотов пользователя по сравнению с официальным Telegram Desktop:
1. Добавить редактор своего профиля («Информация») и окно «Предпросмотр цвета» (`Профиль` | `Имя`, 16+21 палитра, выбор `Фоновый эмодзи`, сброс цвета, примерка коллекционных подарков `Мои`, `ПРИМЕНИТЬ СТИЛЬ`) с реальными MTProto-запросами.
2. Убрать правый пустой зазор в медиа-альбомах с подписью.
3. Обеспечить ввод и отображение Apple iOS 18 эмодзи (вместо системных эмодзи Windows) прямо в поле ввода сообщения.
4. Исправить мелкий просмотр аватара и уход зума в левый верхний угол при прокрутке колёсиком в Lightbox.
5. Устранить обрезку вкладки «Подарки 80» слева, слипание inline-эмодзи с ником (`Contact A`) и лишнюю прозрачность верхней панели чата.
6. Оптимизировать вкладки медиа и 80+ подарков под плавные 240+ FPS и низкое потребление ОЗУ без фоновой нагрузки.
7. Исправить открытие другого фото при клике на несжатый image-документ (`IMG_3385.PNG`).
8. Устранить дёргание статуса, участников и переписки при быстром переключении чатов/каналов.
9. Отделить чат «Избранное» от собственного профиля пользователя.
10. Реализовать загрузку вкладок `Медиа`/`Файлы`/`Ссылки`/`Музыка`/`Голос` во всех группах, каналах и чатах через MTProto.
11. Добавить просмотр списка участников группы и переход в профиль по клику на аватарку или ник рядом с сообщением.
12. Добавить действия «Покинуть группу/канал», «В архив / Вернуть из архива», «Заблокировать» и «Изменить обои».
13. Очистить верхнюю полосу заголовка до одного названия `Mirage` (без `Telegram` и иконки привидения) и убрать пустое пространство снизу в модалке «Написать сообщение».
14. Добавить панель недавних людей и каналов (`Недавние`) при фокусе строки поиска.
15. Открывать все внешние ссылки в системном браузере, а не внутри запертого WebView2.

## 2. Выполненные изменения

### Бэкенд (`tg-core`, `tg-storage`, `tg-daemon`, `apps/tg-ui/src-tauri`)
- **`crates/tg-core/src/models.rs`, `crates/tg-core/src/ipc.rs`:** добавлены `GroupMemberRecord`, поле `name_color` в `ProfileShowcaseResponse`, а также структуры `UpdateProfileColorRequest`, `UpdateProfileInfoRequest`, `UpdateEmojiStatusRequest`.
- **`crates/tg-storage/src/vault.rs`, `crates/tg-storage/src/lib.rs`:** добавлены методы `delete_chat` и `update_chat_archived` с unit-тестом `test_step22_archive_and_delete_chat`.
- **`crates/tg-daemon/src/outbound.rs`, `crates/tg-daemon/src/mtproto.rs`, `crates/tg-daemon/src/ipc.rs`:**
  - `POST /api/profile/update` -> `account::UpdateProfile`
  - `POST /api/profile/color` -> `account::UpdateColor` (цвет профиля, цвет имени, коллекционный подарок и сброс)
  - `POST /api/profile/emoji-status` -> `account::UpdateEmojiStatus`
  - `GET /api/chats/{chat_id}/shared?tab=...` -> `messages::Search` (`InputMessagesFilterPhotoVideo`, `Document`, `Url`, `Music`, `RoundVoice`)
  - `GET /api/chats/{chat_id}/participants` -> `messages::GetFullChat` / `channels::GetParticipants`
  - `POST /api/chats/{chat_id}/leave` -> `channels::LeaveChannel` / `messages::DeleteChatUser` + очистка из SQLite
  - `POST /api/chats/{chat_id}/archive` -> `folders::EditPeerFolders` + `vault.update_chat_archived` + SSE `ChatUpdated`
  - `POST /api/chats/{chat_id}/block` -> `contacts::Block` / `contacts::Unblock`
  - В `FetchProfileShowcase` добавлено заполнение `name_color`.
- **`apps/tg-ui/src-tauri/src/lib.rs`:** добавлена Tauri-команда `open_external_url` (`rundll32.exe url.dll,FileProtocolHandler` с `CREATE_NO_WINDOW` на Windows, валидация схем `https://`, `http://`, `mailto:`, `tg://`).

### Фронтенд (`apps/tg-ui/src`)
- **Новые модули:**
  - `components/ProfileColorEditorModal.tsx` — модальные экраны «Информация» и «Предпросмотр цвета» (`Профиль` | `Имя`, 16+21 палитра, выбор `Фоновый эмодзи`, сброс цвета, сетка коллекционных подарков `Мои`, `ПРИМЕНИТЬ СТИЛЬ`).
  - `components/RichEmojiComposer.tsx` — `contentEditable`-поле ввода с живым рендерингом Apple iOS 18 эмодзи и кастомных эмодзи.
  - `utils/openExternal.ts` — маршрутизация всех внешних ссылок в системный браузер через Tauri `open_external_url`.
- **Обновлённые компоненты и стили:**
  - `components/MediaAlbumGrid.tsx` — `width: 100%` для медиа-альбомов с подписью (устранён правый зазор).
  - `components/MediaLightbox.tsx` — крупное отображение аватаров (`is-avatar`), зум колёсиком от центра (`transformOrigin: '50% 50%'`), защита от подмены фото при клике вне галереи.
  - `components/StickerPlayer.tsx`, `components/GiftCardTile.tsx` — режим `hoverPlay` (0 холостых RAF-тиков на сетке подарков), `IntersectionObserver`-пауза вне экрана, лимит кэша `64` записи.
  - `components/ChatView.tsx` — подключён `RichEmojiComposer`, кэш `peerInfoCacheRef` + `AbortController` (без дёрганий при переключении), включение несжатых image-документов в `galleryItems`, кликабельные аватарка и ник отправителя в группах, пункты меню `⋮` («Изменить обои», «Заблокировать», «Покинуть группу/канал»), Apple-эмодзи в цитатах и `openExternalUrl` в WebPage-карточках.
  - `components/ProfileInspector.tsx` — строгое разделение `isSelfProfile = !chat` от «Избранного», запуск `ProfileColorEditorModal`, вкладка `Участники` с переходом в профиль по клику, подгрузка `getChatSharedTab` для всех вкладок, прогрессивный рендер (`30`/`18`), пункты «Заблокировать» и «Покинуть группу/канал» в меню `Ещё`, `openExternalUrl` во вкладке «Ссылки».
  - `components/IosLeftPane.tsx` — панель недавних чатов/каналов `Недавние` (`mirage_recent_search_peers_v1`) + полоса частых чатов при фокусе поиска, пункты ПКМ-меню («В архив / Вернуть из архива», «Заблокировать», «Покинуть группу/канал»), исправлена высота списка в окне «Написать сообщение».
  - `components/TitleBar.tsx` — оставлена только надпись `Mirage`, индикатор статуса и счётчик непрочитанных (удалены `Telegram` и `<IconGhost>`).
  - `components/FormattedText.tsx`, `App.tsx`, `api/mirageClient.ts`, `types/mirage.ts`, `styles/iosLiquidGlass.css` — полная связка всех обработчиков, открытие профиля любого участника по `userId`, `margin-inline: 0.12em` для `.apple-emoji`, выравнивание `.td-profile-tabs` по левому краю, непрозрачный фон `.ios-chat-header` / `.ios-pinned-bar` и `contain: layout paint style`.

## 3. Результаты проверок и тестов
- `python tools/verify_step22.py`: **STEP 22 VERIFICATION: PASS** (52/52 проверок пройдены, включая строгую проверку Ghost Mode и CSS-гигиены).
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 предупреждений**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml -- -D warnings`: **0 предупреждений**.
- `cargo test --workspace`: **64 passed; 0 failed** (`tg-core`: 13, `tg-audio`: 4, `tg-storage`: 20, `tg-daemon`: 27).
- `npm --prefix apps/tg-ui run build`: **успешно** (`tsc --noEmit && vite build`, 139 модулей, 0 ошибок).
- `python tools/build_release.py`: **успешно** собран портативный релиз в `dist_release/Mirage/` (`tg-daemon.exe` 19.87 MB + `Mirage.exe` 15.59 MB).

## 4. Обновлённые артефакты и документация
- Обновлён `PROJECT_STATE.md`.
- Обновлён `docs/PROJECT_SNAPSHOT.md` (через `python tools/snapshot.py`).
- Создан верификатор `tools/verify_step22.py`.
- Сохранен отчёт `reports/STEP_22_FULL_PARITY_AND_PERF_REPORT.md`.

## 5. Следующие шаги
- Проверить все 19 исправлений на живом аккаунте в новом портативном приложении `dist_release/Mirage/Mirage.exe` (включая нативное открытие ссылок в системном браузере и плавность 240+ FPS на вкладке 80+ подарков).
- При появлении новых визуальных или функциональных пожеланий — собрать список на следующий шаг.
