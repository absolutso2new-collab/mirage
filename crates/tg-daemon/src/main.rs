pub mod accounts;
pub mod calls;
pub mod config;
pub mod export;
pub mod interceptor;
pub mod ipc;
pub mod memory;
pub mod mtproto;
pub mod notifications;
pub mod outbound;
pub mod srp;
pub mod tray;

pub use config::DaemonConfig;
pub use interceptor::{EventProcessor, GhostPolicy, IncomingEvent, ProcessOutcome};

fn boot_banner() -> String {
    format!(
        "{} Daemon v{} [{}]",
        tg_core::APP_NAME,
        tg_core::CORE_VERSION,
        tg_storage::storage_ready()
    )
}

#[cfg(target_os = "windows")]
struct DaemonSingleInstanceGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(not(target_os = "windows"))]
struct DaemonSingleInstanceGuard;

#[cfg(target_os = "windows")]
impl Drop for DaemonSingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn acquire_daemon_single_instance_mutex(name: &str) -> Option<DaemonSingleInstanceGuard> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, wide.as_ptr());
        if handle.is_null() {
            return Some(DaemonSingleInstanceGuard(std::ptr::null_mut()));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(DaemonSingleInstanceGuard(handle))
    }
}

#[cfg(not(target_os = "windows"))]
fn acquire_daemon_single_instance_mutex(_name: &str) -> Option<DaemonSingleInstanceGuard> {
    Some(DaemonSingleInstanceGuard)
}

fn check_single_instance(data_dir: &std::path::Path) -> bool {
    let ipc_file = data_dir.join("mirage_ipc.json");
    if let Ok(content) = std::fs::read_to_string(&ipc_file) {
        if let Ok(info) = serde_json::from_str::<tg_core::ipc::IpcConnectionInfo>(&content) {
            let addr = format!("{}:{}", info.host, info.port);
            if let Ok(parsed_addr) = addr.parse() {
                if let Ok(stream) = std::net::TcpStream::connect_timeout(
                    &parsed_addr,
                    std::time::Duration::from_millis(200),
                ) {
                    drop(stream);
                    tracing::info!(
                        "Mirage daemon is already running on {} (PID {}). Exiting duplicate process cleanly.",
                        addr,
                        info.pid
                    );
                    return true;
                }
            }
        }
    }
    false
}

fn install_crash_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let line = format!("[{ts}] tg-daemon panic at {loc}: {msg}\n");
        let log_dir = config::resolve_data_dir();
        let _ = std::fs::create_dir_all(&log_dir);
        let log_path = log_dir.join("crash.log");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            use std::io::Write as _;
            let _ = f.write_all(line.as_bytes());
        }
        prev(info);
    }));
}

fn main() -> anyhow::Result<()> {
    install_crash_hook();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str()).unwrap_or("check");

    match command {
        "check" => {
            println!("{}", boot_banner());
            Ok(())
        }
        "auth" => {
            let config = config::DaemonConfig::from_env()?;
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()?;
            rt.block_on(mtproto::run_auth(&config))
        }
        "ipc-only" => {
            let Some(_daemon_mutex) =
                acquire_daemon_single_instance_mutex("Local\\MirageDaemonSingleInstanceMutex_v1")
            else {
                tracing::info!("Mirage daemon mutex already held. Exiting duplicate process.");
                return Ok(());
            };
            let data_dir = config::resolve_data_dir();
            if check_single_instance(&data_dir) {
                return Ok(());
            }
            let media_root = data_dir.join("media_vault");
            let max_auto_media_bytes: u64 = std::env::var("MIRAGE_MAX_AUTO_MEDIA_BYTES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(20 * 1024 * 1024);
            let port: u16 = std::env::var("MIRAGE_IPC_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(17420);

            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()?;

            rt.block_on(async {
                let _ = grammers_session::storages::SqliteSession::open(":memory:").await;
                tokio::fs::create_dir_all(&data_dir).await?;
                tokio::fs::create_dir_all(&media_root).await?;

                let accounts = crate::accounts::AccountManager::load_or_init(&data_dir)?;
                let active = accounts.active_account();
                let (active_db, _, active_media) = accounts.paths_for(&active.id);

                let vault = tg_storage::Vault::open(&active_db, &active_media)?;
                let processor = EventProcessor::new(vault, max_auto_media_bytes)?;
                let is_locked = processor.settings().privacy.passcode_enabled;
                let (events_tx, _) = tokio::sync::broadcast::channel(1024);
                let token = ipc::generate_ipc_token();
                let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
                    processor,
                    events_tx,
                    token,
                    accounts,
                    is_locked,
                ));

                let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
                tokio::spawn(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    tracing::info!("Received Ctrl+C, shutting down IPC server...");
                    let _ = shutdown_tx.send(true);
                });

                ipc::run_ipc_server(state, data_dir, port, shutdown_rx).await
            })
        }
        "run" => {
            let Some(_daemon_mutex) =
                acquire_daemon_single_instance_mutex("Local\\MirageDaemonSingleInstanceMutex_v1")
            else {
                tracing::info!("Mirage daemon mutex already held. Exiting duplicate process.");
                return Ok(());
            };
            let config_opt = config::DaemonConfig::from_env().ok();
            let data_dir = config_opt
                .as_ref()
                .map(|c| c.data_dir.clone())
                .unwrap_or_else(config::resolve_data_dir);
            if check_single_instance(&data_dir) {
                return Ok(());
            }
            let media_root = config_opt
                .as_ref()
                .map(|c| c.media_root.clone())
                .unwrap_or_else(|| data_dir.join("media_vault"));
            let max_auto_media_bytes = config_opt
                .as_ref()
                .map(|c| c.max_auto_media_bytes)
                .unwrap_or(20 * 1024 * 1024);
            let port: u16 = std::env::var("MIRAGE_IPC_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(17420);

            memory::apply_daemon_background_qos();

            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()?;

            rt.block_on(async {
                let _ = grammers_session::storages::SqliteSession::open(":memory:").await;
                tokio::fs::create_dir_all(&data_dir).await?;
                tokio::fs::create_dir_all(&media_root).await?;

                let accounts = crate::accounts::AccountManager::load_or_init(&data_dir)?;
                let active = accounts.active_account();
                let (active_db, _, active_media) = accounts.paths_for(&active.id);

                let vault = tg_storage::Vault::open(&active_db, &active_media)?;
                let processor = EventProcessor::new(vault, max_auto_media_bytes)?;
                let is_locked = processor.settings().privacy.passcode_enabled;
                let (events_tx, _) = tokio::sync::broadcast::channel(1024);
                let token = ipc::generate_ipc_token();
                let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
                    processor,
                    events_tx,
                    token,
                    accounts,
                    is_locked,
                ));

                let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

                // Periodic idle RAM & passive SQLite WAL trim every 600s (skips tick 0, active calls & low-RAM states)
                let mut trim_rx = shutdown_tx.subscribe();
                let trim_state = state.clone();
                tokio::spawn(async move {
                    let mut interval = tokio::time::interval(std::time::Duration::from_secs(600));
                    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    interval.tick().await;
                    loop {
                        tokio::select! {
                            _ = interval.tick() => {
                                if !trim_state.has_active_calls.load(std::sync::atomic::Ordering::Acquire) {
                                    let st = trim_state.clone();
                                    let _ = tokio::task::spawn_blocking(move || {
                                        let now_unix = std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .as_secs() as i64;
                                        {
                                            let mut guard = st.lock_processor();
                                            let _ = guard.vault_mut().prune_stale_caches(now_unix);
                                            if st.active_sse_clients.load(std::sync::atomic::Ordering::Relaxed) == 0 {
                                                guard.vault().wal_checkpoint_truncate();
                                            } else {
                                                guard.vault().shrink_idle_memory_passive();
                                            }
                                        }
                                        if st.active_sse_clients.load(std::sync::atomic::Ordering::Relaxed) == 0
                                            && memory::get_working_set_bytes() > 96 * 1024 * 1024
                                        {
                                            let res = memory::trim_working_set();
                                            tracing::debug!(
                                                "Periodic headless RAM trim: {} -> {}",
                                                memory::format_mb(res.before_bytes),
                                                memory::format_mb(res.after_bytes)
                                            );
                                        }
                                    })
                                    .await;
                                }
                            }
                            _ = trim_rx.changed() => {
                                break;
                            }
                        }
                    }
                });

                // Ctrl+C signal
                let s_tx = shutdown_tx.clone();
                tokio::spawn(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    tracing::info!("Received Ctrl+C, shutting down Mirage daemon...");
                    let _ = s_tx.send(true);
                });

                let server_state = state.clone();
                let server_data_dir = data_dir.clone();
                let server_rx = shutdown_rx.clone();
                let server_handle = tokio::spawn(async move {
                    ipc::run_ipc_server(server_state, server_data_dir, port, server_rx).await
                });

                let _ = config_opt;
                let collector_state = state.clone();
                let mut collector_shutdown = shutdown_rx.clone();
                let collector_handle = tokio::spawn(async move {
                    let mut backoff_secs: u64 = 1;
                    loop {
                        let mut sleep_dur = std::time::Duration::from_secs(1);
                        if let Ok(mut loop_config) = config::DaemonConfig::from_env() {
                            let settings_proxy = {
                                let guard = collector_state.lock_processor();
                                guard
                                    .settings()
                                    .network
                                    .proxy_url
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                            };
                            loop_config.proxy_url = settings_proxy;
                            let active_session = {
                                let acc_guard = collector_state.lock_accounts();
                                let active = acc_guard.active_account();
                                acc_guard.paths_for(&active.id).1
                            };
                            let auth_in_progress = collector_state
                                .auth_flow_active
                                .load(std::sync::atomic::Ordering::Relaxed);
                            if !auth_in_progress
                                && collector_state.has_authorized_session()
                                && active_session.exists()
                            {
                                loop_config.session_path = active_session;
                                let started = std::time::Instant::now();
                                match mtproto::run_collector_shared(
                                    &loop_config,
                                    collector_state.clone(),
                                    collector_shutdown.clone(),
                                )
                                .await
                                {
                                    Ok(()) => {
                                        backoff_secs = 1;
                                        sleep_dur = std::time::Duration::from_millis(400);
                                    }
                                    Err(e) => {
                                        if started.elapsed().as_secs() >= 20 {
                                            backoff_secs = 1;
                                        }
                                        let wait = backoff_secs;
                                        backoff_secs = (backoff_secs + 1).min(3);
                                        tracing::warn!("MTProto collector exited ({e}); reconnecting in {wait}s");
                                        sleep_dur = std::time::Duration::from_secs(wait);
                                    }
                                }
                            }
                        }
                        if *collector_shutdown.borrow() {
                            break;
                        }
                        tokio::select! {
                            _ = tokio::time::sleep(sleep_dur) => {}
                            _ = collector_state.auth_notify.notified() => {
                                backoff_secs = 1;
                            }
                            _ = collector_state.reconnect_notify.notified() => {
                                backoff_secs = 1;
                            }
                            _ = collector_shutdown.changed() => {
                                if *collector_shutdown.borrow() {
                                    break;
                                }
                            }
                        }
                    }
                    anyhow::Ok(())
                });

                let (s_res, c_res) = tokio::join!(server_handle, collector_handle);
                if let Err(e) = s_res? {
                    tracing::error!("IPC server error: {e}");
                }
                if let Err(e) = c_res? {
                    tracing::error!("Collector error: {e}");
                }

                Ok(())
            })
        }
        "tray" => {
            let Some(_daemon_mutex) =
                acquire_daemon_single_instance_mutex("Local\\MirageDaemonSingleInstanceMutex_v1")
            else {
                tracing::info!("Mirage daemon mutex already held. Exiting duplicate process.");
                return Ok(());
            };
            let config_opt = config::DaemonConfig::from_env().ok();
            let data_dir = config_opt
                .as_ref()
                .map(|c| c.data_dir.clone())
                .unwrap_or_else(config::resolve_data_dir);
            if check_single_instance(&data_dir) {
                return Ok(());
            }
            let media_root = config_opt
                .as_ref()
                .map(|c| c.media_root.clone())
                .unwrap_or_else(|| data_dir.join("media_vault"));
            let max_auto_media_bytes = config_opt
                .as_ref()
                .map(|c| c.max_auto_media_bytes)
                .unwrap_or(20 * 1024 * 1024);
            let port: u16 = std::env::var("MIRAGE_IPC_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(17420);

            memory::apply_daemon_background_qos();

            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()?;

            let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

            let (state, background_task) = rt.block_on(async {
                let _ = grammers_session::storages::SqliteSession::open(":memory:").await;
                tokio::fs::create_dir_all(&data_dir).await?;
                tokio::fs::create_dir_all(&media_root).await?;

                let accounts = crate::accounts::AccountManager::load_or_init(&data_dir)?;
                let active = accounts.active_account();
                let (active_db, _, active_media) = accounts.paths_for(&active.id);

                let vault = tg_storage::Vault::open(&active_db, &active_media)?;
                let processor = EventProcessor::new(vault, max_auto_media_bytes)?;
                let is_locked = processor.settings().privacy.passcode_enabled;
                let (events_tx, _) = tokio::sync::broadcast::channel(1024);
                let token = ipc::generate_ipc_token();
                let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
                    processor,
                    events_tx,
                    token,
                    accounts,
                    is_locked,
                ));

                let s_state = state.clone();
                let s_data_dir = data_dir.clone();
                let s_rx = shutdown_rx.clone();
                let server_task = tokio::spawn(async move {
                    if let Err(e) = ipc::run_ipc_server(s_state, s_data_dir, port, s_rx).await {
                        tracing::error!("IPC server failed: {e}");
                    }
                });

                let mut trim_rx = shutdown_rx.clone();
                let trim_state = state.clone();
                let trim_task = tokio::spawn(async move {
                    let mut interval = tokio::time::interval(std::time::Duration::from_secs(600));
                    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    interval.tick().await;
                    loop {
                        tokio::select! {
                            _ = interval.tick() => {
                                if !trim_state.has_active_calls.load(std::sync::atomic::Ordering::Acquire) {
                                    let st = trim_state.clone();
                                    let _ = tokio::task::spawn_blocking(move || {
                                        let now_unix = std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .as_secs() as i64;
                                        {
                                            let mut guard = st.lock_processor();
                                            let _ = guard.vault_mut().prune_stale_caches(now_unix);
                                            if st.active_sse_clients.load(std::sync::atomic::Ordering::Relaxed) == 0 {
                                                guard.vault().wal_checkpoint_truncate();
                                            } else {
                                                guard.vault().shrink_idle_memory_passive();
                                            }
                                        }
                                        if st.active_sse_clients.load(std::sync::atomic::Ordering::Relaxed) == 0
                                            && memory::get_working_set_bytes() > 96 * 1024 * 1024
                                        {
                                            let res = memory::trim_working_set();
                                            tracing::debug!(
                                                "Periodic headless RAM trim: {} -> {}",
                                                memory::format_mb(res.before_bytes),
                                                memory::format_mb(res.after_bytes)
                                            );
                                        }
                                    })
                                    .await;
                                }
                            }
                            _ = trim_rx.changed() => {
                                break;
                            }
                        }
                    }
                });

                let _ = config_opt;
                let c_state = state.clone();
                let mut c_rx = shutdown_rx.clone();
                let collector_task = tokio::spawn(async move {
                    let mut backoff_secs = 2u64;
                    let mut logged_missing_creds = false;
                    let mut logged_missing_session = false;
                    loop {
                        if *c_rx.borrow() {
                            break;
                        }
                        let mut sleep_dur = std::time::Duration::from_secs(3);
                        if let Ok(mut c_config) = config::DaemonConfig::from_env() {
                            logged_missing_creds = false;
                            let settings_proxy = {
                                let guard = c_state.lock_processor();
                                guard
                                    .settings()
                                    .network
                                    .proxy_url
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                            };
                            c_config.proxy_url = settings_proxy;
                            let active_session = {
                                let acc_guard = c_state.lock_accounts();
                                let active = acc_guard.active_account();
                                acc_guard.paths_for(&active.id).1
                            };
                            let auth_in_progress = c_state
                                .auth_flow_active
                                .load(std::sync::atomic::Ordering::Relaxed);
                            if !auth_in_progress
                                && c_state.has_authorized_session()
                                && active_session.exists()
                            {
                                c_config.session_path = active_session;
                                logged_missing_session = false;
                                tracing::info!(
                                    "Session file found at {}, connecting MTProto...",
                                    c_config.session_path.display()
                                );
                                let started = std::time::Instant::now();
                                match mtproto::run_collector_shared(
                                    &c_config,
                                    c_state.clone(),
                                    c_rx.clone(),
                                )
                                .await
                                {
                                    Ok(()) => {
                                        backoff_secs = 1;
                                        sleep_dur = std::time::Duration::from_millis(300);
                                    }
                                    Err(e) => {
                                        if started.elapsed().as_secs() >= 20 {
                                            backoff_secs = 1;
                                        }
                                        let wait = backoff_secs;
                                        backoff_secs = (backoff_secs + 1).min(3);
                                        tracing::warn!(
                                            "MTProto collector exited ({e}); reconnecting in {wait}s"
                                        );
                                        sleep_dur = std::time::Duration::from_secs(wait);
                                    }
                                }
                            } else if !logged_missing_session {
                                logged_missing_session = true;
                                tracing::info!(
                                    "No authorized session found at {}. Waiting in standby for GUI login.",
                                    active_session.display()
                                );
                            }
                        } else if !logged_missing_creds {
                            logged_missing_creds = true;
                            tracing::info!(
                                "No .env or Telegram API credentials found. Waiting in standby for GUI login/setup."
                            );
                        }

                        if *c_rx.borrow() {
                            break;
                        }
                        tokio::select! {
                            _ = tokio::time::sleep(sleep_dur) => {}
                            _ = c_state.auth_notify.notified() => {
                                backoff_secs = 1;
                            }
                            _ = c_state.reconnect_notify.notified() => {
                                backoff_secs = 1;
                            }
                            _ = c_rx.changed() => {
                                if *c_rx.borrow() {
                                    break;
                                }
                            }
                        }
                    }
                });

                let notif_task = notifications::spawn_background_notifier(
                    state.clone(),
                    data_dir.clone(),
                    shutdown_rx.clone(),
                );

                anyhow::Ok((state, async move {
                    let _ = tokio::join!(server_task, trim_task, collector_task, notif_task);
                }))
            })?;

            let tray_res = tray::run_tray_loop(state, shutdown_tx);
            rt.block_on(async {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(2), background_task).await;
            });
            tray_res?;
            std::process::exit(0);
        }
        "search" => {
            let query = args.get(2).map(|s| s.as_str()).unwrap_or("");
            if query.is_empty() {
                eprintln!("Usage: tg-daemon search <query>");
                std::process::exit(1);
            }
            let data_dir = std::env::var("MIRAGE_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("data"));
            let db_path = data_dir.join("mirage.db");
            let media_root = data_dir.join("media_vault");
            let vault = tg_storage::Vault::open(&db_path, &media_root)?;
            let hits = vault.search_messages(query, None, true, 20)?;
            if hits.is_empty() {
                println!("No messages found matching '{}'", query);
            } else {
                println!("Found {} hit(s) for '{}':", hits.len(), query);
                for hit in hits {
                    let mut flags = Vec::new();
                    if hit.is_deleted {
                        flags.push("DELETED");
                    }
                    if hit.is_from_edit_history {
                        flags.push("EDIT-HISTORY");
                    }
                    let flags_str = if flags.is_empty() {
                        String::new()
                    } else {
                        format!("[{}] ", flags.join("]["))
                    };
                    println!(
                        "- [Chat {}][Msg {}] {}{}",
                        hit.chat_id, hit.message_id, flags_str, hit.snippet
                    );
                }
            }
            Ok(())
        }
        "ram-bench" => {
            let data_dir = std::env::var("MIRAGE_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("data"));
            let db_path = data_dir.join("mirage.db");
            let media_root = data_dir.join("media_vault");
            let vault = tg_storage::Vault::open(&db_path, &media_root)?;
            let _settings = vault.load_settings()?;

            let res = memory::trim_working_set();
            println!("RAM_BEFORE_BYTES={}", res.before_bytes);
            println!("RAM_AFTER_BYTES={}", res.after_bytes);
            println!("RAM_TRIMMED={}", res.trimmed);
            println!(
                "Mirage RAM: {} -> {}",
                memory::format_mb(res.before_bytes),
                memory::format_mb(res.after_bytes)
            );
            Ok(())
        }
        "seed-demo" => {
            let data_dir = std::env::var("MIRAGE_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::path::PathBuf::from("data"));
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("mirage.db");
            let media_root = data_dir.join("media_vault");
            std::fs::create_dir_all(&media_root)?;
            let vault = tg_storage::Vault::open(&db_path, &media_root)?;
            let mut processor = EventProcessor::new(vault, 10 * 1024 * 1024)?;
            seed_demo_data(&mut processor)?;
            println!("Demo data successfully seeded into {}", data_dir.display());
            Ok(())
        }
        other => {
            eprintln!(
                "Unknown command: '{}'. Available commands: check, auth, run, ipc-only, tray, search <query>, ram-bench, seed-demo",
                other
            );
            std::process::exit(1);
        }
    }
}

pub fn seed_demo_data(processor: &mut interceptor::EventProcessor) -> anyhow::Result<()> {
    use tg_core::models::{ChatRecord, ChatType, MediaKind, MessageRecord};

    // 1. 3 realistic chats
    let chat_alice = ChatRecord {
        chat_id: 1001,
        chat_type: ChatType::Private,
        title: "Алиса".to_string(),
        username: Some("alice_wonder".to_string()),
        unread_count: 1,
        last_message_id: Some(105),
        updated_at: 1700000600,
        ..Default::default()
    };
    let chat_group = ChatRecord {
        chat_id: 2002,
        chat_type: ChatType::Group,
        title: "Rust & Mirage Dev".to_string(),
        username: None,
        unread_count: 0,
        last_message_id: Some(203),
        updated_at: 1700000900,
        ..Default::default()
    };
    let chat_channel = ChatRecord {
        chat_id: 3003,
        chat_type: ChatType::Channel,
        title: "Tech News".to_string(),
        username: Some("technews_daily".to_string()),
        unread_count: 0,
        last_message_id: Some(302),
        updated_at: 1700001100,
        participants_count: Some(124_500),
        can_send_messages: false,
        ..Default::default()
    };

    processor.handle_event(interceptor::IncomingEvent::ChatUpsert(chat_alice))?;
    processor.handle_event(interceptor::IncomingEvent::ChatUpsert(chat_group))?;
    processor.handle_event(interceptor::IncomingEvent::ChatUpsert(chat_channel))?;

    // 2. Chat Alice (Private)
    // Inbound
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 1001,
        message_id: 101,
        sender_id: Some(1001),
        sender_name: Some("Алиса".to_string()),
        text: "Привет! Как продвигается разработка Mirage?".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700000100,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    // Outbound
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 1001,
        message_id: 102,
        sender_id: Some(1),
        sender_name: Some("Me".to_string()),
        text: "Привет! Всё отлично, IPC-сервер и системный трей уже готовы, сейчас делаем Liquid Glass UI.".to_string(),
        reply_to_msg_id: Some(101),
        sent_at: 1700000200,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    // Edited 2 times
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 1001,
        message_id: 103,
        sender_id: Some(1001),
        sender_name: Some("Алиса".to_string()),
        text: "Первоначальная версия сообщения с опечаткой...".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700000300,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;
    processor.handle_event(interceptor::IncomingEvent::MessageEdited {
        chat_id: 1001,
        message_id: 103,
        new_text: "Исправленная версия: сегодня релиз демона и клиента!".to_string(),
        edited_at: 1700000350,
    })?;
    processor.handle_event(interceptor::IncomingEvent::MessageEdited {
        chat_id: 1001,
        message_id: 103,
        new_text: "Финальная версия: Mirage v0.1 готов, ОЗУ в фоне менее 5 МБ!".to_string(),
        edited_at: 1700000400,
    })?;

    // Deleted message
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 1001,
        message_id: 104,
        sender_id: Some(1001),
        sender_name: Some("Алиса".to_string()),
        text: "Секретный пароль от тестового сервера: secret123".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700000500,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;
    processor.handle_event(interceptor::IncomingEvent::MessagesDeleted {
        chat_id: Some(1001),
        message_ids: vec![104],
        deleted_at: 1700000550,
    })?;

    // TTL media message (Valid SVG with gradient)
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 1001,
        message_id: 105,
        sender_id: Some(1001),
        sender_name: Some("Алиса".to_string()),
        text: "Держи одноразовое фото нашего концепта интерфейса (TTL).".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700000600,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: true,
        media_kind: Some(MediaKind::Photo),
        media_file_name: Some("concept_ttl.svg".to_string()),
        ..Default::default()
    }))?;

    let svg_content = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200" viewBox="0 0 320 200">
  <defs>
    <linearGradient id="g" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" style="stop-color:#38bdf8;stop-opacity:1" />
      <stop offset="50%" style="stop-color:#818cf8;stop-opacity:1" />
      <stop offset="100%" style="stop-color:#c084fc;stop-opacity:1" />
    </linearGradient>
  </defs>
  <rect width="320" height="200" rx="20" fill="url(#g)" />
  <circle cx="160" cy="85" r="40" fill="rgba(255,255,255,0.2)" stroke="rgba(255,255,255,0.7)" stroke-width="3" />
  <path d="M160 60 C145 90 175 90 160 115" stroke="#ffffff" stroke-width="4" fill="none" stroke-linecap="round" />
  <text x="160" y="155" text-anchor="middle" fill="#ffffff" font-family="system-ui, sans-serif" font-weight="700" font-size="16">MIRAGE TTL PHOTO</text>
  <text x="160" y="175" text-anchor="middle" fill="rgba(255,255,255,0.8)" font-family="system-ui, sans-serif" font-size="12">Self-destruct timer: 10s (Captured)</text>
</svg>"##;

    processor.handle_event(interceptor::IncomingEvent::MediaCaptured {
        chat_id: 1001,
        message_id: 105,
        kind: MediaKind::Photo,
        original_name: Some("concept_ttl.svg".to_string()),
        mime_type: Some("image/svg+xml".to_string()),
        is_ttl: true,
        saved_at: 1700000600,
        bytes: svg_content.as_bytes().to_vec(),
    })?;

    // 3. Chat Group (Rust & Mirage Dev)
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 2002,
        message_id: 201,
        sender_id: Some(1001),
        sender_name: Some("Алиса".to_string()),
        text: "Коллеги, кто тестировал сброс Working Set через WinAPI?".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700000700,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 2002,
        message_id: 202,
        sender_id: Some(1),
        sender_name: Some("Me".to_string()),
        text: "Да, K32EmptyWorkingSet сбрасывает процесс до 60 КБ в трее!".to_string(),
        reply_to_msg_id: Some(201),
        sent_at: 1700000800,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 2002,
        message_id: 203,
        sender_id: Some(2003),
        sender_name: Some("Bob".to_string()),
        text: "Отличный результат для клиента Telegram. Ни один Electron так не умеет.".to_string(),
        reply_to_msg_id: Some(202),
        sent_at: 1700000900,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    // 4. Chat Channel (Tech News)
    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 3003,
        message_id: 301,
        sender_id: Some(3003),
        sender_name: Some("Tech News".to_string()),
        text: "⚡ Вышел релиз Tauri v2: нативная поддержка мобильных платформ и улучшенная производительность IPC.".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700001000,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 3003,
        message_id: 302,
        sender_id: Some(3003),
        sender_name: Some("Tech News".to_string()),
        text: "Новый тренд в UI/UX 2026-2027: Liquid Glass и глубокие аппаратные эффекты преломления света.".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700001100,
        edited_at: None,
        is_outgoing: false,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    // 5. Chat "Избранное" (chat_id = 7770001)
    let chat_saved = ChatRecord {
        chat_id: 7770001,
        chat_type: ChatType::Private,
        title: "Избранное".to_string(),
        username: None,
        unread_count: 0,
        last_message_id: Some(701),
        updated_at: 1700001200,
        ..Default::default()
    };
    processor.handle_event(interceptor::IncomingEvent::ChatUpsert(chat_saved))?;

    processor.handle_event(interceptor::IncomingEvent::NewMessage(MessageRecord {
        chat_id: 7770001,
        message_id: 701,
        sender_id: Some(7770001),
        sender_name: Some("Избранное".to_string()),
        text: "Заметка: Mirage 2.0 — локальный сейф, 3-колоночный Liquid Glass и безлимитный мультиаккаунт активны.".to_string(),
        reply_to_msg_id: None,
        sent_at: 1700001200,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: false,
        ..Default::default()
    }))?;

    // 6. 3 Demo Folders (Жизнь, Разработка, Новости)
    use tg_core::models::ChatFolderRecord;
    let folder_life = ChatFolderRecord {
        id: 1,
        title: "Жизнь".to_string(),
        icon: "heart".to_string(),
        include_private: true,
        include_groups: false,
        include_channels: false,
        include_bots: false,
        included_chat_ids: vec![1001],
        excluded_chat_ids: vec![],
        sort_order: 1,
        ..Default::default()
    };
    let folder_dev = ChatFolderRecord {
        id: 2,
        title: "Разработка".to_string(),
        icon: "code".to_string(),
        include_private: false,
        include_groups: true,
        include_channels: false,
        include_bots: true,
        included_chat_ids: vec![2002],
        excluded_chat_ids: vec![],
        sort_order: 2,
        ..Default::default()
    };
    let folder_news = ChatFolderRecord {
        id: 3,
        title: "Новости".to_string(),
        icon: "news".to_string(),
        include_private: false,
        include_groups: false,
        include_channels: true,
        include_bots: false,
        included_chat_ids: vec![3003],
        excluded_chat_ids: vec![],
        sort_order: 3,
        ..Default::default()
    };

    processor.vault_mut().upsert_folder(&folder_life)?;
    processor.vault_mut().upsert_folder(&folder_dev)?;
    processor.vault_mut().upsert_folder(&folder_news)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tg_core::models::{ChatRecord, ChatType, MediaKind, MessageRecord};

    #[test]
    fn test_boot_banner() {
        let banner = boot_banner();
        assert!(banner.contains("Mirage"));
        assert!(banner.contains("Daemon"));
        assert!(banner.contains("tg-core:ok:storage-ok"));
    }

    #[test]
    fn test_processor_interceptor_full_flow() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("daemon_test.db");
        let media_root = tmp.path().join("media");

        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let mut processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");

        let chat_id = 1111i64;
        let message_id = 2222i64;

        // 1. ChatUpsert
        let chat = ChatRecord {
            chat_id,
            chat_type: ChatType::Private,
            title: "Test Private".to_string(),
            username: Some("test_user".to_string()),
            unread_count: 0,
            last_message_id: None,
            updated_at: 1700000000,
            ..Default::default()
        };
        let out = processor
            .handle_event(IncomingEvent::ChatUpsert(chat))
            .expect("chat upsert");
        assert_eq!(out, ProcessOutcome::ChatSaved(chat_id));

        // 2. NewMessage
        let msg = MessageRecord {
            chat_id,
            message_id,
            sender_id: Some(99),
            sender_name: Some("Test User".to_string()),
            text: "Initial secret message".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000010,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: false,
            ..Default::default()
        };
        let out = processor
            .handle_event(IncomingEvent::NewMessage(msg))
            .expect("new message");
        assert_eq!(
            out,
            ProcessOutcome::MessageSaved {
                chat_id,
                message_id
            }
        );

        // 3. MessageEdited
        let out = processor
            .handle_event(IncomingEvent::MessageEdited {
                chat_id,
                message_id,
                new_text: "Edited secret message".to_string(),
                edited_at: 1700000020,
            })
            .expect("message edited");
        assert_eq!(
            out,
            ProcessOutcome::EditRecorded {
                chat_id,
                message_id,
                changed: true
            }
        );

        // Check history in vault
        let edits = processor
            .vault()
            .get_edit_history(chat_id, message_id)
            .expect("history");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].old_text, "Initial secret message");

        // 4. MediaCaptured (is_ttl = true)
        let media_bytes = b"SECRET_TTL_PHOTO_BYTES";
        let out = processor
            .handle_event(IncomingEvent::MediaCaptured {
                chat_id,
                message_id,
                kind: MediaKind::Photo,
                original_name: Some("secret.jpg".to_string()),
                mime_type: Some("image/jpeg".to_string()),
                is_ttl: true,
                saved_at: 1700000030,
                bytes: media_bytes.to_vec(),
            })
            .expect("media captured");

        match out {
            ProcessOutcome::MediaSaved {
                path,
                size_bytes,
                is_ttl,
            } => {
                assert!(is_ttl);
                assert_eq!(size_bytes, media_bytes.len() as i64);
                assert!(std::path::Path::new(&path).exists());
            }
            _ => panic!("Expected MediaSaved"),
        }

        // 5. MessagesDeleted { chat_id: None, ... }
        let out = processor
            .handle_event(IncomingEvent::MessagesDeleted {
                chat_id: None,
                message_ids: vec![message_id],
                deleted_at: 1700000040,
            })
            .expect("delete");
        assert_eq!(out, ProcessOutcome::DeletionMarked { count: 1 });

        let saved_msg = processor
            .vault()
            .get_message(chat_id, message_id)
            .expect("get")
            .expect("exists");
        assert!(saved_msg.is_deleted);
        assert_eq!(saved_msg.deleted_at, Some(1700000040));

        // 6. When save_deleted_messages is disabled: SkippedByPolicy
        let mut no_save_settings = processor.settings().clone();
        no_save_settings.ghost.save_deleted_messages = false;
        processor
            .vault_mut()
            .save_settings(&no_save_settings, 1700000050)
            .expect("save settings");
        processor.reload_settings().expect("reload settings");

        let out = processor
            .handle_event(IncomingEvent::MessagesDeleted {
                chat_id: None,
                message_ids: vec![message_id],
                deleted_at: 1700000060,
            })
            .expect("delete disabled");
        assert_eq!(out, ProcessOutcome::HardDeleted { count: 1 });
        assert!(processor
            .vault()
            .get_message(chat_id, message_id)
            .expect("get after hard delete")
            .is_none());
    }

    #[test]
    fn test_daemon_config_paths() {
        let data_dir = std::path::PathBuf::from("custom_data");
        let config = DaemonConfig::from_pairs(
            12345,
            "hash123".to_string(),
            Some("socks5://127.0.0.1:1080".to_string()),
            data_dir.clone(),
            50,
        );
        assert_eq!(config.api_id, 12345);
        assert_eq!(config.api_hash, "hash123");
        assert_eq!(
            config.proxy_url,
            Some("socks5://127.0.0.1:1080".to_string())
        );
        assert_eq!(config.db_path, data_dir.join("mirage.db"));
        assert_eq!(config.session_path, data_dir.join("mirage.session"));
        assert_eq!(config.media_root, data_dir.join("media_vault"));
        assert_eq!(config.max_auto_media_bytes, 50 * 1024 * 1024);
    }

    #[tokio::test]
    async fn test_ipc_auth_rejects_missing_or_wrong_token() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::DaemonStatus;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("auth_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "valid-secret-token-12345".to_string();

        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let is_locked = processor.settings().privacy.passcode_enabled;
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            is_locked,
        ));

        let app = ipc::build_router(state);

        // 1. GET /health without token -> 200 OK
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/health")
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 2. GET /api/status without token -> 401 UNAUTHORIZED
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/status")
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 3. GET /api/status with wrong token -> 401 UNAUTHORIZED
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/status")
            .header("X-Mirage-Token", "wrong-token")
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // 4. GET /api/status with valid X-Mirage-Token -> 200 OK and valid DaemonStatus JSON
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/status")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
        let status: DaemonStatus =
            serde_json::from_slice(&body_bytes).expect("valid DaemonStatus JSON");
        assert_eq!(status.app_name, tg_core::APP_NAME);
        assert_eq!(status.version, tg_core::CORE_VERSION);
    }

    #[tokio::test]
    async fn test_ipc_full_rest_flow_chats_messages_edits_media_search_settings() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::models::*;
        use tg_core::settings::MirageSettings;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("flow_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let mut processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");

        let chat_id = 123456789i64;
        let message_id = 42i64;

        // 1. ChatUpsert
        let chat = ChatRecord {
            chat_id,
            chat_type: ChatType::Private,
            title: "Alice Wonderland".to_string(),
            username: Some("alice".to_string()),
            unread_count: 0,
            last_message_id: Some(message_id),
            updated_at: 1700000000,
            ..Default::default()
        };
        processor
            .handle_event(IncomingEvent::ChatUpsert(chat.clone()))
            .expect("chat upsert");

        // 2. NewMessage
        let msg = MessageRecord {
            chat_id,
            message_id,
            sender_id: Some(101),
            sender_name: Some("Alice".to_string()),
            text: "Original message text before edit".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000010,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: true,
            ..Default::default()
        };
        processor
            .handle_event(IncomingEvent::NewMessage(msg))
            .expect("new message");

        // 3. MessageEdited
        processor
            .handle_event(IncomingEvent::MessageEdited {
                chat_id,
                message_id,
                new_text: "Updated text after edit".to_string(),
                edited_at: 1700000020,
            })
            .expect("message edit");

        // 4. MediaCaptured (TTL)
        let sample_bytes = b"BINARY_IMAGE_DATA_TEST_BYTES_999";
        processor
            .handle_event(IncomingEvent::MediaCaptured {
                chat_id,
                message_id,
                kind: MediaKind::Photo,
                original_name: Some("photo.jpg".to_string()),
                mime_type: Some("image/jpeg".to_string()),
                is_ttl: true,
                saved_at: 1700000030,
                bytes: sample_bytes.to_vec(),
            })
            .expect("media captured");

        // 5. MessagesDeleted
        processor
            .handle_event(IncomingEvent::MessagesDeleted {
                chat_id: Some(chat_id),
                message_ids: vec![message_id],
                deleted_at: 1700000040,
            })
            .expect("message deleted");

        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "test-flow-token-abc".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let is_locked = processor.settings().privacy.passcode_enabled;
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            is_locked,
        ));

        let app = ipc::build_router(state);

        // Check 1: GET /api/chats returns chat
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let chats: Vec<ChatRecord> = serde_json::from_slice(&body).unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].chat_id, chat_id);
        assert_eq!(chats[0].title, "Alice Wonderland");

        // Check 2: GET /api/chats/{id}/messages returns message with is_deleted: true
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!("/api/chats/{}/messages", chat_id))
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let messages: Vec<MessageRecord> = serde_json::from_slice(&body).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].message_id, message_id);
        assert!(messages[0].is_deleted);
        assert_eq!(messages[0].text, "Updated text after edit");

        // Check 3: GET /api/chats/{id}/messages/{msg_id}/edits returns old text
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!(
                "/api/chats/{}/messages/{}/edits",
                chat_id, message_id
            ))
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let edits: Vec<MessageEditRecord> = serde_json::from_slice(&body).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].old_text, "Original message text before edit");

        // Check 4: GET /api/chats/{id}/messages/{msg_id}/media returns media bytes directly (lazy-load)
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!(
                "/api/chats/{}/messages/{}/media",
                chat_id, message_id
            ))
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers().get("content-type").unwrap(), "image/jpeg");
        let body = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body.as_ref(), sample_bytes);

        // Check 4b: GET /api/chats/{id}/messages/{msg_id}/media-records returns metadata list
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!(
                "/api/chats/{}/messages/{}/media-records",
                chat_id, message_id
            ))
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let media_list: Vec<MediaRecord> = serde_json::from_slice(&body).unwrap();
        assert_eq!(media_list.len(), 1);
        let media_id = media_list[0].id;

        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!("/api/media/{}?token={}", media_id, token))
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers().get("content-type").unwrap(), "image/jpeg");
        let body = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body.as_ref(), sample_bytes);

        // Check 5: GET /api/search?q=...&include_deleted=true finds deleted message
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/search?q=Updated&include_deleted=true")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let hits: Vec<SearchHit> = serde_json::from_slice(&body).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].message_id, message_id);
        assert!(hits[0].is_deleted);

        // Check 6: PUT /api/settings updates LiquidGlassConfig.blur_radius, GET /api/settings returns new value
        let mut new_settings = MirageSettings::default();
        new_settings.theme.blur_radius = 28.5;
        let settings_json = serde_json::to_vec(&new_settings).unwrap();

        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("PUT")
            .uri("/api/settings")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(settings_json))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/settings")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let fetched_settings: MirageSettings = serde_json::from_slice(&body).unwrap();
        assert!((fetched_settings.theme.blur_radius - 28.5).abs() < f32::EPSILON);
    }

    #[test]
    fn test_memory_trim_working_set() {
        let res = memory::trim_working_set();
        #[cfg(windows)]
        {
            assert!(
                res.before_bytes > 0,
                "Working set before trim should be > 0 on Windows"
            );
            assert!(res.trimmed, "EmptyWorkingSet should succeed on Windows");
        }
        #[cfg(not(windows))]
        {
            let _ = res;
        }
    }

    #[test]
    fn test_tray_icon_rgba_dimensions() {
        let rgba = tray::generate_mirage_icon_rgba();
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }

    #[test]
    fn test_seed_demo_data_populates_vault() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("demo_test.db");
        let media_root = tmp.path().join("demo_media");

        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let mut processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");

        seed_demo_data(&mut processor).expect("seed demo data");

        // 1. Verify 4 chats exist (Alice, Group, Channel, Saved Messages)
        let chats = processor.vault().list_chats(10).expect("list chats");
        assert_eq!(chats.len(), 4);
        let alice = chats.iter().find(|c| c.chat_id == 1001).expect("alice chat");
        assert_eq!(alice.title, "Алиса");
        let saved = chats.iter().find(|c| c.chat_id == 7770001).expect("saved messages");
        assert_eq!(saved.title, "Избранное");

        // Verify 3 demo folders exist
        let folders = processor.vault().list_folders().expect("list folders");
        assert_eq!(folders.len(), 3);
        assert_eq!(folders[0].title, "Жизнь");
        assert_eq!(folders[1].title, "Разработка");
        assert_eq!(folders[2].title, "Новости");

        // 2. Verify messages in Alice chat
        let msgs = processor
            .vault()
            .list_messages(1001, 50, 0)
            .expect("list messages");
        assert!(msgs.len() >= 4);

        // 3. Verify message 103 was edited twice
        let edits = processor
            .vault()
            .get_edit_history(1001, 103)
            .expect("get message edits");
        assert_eq!(edits.len(), 2, "Message 103 should have exactly 2 edit records");

        // 4. Verify message 104 is marked deleted
        let msg_104 = processor
            .vault()
            .get_message(1001, 104)
            .expect("get msg 104")
            .expect("msg 104 exists");
        assert!(msg_104.is_deleted, "Message 104 must be marked deleted");
        assert!(msg_104.deleted_at.is_some());

        // 5. Verify message 105 has TTL media
        let media_list = processor
            .vault()
            .list_media_for_message(1001, 105)
            .expect("list media");
        assert_eq!(media_list.len(), 1);
        let media = &media_list[0];
        assert!(media.is_ttl, "Media must be marked TTL");
        let media_file = std::path::Path::new(&media.local_path);
        assert!(media_file.exists(), "TTL media file must exist on disk");

        // 6. Verify FTS5 search
        let hits = processor
            .vault()
            .search_messages("secret123", None, true, 10)
            .expect("search");
        assert!(!hits.is_empty(), "FTS5 should find deleted message content");
    }

    #[test]
    fn test_unlimited_multiaccount_add_5_and_switch() {
        use tg_core::ipc::{AddAccountRequest, UpdateAccountRequest};

        let tmp = tempfile::tempdir().expect("tempdir");
        let mut mgr = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("init");

        // Initially 1 default account
        assert_eq!(mgr.list_accounts().len(), 1);
        assert_eq!(mgr.active_account().id, "default");

        // Add 5 accounts consecutively (proving NO LIMIT)
        let mut added_ids = Vec::new();
        for i in 1..=5 {
            let req = AddAccountRequest {
                display_name: format!("Account {}", i),
                username: Some(format!("user_{}", i)),
                background_sync_24_7: i % 2 == 0,
            };
            let slot = mgr.add_account(req).expect("add account");
            added_ids.push(slot.id);
        }

        // Total accounts: 1 (default) + 5 = 6
        assert_eq!(mgr.list_accounts().len(), 6);

        // Switch active account to the 3rd added account
        let target_id = &added_ids[2];
        let switched = mgr.activate_account(target_id).expect("activate");
        assert_eq!(switched.id, *target_id);
        assert_eq!(mgr.active_account().id, *target_id);

        // Verify path isolation
        let (db1, _, media1) = mgr.paths_for(&added_ids[0]);
        let (db2, _, media2) = mgr.paths_for(&added_ids[1]);
        assert_ne!(db1, db2);
        assert_ne!(media1, media2);

        // Toggle background_sync_24_7 via update_account
        let updated = mgr
            .update_account(
                target_id,
                UpdateAccountRequest {
                    display_name: Some("Renamed Acc".to_string()),
                    background_sync_24_7: Some(true),
                },
            )
            .expect("update");
        assert_eq!(updated.display_name, "Renamed Acc");
        assert!(updated.background_sync_24_7);
    }

    #[tokio::test]
    async fn test_ipc_folders_profile_metadata_and_passcode_lock() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::*;
        use tg_core::metadata::AccountMetadata;
        use tg_core::models::*;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("ipc_step5.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "step5-token-xyz".to_string();

        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let is_locked = processor.settings().privacy.passcode_enabled;
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            is_locked,
        ));

        let app = ipc::build_router(state);

        // 1. PUT /api/folders -> create folder
        let folder = ChatFolderRecord {
            id: 10,
            title: "Dev & Code".to_string(),
            icon: "code".to_string(),
            include_private: false,
            include_groups: true,
            include_channels: false,
            include_bots: false,
            included_chat_ids: vec![101, 102],
            excluded_chat_ids: vec![],
            sort_order: 1,
            ..Default::default()
        };
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("PUT")
            .uri("/api/folders")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&folder).unwrap()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 2. GET /api/folders -> list folders
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/folders")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let folders: Vec<ChatFolderRecord> = serde_json::from_slice(&body).unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].title, "Dev & Code");

        // 3. GET /api/profile
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/profile")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let profile: AccountProfile = serde_json::from_slice(&body).unwrap();
        assert_eq!(profile.saved_messages_chat_id, 0);

        // 4. GET /api/chats/100000000/metadata
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/100000000/metadata")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let meta: AccountMetadata = serde_json::from_slice(&body).unwrap();
        assert_eq!(meta.estimated_created, "2014");

        // 5. POST /api/security/passcode -> set passcode "9876"
        let set_req = SetPasscodeRequest {
            current_passcode: None,
            new_passcode: Some("9876".to_string()),
        };
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/security/passcode")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&set_req).unwrap()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 6. GET /api/security/lock-status -> passcode_enabled: true, locked: false
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/security/lock-status")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let lock_stat: LockStatusResponse = serde_json::from_slice(&body).unwrap();
        assert!(lock_stat.passcode_enabled);
        assert!(!lock_stat.locked);

        // 7. POST /api/security/lock -> lock interface
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/security/lock")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 8. GET /api/security/lock-status -> locked: true
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/security/lock-status")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let lock_stat: LockStatusResponse = serde_json::from_slice(&body).unwrap();
        assert!(lock_stat.locked);

        // 9. POST /api/security/unlock with "wrong" -> 403 FORBIDDEN
        let unlock_bad = UnlockRequest {
            passcode: "wrong".to_string(),
        };
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/security/unlock")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&unlock_bad).unwrap()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);

        // 10. POST /api/security/unlock with "9876" -> 200 OK
        let unlock_good = UnlockRequest {
            passcode: "9876".to_string(),
        };
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/security/unlock")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&unlock_good).unwrap()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 11. GET /api/security/lock-status -> locked: false
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/security/lock-status")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let lock_stat: LockStatusResponse = serde_json::from_slice(&body).unwrap();
        assert!(!lock_stat.locked);
    }

    #[tokio::test]
    async fn test_ipc_send_message_and_local_premium_emoji_fallback() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::*;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("send_msg_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "send-msg-token-456".to_string();

        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));

        // Enable local_telegram_premium
        {
            let mut proc = state.processor.lock().unwrap();
            let mut s = proc.settings().clone();
            s.theme.local_telegram_premium = true;
            let _ = proc.vault_mut().save_settings(&s, 1700000000);
            let _ = proc.reload_settings();
        }

        let app = ipc::build_router(state.clone());

        // 1. Send normal message
        let send_req1 = SendMessageRequest {
            text: "Hello from Mirage!".to_string(),
            reply_to_msg_id: None,
            custom_emoji_ids: None,
            sticker_document_id: None,
        };
        let req1 = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/12345/messages")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&send_req1).unwrap()))
            .unwrap();
        let res1 = app.clone().oneshot(req1).await.unwrap();
        assert_eq!(res1.status(), StatusCode::OK);
        let body1 = res1.into_body().collect().await.unwrap().to_bytes();
        let resp1: SendMessageResponse = serde_json::from_slice(&body1).unwrap();
        assert_eq!(resp1.message.text, "Hello from Mirage!");
        assert!(!resp1.delivered_to_telegram);
        assert!(!resp1.used_local_premium_fallback);

        // 2. Non-premium account MUST be rejected (403 Forbidden) when sending custom_emoji_ids
        let send_req2 = SendMessageRequest {
            text: "Check this custom emoji:".to_string(),
            reply_to_msg_id: Some(resp1.message.message_id),
            custom_emoji_ids: Some(vec![5312345]),
            sticker_document_id: None,
        };
        let req2_non_prem = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/12345/messages")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&send_req2).unwrap()))
            .unwrap();
        let res2_non_prem = app.clone().oneshot(req2_non_prem).await.unwrap();
        assert_eq!(res2_non_prem.status(), StatusCode::FORBIDDEN);

        // 2b. Premium account is allowed to send custom_emoji_ids
        {
            let mut acc = state.lock_accounts();
            let _ = acc.update_active_profile("Premium User".to_string(), None, None, 777, true);
        }
        let req2 = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/12345/messages")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&send_req2).unwrap()))
            .unwrap();
        let res2 = app.clone().oneshot(req2).await.unwrap();
        assert_eq!(res2.status(), StatusCode::OK);
        let body2 = res2.into_body().collect().await.unwrap().to_bytes();
        let resp2: SendMessageResponse = serde_json::from_slice(&body2).unwrap();
        assert!(!resp2.used_local_premium_fallback);
        assert!(resp2.message.text.contains("tg://emoji?id=5312345"));
        assert_eq!(resp2.message.reply_to_msg_id, Some(resp1.message.message_id));

        // 3. Verify in Vault
        let messages = state
            .processor
            .lock()
            .unwrap()
            .vault_mut()
            .list_messages(12345, 10, 0)
            .unwrap();
        assert_eq!(messages.len(), 2);
        assert!(messages[0].text.contains("tg://emoji?id=5312345"));
    }

    #[tokio::test]
    async fn test_ipc_stickers_catalog_and_profile_showcase() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::*;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("showcase_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "showcase-token-789".to_string();

        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));

        let app = ipc::build_router(state.clone());

        // 1a. GET /api/stickers/catalog when empty returns zero fake stubs (no "Mirage Liquid Glass")
        let req_empty = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/stickers/catalog")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_empty = app.clone().oneshot(req_empty).await.unwrap();
        assert_eq!(res_empty.status(), StatusCode::OK);
        let body_empty = res_empty.into_body().collect().await.unwrap().to_bytes();
        let empty_cat: StickerCatalogResponse = serde_json::from_slice(&body_empty).unwrap();
        assert!(empty_cat.stickers.is_empty());
        assert!(empty_cat.custom_emojis.is_empty());
        assert!(empty_cat.gifs.is_empty());

        // 1b. Seed real persisted catalog into SQLite Vault and verify 1ms SWR read
        {
            let seeded = StickerCatalogResponse {
                stickers: vec![tg_core::models::StickerItem {
                    document_id: 9001,
                    document_id_str: "9001".into(),
                    emoji: "🐱".into(),
                    pack_title: "Telegram Cats".into(),
                    pack_short_name: Some("TelegramCats".into()),
                    format: "webp".into(),
                    is_premium: false,
                    preview_url: Some("/api/documents/9001/thumb".into()),
                    full_url: Some("/api/documents/9001".into()),
                    text_color: false,
                }],
                custom_emojis: vec![tg_core::models::StickerItem {
                    document_id: 9002,
                    document_id_str: "9002".into(),
                    emoji: "✨".into(),
                    pack_title: "Duck Emojis".into(),
                    pack_short_name: Some("DuckEmojis".into()),
                    format: "tgs".into(),
                    is_premium: true,
                    preview_url: Some("/api/documents/9002/thumb".into()),
                    full_url: Some("/api/documents/9002".into()),
                    text_color: false,
                }],
                gifs: vec![tg_core::models::GifItem {
                    document_id: 9003,
                    document_id_str: "9003".into(),
                    title: "Cat Dance".into(),
                    mime_type: "video/mp4".into(),
                    preview_url: Some("/api/documents/9003".into()),
                }],
                effective_premium: true,
            };
            let proc = state.lock_processor();
            proc.vault()
                .save_sticker_catalog_cache(&serde_json::to_string(&seeded).unwrap(), 1_770_000_100)
                .unwrap();
        }

        let req_st = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/stickers/catalog")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_st = app.clone().oneshot(req_st).await.unwrap();
        assert_eq!(res_st.status(), StatusCode::OK);
        let body_st = res_st.into_body().collect().await.unwrap().to_bytes();
        let cat: StickerCatalogResponse = serde_json::from_slice(&body_st).unwrap();
        assert!(!cat.stickers.is_empty());
        assert!(!cat.custom_emojis.is_empty());
        assert!(!cat.gifs.is_empty());
        assert_eq!(cat.stickers[0].pack_title, "Telegram Cats");

        // 2. GET /api/profile/showcase
        let req_sc = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/profile/showcase")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_sc = app.clone().oneshot(req_sc).await.unwrap();
        assert_eq!(res_sc.status(), StatusCode::OK);
        let body_sc = res_sc.into_body().collect().await.unwrap().to_bytes();
        let sc: ProfileShowcaseResponse = serde_json::from_slice(&body_sc).unwrap();
        assert!(sc.gifts.is_empty());
        assert!(sc.tracks.is_empty());

        // 3. Removed demo endpoint MUST return 404 Not Found
        let req_au = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/audio/demo-track/profile")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_au = app.clone().oneshot(req_au).await.unwrap();
        assert_eq!(res_au.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn test_ipc_batch_delete_over_100_chunks() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::*;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("batch_del_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "batch-del-token-123".to_string();

        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));

        let app = ipc::build_router(state.clone());

        // 1. Send a message to chat 100
        let send_req = SendMessageRequest {
            text: "Hello before batch delete".to_string(),
            reply_to_msg_id: None,
            custom_emoji_ids: None,
            sticker_document_id: None,
        };
        let req1 = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/100/messages")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&send_req).unwrap()))
            .unwrap();
        let res1 = app.clone().oneshot(req1).await.unwrap();
        assert_eq!(res1.status(), StatusCode::OK);
        let body1 = res1.into_body().collect().await.unwrap().to_bytes();
        let send_resp: SendMessageResponse = serde_json::from_slice(&body1).unwrap();
        let target_msg_id = send_resp.message.message_id;

        // 2. Build list of 125 message IDs (including target_msg_id)
        let mut msg_ids = Vec::with_capacity(125);
        msg_ids.push(target_msg_id);
        for i in 1..125 {
            msg_ids.push(20000 + i);
        }
        assert_eq!(msg_ids.len(), 125);

        // 3. POST /api/chats/100/messages/batch-delete
        let batch_req = BatchDeleteRequest {
            message_ids: msg_ids,
            revoke_for_all: true,
        };
        let req2 = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/100/messages/batch-delete")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&batch_req).unwrap()))
            .unwrap();
        let res2 = app.clone().oneshot(req2).await.unwrap();
        assert_eq!(res2.status(), StatusCode::OK);
        let body2 = res2.into_body().collect().await.unwrap().to_bytes();
        let del_resp: BatchDeleteResponse = serde_json::from_slice(&body2).unwrap();

        assert_eq!(del_resp.requested, 125);
        assert_eq!(del_resp.chunks_sent, 2); // 125 chunks of 100 = 2 chunks
        assert_eq!(del_resp.marked_local, 1); // target_msg_id was in Vault

        // 4. Verify self-deleted message is physically removed from Vault + FTS5
        let messages = state
            .processor
            .lock()
            .unwrap()
            .vault_mut()
            .list_messages(100, 10, 0)
            .unwrap();
        assert!(messages.is_empty());
    }

    #[tokio::test]
    async fn test_ipc_audio_denoise_and_voice_message() {
        use axum::http::{Request, StatusCode};
        use base64::prelude::*;
        use http_body_util::BodyExt;
        use tg_core::ipc::*;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("audio_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "audio-token-456".to_string();

        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));

        let app = ipc::build_router(state.clone());

        // 1. Generate a test WAV tone (0.1s at 48000 Hz)
        let sample_rate = 48_000;
        let mut samples = Vec::with_capacity(4800);
        for i in 0..4800 {
            let t = i as f32 / sample_rate as f32;
            samples.push((t * 440.0 * 2.0 * std::f32::consts::PI).sin() * 0.5);
        }
        let raw_wav = tg_audio::encode_wav_pcm16_mono(&samples, sample_rate);
        let wav_b64 = BASE64_STANDARD.encode(&raw_wav);

        // 2. Test POST /api/audio/denoise
        let denoise_req = AudioDenoiseRequest {
            wav_base64: wav_b64.clone(),
            level: Some(tg_core::settings::NoiseSuppressionLevel::Soft),
        };
        let req_denoise = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/audio/denoise")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&denoise_req).unwrap()))
            .unwrap();
        let res_denoise = app.clone().oneshot(req_denoise).await.unwrap();
        assert_eq!(res_denoise.status(), StatusCode::OK);
        let body_denoise = res_denoise.into_body().collect().await.unwrap().to_bytes();
        let denoise_resp: AudioDenoiseResponse = serde_json::from_slice(&body_denoise).unwrap();

        assert!(denoise_resp.frames_processed > 0);
        assert!(!denoise_resp.wav_base64.is_empty());
        let decoded_cleaned = BASE64_STANDARD.decode(&denoise_resp.wav_base64).unwrap();
        assert_eq!(&decoded_cleaned[0..4], b"RIFF");
        assert_eq!(&decoded_cleaned[8..12], b"WAVE");

        // 3. Test POST /api/chats/100/voice
        let voice_req = SendVoiceRequest {
            wav_base64: wav_b64,
            ogg_base64: None,
            waveform_5bit_base64: None,
            duration_secs: 1,
        };
        let req_voice = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/100/voice")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&voice_req).unwrap()))
            .unwrap();
        let res_voice = app.clone().oneshot(req_voice).await.unwrap();
        assert_eq!(res_voice.status(), StatusCode::OK);
        let body_voice = res_voice.into_body().collect().await.unwrap().to_bytes();
        let voice_resp: SendMessageResponse = serde_json::from_slice(&body_voice).unwrap();

        assert_eq!(voice_resp.message.chat_id, 100);
        assert!(voice_resp.message.has_media);

        // 4. Verify in Vault that media was saved as Voice
        let media_list = state
            .processor
            .lock()
            .unwrap()
            .vault()
            .list_media_for_message(100, voice_resp.message.message_id)
            .unwrap();
        assert_eq!(media_list.len(), 1);
        assert_eq!(media_list[0].kind, tg_core::models::MediaKind::Voice);
        let mime = media_list[0].mime_type.as_deref();
        assert!(
            mime == Some("audio/ogg") || mime == Some("audio/wav"),
            "unexpected voice mime: {mime:?}"
        );
    }

    #[tokio::test]
    async fn test_security_ipc_blocks_data_when_locked() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::*;
        use tg_core::metadata::hash_passcode;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("sec_lock_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");

        let mut settings = tg_core::settings::MirageSettings::default();
        let salt = "testsalt123".to_string();
        let hash = hash_passcode("9999", &salt);
        settings.privacy.passcode_enabled = true;
        settings.privacy.passcode_salt = Some(salt);
        settings.privacy.passcode_hash = Some(hash);

        vault
            .save_settings(&settings, 1000)
            .expect("save settings");

        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "sec-lock-token".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");

        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            true, // Locked!
        ));

        let app = ipc::build_router(state.clone());

        // 1. GET /api/chats should be rejected with 423 LOCKED
        let req_chats = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_chats = app.clone().oneshot(req_chats).await.unwrap();
        assert_eq!(res_chats.status(), StatusCode::LOCKED);

        // 2. GET /api/search should be rejected with 423 LOCKED
        let req_search = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/search?q=hello")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_search = app.clone().oneshot(req_search).await.unwrap();
        assert_eq!(res_search.status(), StatusCode::LOCKED);

        // 3. GET /api/settings should be rejected with 423 LOCKED
        let req_settings = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/settings")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_settings = app.clone().oneshot(req_settings).await.unwrap();
        assert_eq!(res_settings.status(), StatusCode::LOCKED);

        // 4. GET /api/security/lock-status should be allowed (200 OK)
        let req_status = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/security/lock-status")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_status = app.clone().oneshot(req_status).await.unwrap();
        assert_eq!(res_status.status(), StatusCode::OK);
        let body_status = res_status.into_body().collect().await.unwrap().to_bytes();
        let lock_resp: LockStatusResponse = serde_json::from_slice(&body_status).unwrap();
        assert!(lock_resp.locked);
        assert!(lock_resp.passcode_enabled);

        // 5. POST /api/security/unlock with wrong passcode returns 403
        let unlock_wrong = UnlockRequest {
            passcode: "wrong".to_string(),
        };
        let req_wrong = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/security/unlock")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&unlock_wrong).unwrap()))
            .unwrap();
        let res_wrong = app.clone().oneshot(req_wrong).await.unwrap();
        assert_eq!(res_wrong.status(), StatusCode::FORBIDDEN);
        assert!(state.is_locked.load(std::sync::atomic::Ordering::SeqCst));

        // 6. POST /api/security/unlock with correct passcode returns 200 OK and unlocks
        let unlock_correct = UnlockRequest {
            passcode: "9999".to_string(),
        };
        let req_correct = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/security/unlock")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&unlock_correct).unwrap()))
            .unwrap();
        let res_correct = app.clone().oneshot(req_correct).await.unwrap();
        assert_eq!(res_correct.status(), StatusCode::OK);
        assert!(!state.is_locked.load(std::sync::atomic::Ordering::SeqCst));

        // 7. GET /api/chats is now accessible
        let req_chats_ok = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_chats_ok = app.clone().oneshot(req_chats_ok).await.unwrap();
        assert_eq!(res_chats_ok.status(), StatusCode::OK);

        // 8. GET /api/settings is accessible and does NOT leak hash or salt
        let req_settings_ok = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/settings")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_settings_ok = app.clone().oneshot(req_settings_ok).await.unwrap();
        assert_eq!(res_settings_ok.status(), StatusCode::OK);
        let body_settings = res_settings_ok.into_body().collect().await.unwrap().to_bytes();
        let settings_resp: tg_core::settings::MirageSettings = serde_json::from_slice(&body_settings).unwrap();
        assert_eq!(settings_resp.privacy.passcode_hash, None, "Hash must never leak over API!");
        assert_eq!(settings_resp.privacy.passcode_salt, None, "Salt must never leak over API!");
        assert!(settings_resp.privacy.passcode_enabled);
    }

    #[tokio::test]
    async fn test_security_path_traversal_rejected() {
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("sec_traversal.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "sec-trav-token".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");

        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));

        let app = ipc::build_router(state.clone());

        // 1. Account path traversal in URL: POST /api/accounts/..%2F..%2Fevil/activate must return 400 Bad Request
        let req_evil = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/accounts/..%2F..%2Fevil/activate")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_evil = app.clone().oneshot(req_evil).await.unwrap();
        assert_eq!(res_evil.status(), StatusCode::BAD_REQUEST);

        // 2. Unit test account ID validator
        assert!(!crate::accounts::is_valid_account_id(""));
        assert!(!crate::accounts::is_valid_account_id(".."));
        assert!(!crate::accounts::is_valid_account_id("../../etc/passwd"));
        assert!(!crate::accounts::is_valid_account_id("foo/bar"));
        assert!(!crate::accounts::is_valid_account_id("foo\\bar"));
        assert!(!crate::accounts::is_valid_account_id("acc:colon"));
        assert!(crate::accounts::is_valid_account_id("default"));
        assert!(crate::accounts::is_valid_account_id("acc_12345678-abcd"));
    }

    #[test]
    fn test_step32_daemon_single_instance_mutex() {
        let name = format!("Local\\MirageDaemonSingleInstanceTest_{}", std::process::id());
        let first = super::acquire_daemon_single_instance_mutex(&name);
        assert!(first.is_some(), "first mutex acquisition must succeed");

        #[cfg(target_os = "windows")]
        {
            let second = super::acquire_daemon_single_instance_mutex(&name);
            assert!(second.is_none(), "second acquisition while held must fail");
        }

        drop(first);
        let third = super::acquire_daemon_single_instance_mutex(&name);
        assert!(third.is_some(), "acquisition after drop must succeed");
    }

    #[tokio::test]
    async fn test_step34_trim_ram_blocked_during_active_call() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("trim_call.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "trim-call-token".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");

        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));
        state.set_has_active_calls(true);

        let app = ipc::build_router(state.clone());
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/system/trim-ram")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let parsed: tg_core::ipc::TrimRamResponse = serde_json::from_slice(&bytes).unwrap();
        assert!(!parsed.trimmed, "RAM trim must be blocked during active call");
        assert_eq!(parsed.before_bytes, parsed.after_bytes);
        state.set_has_active_calls(false);
    }

    #[tokio::test]
    async fn test_step34_concurrent_ipc_no_starvation() {
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("conc_ipc.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(64);
        let token = "conc-ipc-token".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");

        let state = std::sync::Arc::new(ipc::SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = ipc::build_router(state);

        let mut handles = Vec::new();
        for i in 0..32 {
            let app_c = app.clone();
            let tok = token.clone();
            handles.push(tokio::spawn(async move {
                let (method, uri, body) = match i % 4 {
                    0 => ("GET", "/api/status", axum::body::Body::empty()),
                    1 => ("GET", "/api/chats", axum::body::Body::empty()),
                    2 => ("POST", "/api/system/trim-ram", axum::body::Body::empty()),
                    _ => (
                        "POST",
                        "/api/calls/diag",
                        axum::body::Body::from(r#"{"line":"stress test"}"#),
                    ),
                };
                let mut builder = Request::builder().header("Host", "127.0.0.1:17420")
                    .method(method)
                    .uri(uri)
                    .header("X-Mirage-Token", &tok);
                if method == "POST" && uri == "/api/calls/diag" {
                    builder = builder.header("Content-Type", "application/json");
                }
                let req = builder.body(body).unwrap();
                let res = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    app_c.oneshot(req),
                )
                .await
                .expect("IPC request must not starve or hang")
                .unwrap();
                assert_eq!(res.status(), StatusCode::OK);
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
    }

    #[test]
    fn test_step34_call_qos_toggle_safe() {
        crate::memory::apply_daemon_qos(false);
        crate::memory::apply_daemon_qos(true);
    }
}
