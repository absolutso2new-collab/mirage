# Отчёт о выполнении Задачи №5 проекта Mirage

## 1. Цель и задачи этапа
Целью этапа являлось создание надёжной платформы мультиаккаунта с неограниченным числом профилей и возможностью 24/7 фоновой синхронизации, внедрение полноценного CRUD-управления папками диалогов и их фильтрации, разработка защитного экрана блокировки с код-паролем, очистки вредоносного Zalgo-текста, расширения настроек Liquid Glass и аудио, а также проведение глубокого технического аудита кодовой базы AyuGram Desktop и TL-слоя `grammers` (Layer 233) для подготовки к полномасштабной реализации Шага 6.

### Основные выполненные задачи:
1. **Технический аудит:** Исследованы механизмы Local Telegram Premium и кастомных эмодзи в `references/AyuGramDesktop`, а также актуальные методы TL-схемы `grammers-tl-types 0.12.0` (Layer 233).
2. **Ядро `tg-core`:** Разработан модуль `metadata.rs` (оценка даты регистрации аккаунтов, санитизация Zalgo-текста, хеширование код-пароля с SHA-256 солью), расширены структуры данных `AccountSlot`, `AccountProfile`, `ChatFolderRecord`, `ActiveSessionRecord`, `PrivacySecurityConfig`, `AdvancedConfig`, `LiquidGlassConfig` (с полной обратной совместимостью через `#[serde(default)]`) и DTO для IPC.
3. **Хранилище `tg-storage`:** Создана таблица `chat_folders` в SQLite, реализованы методы `upsert_folder`, `list_folders`, `delete_folder`, а также атомарный метод массовой отметки диалогов прочитанными `mark_all_chats_read`.
4. **Фоновый демон `tg-daemon`:**
   - Реализован менеджер мультиаккаунта `AccountManager` с изоляцией сессий в `data/accounts/<id>/` и сохранением обратной совместимости со слотом `default`.
   - Добавлены 16 REST-эндпоинтов управления аккаунтами, профилем, метаданными диалогов, папками, сессиями, блокировкой и разблокировкой.
   - Обновлена субкоманда `seed-demo` (добавлен чат «Избранное» с `chat_id=7770001` и 3 демонстрационные папки: «Жизнь», «Разработка», «Новости»).
5. **Интерфейс `apps/tg-ui`:**
   - Разработаны компоненты `LockScreen.tsx` (экран ввода PIN с анимацией встряхивания) и `AccountMenuPopover.tsx` (переключение аккаунтов, тумблеры 24/7, быстрое добавление, действия).
   - Интегрирована библиотека `qrcode` для отрисовки профильного QR-кода с 4 градиентными темами и поддержкой прозрачности.
   - Обновлена левая навигационная колонка `NavRail.tsx` (аватарка профиля, вертикальный список папок с бейджами, замок блокировки).
   - Обновлена колонка `Sidebar.tsx` (фильтрация чатов по критериям активной папки).
   - Обновлена лента `ChatView.tsx` (бейджи ID чата и даты регистрации, показ секунд, кастомные надписи удалённых/отредактированных сообщений, фильтрация Zalgo).
   - Развернуты 7 полноэкранных секций в `SettingsView.tsx` (включая выбор реальных микрофонов и динамиков через Web Audio API, уровни RNNoise, управление ОЗУ и кэшем).
6. **Верификация:** Создан скрипт `tools/verify_step5.py`, валидирующий 5 ключевых тестов, сборку фронтенда, clippy без предупреждений и актуальность снимка проекта.

---

## 2. Архитектурные решения и изменения

### 2.1. Изоляция мультиаккаунта (`AccountManager`)
Для поддержки безлимитного числа аккаунтов без взаимных коллизий сессий внедрена файловая структура:
- Каталог аккаунта: `data/accounts/<account_id>/`.
- Внутри каждого каталога изолированно сохраняются `session.db` (MTProto сессия) и локальные медиафайлы.
- Реестр аккаунтов хранится в `data/accounts/accounts.json`.
- Для обратной совместимости при отсутствии `accounts.json` автоматически мигрируется текущая база данных в слот с `id: "default"`.
- Каждый слот содержит флаг `background_sync_24_7: bool`, позволяющий независимо управлять фоновой синхронизацией сообщений и захватом TTL-медиа для конкретного профиля.

### 2.2. Защита код-паролем и санитизация текста (`metadata.rs`)
- **Хеширование пароля:** Использован алгоритм `SHA-256(passcode + salt)`. Соль генерируется из 16 случайных криптографических байтов и сохраняется в hex-формате в конфигурации `PrivacySecurityConfig`. При вводе неверного PIN-кода возвращается `403 Forbidden`, а на клиенте срабатывает визуальная CSS-анимация `shake`.
- **Защита от Zalgo (Unicode glitch-текста):** Функция `strip_zalgo` фильтрует комбинируемые диакритические символы из блоков Unicode (`0x0300..=0x036F`, `0x0483..=0x0489`, `0x1AB0..=0x1AFF`, `0x1DC0..=0x1DFF`, `0x20D0..=0x20FF`, `0xFE20..=0xFE2F`). Лимит последовательных диакритик ограничен 1 символом на базовую букву, что полностью защищает от переполнения и зависания шрифтового рендерера Blink/WebKit, сохраняя легитимные буквы кириллицы (например, «й», «ё»).
- **Оценка даты создания аккаунта:** Разработана эвристика `estimate_account_creation(id)` на основе исторической динамики роста базы пользователей Telegram:
  * `< 10_000_000`: 2013-2014 г.
  * `< 50_000_000`: 2014-2015 г.
  * `< 200_000_000`: 2016-2017 г.
  * `< 500_000_000`: 2017-2018 г.
  * `< 1_000_000_000`: 2019-2020 г.
  * `< 1_500_000_000`: 2021-2022 г.
  * `< 2_000_000_000`: 2023-2024 г.
  * `>= 2_000_000_000`: 2024-2026 г.

### 2.3. Обратная совместимость `MirageSettings`
Все новые разделы (`privacy: PrivacySecurityConfig`, `advanced: AdvancedConfig`) и новые поля `LiquidGlassConfig` аннотированы `#[serde(default)]`. Это предотвращает ошибки десериализации старых записей из таблицы `app_settings` в SQLite, исключая необходимость сброса настроек пользователя.

---

## 3. Аудит AyuGram и TL-слоя grammers

### 3.1. Механизм Local Telegram Premium в AyuGram Desktop
В ходе исследования исходных текстов `references/AyuGramDesktop/` (файлы `Telegram/SourceFiles/ayu/ayu_settings.cpp`, `Telegram/SourceFiles/data/data_user.cpp`, `Telegram/SourceFiles/main/main_session.cpp`, `Telegram/SourceFiles/history/view/history_view_element.cpp`, `Telegram/SourceFiles/chat_helpers/stickers_list_widget.cpp`) зафиксированы ключевые технические аспекты:
1. **Снятие локальных UI-ограничений:**
   - В `main_session.cpp` метод `session->premium()` при включённой настройке `AyuSettings::localPremium()` форсированно возвращает `true`.
   - Это открывает доступ к UI-компонентам: отправка кастомных эмодзи в текстах, реакциям из расширенных наборов, просмотру премиум-стикеров без блокирующих оверлеев.
2. **Трансформация кастомных эмодзи:**
   - Telegram API на уровне сервера отвергает сообщения с `MessageEntity::CustomEmoji` от пользователей без официальной подписки Premium.
   - AyuGram перехватывает исходящие сообщения и упаковывает кастомные эмодзи в markdown-ссылки специального протокола `tg://emoji?id=<document_id>`.
   - На приёмной стороне в модуле `history_view_element.cpp` (функция `applyLocalPremiumEmoji`) входящий текст сканируется регулярным выражением на ссылки `tg://emoji?id=(\d+)`. Найденные фрагменты парсятся и локально трансформируются в сущность `CustomEmoji` с выставлением флага `.setLocal(true)`.
   - **Вывод:** Для работы кастомных эмодзи между пользователями клиента не требуется отдельный централизованный сервер — используется исключительно детерминированное клиентское преобразование ссылок `tg://emoji?id=...`.

### 3.2. Доступные методы TL-слоя `grammers` (Layer 233)
Аудит схемы `references/grammers/grammers-tl-types/tl/api.tl` в составе `grammers-tl-types = 0.12.0` подтвердил наличие следующих типов и методов MTProto Layer 233 для реализации следующего этапа (Шаг 6):
- **Папки диалогов:**
  * Метод `messages.getDialogFilters` -> возвращает вектор `DialogFilter` (включая `dialogFilter#7438e734`, `dialogFilterDefault#363293ae`, `dialogFilterChatlist#d64a0e32`).
  * Метод `messages.updateDialogFilter` (`flags`, `id`, `filter`) -> серверное создание и изменение папок.
- **Активные сеансы:**
  * Метод `account.getAuthorizations` -> вектор `account.Authorizations` со списком `authorization#ad01d61d` (параметры: `hash:long`, `device_model:string`, `platform:string`, `system_version:string`, `api_id:int`, `app_name:string`, `app_version:string`, `date_created:int`, `date_active:int`, `ip:string`, `country:string`, `region:string`).
  * Метод `account.resetAuthorization` (`hash:long`) -> завершение конкретного сеанса.
- **Подарки (Star Gifts):**
  * Метод `payments.getSavedStarGifts` (`flags`, `exclude_unsaved:flags.0?true`, `exclude_saved:flags.1?true`, `peer:InputPeer`, `offset:string`, `limit:int`) -> `payments.SavedStarGifts`.
  * Типы `starGift#...`, `starGiftUnique#...`, `starGiftAttribute...`.
- **Стикеры, GIF и кастомные эмодзи:**
  * Метод `messages.getAllStickers` (`hash:long`) -> `messages.AllStickers`.
  * Метод `messages.getSavedGifs` (`hash:long`) -> `messages.SavedGifs`.
  * Метод `messages.getCustomEmojiDocuments` (`document_id:Vector<long>`) -> `Vector<Document>`.
- **Музыка профиля:**
  * В Layer 233 поле музыки профиля представлено в структуре `userFull#...` (`saved_music:Document`), а права доступа регулируются через ключ приватности `privacyKeySavedMusic#4532e8d7`.

---

## 4. Тестирование и верификация

### 4.1. Автоматизированные unit- и integration-тесты
Запущен полный цикл тестирования Rust workspace: `cargo test --workspace`.
Все 24 теста пройдены успешно (`24 passed; 0 failed`):

| Крейт | Кол-во тестов | Ключевые валидированные тесты | Результат |
| :--- | :---: | :--- | :---: |
| `crates/tg-core` | 7 | `test_metadata_zalgo_and_passcode_hashing`<br>`test_settings_backward_compatible_deserialization` | **PASS** |
| `crates/tg-storage` | 7 | `test_chat_folders_crud_and_mark_all_read`<br>`test_full_lifecycle_edit_delete_and_russian_fts5` | **PASS** |
| `crates/tg-daemon` | 10 | `test_unlimited_multiaccount_add_5_and_switch`<br>`test_ipc_folders_profile_metadata_and_passcode_lock`<br>`test_seed_demo_data_populates_vault` | **PASS** |
| **Итого** | **24** | **Все 5 ключевых тестов Задачи №5 подтверждены** | **PASS** |

### 4.2. Статический анализ Clippy
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 предупреждений**.
- `cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings`: **0 предупреждений**.

### 4.3. Сборка клиентского интерфейса
- `npm run build` в `apps/tg-ui` (TypeScript 5.8 + Vite 6.4.6): сборка прошла без ошибок, сгенерированы оптимизированные production-бандлы (JavaScript: 294.72 kB, CSS: 7.63 kB).

### 4.4. Прогон верификатора `tools/verify_step5.py`
Результат запуска `python tools/verify_step5.py`:
```text
=== MIRAGE STEP 5 VERIFICATION ===
[OK] Found: crates\tg-core\src\metadata.rs
[OK] Found: crates\tg-daemon\src\accounts.rs
[OK] Found: apps\tg-ui\src\components\LockScreen.tsx
[OK] Found: apps\tg-ui\src\components\AccountMenuPopover.tsx
[RUN] cargo test --workspace (cwd=.)
[OK] Verified test: test_unlimited_multiaccount_add_5_and_switch
[OK] Verified test: test_chat_folders_crud_and_mark_all_read
[OK] Verified test: test_metadata_zalgo_and_passcode_hashing
[OK] Verified test: test_settings_backward_compatible_deserialization
[OK] Verified test: test_ipc_folders_profile_metadata_and_passcode_lock
[OK] All workspace tests passed successfully.
[RUN] cargo clippy --workspace --all-targets -- -D warnings (cwd=.)
[OK] Workspace clippy passed with 0 warnings.
[RUN] npm run build (cwd=apps\tg-ui)
[OK] Frontend npm build (TypeScript + Vite) succeeded.
[RUN] cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings (cwd=.)
[OK] Tauri src-tauri clippy passed with 0 warnings.
[RUN] python tools/snapshot.py (cwd=.)
[OK] tools/snapshot.py executed successfully.
[OK] Found 'AccountManager' in docs/PROJECT_SNAPSHOT.md
[OK] Found 'ChatFolderRecord' in docs/PROJECT_SNAPSHOT.md
[OK] Found 'PrivacySecurityConfig' in docs/PROJECT_SNAPSHOT.md

==============================
STEP 5 VERIFICATION: PASS
==============================
```

---

## 5. Заключение и готовность к следующему этапу
Задача №5 выполнена в полном объёме согласно ТЗ:
1. Архитектура мультиаккаунта полностью готова к одновременному обслуживанию неограниченного числа учетных записей Telegram в изолированных средах.
2. Интерфейс `apps/tg-ui` расширен полноценным экраном ввода код-пароля, переключателем папок, генератором профильных QR-кодов и продвинутыми настройками.
3. Проведён исчерпывающий технический аудит `AyuGramDesktop` и схемы `grammers-tl-types 0.12.0` (Layer 233), зафиксировавший точные сигнатуры типов и методов для бесшовной реализации следующей задачи.
4. Проект находится в стабильном состоянии: `cargo test` (24/24 PASS), `clippy` (0 warnings), `verify_step5.py` (PASS).
5. Система готова к переходу к **Задаче №6**.
