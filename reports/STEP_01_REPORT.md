# Отчёт по задаче №1: Модели ядра (tg-core) и локальный сейф SQLite + FTS5 (tg-storage)

**Проект:** Mirage  
**Дата:** 2026-11-19  
**Исполнитель:** Senior Rust разработчик  
**Роль:** Под руководством Lead Engineer  
**Статус:** Выполнен успешно (STEP 1 VERIFICATION: PASS)

---

## 1. Выполненные задачи и затронутые файлы

1. **`Cargo.toml`** — Добавлены общие зависимости воркспейса: `serde`, `serde_json`, `thiserror`, `rusqlite` (bundled), `tempfile`.
2. **`crates/tg-core/Cargo.toml`** — Подключены зависимости `serde`, `serde_json`, `thiserror`.
3. **`crates/tg-core/src/models.rs`** — Созданы публичные структуры и перечисления: `ChatType`, `ChatRecord`, `MessageRecord`, `MessageEditRecord`, `MediaKind`, `MediaRecord`, `SearchHit`.
4. **`crates/tg-core/src/settings.rs`** — Созданы структуры конфигурации со значениями по умолчанию: `MirageSettings`, `GhostModeConfig`, `AudioConfig`, `NoiseSuppressionLevel`, `NetworkConfig`, `LiquidGlassConfig`.
5. **`crates/tg-core/src/lib.rs`** — Подключены модули `models` и `settings`, добавлены unit-тесты JSON roundtrip для настроек и сообщений.
6. **`crates/tg-storage/Cargo.toml`** — Подключены зависимости `tg-core`, `rusqlite`, `serde`, `serde_json`, `thiserror`, `tempfile` (в dev-dependencies).
7. **`crates/tg-storage/src/error.rs`** — Описан тип ошибок `StorageError` и псевдоним `StorageResult<T>`.
8. **`crates/tg-storage/src/schema.rs`** — Реализованы обязательные PRAGMA (WAL, NORMAL synchronous, foreign keys, cache size -2000 KiB, temp store MEMORY, busy timeout 5000ms), миграции таблиц `chats`, `messages`, `message_edits`, `media_files`, `app_settings` и виртуальной таблицы FTS5 `messages_fts` (tokenize='unicode61').
9. **`crates/tg-storage/src/vault.rs`** — Реализована структура `Vault` с полным набором методов (CRUD для чатов и сообщений, история правок, мягкое удаление, санитизация путей и сохранение медиа, FTS5 полнотекстовый поиск с защитой от спецсимволов, управление настройками).
10. **`crates/tg-storage/src/lib.rs`** — Реэкспорт интерфейсов и 4 глубоких unit-теста (`test_wal_and_low_ram_cache_pragma`, `test_full_lifecycle_edit_delete_and_russian_fts5`, `test_media_vault_and_ttl_and_path_sanitization`, `test_settings_roundtrip`).
11. **`AGENT_PROTOCOL.md`** — Добавлено постоянное правило авто-коммитов Git (пункт 8).
12. **`PROJECT_STATE.md`** — Обновлён статус проекта (Этап 1 завершён), описаны новые структуры и модули.
13. **`docs/PROJECT_SNAPSHOT.md`** — Актуализирован снимок проекта (дерево, toml, состояние, публичные контракты).
14. **`tools/verify_step1.py`** — Написан автотест-валидатор Шага 1.
15. **`reports/STEP_01_REPORT.md`** — Сохранён полный отчёт по Шагу 1.

---

## 2. Актуальное дерево проекта

```
tgrust/
├── crates/
│   ├── tg-core/
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── models.rs
│   │   │   └── settings.rs
│   │   └── Cargo.toml
│   ├── tg-daemon/
│   │   ├── src/
│   │   │   └── main.rs
│   │   └── Cargo.toml
│   └── tg-storage/
│       ├── src/
│       │   ├── error.rs
│       │   ├── lib.rs
│       │   ├── schema.rs
│       │   └── vault.rs
│       └── Cargo.toml
├── docs/
│   └── PROJECT_SNAPSHOT.md
├── reports/
│   ├── STEP_00_REPORT.md
│   └── STEP_01_REPORT.md
├── tools/
│   ├── fetch_refs.ps1
│   ├── snapshot.py
│   ├── verify_step0.py
│   └── verify_step1.py
├── .env.example
├── .gitignore
├── AGENT_PROTOCOL.md
├── Cargo.lock
├── Cargo.toml
└── PROJECT_STATE.md
```

---

## 3. Публичные контракты

### Крейт `tg-core`
```rust
// tg-core/src/lib.rs
pub const APP_NAME: &str = "Mirage";
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn health_check() -> &'static str;

// tg-core/src/models.rs
pub enum ChatType { Private, Group, Supergroup, Channel }
pub struct ChatRecord { pub chat_id: i64, pub chat_type: ChatType, pub title: String, pub username: Option<String>, pub unread_count: i32, pub last_message_id: Option<i64>, pub updated_at: i64 }
pub struct MessageRecord { pub chat_id: i64, pub message_id: i64, pub sender_id: Option<i64>, pub sender_name: Option<String>, pub text: String, pub reply_to_msg_id: Option<i64>, pub sent_at: i64, pub edited_at: Option<i64>, pub is_outgoing: bool, pub is_deleted: bool, pub deleted_at: Option<i64>, pub has_media: bool }
pub struct MessageEditRecord { pub id: i64, pub chat_id: i64, pub message_id: i64, pub old_text: String, pub edited_at: i64 }
pub enum MediaKind { Photo, Video, RoundVideo, Voice, Audio, Document, Sticker, Other }
pub struct MediaRecord { pub id: i64, pub chat_id: i64, pub message_id: i64, pub kind: MediaKind, pub local_path: String, pub original_name: Option<String>, pub mime_type: Option<String>, pub size_bytes: i64, pub is_ttl: bool, pub saved_at: i64 }
pub struct SearchHit { pub chat_id: i64, pub message_id: i64, pub snippet: String, pub is_deleted: bool, pub is_from_edit_history: bool, pub timestamp: i64 }

// tg-core/src/settings.rs
pub enum NoiseSuppressionLevel { Off, Soft, Max }
pub struct GhostModeConfig { pub hide_read_receipts: bool, pub hide_online_status: bool, pub hide_typing: bool, pub hide_story_views: bool, pub save_deleted_messages: bool, pub save_edit_history: bool, pub auto_save_ttl_media: bool }
pub struct AudioConfig { pub rnnoise_level: NoiseSuppressionLevel, pub high_bitrate_voice: bool }
pub struct NetworkConfig { pub proxy_url: Option<String>, pub preload_media_on_scroll: bool, pub send_photos_uncompressed: bool }
pub struct LiquidGlassConfig { pub opacity: f32, pub blur_radius: f32, pub refraction_strength: f32, pub water_ripple_enabled: bool, pub accent_color: String, pub font_family: String, pub custom_icons_dir: Option<String> }
pub struct MirageSettings { pub ghost: GhostModeConfig, pub audio: AudioConfig, pub network: NetworkConfig, pub theme: LiquidGlassConfig }
```

### Крейт `tg-storage`
```rust
// tg-storage/src/error.rs
pub enum StorageError { Sqlite(rusqlite::Error), Io(std::io::Error), Json(serde_json::Error), NotFound(String) }
pub type StorageResult<T> = Result<T, StorageError>;

// tg-storage/src/vault.rs
pub struct Vault { /* private fields */ }
impl Vault {
    pub fn open(db_path: impl AsRef<Path>, media_root: impl AsRef<Path>) -> StorageResult<Self>;
    pub fn open_in_memory(media_root: impl AsRef<Path>) -> StorageResult<Self>;
    pub fn upsert_chat(&self, chat: &ChatRecord) -> StorageResult<()>;
    pub fn list_chats(&self, limit: usize) -> StorageResult<Vec<ChatRecord>>;
    pub fn save_message(&mut self, msg: &MessageRecord) -> StorageResult<()>;
    pub fn get_message(&self, chat_id: i64, message_id: i64) -> StorageResult<Option<MessageRecord>>;
    pub fn list_messages(&self, chat_id: i64, limit: usize, offset: usize) -> StorageResult<Vec<MessageRecord>>;
    pub fn record_message_edit(&mut self, chat_id: i64, message_id: i64, new_text: &str, edited_at: i64) -> StorageResult<bool>;
    pub fn get_edit_history(&self, chat_id: i64, message_id: i64) -> StorageResult<Vec<MessageEditRecord>>;
    pub fn mark_messages_deleted(&mut self, chat_id: i64, message_ids: &[i64], deleted_at: i64) -> StorageResult<usize>;
    pub fn save_media_bytes(&self, chat_id: i64, message_id: i64, kind: MediaKind, original_name: Option<&str>, mime_type: Option<&str>, is_ttl: bool, saved_at: i64, bytes: &[u8]) -> StorageResult<MediaRecord>;
    pub fn list_media_for_message(&self, chat_id: i64, message_id: i64) -> StorageResult<Vec<MediaRecord>>;
    pub fn search_messages(&self, query: &str, chat_id: Option<i64>, include_deleted: bool, limit: usize) -> StorageResult<Vec<SearchHit>>;
    pub fn save_settings(&self, settings: &MirageSettings, updated_at: i64) -> StorageResult<()>;
    pub fn load_settings(&self) -> StorageResult<MirageSettings>;
    pub fn check_pragmas(&self) -> StorageResult<(String, i64)>;
}
```

### SQL-схема SQLite
```sql
CREATE TABLE IF NOT EXISTS chats (chat_id INTEGER PRIMARY KEY, chat_type TEXT NOT NULL, title TEXT NOT NULL, username TEXT, unread_count INTEGER NOT NULL DEFAULT 0, last_message_id INTEGER, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS messages (chat_id INTEGER NOT NULL, message_id INTEGER NOT NULL, sender_id INTEGER, sender_name TEXT, text TEXT NOT NULL, reply_to_msg_id INTEGER, sent_at INTEGER NOT NULL, edited_at INTEGER, is_outgoing INTEGER NOT NULL DEFAULT 0, is_deleted INTEGER NOT NULL DEFAULT 0, deleted_at INTEGER, has_media INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (chat_id, message_id));
CREATE INDEX IF NOT EXISTS idx_messages_chat_time ON messages (chat_id, sent_at DESC);
CREATE TABLE IF NOT EXISTS message_edits (id INTEGER PRIMARY KEY AUTOINCREMENT, chat_id INTEGER NOT NULL, message_id INTEGER NOT NULL, old_text TEXT NOT NULL, edited_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS idx_edits_msg ON message_edits (chat_id, message_id, edited_at ASC);
CREATE TABLE IF NOT EXISTS media_files (id INTEGER PRIMARY KEY AUTOINCREMENT, chat_id INTEGER NOT NULL, message_id INTEGER NOT NULL, kind TEXT NOT NULL, local_path TEXT NOT NULL, original_name TEXT, mime_type TEXT, size_bytes INTEGER NOT NULL, is_ttl INTEGER NOT NULL DEFAULT 0, saved_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS idx_media_msg ON media_files (chat_id, message_id);
CREATE TABLE IF NOT EXISTS app_settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(chat_id UNINDEXED, message_id UNINDEXED, is_edit UNINDEXED, body, tokenize='unicode61');
```

---

## 4. Результаты автотестов и проверок

### 4.1. Вывод `cargo test --workspace`
```
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src\lib.rs (target\debug\deps\tg_core-c999bcca34589195.exe)

running 3 tests
test tests::test_core_health_check ... ok
test tests::test_message_record_json_roundtrip ... ok
test tests::test_settings_json_roundtrip ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (target\debug\deps\tg_daemon-9ae8895839cea70c.exe)

running 1 test
test tests::test_boot_banner ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (target\debug\deps\tg_storage-6b36d683854e9708.exe)

running 5 tests
test tests::test_storage_ready ... ok
test tests::test_wal_and_low_ram_cache_pragma ... ok
test tests::test_settings_roundtrip ... ok
test tests::test_full_lifecycle_edit_delete_and_russian_fts5 ... ok
test tests::test_media_vault_and_ttl_and_path_sanitization ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

   Doc-tests tg_core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests tg_storage

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### 4.2. Вывод `cargo clippy --workspace --all-targets -- -D warnings`
```
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.08s
```
*(Все предупреждения устранены, проверка пройдена).*

### 4.3. Вывод `python tools/verify_step1.py`
```
=== STARTING STEP 1 VERIFICATION ===

--- 1. Checking required files ---
[OK] File exists: crates/tg-core/src/models.rs
[OK] File exists: crates/tg-core/src/settings.rs
[OK] File exists: crates/tg-storage/src/error.rs
[OK] File exists: crates/tg-storage/src/schema.rs
[OK] File exists: crates/tg-storage/src/vault.rs

--- 2. Running cargo test --workspace -- --nocapture ---
[OK] cargo test passed
[OK] Test found in output: test_wal_and_low_ram_cache_pragma
[OK] Test found in output: test_full_lifecycle_edit_delete_and_russian_fts5
[OK] Test found in output: test_media_vault_and_ttl_and_path_sanitization
[OK] Test found in output: test_settings_roundtrip

--- 3. Running cargo clippy ---
[OK] cargo clippy passed with 0 warnings

--- 4. Running snapshot.py and verifying contracts ---
[OK] snapshot.py executed
[OK] Symbol found in snapshot: pub struct Vault
[OK] Symbol found in snapshot: pub struct MirageSettings
[OK] Symbol found in snapshot: pub struct LiquidGlassConfig

====================================
STEP 1 VERIFICATION: PASS
```

---

## 5. Проблемы, допущения и TODO

- **Проблемы:** В ходе проверки clippy выявил `clippy::too_many_arguments` для публичного метода `save_media_bytes`. В соответствии с правилом неизменности публичных контрактов ТЗ к методу применён атрибут `#[allow(clippy::too_many_arguments)]`. Также `NoiseSuppressionLevel` переведён на `#[derive(Default)]` с `#[default]` аннотацией на варианте `Soft`.
- **Допущения:** Токенизатор FTS5 `unicode61` в связке с экранированием токенов в двойные кавычки и `*` гарантирует корректную работу поиска по русским и английским словам, предотвращая ошибки парсера SQLite при спецсимволах.
- **TODO для Этапа №2:**
  - Подключение `grammers` в `tg-daemon`.
  - Реализация клиента авторизации по номеру телефона / QR-коду и MTProto сессий.
  - Потоковая обработка обновлений и сохранение в `tg-storage`.
