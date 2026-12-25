use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use tg_core::ipc::DaemonPushEvent;
use tg_core::models::{ChatRecord, ChatType, MediaKind, MessageRecord};

static LAST_BG_SOUND_MS: AtomicI64 = AtomicI64::new(0);
static BG_RINGTONE_ACTIVE: AtomicBool = AtomicBool::new(false);
static BG_RINGTONE_GEN: AtomicU64 = AtomicU64::new(0);

pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\0' => {}
            c if c.is_control() && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn format_notification_preview(
    msg: &MessageRecord,
    chat: Option<&ChatRecord>,
) -> (String, String) {
    let chat_title = chat
        .map(|c| c.title.as_str())
        .filter(|s| !s.trim().is_empty())
        .or(msg.sender_name.as_deref())
        .unwrap_or("Mirage");

    let is_private = chat.is_none_or(|c| c.chat_type == ChatType::Private);
    let title = if is_private {
        chat_title.to_string()
    } else if let Some(sender) = msg.sender_name.as_deref().filter(|s| !s.trim().is_empty()) {
        if sender != chat_title {
            format!("{sender} -> {chat_title}")
        } else {
            chat_title.to_string()
        }
    } else {
        chat_title.to_string()
    };

    let raw_text = msg.text.trim();
    let body = if msg.has_media {
        match msg.media_kind {
            Some(MediaKind::Sticker) => {
                if raw_text.is_empty() {
                    "Стикер".to_string()
                } else {
                    format!("Стикер {raw_text}")
                }
            }
            Some(MediaKind::Photo) => {
                if raw_text.is_empty() {
                    "Фотография".to_string()
                } else {
                    format!("🖼 {raw_text}")
                }
            }
            Some(MediaKind::Video) => {
                if raw_text.is_empty() {
                    "Видео".to_string()
                } else {
                    format!("🎥 {raw_text}")
                }
            }
            Some(MediaKind::Gif) => {
                if raw_text.is_empty() {
                    "GIF".to_string()
                } else {
                    format!("GIF · {raw_text}")
                }
            }
            Some(MediaKind::Voice) => "Голосовое сообщение".to_string(),
            Some(MediaKind::RoundVideo) => "Видеосообщение".to_string(),
            Some(MediaKind::Audio) => {
                if raw_text.is_empty() {
                    "Аудиозапись".to_string()
                } else {
                    format!("🎵 {raw_text}")
                }
            }
            Some(MediaKind::Document | MediaKind::Other) | None => {
                if !raw_text.is_empty() {
                    format!("📎 {raw_text}")
                } else if let Some(name) = msg.media_file_name.as_deref().filter(|s| !s.is_empty())
                {
                    name.to_string()
                } else {
                    "Файл".to_string()
                }
            }
        }
    } else if raw_text.is_empty() {
        "Новое сообщение".to_string()
    } else {
        raw_text.to_string()
    };

    (title, body)
}

#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn mciSendStringW(
        lpsz_command: *const u16,
        lpsz_return_string: *mut u16,
        cch_return: u32,
        hwnd_callback: *mut std::ffi::c_void,
    ) -> u32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBeep(u_type: u32) -> i32;
}

#[cfg(windows)]
fn mci_exec(cmd: &str) -> u32 {
    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
}

pub fn play_sound_file_or_default(sound_path: Option<&Path>, volume_pct: u8) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let prev = LAST_BG_SOUND_MS.load(Ordering::Acquire);
    if now_ms - prev < 600 {
        return;
    }
    if LAST_BG_SOUND_MS
        .compare_exchange(prev, now_ms, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    #[cfg(windows)]
    {
        static BG_SOUND_TX: std::sync::OnceLock<
            std::sync::mpsc::SyncSender<(Option<std::path::PathBuf>, u32)>,
        > = std::sync::OnceLock::new();
        let tx = BG_SOUND_TX.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel::<(Option<std::path::PathBuf>, u32)>(2);
            let _ = std::thread::Builder::new()
                .name("mirage-bg-sound".to_string())
                .spawn(move || {
                    const ALIAS: &str = "mirage_bg_notif";
                    while let Ok((path_opt, vol)) = rx.recv() {
                        let _ = mci_exec(&format!("stop {ALIAS}"));
                        let _ = mci_exec(&format!("close {ALIAS}"));
                        let mut played = false;
                        if let Some(ref p) = path_opt {
                            if p.is_file() {
                                let ext = p
                                    .extension()
                                    .and_then(|s| s.to_str())
                                    .map(|s| s.to_ascii_lowercase())
                                    .unwrap_or_default();
                                if matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "wma" | "aac") {
                                    let raw_str = p.to_string_lossy();
                                    let stripped =
                                        raw_str.strip_prefix(r"\\?\").unwrap_or(&raw_str);
                                    let clean = stripped.replace('"', "");
                                    let open_cmd = format!("open \"{clean}\" alias {ALIAS}");
                                    if mci_exec(&open_cmd) == 0 {
                                        let _ = mci_exec(&format!(
                                            "setaudio {ALIAS} volume to {vol}"
                                        ));
                                        if mci_exec(&format!("play {ALIAS}")) == 0 {
                                            played = true;
                                            let started = std::time::Instant::now();
                                            while started.elapsed()
                                                < std::time::Duration::from_secs(8)
                                                && mci_is_playing(ALIAS)
                                            {
                                                std::thread::sleep(
                                                    std::time::Duration::from_millis(80),
                                                );
                                            }
                                        }
                                        let _ = mci_exec(&format!("stop {ALIAS}"));
                                        let _ = mci_exec(&format!("close {ALIAS}"));
                                    }
                                }
                            }
                        }
                        if !played {
                            unsafe {
                                let _ = MessageBeep(0x0000_0040);
                            }
                        }
                    }
                });
            tx
        });
        let vol = (volume_pct.min(100) as u32) * 10;
        let _ = tx.try_send((sound_path.map(|p| p.to_path_buf()), vol));
    }

    #[cfg(not(windows))]
    {
        let _ = (sound_path, volume_pct);
    }
}

const BG_TOAST_PS_SCRIPT: &str = "\
$ErrorActionPreference='SilentlyContinue';\
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null;\
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null;\
$t = [System.Security.SecurityElement]::Escape($env:MIRAGE_TOAST_TITLE);\
$b = [System.Security.SecurityElement]::Escape($env:MIRAGE_TOAST_BODY);\
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument;\
$xml.LoadXml(\"<toast><visual><binding template='ToastText02'><text id='1'>$t</text><text id='2'>$b</text></binding></visual><audio silent='true'/></toast>\");\
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml);\
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Mirage').Show($toast)";

pub fn is_safe_sound_filename(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 128
        && !trimmed.contains("..")
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn sanitize_toast_text(input: &str, max_chars: usize) -> String {
    input
        .chars()
        .filter(|&c| c != '\0' && (!c.is_control() || c == ' '))
        .take(max_chars)
        .collect()
}

fn resolve_safe_sound_path(data_dir: &Path, filename: &str) -> Option<PathBuf> {
    if !is_safe_sound_filename(filename) {
        return None;
    }
    let sounds_dir = data_dir.join("sounds");
    let canon_dir = std::fs::canonicalize(&sounds_dir).ok()?;
    let candidate = canon_dir.join(filename.trim());
    let canon_file = std::fs::canonicalize(&candidate).ok()?;
    if canon_file.starts_with(&canon_dir) && canon_file.is_file() {
        Some(canon_file)
    } else {
        None
    }
}

pub fn show_background_toast(title: &str, body: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        static LAST_TOAST_MS: AtomicU64 = AtomicU64::new(0);
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let prev = LAST_TOAST_MS.load(Ordering::Relaxed);
        if now_ms.saturating_sub(prev) < 2500
            || LAST_TOAST_MS
                .compare_exchange(prev, now_ms, Ordering::SeqCst, Ordering::Relaxed)
                .is_err()
        {
            return;
        }

        let safe_title = sanitize_toast_text(title, 120);
        let safe_body = sanitize_toast_text(body, 240);
        let ps_exe = std::env::var("SystemRoot")
            .map(|r| {
                std::path::PathBuf::from(r)
                    .join("System32")
                    .join("WindowsPowerShell")
                    .join("v1.0")
                    .join("powershell.exe")
            })
            .unwrap_or_else(|_| std::path::PathBuf::from("powershell.exe"));

        let _ = std::process::Command::new(ps_exe)
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", BG_TOAST_PS_SCRIPT])
            .env("MIRAGE_TOAST_TITLE", safe_title)
            .env("MIRAGE_TOAST_BODY", safe_body)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    #[cfg(not(windows))]
    {
        let _ = (title, body);
    }
}

pub fn stop_background_ringtone() {
    BG_RINGTONE_ACTIVE.store(false, Ordering::SeqCst);
    BG_RINGTONE_GEN.fetch_add(1, Ordering::SeqCst);
}

#[cfg(windows)]
fn mci_is_playing(alias: &str) -> bool {
    let cmd = format!("status {alias} mode");
    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 64];
    let rc = unsafe {
        mciSendStringW(
            wide.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null_mut(),
        )
    };
    if rc != 0 {
        return false;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).eq_ignore_ascii_case("playing")
}

pub fn start_background_ringtone(sound_path: Option<PathBuf>, volume_pct: u8) {
    stop_background_ringtone();
    let gen = BG_RINGTONE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    BG_RINGTONE_ACTIVE.store(true, Ordering::SeqCst);

    #[cfg(windows)]
    {
        let vol = (volume_pct.min(100) as u32) * 10;
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let can_mci = sound_path.as_ref().is_some_and(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .is_some_and(|ext| {
                            matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "wma" | "aac")
                        })
            });

            if can_mci {
                if let Some(ref p) = sound_path {
                    let alias = format!("mirage_bg_ring_{}", gen & 0xFFFFF);
                    let raw_str = p.to_string_lossy();
                    let stripped = raw_str.strip_prefix(r"\\?\").unwrap_or(&raw_str);
                    let clean = stripped.replace('"', "");
                    let open_cmd = format!("open \"{clean}\" alias {alias}");
                    if mci_exec(&open_cmd) == 0 {
                        let _ = mci_exec(&format!("setaudio {alias} volume to {vol}"));
                        while BG_RINGTONE_ACTIVE.load(Ordering::Acquire)
                            && BG_RINGTONE_GEN.load(Ordering::Acquire) == gen
                            && started.elapsed() < std::time::Duration::from_secs(45)
                        {
                            let _ = mci_exec(&format!("seek {alias} to start"));
                            if mci_exec(&format!("play {alias}")) != 0 {
                                break;
                            }
                            while BG_RINGTONE_ACTIVE.load(Ordering::Acquire)
                                && BG_RINGTONE_GEN.load(Ordering::Acquire) == gen
                                && started.elapsed() < std::time::Duration::from_secs(45)
                                && mci_is_playing(&alias)
                            {
                                std::thread::sleep(std::time::Duration::from_millis(80));
                            }
                            if !BG_RINGTONE_ACTIVE.load(Ordering::Acquire)
                                || BG_RINGTONE_GEN.load(Ordering::Acquire) != gen
                            {
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(250));
                        }
                        let _ = mci_exec(&format!("stop {alias}"));
                        let _ = mci_exec(&format!("close {alias}"));
                        return;
                    }
                }
            }

            while BG_RINGTONE_ACTIVE.load(Ordering::Acquire)
                && BG_RINGTONE_GEN.load(Ordering::Acquire) == gen
                && started.elapsed() < std::time::Duration::from_secs(45)
            {
                unsafe {
                    let _ = MessageBeep(0x0000_0040);
                }
                for _ in 0..15 {
                    if !BG_RINGTONE_ACTIVE.load(Ordering::Acquire)
                        || BG_RINGTONE_GEN.load(Ordering::Acquire) != gen
                    {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = (sound_path, volume_pct, gen);
    }
}

pub fn spawn_background_notifier(
    state: Arc<crate::ipc::SharedDaemonState>,
    data_dir: PathBuf,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    let mut rx = state.events_tx.subscribe();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                ev = rx.recv() => {
                    match ev {
                        Ok(DaemonPushEvent::NewMessage(msg)) => {
                            if state.active_sse_clients.load(Ordering::Relaxed) > 0 {
                                continue;
                            }
                            if state.is_locked.load(Ordering::Relaxed) || msg.is_outgoing {
                                continue;
                            }
                            let now_unix = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs() as i64;
                            if now_unix.abs_diff(msg.sent_at) > 600 {
                                continue;
                            }
                            let self_user_id = {
                                let acc = state.lock_accounts();
                                acc.active_account().user_id
                            };
                            let (should_notify, sound_enabled, sound_volume, custom_sound, chat_opt) = {
                                let guard = state.lock_processor();
                                let adv = &guard.settings().advanced;
                                let ch = guard.vault().get_chat(msg.chat_id).ok().flatten();
                                let notify = adv.should_notify_message(
                                    msg.chat_id,
                                    ch.as_ref(),
                                    self_user_id,
                                    msg.is_outgoing,
                                    msg.sender_id,
                                );
                                (
                                    notify,
                                    adv.notification_sound_enabled,
                                    adv.notification_sound_volume,
                                    adv.custom_notification_sound.clone(),
                                    ch,
                                )
                            };
                            if !should_notify {
                                continue;
                            }
                            let (title, body) = format_notification_preview(&msg, chat_opt.as_ref());
                            let sound_path = custom_sound
                                .as_deref()
                                .and_then(|fname| resolve_safe_sound_path(&data_dir, fname));
                            let _ = tokio::task::spawn_blocking(move || {
                                show_background_toast(&title, &body);
                                if sound_enabled {
                                    play_sound_file_or_default(sound_path.as_deref(), sound_volume);
                                }
                            }).await;
                        }
                        Ok(DaemonPushEvent::PhoneCallUpdated(info)) => {
                            if !info.is_outgoing && info.state == "ringing" {
                                if state.active_sse_clients.load(Ordering::Relaxed) > 0
                                    || state.is_locked.load(Ordering::Relaxed)
                                {
                                    continue;
                                }
                                let (ringtone_enabled, ringtone_volume, custom_ringtone) = {
                                    let guard = state.lock_processor();
                                    let adv = &guard.settings().advanced;
                                    (
                                        adv.call_ringtone_enabled,
                                        adv.call_ringtone_volume,
                                        adv.custom_call_ringtone.clone(),
                                    )
                                };
                                let peer_title = if info.peer_title.trim().is_empty() {
                                    format!("ID {}", info.peer_id)
                                } else {
                                    info.peer_title.clone()
                                };
                                let title = format!("Входящий звонок — {peer_title}");
                                let body = if info.is_video {
                                    "Видеозвонок в Mirage".to_string()
                                } else {
                                    "Голосовой звонок в Mirage".to_string()
                                };
                                let sound_path = custom_ringtone
                                    .as_deref()
                                    .and_then(|fname| resolve_safe_sound_path(&data_dir, fname));
                                let _ = tokio::task::spawn_blocking(move || {
                                    show_background_toast(&title, &body);
                                    if ringtone_enabled {
                                        start_background_ringtone(sound_path, ringtone_volume);
                                    }
                                })
                                .await;
                            } else if matches!(
                                info.state.as_str(),
                                "discarded" | "active" | "accepted"
                            ) {
                                stop_background_ringtone();
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        _ => {}
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step31_xml_escape_and_preview() {
        assert_eq!(escape_xml("A & <B> \"C\" 'D'"), "A &amp; &lt;B&gt; &quot;C&quot; &apos;D&apos;");

        let chat = ChatRecord {
            chat_id: -1001,
            chat_type: ChatType::Group,
            title: "Dev Chat".to_string(),
            ..Default::default()
        };
        let msg = MessageRecord {
            chat_id: -1001,
            message_id: 10,
            sender_name: Some("Alice".to_string()),
            has_media: true,
            media_kind: Some(MediaKind::Voice),
            ..Default::default()
        };
        let (title, body) = format_notification_preview(&msg, Some(&chat));
        assert_eq!(title, "Alice -> Dev Chat");
        assert_eq!(body, "Голосовое сообщение");
    }

    #[test]
    fn test_step33_background_notification_filtering() {
        let mut adv = tg_core::settings::AdvancedConfig::default();
        let me = 900_001_i64;
        let friend = ChatRecord {
            chat_id: 202,
            chat_type: ChatType::Private,
            title: "Friend".to_string(),
            is_muted: false,
            ..Default::default()
        };
        let saved = ChatRecord {
            chat_id: me,
            chat_type: ChatType::Private,
            title: "Избранное".to_string(),
            is_muted: false,
            ..Default::default()
        };

        assert!(!adv.should_notify_message(me, Some(&saved), Some(me), false, Some(me)));
        assert!(adv.should_notify_message(202, Some(&friend), Some(me), false, Some(202)));

        adv.notification_mode = "whitelist".to_string();
        assert!(!adv.should_notify_message(202, Some(&friend), Some(me), false, Some(202)));
        adv.notification_whitelist_ids = vec![202];
        assert!(adv.should_notify_message(202, Some(&friend), Some(me), false, Some(202)));

        adv.notification_mode = "mute_all".to_string();
        assert!(!adv.should_notify_message(202, Some(&friend), Some(me), false, Some(202)));
    }

    #[test]
    fn test_step38_toast_script_has_no_user_interpolation_and_safe_sound_names() {
        assert!(!BG_TOAST_PS_SCRIPT.contains("{safe_title}"));
        assert!(!BG_TOAST_PS_SCRIPT.contains("{safe_body}"));
        assert!(BG_TOAST_PS_SCRIPT.contains("$env:MIRAGE_TOAST_TITLE"));
        assert!(BG_TOAST_PS_SCRIPT.contains("$env:MIRAGE_TOAST_BODY"));

        let nasty = "‘’‚‛'\"`$(calc.exe)";
        let sanitized = sanitize_toast_text(nasty, 120);
        assert_eq!(sanitized, nasty);
        assert!(!BG_TOAST_PS_SCRIPT.contains("calc.exe"));

        assert!(is_safe_sound_filename("ringtone_1.mp3"));
        assert!(!is_safe_sound_filename("C:evil.wav"));
        assert!(!is_safe_sound_filename("../evil.wav"));
        assert!(!is_safe_sound_filename("a\\b.wav"));
        assert!(!is_safe_sound_filename("a/b.wav"));
    }
}
