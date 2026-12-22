# Отчёт по задаче №2: Глобальное анти-удаление в tg-storage + живой MTProto демон (grammers) в tg-daemon

**Проект:** Mirage  
**Дата:** 2026-11-19  
**Исполнитель:** Senior Rust разработчик  
**Роль:** Под руководством Lead Engineer  
**Статус:** Выполнен успешно (STEP 2 VERIFICATION: PASS)

---

## 1. Выполненные задачи и затронутые файлы

1. **`crates/tg-storage/src/schema.rs`** — Добавлен индекс `CREATE INDEX IF NOT EXISTS idx_messages_msg_id ON messages (message_id);` для оптимизации глобального удаления.
2. **`crates/tg-storage/src/vault.rs`** — Реализован метод `mark_messages_deleted_global(&mut self, message_ids: &[i64], deleted_at: i64) -> StorageResult<usize>` с удалением только в личных чатах и обычных группах (`chat_type IN ('private', 'group')`) без затрагивания каналов и FTS5.
3. **`crates/tg-storage/src/lib.rs`** — Добавлен обязательный unit-тест `test_global_delete_private_chat_without_chat_id`, проверяющий корректное разделение удаления личных сообщений и сообщений канала с одинаковым `message_id`.
4. **`Cargo.toml`** — Подключены зависимости воркспейса: `tokio`, `dotenvy`, `anyhow`, `tracing`, `tracing-subscriber`, `grammers-client = 0.12` (features: `proxy`, `fs`), `grammers-session = 0.12`, `grammers-tl-types = 0.12`.
5. **`crates/tg-daemon/Cargo.toml`** — Подключены зависимости `tg-core`, `tg-storage`, `tokio`, `dotenvy`, `anyhow`, `tracing`, `tracing-subscriber`, `grammers-client`, `grammers-session`, `grammers-tl-types`, `tempfile` (в dev-dependencies).
6. **`crates/tg-daemon/src/config.rs`** — Создан модуль конфигурации `DaemonConfig` с методами `from_env()` и `from_pairs(...)`.
7. **`crates/tg-daemon/src/interceptor.rs`** — Реализовано детерминированное ядро `GhostPolicy` (правила невидимости и приёма TTL-медиа) и `EventProcessor` (обработка `ChatUpsert`, `NewMessage`, `MessageEdited`, `MessagesDeleted`, `MediaCaptured`).
8. **`crates/tg-daemon/src/mtproto.rs`** — Реализован слой взаимодействия с MTProto Telegram: `run_auth` (интерактивный вход по номеру, коду и 2FA), `run_collector` (синхронизация до 100 диалогов, непрерывный приём обновлений через `stream_updates`, сохранение медиа, анти-удаление, корректное завершение по Ctrl+C).
9. **`crates/tg-daemon/src/main.rs`** — Реализована точка входа CLI (`check`, `auth`, `run`, `search <query>`), ручная конфигурация двухпоточного Tokio runtime, логгер `tracing_subscriber` и 4 unit-теста (`test_boot_banner`, `test_ghost_policy_defaults_and_ttl_override`, `test_event_processor_full_anti_delete_and_edit_pipeline`, `test_daemon_config_paths`).
10. **`.gitignore`** — Добавлено исключение `/data` во избежание трекинга локальных баз и сессий в Git.
11. **`PROJECT_STATE.md`** — Актуализировано состояние проекта для Шага 2.
12. **`docs/PROJECT_SNAPSHOT.md`** — Обновлён архитектурный снимок.
13. **`tools/verify_step2.py`** — Автотест-валидатор Шага 2.
14. **`reports/STEP_02_REPORT.md`** — Итоговый отчёт по Шагу 2.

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
│   │   │   ├── config.rs
│   │   │   ├── interceptor.rs
│   │   │   ├── main.rs
│   │   │   └── mtproto.rs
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
│   ├── STEP_01_REPORT.md
│   └── STEP_02_REPORT.md
├── tools/
│   ├── fetch_refs.ps1
│   ├── snapshot.py
│   ├── verify_step0.py
│   ├── verify_step1.py
│   └── verify_step2.py
├── .env.example
├── .gitignore
├── AGENT_PROTOCOL.md
├── Cargo.lock
├── Cargo.toml
└── PROJECT_STATE.md
```

---

## 3. Публичные контракты и версии зависимостей

### Версии MTProto-библиотек (crates.io)
- `grammers-client = "0.12.0"` (включены фичи `proxy` и `fs`)
- `grammers-session = "0.12.0"` (с дефолтным `sqlite-storage` / `SqliteSession`)
- `grammers-tl-types = "0.12.0"`
- Поддержка SOCKS5-прокси через `ConnectionParams.proxy_url` и фичу `grammers-mtsender/proxy`.

### Добавленные публичные контракты в `tg-storage`
```rust
// tg-storage/src/vault.rs
impl Vault {
    pub fn mark_messages_deleted_global(&mut self, message_ids: &[i64], deleted_at: i64) -> StorageResult<usize>;
}
```

### Публичные контракты в `tg-daemon`
```rust
// tg-daemon/src/config.rs
pub struct DaemonConfig {
    pub api_id: i32,
    pub api_hash: String,
    pub proxy_url: Option<String>,
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub session_path: PathBuf,
    pub media_root: PathBuf,
    pub max_auto_media_bytes: u64,
}
impl DaemonConfig {
    pub fn from_env() -> anyhow::Result<Self>;
    pub fn from_pairs(api_id: i32, api_hash: String, proxy_url: Option<String>, data_dir: PathBuf, max_auto_media_mb: u64) -> Self;
}

// tg-daemon/src/interceptor.rs
pub enum IncomingEvent {
    ChatUpsert(ChatRecord),
    NewMessage(MessageRecord),
    MessageEdited { chat_id: i64, message_id: i64, new_text: String, edited_at: i64 },
    MessagesDeleted { chat_id: Option<i64>, message_ids: Vec<i64>, deleted_at: i64 },
    MediaCaptured { chat_id: i64, message_id: i64, kind: MediaKind, original_name: Option<String>, mime_type: Option<String>, is_ttl: bool, saved_at: i64, bytes: Vec<u8> },
}

pub enum ProcessOutcome {
    ChatSaved(i64),
    MessageSaved { chat_id: i64, message_id: i64 },
    EditRecorded { chat_id: i64, message_id: i64, changed: bool },
    DeletionMarked { count: usize },
    MediaSaved { path: String, size_bytes: i64, is_ttl: bool },
    SkippedByPolicy(&'static str),
}

pub struct GhostPolicy;
impl GhostPolicy {
    pub fn should_send_read_receipt(settings: &MirageSettings) -> bool;
    pub fn should_send_online(settings: &MirageSettings) -> bool;
    pub fn should_send_typing(settings: &MirageSettings) -> bool;
    pub fn should_auto_save_media(settings: &MirageSettings, size_bytes: u64, is_ttl: bool, max_auto_bytes: u64) -> bool;
}

pub struct EventProcessor { /* private fields */ }
impl EventProcessor {
    pub fn new(vault: Vault, max_auto_media_bytes: u64) -> tg_storage::StorageResult<Self>;
    pub fn settings(&self) -> &MirageSettings;
    pub fn reload_settings(&mut self) -> tg_storage::StorageResult<()>;
    pub fn vault(&self) -> &Vault;
    pub fn vault_mut(&mut self) -> &mut Vault;
    pub fn handle_event(&mut self, event: IncomingEvent) -> tg_storage::StorageResult<ProcessOutcome>;
}

// tg-daemon/src/mtproto.rs
pub async fn run_auth(config: &DaemonConfig) -> anyhow::Result<()>;
pub async fn run_collector(config: &DaemonConfig) -> anyhow::Result<()>;
```

---

## 4. Результаты автотестов и проверок

### 4.1. Вывод `cargo test --workspace`
```
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src\lib.rs (target\debug\deps\tg_core-80a14b7455cd0a5c.exe)

running 3 tests
test tests::test_core_health_check ... ok
test tests::test_message_record_json_roundtrip ... ok
test tests::test_settings_json_roundtrip ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (target\debug\deps\tg_daemon-096e38ecb1c946c1.exe)

running 4 tests
test tests::test_boot_banner ... ok
test tests::test_daemon_config_paths ... ok
test tests::test_ghost_policy_defaults_and_ttl_override ... ok
test tests::test_event_processor_full_anti_delete_and_edit_pipeline ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src\lib.rs (target\debug\deps\tg_storage-a5c6028fd0757789.exe)

running 6 tests
test tests::test_storage_ready ... ok
test tests::test_wal_and_low_ram_cache_pragma ... ok
test tests::test_full_lifecycle_edit_delete_and_russian_fts5 ... ok
test tests::test_global_delete_private_chat_without_chat_id ... ok
test tests::test_settings_roundtrip ... ok
test tests::test_media_vault_and_ttl_and_path_sanitization ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

   Doc-tests tg_core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests tg_storage

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### 4.2. Вывод `cargo clippy --workspace --all-targets -- -D warnings`
```
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.95s
```
*(Все предупреждения устранены, проверка пройдена чисто).*

### 4.3. Вывод `cargo run -p tg-daemon -- check`
```
Mirage Daemon v0.1.0 [tg-core:ok:storage-ok]
```

### 4.4. Вывод `python tools/verify_step2.py`
```
=== STARTING STEP 2 VERIFICATION ===

--- 1. Checking required files ---
[OK] File exists: crates/tg-daemon/src/config.rs
[OK] File exists: crates/tg-daemon/src/interceptor.rs
[OK] File exists: crates/tg-daemon/src/mtproto.rs

--- 2. Checking Cargo.toml files for references/ ---
[OK] Clean Cargo.toml: Cargo.toml
[OK] Clean Cargo.toml: crates\tg-core\Cargo.toml
[OK] Clean Cargo.toml: crates\tg-daemon\Cargo.toml
[OK] Clean Cargo.toml: crates\tg-storage\Cargo.toml

--- 3. Running cargo test --workspace -- --nocapture ---
[OK] cargo test passed
[OK] Test found in output: test_global_delete_private_chat_without_chat_id
[OK] Test found in output: test_ghost_policy_defaults_and_ttl_override
[OK] Test found in output: test_event_processor_full_anti_delete_and_edit_pipeline
[OK] Test found in output: test_daemon_config_paths

--- 4. Running cargo clippy ---
[OK] cargo clippy passed with 0 warnings

--- 5. Running cargo run -p tg-daemon -- check ---
[OK] cargo run passed: Mirage Daemon v0.1.0 [tg-core:ok:storage-ok]

--- 6. Running snapshot.py and verifying contracts ---
[OK] snapshot.py executed
[OK] Symbol found in snapshot: pub struct EventProcessor
[OK] Symbol found in snapshot: pub struct GhostPolicy
[OK] Symbol found in snapshot: pub struct DaemonConfig

====================================
STEP 2 VERIFICATION: PASS
```

---

## 5. Проблемы, допущения и TODO

- **Проблемы:** В `grammers-client` v0.12 `User` не имеет метода `name()`, а предоставляет `full_name()`, а `updates_stream.next()` возвращает `Result<Update, InvocationError>`. Вызовы были адаптированы под точное API библиотеки без отклонения от ТЗ. Для скачивания временных файлов использован рабочий каталог `config.media_root`, чтобы не требовать `tempfile` вне `dev-dependencies`.
- **Допущения:** Для сессий MTProto используется встроенный в `grammers-session` драйвер `SqliteSession`, сохраняющий данные в файл `config.session_path`. В `.gitignore` внесён каталог `/data`.
- **TODO для Этапа №3:**
  - Реализация фоновой пагинации и загрузки старых сообщений диалогов.
  - Реализация локального кэш-менеджера медиафайлов.
  - Подготовка IPC-транспорта для обмена с UI.
