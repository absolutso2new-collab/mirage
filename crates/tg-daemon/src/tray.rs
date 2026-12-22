use std::sync::Arc;
use crate::ipc::SharedDaemonState;

/// Программная генерация иконки 32x32 RGBA (стеклянная капля Mirage).
pub fn generate_mirage_icon_rgba() -> Vec<u8> {
    let width = 32;
    let height = 32;
    let mut rgba = Vec::with_capacity(width * height * 4);

    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= 14.0 {
                let t_y = y as f32 / 31.0;
                let mut r = 35.0 + t_y * 15.0;
                let mut g = 40.0 + t_y * 15.0;
                let mut b = 50.0 + t_y * 20.0;
                let mut a = 230.0;

                let orange_dist = ((x as f32 - 8.0).powi(2) + (y as f32 - 8.0).powi(2)).sqrt();
                if orange_dist < 8.0 {
                    let factor = (1.0 - orange_dist / 8.0).powi(2);
                    r += (255.0 - r) * factor * 0.9;
                    g += (140.0 - g) * factor * 0.8;
                    b += (40.0 - b) * factor * 0.3;
                }

                let cyan_dist = ((x as f32 - 23.0).powi(2) + (y as f32 - 23.0).powi(2)).sqrt();
                if cyan_dist < 8.0 {
                    let factor = (1.0 - cyan_dist / 8.0).powi(2);
                    r += (20.0 - r) * factor * 0.2;
                    g += (220.0 - g) * factor * 0.85;
                    b += (240.0 - b) * factor * 0.9;
                }

                if dist > 12.5 {
                    let edge_factor = (14.0 - dist) / 1.5;
                    a *= edge_factor.clamp(0.0, 1.0);
                }

                rgba.push(r.clamp(0.0, 255.0) as u8);
                rgba.push(g.clamp(0.0, 255.0) as u8);
                rgba.push(b.clamp(0.0, 255.0) as u8);
                rgba.push(a.clamp(0.0, 255.0) as u8);
            } else {
                rgba.push(0);
                rgba.push(0);
                rgba.push(0);
                rgba.push(0);
            }
        }
    }

    rgba
}

/// Получение иконки 32x32 RGBA (из актива assets/tray_icon_32.rgba либо программного генератора).
pub fn get_tray_icon_rgba() -> Vec<u8> {
    const ASSET_BYTES: &[u8] = include_bytes!("../assets/tray_icon_32.rgba");
    if ASSET_BYTES.len() == 32 * 32 * 4 {
        ASSET_BYTES.to_vec()
    } else {
        generate_mirage_icon_rgba()
    }
}

#[cfg(windows)]
fn snapshot_mirage_ui_processes() -> (Vec<u32>, std::collections::HashMap<u32, Vec<u32>>) {
    use std::collections::HashMap;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut ui_pids = Vec::new();
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    let cur_pid = std::process::id();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return (ui_pids, children_by_parent);
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                let ppid = entry.th32ParentProcessID;
                if pid != 0 && pid != cur_pid {
                    children_by_parent.entry(ppid).or_default().push(pid);
                    let nul = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe = String::from_utf16_lossy(&entry.szExeFile[..nul]);
                    if exe.eq_ignore_ascii_case("Mirage.exe")
                        || exe.eq_ignore_ascii_case("tg-ui.exe")
                    {
                        ui_pids.push(pid);
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    (ui_pids, children_by_parent)
}

#[cfg(windows)]
fn find_and_show_mirage_window() -> bool {
    use std::collections::HashSet;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BringWindowToTop, EnumWindows, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
        SW_SHOW,
    };

    let (ui_pids, _) = snapshot_mirage_ui_processes();
    if ui_pids.is_empty() {
        return false;
    }
    let pid_set: HashSet<u32> = ui_pids.into_iter().collect();

    struct SearchState<'a> {
        pids: &'a HashSet<u32>,
        best: Option<(HWND, u32, bool)>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        if lparam == 0 || IsWindow(hwnd) == 0 {
            return 1;
        }
        let state = &mut *(lparam as *mut SearchState<'_>);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || !state.pids.contains(&pid) {
            return 1;
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = if len > 0 {
            let safe_len = (len as usize).min(buf.len());
            String::from_utf16_lossy(&buf[..safe_len])
        } else {
            String::new()
        };
        if title == "Mirage Notification" {
            return 1;
        }
        let is_mirage_title = title.starts_with("Mirage");
        match state.best {
            None => state.best = Some((hwnd, pid, is_mirage_title)),
            Some((_, _, best_title)) if !best_title && is_mirage_title => {
                state.best = Some((hwnd, pid, true));
            }
            _ => {}
        }
        if is_mirage_title {
            return 0;
        }
        1
    }

    let mut search = SearchState {
        pids: &pid_set,
        best: None,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), (&mut search as *mut SearchState<'_>) as isize);
    }

    if let Some((hwnd, owner_pid, _)) = search.best {
        unsafe {
            let _ = AllowSetForegroundWindow(owner_pid);
            let show_cmd = if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(hwnd, show_cmd);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
        true
    } else {
        false
    }
}

#[cfg(windows)]
fn open_or_launch_mirage_ui(data_dir: Option<&std::path::Path>) {
    if find_and_show_mirage_window() {
        return;
    }
    if let Ok(current_exe) = std::env::current_exe() {
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut candidates = vec![
            current_exe.with_file_name("Mirage.exe"),
            current_exe.with_file_name("tg-ui.exe"),
        ];
        #[cfg(debug_assertions)]
        {
            candidates.push(std::path::PathBuf::from(
                "apps/tg-ui/src-tauri/target/release/Mirage.exe",
            ));
            candidates.push(std::path::PathBuf::from(
                "apps/tg-ui/src-tauri/target/release/tg-ui.exe",
            ));
            candidates.push(std::path::PathBuf::from("target/release/Mirage.exe"));
            candidates.push(std::path::PathBuf::from("target/release/tg-ui.exe"));
            candidates.push(std::path::PathBuf::from("dist_release/Mirage/Mirage.exe"));
        }
        if let Some(target) = candidates.into_iter().find(|p| p.is_file()) {
            tracing::info!("Launching Mirage UI: {}", target.display());
            let mut cmd = std::process::Command::new(&target);
            if let Some(parent) = target.parent() {
                cmd.current_dir(parent);
            }
            if std::env::var_os("MIRAGE_DATA_DIR").is_none() {
                if let Some(dir) = data_dir {
                    cmd.env("MIRAGE_DATA_DIR", dir);
                }
            }
            let _ = cmd.spawn();
        } else {
            tracing::warn!("Neither Mirage.exe nor tg-ui.exe found to launch");
        }
    }
}

#[cfg(windows)]
fn terminate_all_mirage_ui_processes() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    let (ui_pids, children_by_parent) = snapshot_mirage_ui_processes();
    if ui_pids.is_empty() {
        return;
    }
    let all_targets = collect_descendant_pids(&ui_pids, &children_by_parent);
    let cur_pid = std::process::id();
    for pid in all_targets {
        if pid == 0 || pid == cur_pid {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                let _ = TerminateProcess(h, 0);
                let _ = WaitForSingleObject(h, 1500);
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(windows)]
pub fn run_tray_loop(
    state: Arc<SharedDaemonState>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
) -> anyhow::Result<()> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, PeekMessageW, PostQuitMessage, TranslateMessage, MSG,
        PM_NOREMOVE, WM_APP, WM_QUIT, WM_USER,
    };

    const WM_TRAY_WAKE: u32 = WM_APP + 1;

    let (initial_show_tray, initial_ghost_on) = {
        let guard = state.lock_processor();
        let initial_show = guard.settings().advanced.show_tray_icon;
        (initial_show, guard.settings().ghost.is_ghost_active())
    };

    let icon_rgba = get_tray_icon_rgba();
    let icon = Icon::from_rgba(icon_rgba, 32, 32)?;

    let menu = Menu::new();
    let item_open = MenuItem::with_id("open_ui", "Open Mirage UI", true, None);
    let item_trim = MenuItem::with_id("trim_ram", "Trim RAM now", true, None);
    let item_ghost = MenuItem::with_id(
        "toggle_ghost",
        if initial_ghost_on {
            "Ghost Mode: ON"
        } else {
            "Ghost Mode: OFF"
        },
        true,
        None,
    );
    let item_quit = MenuItem::with_id("quit", "Quit Mirage", true, None);

    menu.append(&item_open)?;
    menu.append(&item_trim)?;
    menu.append(&item_ghost)?;
    menu.append(&item_quit)?;

    let tray_icon_res = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Mirage — Telegram Daemon")
        .with_icon(icon)
        .build();

    let _tray_icon = match tray_icon_res {
        Ok(t) => {
            let _ = t.set_visible(initial_show_tray);
            Some(t)
        }
        Err(e) => {
            tracing::warn!("Failed to create system tray icon: {e}. Running in headless background loop.");
            None
        }
    };

    // Initial RAM trim
    let initial_trim = crate::memory::trim_working_set();
    tracing::info!(
        "Initial RAM trim on tray startup: {} -> {} (trimmed: {})",
        crate::memory::format_mb(initial_trim.before_bytes),
        crate::memory::format_mb(initial_trim.after_bytes),
        initial_trim.trimmed
    );

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // Ensure Win32 message queue exists before publishing thread ID for PostThreadMessageW wakeups
    unsafe {
        PeekMessageW(&mut msg, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        state
            .tray_thread_id
            .store(GetCurrentThreadId(), std::sync::atomic::Ordering::SeqCst);
    }
    struct ClearTrayTid(Arc<SharedDaemonState>);
    impl Drop for ClearTrayTid {
        fn drop(&mut self) {
            self.0
                .tray_thread_id
                .store(0, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _tid_guard = ClearTrayTid(state.clone());

    let shutdown_rx = shutdown_tx.subscribe();
    let mut tray_watch_rx = state.tray_watch_tx.subscribe();

    let handle_menu_events = |item_ghost: &MenuItem| {
        while let Ok(tray_ev) = TrayIconEvent::receiver().try_recv() {
            match tray_ev {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    let data_dir = state.lock_accounts().data_dir.clone();
                    open_or_launch_mirage_ui(Some(&data_dir));
                }
                _ => {}
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            match event.id().0.as_str() {
                "open_ui" => {
                    let data_dir = state.lock_accounts().data_dir.clone();
                    open_or_launch_mirage_ui(Some(&data_dir));
                }
                "trim_ram" => {
                    if !state.has_active_calls.load(std::sync::atomic::Ordering::Acquire) {
                        {
                            let guard = state.lock_processor();
                            guard.vault().shrink_idle_memory();
                        }
                        let resp = crate::memory::trim_working_set();
                        tracing::info!(
                            "Manual RAM trim: {} -> {} (trimmed: {})",
                            crate::memory::format_mb(resp.before_bytes),
                            crate::memory::format_mb(resp.after_bytes),
                            resp.trimmed
                        );
                    } else {
                        tracing::info!("Manual RAM trim skipped: active call in progress");
                    }
                }
                "toggle_ghost" => {
                    let updated_settings = {
                        let mut guard = state.lock_processor();
                        let mut s = guard.settings().clone();
                        let target = !s.ghost.is_ghost_active();
                        s.ghost.ghost_mode_enabled = target;
                        s.ghost.hide_read_receipts = target;
                        s.ghost.hide_online_status = target;
                        s.ghost.hide_typing = target;
                        s.ghost.hide_story_views = target;
                        s.ghost.dont_listen_voice = target;
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs() as i64;
                        let _ = guard.vault_mut().save_settings(&s, now);
                        let _ = guard.reload_settings();
                        guard.settings().clone()
                    };
                    let new_ghost = updated_settings.ghost.is_ghost_active();
                    item_ghost.set_text(if new_ghost {
                        "Ghost Mode: ON"
                    } else {
                        "Ghost Mode: OFF"
                    });
                    let _ = state.tray_watch_tx.send((
                        updated_settings.advanced.show_tray_icon,
                        new_ghost,
                    ));
                    let mut safe_settings = updated_settings.clone();
                    safe_settings.privacy.passcode_hash = None;
                    safe_settings.privacy.passcode_salt = None;
                    let _ = state
                        .events_tx
                        .send(tg_core::ipc::DaemonPushEvent::SettingsUpdated(safe_settings));
                    if let Some(tx) = state.clone_outbound() {
                        let (reply_tx, _reply_rx) = tokio::sync::oneshot::channel();
                        let _ = tx.try_send(crate::outbound::OutboundCommand::UpdateOnlineStatus {
                            offline: updated_settings.ghost.hide_online_status,
                            reply: reply_tx,
                        });
                    }
                    tracing::info!("Ghost mode toggled: {}", new_ghost);
                }
                "quit" => {
                    tracing::info!("Quit requested via System Tray -> terminating Mirage UI and daemon");
                    terminate_all_mirage_ui_processes();
                    let _ = shutdown_tx.send(true);
                    unsafe {
                        PostQuitMessage(0);
                    }
                    return true;
                }
                _ => {}
            }
        }
        false
    };

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        if tray_watch_rx.has_changed().unwrap_or(false) {
            let (show_tray, ghost_on) = *tray_watch_rx.borrow_and_update();
            if let Some(ref t) = _tray_icon {
                let _ = t.set_visible(show_tray);
            }
            item_ghost.set_text(if ghost_on {
                "Ghost Mode: ON"
            } else {
                "Ghost Mode: OFF"
            });
        }

        // Blocking GetMessageW: 0 wakeups/sec and 0% CPU when idle in tray
        let gm_ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if gm_ret <= 0 {
            if gm_ret == 0 {
                let _ = shutdown_tx.send(true);
            }
            break;
        }
        if msg.message == WM_QUIT {
            let _ = shutdown_tx.send(true);
            break;
        }
        if msg.message != WM_TRAY_WAKE {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if handle_menu_events(&item_ghost) {
            return Ok(());
        }
    }

    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn run_tray_loop(
    _state: Arc<SharedDaemonState>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
) -> anyhow::Result<()> {
    tracing::info!("System tray not supported on this platform, waiting for shutdown");
    let mut rx = shutdown_tx.subscribe();
    while !*rx.borrow_and_update() {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Ok(())
}

/// Чистый обход дерева PID: собирает все корневые PID и всех их потомков.
pub fn collect_descendant_pids(
    root_pids: &[u32],
    children_by_parent: &std::collections::HashMap<u32, Vec<u32>>,
) -> std::collections::HashSet<u32> {
    let mut all_targets = std::collections::HashSet::new();
    let mut stack: Vec<u32> = Vec::new();
    for &pid in root_pids {
        if pid != 0 && all_targets.insert(pid) {
            stack.push(pid);
        }
    }
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children_by_parent.get(&pid) {
            for &kid in kids {
                if kid != 0 && all_targets.insert(kid) {
                    stack.push(kid);
                }
            }
        }
    }
    all_targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_step36_process_tree_collector_includes_children() {
        let mut tree: HashMap<u32, Vec<u32>> = HashMap::new();
        tree.insert(100, vec![201, 202]);
        tree.insert(201, vec![301, 302]);
        tree.insert(202, vec![303]);
        tree.insert(999, vec![1000]);

        let targets = collect_descendant_pids(&[100], &tree);
        assert!(targets.contains(&100));
        assert!(targets.contains(&201));
        assert!(targets.contains(&202));
        assert!(targets.contains(&301));
        assert!(targets.contains(&302));
        assert!(targets.contains(&303));
        assert!(!targets.contains(&999));
        assert!(!targets.contains(&1000));
    }
}
