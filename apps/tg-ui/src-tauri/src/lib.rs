use tauri::Manager;

pub mod commands {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use tauri::{Emitter, Manager};

    static CACHED_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

    fn resolve_data_dir_uncached() -> Option<PathBuf> {
        let mut candidates = Vec::new();
        if let Ok(data_dir) = std::env::var("MIRAGE_DATA_DIR") {
            let trimmed = data_dir.trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                candidates.push(parent.join("data"));
            }
        }
        #[cfg(debug_assertions)]
        {
            candidates.push(PathBuf::from("data"));
            candidates.push(PathBuf::from("../data"));
            candidates.push(PathBuf::from("../../data"));
            candidates.push(PathBuf::from("../../../data"));
        }

        if let Some(found) = candidates.into_iter().find(|p| p.exists() && p.is_dir()) {
            return Some(std::fs::canonicalize(&found).unwrap_or(found));
        }

        let fallback = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.join("data")))
            .unwrap_or_else(|| PathBuf::from("data"));
        let _ = std::fs::create_dir_all(&fallback);
        Some(std::fs::canonicalize(&fallback).unwrap_or(fallback))
    }

    pub fn resolve_data_dir() -> Option<PathBuf> {
        if cfg!(test) {
            return resolve_data_dir_uncached();
        }
        if let Some(cached) = CACHED_DATA_DIR.get() {
            return Some(cached.clone());
        }
        let resolved = resolve_data_dir_uncached()?;
        let _ = CACHED_DATA_DIR.set(resolved.clone());
        Some(resolved)
    }

    pub fn is_safe_sound_filename(name: &str) -> bool {
        let trimmed = name.trim();
        !trimmed.is_empty()
            && trimmed.len() <= 128
            && !trimmed.contains("..")
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }

    pub enum ResolvedCacheTarget {
        DiskFile(PathBuf, &'static str, String),
        LottieTgs(PathBuf, PathBuf, String),
    }

    fn etag_from_meta(meta: &std::fs::Metadata) -> String {
        let len = meta.len();
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))
            .unwrap_or((0, 0));
        format!("\"{len}-{secs}-{nanos}\"")
    }

    pub fn resolve_cached_file_target_in(
        data_dir: &std::path::Path,
        rel_path: &str,
        query: Option<&str>,
    ) -> Option<ResolvedCacheTarget> {
        const MAX_STATIC_CACHE_BYTES: u64 = 8 * 1024 * 1024;

        let clean = rel_path.trim_start_matches('/');
        if clean.is_empty() || clean.contains("..") || clean.contains('\\') {
            return None;
        }
        let parts: Vec<&str> = clean.split('/').collect();

        let cache_dir = data_dir.join("cache");
        let cache_root = std::fs::canonicalize(&cache_dir).ok();

        // Immutable sharded avatar route: mirage-cache://localhost/avatar/{peer_id}/{photo_id}?size=small|big
        if parts.len() == 3 && parts[0] == "avatar" {
            let root = cache_root.as_ref()?;
            let peer_id = parts[1].parse::<i64>().ok()?;
            let photo_id = parts[2].parse::<i64>().ok()?;
            if photo_id == 0 {
                return None;
            }
            let size = if query
                .unwrap_or("")
                .split('&')
                .any(|kv| kv.eq_ignore_ascii_case("size=big"))
            {
                "big"
            } else {
                "small"
            };
            let rel = tg_core::cache_avatar_rel_path(peer_id, photo_id, size);
            let candidate = cache_dir.join(rel);
            if let Ok(canon) = std::fs::canonicalize(&candidate) {
                if canon.starts_with(root) {
                    if let Ok(meta) = std::fs::metadata(&canon) {
                        if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                            return Some(ResolvedCacheTarget::DiskFile(
                                canon,
                                "image/jpeg",
                                etag_from_meta(&meta),
                            ));
                        }
                    }
                }
            }
            return None;
        }

        // Unpacked Lottie JSON route: mirage-cache://localhost/lottie/{document_id}.json
        if parts.len() == 2 && parts[0] == "lottie" {
            let root = cache_root.as_ref()?;
            let fname = parts[1];
            let stem = fname.strip_suffix(".json")?;
            let doc_id = stem.parse::<i64>().ok()?;
            let lottie_dir = cache_dir.join("lottie");
            let json_path = lottie_dir.join(format!("{doc_id}.json"));
            if let Ok(canon) = std::fs::canonicalize(&json_path) {
                if canon.starts_with(root) {
                    if let Ok(meta) = std::fs::metadata(&canon) {
                        if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                            return Some(ResolvedCacheTarget::DiskFile(
                                canon,
                                "application/json",
                                etag_from_meta(&meta),
                            ));
                        }
                    }
                }
            }
            // Gunzip .tgs -> JSON transparently on first disk read and persist under cache/lottie/
            let vault_dir = data_dir.join("media_vault");
            let vault_root = std::fs::canonicalize(&vault_dir).ok();
            let tgs_candidates: [(PathBuf, Option<&PathBuf>); 2] = [
                (cache_dir.join("docs").join(format!("{doc_id}.tgs")), cache_root.as_ref()),
                (vault_dir.join("docs").join(format!("{doc_id}.tgs")), vault_root.as_ref()),
            ];
            for (tgs_path, allowed_root) in tgs_candidates {
                let Some(allowed_root) = allowed_root else {
                    continue;
                };
                if let Ok(canon) = std::fs::canonicalize(&tgs_path) {
                    if canon.starts_with(allowed_root) {
                        if let Ok(meta) = std::fs::metadata(&canon) {
                            if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                                return Some(ResolvedCacheTarget::LottieTgs(
                                    canon,
                                    json_path,
                                    etag_from_meta(&meta),
                                ));
                            }
                        }
                    }
                }
            }
            return None;
        }

        if parts.len() == 2 && (parts[0] == "doc_thumb" || parts[0] == "doc") {
            let doc_id = parts[1];
            if doc_id.is_empty() || !doc_id.chars().all(|c| c.is_ascii_digit() || c == '-') {
                return None;
            }
            if parts[0] == "doc_thumb" {
                let thumbs_dir = cache_dir.join("doc_thumbs");
                for (ext, mime) in [("webp", "image/webp"), ("jpg", "image/jpeg"), ("png", "image/png")] {
                    let cand = thumbs_dir.join(format!("{doc_id}.{ext}"));
                    if let Ok(meta) = std::fs::metadata(&cand) {
                        if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                            return Some(ResolvedCacheTarget::DiskFile(cand, mime, etag_from_meta(&meta)));
                        }
                    }
                }
                return None;
            }
            let json_path = cache_dir.join("lottie").join(format!("{doc_id}.json"));
            if let Ok(meta) = std::fs::metadata(&json_path) {
                if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                    return Some(ResolvedCacheTarget::DiskFile(
                        json_path,
                        "application/json",
                        etag_from_meta(&meta),
                    ));
                }
            }
            let docs_dir = cache_dir.join("docs");
            let tgs_path = docs_dir.join(format!("{doc_id}.tgs"));
            if let Ok(meta) = std::fs::metadata(&tgs_path) {
                if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                    return Some(ResolvedCacheTarget::LottieTgs(
                        tgs_path,
                        json_path,
                        etag_from_meta(&meta),
                    ));
                }
            }
            for (ext, mime) in [
                ("webm", "video/webm"),
                ("webp", "image/webp"),
                ("gif", "image/gif"),
                ("mp4", "video/mp4"),
            ] {
                let cand = docs_dir.join(format!("{doc_id}.{ext}"));
                if let Ok(meta) = std::fs::metadata(&cand) {
                    if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_STATIC_CACHE_BYTES {
                        return Some(ResolvedCacheTarget::DiskFile(cand, mime, etag_from_meta(&meta)));
                    }
                }
            }
            return None;
        }

        if parts.len() != 2 {
            return None;
        }
        let bucket = parts[0];
        let rest = parts[1];
        if !matches!(
            bucket,
            "avatars"
                | "photos"
                | "thumbs"
                | "doc_thumbs"
                | "docs"
                | "voice"
                | "stories"
                | "album_art"
        ) || rest.is_empty()
            || !rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return None;
        }

        let vault_dir = data_dir.join("media_vault");
        let vault_root = std::fs::canonicalize(&vault_dir).ok();
        let candidates: [(PathBuf, Option<&PathBuf>); 2] = [
            (cache_dir.join(bucket).join(rest), cache_root.as_ref()),
            (vault_dir.join(bucket).join(rest), vault_root.as_ref()),
        ];
        for (candidate, maybe_root) in candidates {
            let Some(allowed_root) = maybe_root else {
                continue;
            };
            if let Ok(canon) = std::fs::canonicalize(&candidate) {
                if !canon.starts_with(allowed_root) {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(&canon) else {
                    continue;
                };
                if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_STATIC_CACHE_BYTES {
                    continue;
                }
                let mime = match canon
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("jpg" | "jpeg") => "image/jpeg",
                    Some("png") => "image/png",
                    Some("webp") => "image/webp",
                    Some("webm") => "video/webm",
                    Some("gif") => "image/gif",
                    Some("tgs") => "application/x-tgsticker",
                    Some("ogg" | "opus") => "audio/ogg",
                    Some("wav") => "audio/wav",
                    Some("mp3") => "audio/mpeg",
                    _ => continue,
                };
                return Some(ResolvedCacheTarget::DiskFile(canon, mime, etag_from_meta(&meta)));
            }
        }
        None
    }

    fn resolve_cached_file_target(
        rel_path: &str,
        query: Option<&str>,
    ) -> Option<ResolvedCacheTarget> {
        let data_dir = resolve_data_dir()?;
        resolve_cached_file_target_in(&data_dir, rel_path, query)
    }

    pub fn resolve_cached_file_head(
        rel_path: &str,
        query: Option<&str>,
    ) -> Option<(&'static str, String)> {
        match resolve_cached_file_target(rel_path, query)? {
            ResolvedCacheTarget::DiskFile(_, mime, etag) => Some((mime, etag)),
            ResolvedCacheTarget::LottieTgs(_, _, etag) => Some(("application/json", etag)),
        }
    }

    pub fn resolve_cached_file_bytes_with_etag(
        rel_path: &str,
        query: Option<&str>,
    ) -> Option<(Vec<u8>, &'static str, String)> {
        const MAX_STATIC_CACHE_BYTES: u64 = 8 * 1024 * 1024;
        match resolve_cached_file_target(rel_path, query)? {
            ResolvedCacheTarget::DiskFile(canon, mime, etag) => {
                let bytes = std::fs::read(&canon).ok()?;
                if bytes.is_empty() {
                    None
                } else {
                    Some((bytes, mime, etag))
                }
            }
            ResolvedCacheTarget::LottieTgs(tgs_path, json_path, etag) => {
                let raw = std::fs::read(&tgs_path).ok()?;
                let json_bytes = tg_core::gunzip_tgs_to_json(&raw).ok()?;
                if json_bytes.is_empty() || (json_bytes.len() as u64) > MAX_STATIC_CACHE_BYTES {
                    return None;
                }
                if let Some(lottie_dir) = json_path.parent() {
                    let _ = std::fs::create_dir_all(lottie_dir);
                }
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos();
                let tmp_json = json_path.with_extension(format!("json.{nanos}.tmp"));
                if std::fs::write(&tmp_json, &json_bytes).is_ok() {
                    #[cfg(windows)]
                    if json_path.exists() {
                        let _ = std::fs::remove_file(&json_path);
                    }
                    let _ = std::fs::rename(&tmp_json, &json_path);
                }
                Some((json_bytes, "application/json", etag))
            }
        }
    }

    fn allowed_reveal_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if let Some(data_dir) = resolve_data_dir() {
            for sub in ["exports", "media_vault", "cache"] {
                if let Ok(c) = std::fs::canonicalize(data_dir.join(sub)) {
                    roots.push(c);
                }
            }
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let dl = PathBuf::from(profile).join("Downloads");
            if let Ok(c) = std::fs::canonicalize(&dl) {
                roots.push(c);
            }
        }
        roots
    }

    #[tauri::command]
    pub fn set_ui_locked_state(window: tauri::WebviewWindow, locked: bool) -> Result<(), String> {
        if window.label() != "main" {
            return Err("Forbidden".to_string());
        }
        crate::UI_IS_LOCKED.store(locked, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    #[tauri::command]
    pub fn reveal_path_in_explorer(window: tauri::WebviewWindow, path: String) -> Result<(), String> {
        if window.label() != "main" {
            return Err("Forbidden".to_string());
        }
        reveal_path_in_explorer_inner(path)
    }

    pub(crate) fn reveal_path_in_explorer_inner(path: String) -> Result<(), String> {
        if crate::UI_IS_LOCKED.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("Application is locked".to_string());
        }
        let trimmed = path.trim();
        if trimmed.is_empty()
            || trimmed.contains(['\r', '\n', '\0', ','])
            || trimmed.starts_with(r"\\")
            || trimmed.starts_with("//")
        {
            return Err("Invalid path".to_string());
        }
        let target = std::path::PathBuf::from(trimmed);
        let canonical = std::fs::canonicalize(&target)
            .map_err(|_| "Target path does not exist".to_string())?;
        if !canonical.exists() {
            return Err("Target path does not exist".to_string());
        }
        let roots = allowed_reveal_roots();
        if !roots.iter().any(|root| canonical.starts_with(root)) {
            return Err("Path is outside allowed directories".to_string());
        }
        if let Some(fname) = canonical.file_name().and_then(|n| n.to_str()) {
            let lower = fname.to_ascii_lowercase();
            let is_secret = lower == "mirage_ipc.json"
                || lower == "credentials.dpapi"
                || lower == "accounts.json"
                || lower == ".env"
                || lower.starts_with(".env.")
                || lower.ends_with(".session")
                || lower.ends_with(".session-wal")
                || lower.ends_with(".session-shm")
                || lower.ends_with(".db")
                || lower.ends_with(".db-wal")
                || lower.ends_with(".db-shm");
            if is_secret {
                return Err("Revealing sensitive files is not allowed".to_string());
            }
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            // Strip \\?\ extended-length prefix so explorer.exe /select handles it cleanly
            let raw_str = canonical.to_string_lossy();
            let clean_str = raw_str.strip_prefix(r"\\?\").unwrap_or(&raw_str);
            if clean_str.contains(',') || clean_str.starts_with(r"\\") {
                return Err("Unsupported path character".to_string());
            }
            let explorer_bin = std::env::var_os("SystemRoot")
                .map(|sr| PathBuf::from(sr).join("explorer.exe"))
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows\explorer.exe"));
            let mut cmd = std::process::Command::new(explorer_bin);
            if canonical.is_file() {
                cmd.arg(format!("/select,{clean_str}"));
            } else {
                cmd.arg(clean_str);
            }
            cmd.creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Failed to open Explorer: {e}"))?;
            Ok(())
        }

        #[cfg(not(target_os = "windows"))]
        {
            let dir = if canonical.is_file() {
                canonical.parent().unwrap_or(&canonical)
            } else {
                &canonical
            };
            std::process::Command::new("xdg-open")
                .arg(dir)
                .spawn()
                .map_err(|e| format!("Failed to open file manager: {e}"))?;
            Ok(())
        }
    }

    pub fn validate_external_url(url: &str) -> Result<String, String> {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || trimmed.len() > 2048
            || trimmed.starts_with("//")
            || trimmed.starts_with("\\\\")
            || trimmed.chars().any(|c| {
                c.is_control()
                    || c.is_whitespace()
                    || matches!(c, '\\' | '"' | '\'' | '<' | '>' | '`')
            })
        {
            return Err("Unsupported or invalid URL".to_string());
        }
        let low = trimmed.to_ascii_lowercase();
        if let Some(rest) = low.strip_prefix("https://").or_else(|| low.strip_prefix("http://")) {
            let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
            let host = authority.rsplit('@').next().unwrap_or("");
            let host_only = host.split(':').next().unwrap_or("");
            if host_only.is_empty() || host_only.starts_with('.') {
                return Err("URL missing valid host".to_string());
            }
            return Ok(trimmed.to_string());
        }
        if let Some(rest) = low.strip_prefix("mailto:") {
            let addr = rest.split('?').next().unwrap_or("");
            if addr.is_empty() || !addr.contains('@') {
                return Err("Invalid mailto URL".to_string());
            }
            return Ok(trimmed.to_string());
        }
        if let Some(rest) = low.strip_prefix("tg://") {
            if rest.is_empty() {
                return Err("Invalid tg:// URL".to_string());
            }
            return Ok(trimmed.to_string());
        }
        Err("Unsupported or invalid URL scheme".to_string())
    }

    #[tauri::command]
    pub fn open_external_url(url: String) -> Result<(), String> {
        let safe = validate_external_url(&url)?;
        let trimmed = safe.as_str();

        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let op: Vec<u16> = "open\0".encode_utf16().collect();
            let file: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
            let res = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    op.as_ptr(),
                    file.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            } as isize;
            if res <= 32 {
                return Err(format!("Failed to open browser (ShellExecuteW code {res})"));
            }
            Ok(())
        }

        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(trimmed)
                .spawn()
                .map_err(|e| format!("Failed to open browser: {e}"))?;
            Ok(())
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(trimmed)
                .spawn()
                .map_err(|e| format!("Failed to open browser: {e}"))?;
            Ok(())
        }
    }

    #[tauri::command]
    pub async fn get_ipc_connection() -> Option<tg_core::ipc::IpcConnectionInfo> {
        crate::log_diag("get_ipc_connection invoked");
        tauri::async_runtime::spawn_blocking(get_ipc_connection_sync)
            .await
            .ok()
            .flatten()
    }

    fn get_ipc_connection_sync() -> Option<tg_core::ipc::IpcConnectionInfo> {
        let mut candidates = Vec::new();
        if let Some(d) = resolve_data_dir() {
            candidates.push(d.join("mirage_ipc.json"));
        }
        if let Ok(data_dir) = std::env::var("MIRAGE_DATA_DIR") {
            candidates.push(std::path::PathBuf::from(data_dir).join("mirage_ipc.json"));
        }
        #[cfg(debug_assertions)]
        {
            candidates.push(std::path::PathBuf::from("data/mirage_ipc.json"));
            candidates.push(std::path::PathBuf::from("../data/mirage_ipc.json"));
            candidates.push(std::path::PathBuf::from("../../data/mirage_ipc.json"));
            candidates.push(std::path::PathBuf::from("../../../data/mirage_ipc.json"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                candidates.push(parent.join("data/mirage_ipc.json"));
                candidates.push(parent.join("mirage_ipc.json"));
            }
        }

        for path in candidates {
            if path.exists() {
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(info) = serde_json::from_slice::<tg_core::ipc::IpcConnectionInfo>(&bytes) {
                        use std::net::{SocketAddr, TcpStream};
                        use std::time::Duration;
                        let addr_str = format!("{}:{}", info.host, info.port);
                        if let Ok(addr) = addr_str.parse::<SocketAddr>() {
                            if !addr.ip().is_loopback() || info.port == 0 {
                                continue;
                            }
                            if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
                                return Some(info);
                            } else {
                                let _ = std::fs::remove_file(&path);
                            }
                        }
                    } else if std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|e| e.as_secs() >= 2)
                    {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        None
    }

    #[tauri::command]
    pub async fn load_custom_icons(dir_path: String) -> Result<HashMap<String, String>, String> {
        tauri::async_runtime::spawn_blocking(move || load_custom_icons_sync(dir_path))
            .await
            .map_err(|e| format!("Icon task failed: {e}"))?
    }

    fn load_custom_icons_sync(dir_path: String) -> Result<HashMap<String, String>, String> {
        use base64::Engine;

        let trimmed = dir_path.trim();
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(p) = exe.parent() {
                candidates.push(p.join("my_icons"));
                #[cfg(debug_assertions)]
                candidates.push(p.join("../../my_icons"));
            }
        }
        #[cfg(debug_assertions)]
        {
            candidates.push(std::path::PathBuf::from("my_icons"));
            candidates.push(std::path::PathBuf::from("../my_icons"));
            candidates.push(std::path::PathBuf::from("../../my_icons"));
            candidates.push(std::path::PathBuf::from("../../../my_icons"));
        }

        let target_path = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
            candidates.into_iter().find(|p| p.exists() && p.is_dir())
        } else {
            let req_canon = std::fs::canonicalize(trimmed).ok();
            let allowed_canons: Vec<PathBuf> = candidates
                .into_iter()
                .filter_map(|p| std::fs::canonicalize(p).ok())
                .collect();
            req_canon.filter(|rc| allowed_canons.iter().any(|ac| rc == ac))
        };

        let path = match target_path {
            Some(p) => p,
            None => return Ok(HashMap::new()),
        };

        let canonical_dir = match path.canonicalize() {
            Ok(cd) => cd,
            Err(e) => return Err(format!("Cannot resolve icon directory: {e}")),
        };

        let allowed_names = [
            "send", "ghost", "trash", "search", "settings", "edit", "media", "ram", "shield", "close",
        ];

        let mut icons = HashMap::new();
        let entries = std::fs::read_dir(&canonical_dir).map_err(|e| format!("Failed to read directory: {e}"))?;

        for entry in entries.flatten() {
            let entry_path = entry.path();
            if !entry_path.is_file() {
                continue;
            }

            let canonical_entry = match entry_path.canonicalize() {
                Ok(p) => p,
                Err(_) => continue,
            };
            if !canonical_entry.starts_with(&canonical_dir) {
                continue;
            }

            let stem = match entry_path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s.to_lowercase(),
                None => continue,
            };

            if !allowed_names.contains(&stem.as_str()) {
                continue;
            }

            let ext = match entry_path.extension().and_then(|e| e.to_str()) {
                Some(e) => e.to_lowercase(),
                None => continue,
            };

            let mime = match ext.as_str() {
                "png" => "image/png",
                "webp" => "image/webp",
                "ico" => "image/x-icon",
                _ => continue,
            };

            let metadata = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };

            if metadata.len() > 2 * 1024 * 1024 {
                continue;
            }

            let bytes = match std::fs::read(&entry_path) {
                Ok(b) => b,
                Err(_) => continue,
            };

            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let data_uri = format!("data:{mime};base64,{b64}");
            icons.insert(stem, data_uri);
        }

        Ok(icons)
    }

    pub fn should_hide_to_tray_on_close(force_quit: bool) -> bool {
        !force_quit
    }

    pub fn should_exit_ui_process_on_tray_hide(call_active: bool) -> bool {
        !call_active
    }

    pub fn hide_main_window_to_tray(app: &tauri::AppHandle) {
        use std::sync::atomic::Ordering;
        stop_sound_preview_sync();
        if should_exit_ui_process_on_tray_hide(crate::UI_CALL_ACTIVE.load(Ordering::Acquire)) {
            stop_call_ringtone_sync();
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.hide();
            }
            crate::log_diag("hide_main_window_to_tray -> ensure daemon + exit_app_cleanly (0 MB WebView2 in tray)");
            let app_h = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = tauri::async_runtime::spawn_blocking(ensure_daemon_running_sync).await;
                exit_app_cleanly(&app_h);
            });
            return;
        }
        crate::HIDE_TO_TRAY_PENDING_EXIT.store(true, Ordering::SeqCst);
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
            crate::set_webview_memory_level(&win, true);
            tauri::async_runtime::spawn_blocking(|| {
                crate::apply_ui_tree_background_qos(true);
            });
        }
    }

    #[tauri::command]
    pub async fn window_hide_to_tray(app: tauri::AppHandle) {
        crate::log_diag("window_hide_to_tray invoked");
        hide_main_window_to_tray(&app);
    }

    pub(crate) fn exit_app_cleanly(app: &tauri::AppHandle) {
        if let Some(notif) = app.get_webview_window("mirage-notif") {
            let _ = notif.close();
        }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            std::process::exit(0);
        });
        app.exit(0);
    }

    #[tauri::command]
    pub async fn close_ui_and_release_ram(app: tauri::AppHandle) {
        crate::log_diag("close_ui_and_release_ram invoked!");
        exit_app_cleanly(&app);
    }

    #[tauri::command]
    pub async fn window_close_app(app: tauri::AppHandle) {
        crate::log_diag("window_close_app -> hide_main_window_to_tray");
        hide_main_window_to_tray(&app);
    }

    #[tauri::command]
    pub async fn start_window_drag(window: tauri::WebviewWindow) -> Result<(), String> {
        crate::mark_window_interaction();
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                IsWindow, PostMessageW, HTCAPTION, WM_NCLBUTTONDOWN,
            };
            let win_clone = window.clone();
            window
                .run_on_main_thread(move || unsafe {
                    if let Ok(hwnd) = win_clone.hwnd() {
                        if IsWindow(hwnd.0) != 0 {
                            let _ = ReleaseCapture();
                            let _ = PostMessageW(hwnd.0, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                        }
                    }
                })
                .map_err(|e| format!("Unable to schedule window drag: {e}"))?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            window
                .start_dragging()
                .map_err(|e| format!("Unable to initiate window drag: {e}"))
        }
    }

    #[tauri::command]
    pub async fn set_call_active(window: tauri::WebviewWindow, active: bool) {
        crate::set_ui_call_active_state(&window, active);
    }

    #[tauri::command]
    pub async fn set_audio_playing(window: tauri::WebviewWindow, active: bool) {
        crate::set_ui_audio_playing_state(&window, active);
    }

    #[tauri::command]
    pub async fn set_ui_zoom(window: tauri::WebviewWindow, scale_percent: f64) -> Result<(), String> {
        let factor = crate::normalize_ui_zoom_factor(scale_percent);
        window.set_zoom(factor).map_err(|e| format!("set_zoom failed: {e}"))
    }

    #[tauri::command]
    pub async fn window_minimize(window: tauri::WebviewWindow) -> Result<(), String> {
        if window.minimize().is_ok() {
            return Ok(());
        }
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MINIMIZE};
            if let Ok(hwnd) = window.hwnd() {
                unsafe {
                    let _ = ShowWindow(hwnd.0, SW_MINIMIZE);
                }
                return Ok(());
            }
        }
        Err("Unable to minimize window".to_string())
    }

    #[tauri::command]
    pub async fn window_toggle_maximize(window: tauri::WebviewWindow) -> Result<bool, String> {
        let is_max = window.is_maximized().unwrap_or(false);
        if is_max {
            window.unmaximize().map_err(|e| e.to_string())?;
            Ok(false)
        } else {
            window.maximize().map_err(|e| e.to_string())?;
            Ok(true)
        }
    }

    #[tauri::command]
    pub async fn trim_ui_working_set() {
        let _ = tauri::async_runtime::spawn_blocking(crate::trim_ui_working_set_impl).await;
    }

    #[tauri::command]
    pub async fn append_scroll_diag(lines: Vec<String>) {
        if lines.is_empty()
            || (!cfg!(debug_assertions) && std::env::var_os("MIRAGE_DIAG").is_none())
        {
            return;
        }
        let _ = tauri::async_runtime::spawn_blocking(move || {
            use std::io::Write;
            let target = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|p| p.join("scroll_diag.log")))
                .unwrap_or_else(|| std::path::PathBuf::from("scroll_diag.log"));
            if let Ok(meta) = std::fs::metadata(&target) {
                if meta.len() > 2 * 1024 * 1024 {
                    let _ = std::fs::write(&target, b"");
                }
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&target)
            {
                for line in lines {
                    let _ = writeln!(f, "{line}");
                }
            }
        })
        .await;
    }

    #[tauri::command]
    pub async fn ensure_daemon_running() -> Result<bool, String> {
        crate::log_diag("ensure_daemon_running invoked");
        tauri::async_runtime::spawn_blocking(ensure_daemon_running_sync)
            .await
            .map_err(|e| format!("Daemon spawn task failed: {e}"))?
    }

    pub fn ensure_daemon_running_sync() -> Result<bool, String> {
        use std::net::{SocketAddr, TcpStream};
        use std::sync::Mutex;
        use std::time::Duration;

        static DAEMON_SPAWN_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let _spawn_guard = DAEMON_SPAWN_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());

        let check_port = || -> bool {
            if let Some(info) = get_ipc_connection_sync() {
                let addr_str = format!("{}:{}", info.host, info.port);
                if let Ok(addr) = addr_str.parse::<SocketAddr>() {
                    if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
                        return true;
                    }
                }
            }
            false
        };

        if check_port() {
            return Ok(true);
        }

        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(p) = exe.parent() {
                candidates.push(p.join("tg-daemon.exe"));
                #[cfg(debug_assertions)]
                {
                    candidates.push(p.join("../tg-daemon.exe"));
                    candidates.push(p.join("../../tg-daemon.exe"));
                }
            }
        }
        #[cfg(debug_assertions)]
        {
            candidates.push(std::path::PathBuf::from("tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("target/release/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("target/debug/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("../target/release/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("../../target/release/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("../../../target/release/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("../target/debug/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("../../target/debug/tg-daemon.exe"));
            candidates.push(std::path::PathBuf::from("../../../target/debug/tg-daemon.exe"));
        }

        let daemon_path = candidates.into_iter().find(|p| p.exists());
        let path = match daemon_path {
            Some(p) => p,
            None => return Err("tg-daemon.exe not found".to_string()),
        };

        let canonical_path = path.canonicalize().unwrap_or_else(|_| path.clone());
        let mut clean_path_str = canonical_path.to_string_lossy().to_string();
        if clean_path_str.starts_with(r"\\?\") {
            clean_path_str = clean_path_str.trim_start_matches(r"\\?\").to_string();
        }
        let exec_path = std::path::PathBuf::from(clean_path_str);
        let daemon_dir = exec_path.parent().map(|p| p.to_path_buf());

        let mut cmd = std::process::Command::new(&exec_path);
        cmd.arg("tray");
        if let Some(data_dir) = resolve_data_dir() {
            cmd.env("MIRAGE_DATA_DIR", data_dir);
        }

        if let Some(dir) = daemon_dir {
            cmd.current_dir(dir);
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        if let Err(e) = cmd.spawn() {
            return Err(format!("Failed to spawn daemon: {e}"));
        }

        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(100));
            if check_port() {
                return Ok(true);
            }
        }

        Ok(false)
    }

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct DesktopNotificationItem {
        pub id: String,
        pub chat_id: i64,
        pub title: String,
        pub body: String,
        pub avatar_url: Option<String>,
        pub initials: Option<String>,
        pub avatar_seed: i64,
        pub corner: String,
        pub created_at_ms: i64,
        #[serde(default)]
        pub kind: Option<String>,
        #[serde(default)]
        pub call_id_str: Option<String>,
        #[serde(default)]
        pub is_video: Option<bool>,
    }

    const MAX_DESKTOP_NOTIFS: usize = 2;

    static NOTIF_QUEUE: std::sync::OnceLock<std::sync::Mutex<Vec<DesktopNotificationItem>>> =
        std::sync::OnceLock::new();
    static NOTIF_WINDOW_CREATING: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    static NOTIF_WINDOW_READY: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    static NOTIF_WATCHER_GEN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static NOTIF_CLOSE_GEN: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static MCI_WORKER_TX: std::sync::OnceLock<std::sync::mpsc::Sender<MciCommand>> =
        std::sync::OnceLock::new();

    fn notif_queue() -> &'static std::sync::Mutex<Vec<DesktopNotificationItem>> {
        NOTIF_QUEUE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
    }

    #[cfg(target_os = "windows")]
    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(pquns: *mut u32) -> i32;
    }

    /// Returns true if a fullscreen Direct3D game (e.g. CS2) or presentation mode is active.
    pub fn is_fullscreen_game_active() -> bool {
        #[cfg(target_os = "windows")]
        {
            const QUNS_BUSY: u32 = 2;
            const QUNS_RUNNING_D3D_FULL_SCREEN: u32 = 3;
            const QUNS_PRESENTATION_MODE: u32 = 4;
            let mut state: u32 = 0;
            let hr = unsafe { SHQueryUserNotificationState(&mut state) };
            if hr == 0 {
                return matches!(
                    state,
                    QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
                );
            }
            false
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    #[cfg(target_os = "windows")]
    fn configure_notif_window_styles(win: &tauri::WebviewWindow, topmost: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        };
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let ex = GetWindowLongPtrW(hwnd.0, GWL_EXSTYLE);
                let mut next = ex | ((WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize);
                if topmost {
                    next |= WS_EX_TOPMOST as isize;
                } else {
                    next &= !(WS_EX_TOPMOST as isize);
                }
                if next != ex {
                    let _ = SetWindowLongPtrW(hwnd.0, GWL_EXSTYLE, next);
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn configure_notif_window_styles(_win: &tauri::WebviewWindow, _topmost: bool) {}

    #[cfg(target_os = "windows")]
    fn position_and_show_notif_atomic(
        win: &tauri::WebviewWindow,
        phys_x: i32,
        phys_y: i32,
        phys_w: i32,
        phys_h: i32,
        topmost: bool,
        fullscreen_game: bool,
    ) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOOWNERZORDER, SWP_SHOWWINDOW,
        };
        configure_notif_window_styles(win, topmost);
        let w = phys_w.max(1);
        let h = phys_h.max(1);
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                if topmost {
                    let _ = SetWindowPos(
                        hwnd.0,
                        HWND_TOPMOST,
                        phys_x,
                        phys_y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    );
                } else if fullscreen_game {
                    let _ = SetWindowPos(
                        hwnd.0,
                        HWND_NOTOPMOST,
                        phys_x,
                        phys_y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    );
                } else {
                    let _ = SetWindowPos(
                        hwnd.0,
                        HWND_NOTOPMOST,
                        phys_x,
                        phys_y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                    let _ = SetWindowPos(
                        hwnd.0,
                        HWND_TOP,
                        phys_x,
                        phys_y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    );
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn position_and_show_notif_atomic(
        win: &tauri::WebviewWindow,
        phys_x: i32,
        phys_y: i32,
        phys_w: i32,
        phys_h: i32,
        topmost: bool,
        _fullscreen_game: bool,
    ) {
        let _ = win.set_always_on_top(topmost);
        let _ = win.set_size(tauri::PhysicalSize::new(phys_w.max(1) as u32, phys_h.max(1) as u32));
        let _ = win.set_position(tauri::PhysicalPosition::new(phys_x, phys_y));
        let _ = win.show();
    }

    #[cfg(target_os = "windows")]
    fn hide_notif_window(win: &tauri::WebviewWindow) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let _ = ShowWindow(hwnd.0, SW_HIDE);
            }
        } else {
            let _ = win.hide();
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn hide_notif_window(win: &tauri::WebviewWindow) {
        let _ = win.hide();
    }

    fn query_primary_work_area_phys(app: &tauri::AppHandle) -> (i32, i32, i32, i32, f64) {
        let scale = app
            .primary_monitor()
            .ok()
            .flatten()
            .or_else(|| {
                app.get_webview_window("main")
                    .and_then(|w| w.current_monitor().ok().flatten())
            })
            .map(|m| m.scale_factor().max(0.5))
            .unwrap_or(1.0);

        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Foundation::RECT;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SystemParametersInfoW, SPI_GETWORKAREA,
            };
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let ok = unsafe {
                SystemParametersInfoW(
                    SPI_GETWORKAREA,
                    0,
                    &mut rect as *mut RECT as *mut core::ffi::c_void,
                    0,
                )
            };
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if ok != 0 && w >= 320 && h >= 240 {
                return (rect.left, rect.top, w, h, scale);
            }
        }

        if let Some(monitor) = app
            .primary_monitor()
            .ok()
            .flatten()
            .or_else(|| {
                app.get_webview_window("main")
                    .and_then(|w| w.current_monitor().ok().flatten())
            })
        {
            let wa = monitor.work_area();
            return (
                wa.position.x,
                wa.position.y,
                wa.size.width as i32,
                wa.size.height as i32,
                monitor.scale_factor().max(0.5),
            );
        }

        (0, 0, 1920, 1040, scale)
    }

    fn compute_notif_window_geometry(
        app: &tauri::AppHandle,
        items: &[DesktopNotificationItem],
        corner: &str,
    ) -> (i32, i32, i32, i32, f64) {
        let call_count = items
            .iter()
            .filter(|i| i.kind.as_deref() == Some("call"))
            .count();
        let msg_count = items.len().saturating_sub(call_count);
        let width_logical = 360.0;
        let hide_all_h = if items.len() >= 2 { 32.0 } else { 0.0 };
        let gaps = items.len().saturating_sub(1) + usize::from(items.len() >= 2);
        let height_logical = (24.0
            + (call_count as f64) * 118.0
            + (msg_count as f64) * 76.0
            + hide_all_h
            + (gaps as f64) * 8.0
            + 6.0)
            .max(100.0);

        let (wa_x, wa_y, wa_w, wa_h, scale) = query_primary_work_area_phys(app);
        let (phys_x, phys_y, phys_w, phys_h) = crate::compute_notif_rect_for_work_area(
            wa_x,
            wa_y,
            wa_w,
            wa_h,
            width_logical,
            height_logical,
            scale,
            corner,
        );
        (phys_x, phys_y, phys_w, phys_h, scale)
    }

    pub fn reposition_notif_window_if_visible(app: &tauri::AppHandle) {
        use std::sync::atomic::Ordering;
        if !NOTIF_WINDOW_READY.load(Ordering::Acquire) {
            return;
        }
        let items = notif_queue()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if items.is_empty() {
            return;
        }
        if let Some(win) = app.get_webview_window("mirage-notif") {
            let corner = items
                .last()
                .map(|x| x.corner.as_str())
                .unwrap_or("bottom-right");
            let has_call = items.iter().any(|x| x.kind.as_deref() == Some("call"));
            let fullscreen_game = is_fullscreen_game_active();
            let topmost = crate::should_notif_use_topmost(has_call, fullscreen_game);
            let (phys_x, phys_y, phys_w, phys_h, _scale) =
                compute_notif_window_geometry(app, &items, corner);
            position_and_show_notif_atomic(
                &win,
                phys_x,
                phys_y,
                phys_w,
                phys_h,
                topmost,
                fullscreen_game,
            );
        }
    }

    fn start_notif_display_watcher(app: tauri::AppHandle) {
        use std::sync::atomic::Ordering;
        let gen = NOTIF_WATCHER_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        tauri::async_runtime::spawn(async move {
            let (x0, y0, w0, h0, _) = query_primary_work_area_phys(&app);
            let mut last_state = (x0, y0, w0, h0, is_fullscreen_game_active());
            // Watch display resolution / fullscreen changes (e.g. CS2 1280x768 <-> Desktop 1920x1080)
            for _ in 0..1500 {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                if NOTIF_WATCHER_GEN.load(Ordering::SeqCst) != gen {
                    break;
                }
                let empty_now = notif_queue()
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .is_empty();
                if empty_now {
                    break;
                }
                let (cx, cy, cw, ch, _) = query_primary_work_area_phys(&app);
                let cfs = is_fullscreen_game_active();
                let cur_state = (cx, cy, cw, ch, cfs);
                if cur_state != last_state {
                    last_state = cur_state;
                    reposition_notif_window_if_visible(&app);
                }
            }
        });
    }

    fn sync_notif_window_async(app: tauri::AppHandle, items: Vec<DesktopNotificationItem>) {
        use std::sync::atomic::Ordering;

        tauri::async_runtime::spawn(async move {
            if items.is_empty() {
                NOTIF_WATCHER_GEN.fetch_add(1, Ordering::SeqCst);
                let close_gen = NOTIF_CLOSE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                if let Some(_win) = app.get_webview_window("mirage-notif") {
                    let _ = app.emit_to("mirage-notif", "mirage://notifications-sync", &items);
                    let app_h = app.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(220)).await;
                        let empty_now = notif_queue()
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .is_empty();
                        if empty_now {
                            if let Some(w) = app_h.get_webview_window("mirage-notif") {
                                hide_notif_window(&w);
                                crate::set_webview_memory_level(&w, true);
                            }
                            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                            if NOTIF_CLOSE_GEN.load(Ordering::SeqCst) != close_gen {
                                return;
                            }
                            let still_empty = notif_queue()
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .is_empty();
                            if still_empty {
                                if let Some(w) = app_h.get_webview_window("mirage-notif") {
                                    NOTIF_WINDOW_READY.store(false, Ordering::Release);
                                    let _ = w.close();
                                }
                            }
                        }
                    });
                }
                return;
            }
            NOTIF_CLOSE_GEN.fetch_add(1, Ordering::SeqCst);

            let corner = items
                .last()
                .map(|x| x.corner.as_str())
                .unwrap_or("bottom-right");
            let has_call = items.iter().any(|x| x.kind.as_deref() == Some("call"));
            let fullscreen_game = is_fullscreen_game_active();
            let topmost = crate::should_notif_use_topmost(has_call, fullscreen_game);
            let (phys_x, phys_y, phys_w, phys_h, scale) =
                compute_notif_window_geometry(&app, &items, corner);
            let width_log = phys_w as f64 / scale;
            let height_log = phys_h as f64 / scale;
            let x_log = phys_x as f64 / scale;
            let y_log = phys_y as f64 / scale;

            start_notif_display_watcher(app.clone());

            if let Some(win) = app.get_webview_window("mirage-notif") {
                crate::set_webview_memory_level(&win, false);
                if NOTIF_WINDOW_READY.load(Ordering::Acquire) {
                    position_and_show_notif_atomic(
                        &win,
                        phys_x,
                        phys_y,
                        phys_w,
                        phys_h,
                        topmost,
                        fullscreen_game,
                    );
                }
                let _ = app.emit_to("mirage-notif", "mirage://notifications-sync", &items);
                return;
            }

            if NOTIF_WINDOW_CREATING
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return;
            }
            struct ResetCreatingFlag;
            impl Drop for ResetCreatingFlag {
                fn drop(&mut self) {
                    NOTIF_WINDOW_CREATING.store(false, Ordering::SeqCst);
                }
            }
            let _reset_guard = ResetCreatingFlag;

            if let Ok(win) = tauri::WebviewWindowBuilder::new(
                &app,
                "mirage-notif",
                tauri::WebviewUrl::App("index.html?mode=notifications".into()),
            )
            .title("Mirage Notification")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .inner_size(width_log, height_log)
            .position(x_log, y_log)
            .visible(false)
            .build()
            {
                let _ = win.set_ignore_cursor_events(false);
                configure_notif_window_styles(&win, topmost);
                crate::set_webview_memory_level(&win, false);
                let latest = notif_queue()
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                if latest.is_empty() {
                    hide_notif_window(&win);
                    crate::set_webview_memory_level(&win, true);
                } else if NOTIF_WINDOW_READY.load(Ordering::Acquire) {
                    let c = latest
                        .last()
                        .map(|it| it.corner.as_str())
                        .unwrap_or("bottom-right");
                    let has_call2 = latest.iter().any(|it| it.kind.as_deref() == Some("call"));
                    let fs2 = is_fullscreen_game_active();
                    let top2 = crate::should_notif_use_topmost(has_call2, fs2);
                    let (px2, py2, pw2, ph2, _s2) =
                        compute_notif_window_geometry(&app, &latest, c);
                    position_and_show_notif_atomic(&win, px2, py2, pw2, ph2, top2, fs2);
                    let _ = app.emit_to("mirage-notif", "mirage://notifications-sync", &latest);
                }
            }
        });
    }

    #[tauri::command]
    pub async fn notif_overlay_ready(app: tauri::AppHandle) {
        use std::sync::atomic::Ordering;
        NOTIF_WINDOW_READY.store(true, Ordering::Release);
        let latest = notif_queue()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(win) = app.get_webview_window("mirage-notif") {
            if latest.is_empty() {
                hide_notif_window(&win);
                crate::set_webview_memory_level(&win, true);
            } else {
                let corner = latest
                    .last()
                    .map(|x| x.corner.as_str())
                    .unwrap_or("bottom-right");
                let has_call = latest.iter().any(|x| x.kind.as_deref() == Some("call"));
                let fullscreen_game = is_fullscreen_game_active();
                let topmost = crate::should_notif_use_topmost(has_call, fullscreen_game);
                let (phys_x, phys_y, phys_w, phys_h, _scale) =
                    compute_notif_window_geometry(&app, &latest, corner);
                position_and_show_notif_atomic(
                    &win,
                    phys_x,
                    phys_y,
                    phys_w,
                    phys_h,
                    topmost,
                    fullscreen_game,
                );
                let _ = app.emit_to("mirage-notif", "mirage://notifications-sync", &latest);
            }
        }
    }

    #[tauri::command]
    pub async fn hide_desktop_notification_window(app: tauri::AppHandle) {
        let empty = notif_queue()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty();
        if empty {
            if let Some(win) = app.get_webview_window("mirage-notif") {
                hide_notif_window(&win);
                crate::set_webview_memory_level(&win, true);
            }
        }
    }

    #[tauri::command]
    pub async fn show_desktop_notification(app: tauri::AppHandle, item: DesktopNotificationItem) {
        let snapshot = {
            let mut q = notif_queue().lock().unwrap_or_else(|p| p.into_inner());
            if let Some(pos) = q.iter().position(|x| x.id == item.id) {
                q.remove(pos);
            }
            q.push(item);
            while q.len() > MAX_DESKTOP_NOTIFS {
                if let Some(drop_idx) = q.iter().position(|x| x.kind.as_deref() != Some("call")) {
                    q.remove(drop_idx);
                } else {
                    q.remove(0);
                }
            }
            q.clone()
        };
        sync_notif_window_async(app, snapshot);
    }

    #[tauri::command]
    pub async fn dismiss_incoming_call_notification(
        app: tauri::AppHandle,
        call_id_str: Option<String>,
    ) {
        let snapshot = {
            let mut q = notif_queue().lock().unwrap_or_else(|p| p.into_inner());
            q.retain(|x| {
                if x.kind.as_deref() != Some("call") {
                    return true;
                }
                match call_id_str.as_deref() {
                    Some(cid) => x.call_id_str.as_deref() != Some(cid),
                    None => false,
                }
            });
            q.clone()
        };
        sync_notif_window_async(app, snapshot);
    }

    #[tauri::command]
    pub async fn respond_incoming_call_from_notification(
        app: tauri::AppHandle,
        call_id_str: String,
        action: String,
    ) {
        let snapshot = {
            let mut q = notif_queue().lock().unwrap_or_else(|p| p.into_inner());
            q.retain(|x| {
                !(x.kind.as_deref() == Some("call")
                    && x.call_id_str.as_deref() == Some(call_id_str.as_str()))
            });
            q.clone()
        };
        sync_notif_window_async(app.clone(), snapshot);

        if matches!(action.as_str(), "accept" | "accept_video" | "open") {
            if let Some(main_win) = app.get_webview_window("main") {
                crate::resume_main_webview(&main_win);
                let _ = main_win.unminimize();
                let _ = main_win.show();
                let _ = main_win.set_focus();
            }
        }
        let _ = app.emit_to(
            "main",
            "mirage://call-action",
            serde_json::json!({
                "call_id_str": call_id_str,
                "action": action,
            }),
        );
    }

    #[tauri::command]
    pub async fn get_desktop_notifications() -> Vec<DesktopNotificationItem> {
        notif_queue()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    #[tauri::command]
    pub async fn dismiss_desktop_notification(app: tauri::AppHandle, id: String) {
        let snapshot = {
            let mut q = notif_queue().lock().unwrap_or_else(|p| p.into_inner());
            q.retain(|x| x.id != id);
            q.clone()
        };
        sync_notif_window_async(app, snapshot);
    }

    #[tauri::command]
    pub async fn dismiss_all_desktop_notifications(app: tauri::AppHandle) {
        {
            let mut q = notif_queue().lock().unwrap_or_else(|p| p.into_inner());
            q.clear();
        }
        sync_notif_window_async(app, Vec::new());
    }

    #[tauri::command]
    pub async fn open_chat_from_notification(app: tauri::AppHandle, chat_id: i64) {
        let snapshot = {
            let mut q = notif_queue().lock().unwrap_or_else(|p| p.into_inner());
            q.retain(|x| x.chat_id != chat_id);
            q.clone()
        };
        sync_notif_window_async(app.clone(), snapshot);

        if let Some(main_win) = app.get_webview_window("main") {
            crate::resume_main_webview(&main_win);
            let _ = main_win.unminimize();
            let _ = main_win.show();
            let _ = main_win.set_focus();
        }
        let _ = app.emit_to("main", "mirage://open-chat", chat_id);
    }

    #[cfg(target_os = "windows")]
    #[link(name = "winmm")]
    extern "system" {
        fn mciSendStringW(
            lpsz_command: *const u16,
            lpsz_return_string: *mut u16,
            cch_return: u32,
            hwnd_callback: *mut std::ffi::c_void,
        ) -> u32;
    }

    #[cfg(target_os = "windows")]
    fn mci_exec(cmd: &str) -> u32 {
        let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
    }

    #[cfg(target_os = "windows")]
    fn mci_status_mode(alias: &str) -> String {
        let cmd = format!("status {alias} mode");
        let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        let mut buf = [0u16; 64];
        let rc = unsafe { mciSendStringW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut()) };
        if rc != 0 {
            return String::new();
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end]).trim().to_ascii_lowercase()
    }

    enum MciCommand {
        PlayPreview {
            path: PathBuf,
            volume_pct: u8,
            max_duration_ms: u64,
            reply: tokio::sync::oneshot::Sender<bool>,
        },
        StopPreview,
        PlayNotif {
            path: PathBuf,
            volume_pct: u8,
            reply: tokio::sync::oneshot::Sender<bool>,
        },
        StartRingtone {
            path: PathBuf,
            volume_pct: u8,
            reply: tokio::sync::oneshot::Sender<bool>,
        },
        StopRingtone,
    }

    fn mci_worker_sender() -> &'static std::sync::mpsc::Sender<MciCommand> {
        MCI_WORKER_TX.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<MciCommand>();
            let _ = std::thread::Builder::new()
                .name("mirage-mci-audio".to_string())
                .spawn(move || {
                    #[cfg(target_os = "windows")]
                    {
                        let close_alias = |alias: &str| {
                            let _ = mci_exec(&format!("stop {alias}"));
                            let _ = mci_exec(&format!("close {alias}"));
                        };
                        let mut preview_deadline: Option<std::time::Instant> = None;
                        let mut notif_deadline: Option<std::time::Instant> = None;
                        let mut ring_deadline: Option<std::time::Instant> = None;
                        let mut ring_retrigger_at: Option<std::time::Instant> = None;

                        loop {
                            let has_active = preview_deadline.is_some()
                                || notif_deadline.is_some()
                                || ring_deadline.is_some();
                            let cmd_opt = if has_active {
                                match rx.recv_timeout(std::time::Duration::from_millis(30)) {
                                    Ok(c) => Some(c),
                                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                                }
                            } else {
                                match rx.recv() {
                                    Ok(c) => Some(c),
                                    Err(_) => break,
                                }
                            };

                            if let Some(cmd) = cmd_opt {
                                match cmd {
                                    MciCommand::PlayPreview {
                                        path,
                                        volume_pct,
                                        max_duration_ms,
                                        reply,
                                    } => {
                                        close_alias("mirage_preview");
                                        preview_deadline = None;
                                        let vol = (volume_pct.min(100) as u32) * 10;
                                        let raw_path = path.to_string_lossy();
                                        let clean = raw_path
                                            .strip_prefix(r"\\?\")
                                            .unwrap_or(&raw_path)
                                            .replace('"', "");
                                        if mci_exec(&format!("open \"{clean}\" alias mirage_preview"))
                                            != 0
                                        {
                                            let _ = reply.send(false);
                                        } else {
                                            let _ = mci_exec(&format!(
                                                "setaudio mirage_preview volume to {vol}"
                                            ));
                                            let ok = mci_exec("play mirage_preview") == 0;
                                            if ok {
                                                preview_deadline = Some(
                                                    std::time::Instant::now()
                                                        + std::time::Duration::from_millis(
                                                            max_duration_ms.clamp(250, 30_000),
                                                        ),
                                                );
                                            } else {
                                                close_alias("mirage_preview");
                                            }
                                            let _ = reply.send(ok);
                                        }
                                    }
                                    MciCommand::StopPreview => {
                                        close_alias("mirage_preview");
                                        preview_deadline = None;
                                    }
                                    MciCommand::PlayNotif {
                                        path,
                                        volume_pct,
                                        reply,
                                    } => {
                                        close_alias("mirage_notif");
                                        notif_deadline = None;
                                        let vol = (volume_pct.min(100) as u32) * 10;
                                        let raw_path = path.to_string_lossy();
                                        let clean = raw_path
                                            .strip_prefix(r"\\?\")
                                            .unwrap_or(&raw_path)
                                            .replace('"', "");
                                        if mci_exec(&format!("open \"{clean}\" alias mirage_notif"))
                                            != 0
                                        {
                                            let _ = reply.send(false);
                                        } else {
                                            let _ = mci_exec(&format!(
                                                "setaudio mirage_notif volume to {vol}"
                                            ));
                                            let ok = mci_exec("play mirage_notif") == 0;
                                            if ok {
                                                notif_deadline = Some(
                                                    std::time::Instant::now()
                                                        + std::time::Duration::from_secs(10),
                                                );
                                            } else {
                                                close_alias("mirage_notif");
                                            }
                                            let _ = reply.send(ok);
                                        }
                                    }
                                    MciCommand::StartRingtone {
                                        path,
                                        volume_pct,
                                        reply,
                                    } => {
                                        close_alias("mirage_ring");
                                        ring_deadline = None;
                                        ring_retrigger_at = None;
                                        let vol = (volume_pct.min(100) as u32) * 10;
                                        let raw_path = path.to_string_lossy();
                                        let clean = raw_path
                                            .strip_prefix(r"\\?\")
                                            .unwrap_or(&raw_path)
                                            .replace('"', "");
                                        if mci_exec(&format!("open \"{clean}\" alias mirage_ring"))
                                            != 0
                                        {
                                            let _ = reply.send(false);
                                        } else {
                                            let _ = mci_exec(&format!(
                                                "setaudio mirage_ring volume to {vol}"
                                            ));
                                            let ok = mci_exec("play mirage_ring") == 0;
                                            if ok {
                                                ring_deadline = Some(
                                                    std::time::Instant::now()
                                                        + std::time::Duration::from_secs(60),
                                                );
                                            } else {
                                                close_alias("mirage_ring");
                                            }
                                            let _ = reply.send(ok);
                                        }
                                    }
                                    MciCommand::StopRingtone => {
                                        close_alias("mirage_ring");
                                        ring_deadline = None;
                                        ring_retrigger_at = None;
                                    }
                                }
                            }

                            let now = std::time::Instant::now();
                            if let Some(dl) = preview_deadline {
                                if now >= dl || mci_status_mode("mirage_preview") != "playing" {
                                    close_alias("mirage_preview");
                                    preview_deadline = None;
                                }
                            }
                            if let Some(dl) = notif_deadline {
                                if now >= dl || mci_status_mode("mirage_notif") != "playing" {
                                    close_alias("mirage_notif");
                                    notif_deadline = None;
                                }
                            }
                            if let Some(dl) = ring_deadline {
                                if now >= dl {
                                    close_alias("mirage_ring");
                                    ring_deadline = None;
                                    ring_retrigger_at = None;
                                } else if mci_status_mode("mirage_ring") != "playing" {
                                    if let Some(rt) = ring_retrigger_at {
                                        if now >= rt {
                                            let _ = mci_exec("seek mirage_ring to start");
                                            if mci_exec("play mirage_ring") != 0 {
                                                close_alias("mirage_ring");
                                                ring_deadline = None;
                                            }
                                            ring_retrigger_at = None;
                                        }
                                    } else {
                                        ring_retrigger_at = Some(
                                            now + std::time::Duration::from_millis(220),
                                        );
                                    }
                                } else {
                                    ring_retrigger_at = None;
                                }
                            }
                        }
                        close_alias("mirage_preview");
                        close_alias("mirage_notif");
                        close_alias("mirage_ring");
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        while let Ok(cmd) = rx.recv() {
                            match cmd {
                                MciCommand::PlayPreview { reply, .. }
                                | MciCommand::PlayNotif { reply, .. }
                                | MciCommand::StartRingtone { reply, .. } => {
                                    let _ = reply.send(false);
                                }
                                MciCommand::StopPreview | MciCommand::StopRingtone => {}
                            }
                        }
                    }
                });
            tx
        })
    }

    pub fn stop_sound_preview_sync() {
        if let Some(tx) = MCI_WORKER_TX.get() {
            let _ = tx.send(MciCommand::StopPreview);
        }
    }

    #[tauri::command]
    pub async fn preview_sound_file(
        file_name: Option<String>,
        volume_pct: u8,
        max_duration_ms: Option<u64>,
    ) -> Result<bool, String> {
        let Some(fname) = file_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(false);
        };
        let Some(sound_path) = resolve_safe_sound_path(fname) else {
            return Ok(false);
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        let _ = mci_worker_sender().send(MciCommand::PlayPreview {
            path: sound_path,
            volume_pct,
            max_duration_ms: max_duration_ms.unwrap_or(6000),
            reply: tx,
        });
        Ok(rx.await.unwrap_or(false))
    }

    #[tauri::command]
    pub async fn stop_sound_preview() -> Result<(), String> {
        stop_sound_preview_sync();
        Ok(())
    }

    fn resolve_safe_sound_path(fname: &str) -> Option<PathBuf> {
        if !is_safe_sound_filename(fname) {
            return None;
        }
        let ext = std::path::Path::new(fname)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "wma" | "aac") {
            return None;
        }
        let data_dir = resolve_data_dir()?;
        let sounds_dir = data_dir.join("sounds");
        let canon_dir = std::fs::canonicalize(&sounds_dir).ok()?;
        let canon_file = std::fs::canonicalize(canon_dir.join(fname.trim())).ok()?;
        if canon_file.starts_with(&canon_dir) && canon_file.is_file() {
            Some(canon_file)
        } else {
            None
        }
    }

    #[tauri::command]
    pub async fn play_notification_sound(
        file_name: Option<String>,
        volume_pct: u8,
    ) -> Result<bool, String> {
        let Some(fname) = file_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(false);
        };
        let Some(sound_path) = resolve_safe_sound_path(fname) else {
            return Ok(false);
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        let _ = mci_worker_sender().send(MciCommand::PlayNotif {
            path: sound_path,
            volume_pct,
            reply: tx,
        });
        Ok(rx.await.unwrap_or(false))
    }

    fn stop_call_ringtone_sync() {
        if let Some(tx) = MCI_WORKER_TX.get() {
            let _ = tx.send(MciCommand::StopRingtone);
        }
    }

    #[tauri::command]
    pub async fn start_call_ringtone(
        file_name: Option<String>,
        volume_pct: u8,
    ) -> Result<bool, String> {
        stop_call_ringtone_sync();

        let Some(fname) = file_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(false);
        };
        let Some(sound_path) = resolve_safe_sound_path(fname) else {
            return Ok(false);
        };

        let (tx, rx) = tokio::sync::oneshot::channel();
        let _ = mci_worker_sender().send(MciCommand::StartRingtone {
            path: sound_path,
            volume_pct,
            reply: tx,
        });
        Ok(rx.await.unwrap_or(false))
    }

    #[tauri::command]
    pub async fn stop_call_ringtone() -> Result<(), String> {
        stop_call_ringtone_sync();
        Ok(())
    }
}

pub use commands::{
    close_ui_and_release_ram, dismiss_all_desktop_notifications, dismiss_desktop_notification,
    dismiss_incoming_call_notification, ensure_daemon_running, get_desktop_notifications,
    get_ipc_connection, hide_desktop_notification_window, load_custom_icons, notif_overlay_ready,
    open_chat_from_notification, play_notification_sound,
    respond_incoming_call_from_notification, set_audio_playing, set_call_active,
    show_desktop_notification, start_call_ringtone, start_window_drag, stop_call_ringtone,
    trim_ui_working_set, window_close_app, window_minimize, window_toggle_maximize,
};

pub fn should_notif_use_topmost(has_call: bool, fullscreen_game: bool) -> bool {
    !has_call && !fullscreen_game
}

#[allow(clippy::too_many_arguments)]
pub fn compute_notif_rect_for_work_area(
    wa_left: i32,
    wa_top: i32,
    wa_width: i32,
    wa_height: i32,
    width_logical: f64,
    height_logical: f64,
    scale: f64,
    corner: &str,
) -> (i32, i32, i32, i32) {
    let eff_scale = scale.max(0.5);
    let phys_w = (width_logical * eff_scale).round().max(1.0) as i32;
    let phys_h = (height_logical * eff_scale).round().max(1.0) as i32;
    let margin = (4.0 * eff_scale).round() as i32;
    let norm = corner.to_ascii_lowercase().replace('_', "-");
    let (phys_x, phys_y) = match norm.as_str() {
        "top-left" => (wa_left + margin, wa_top + margin),
        "top-right" => (wa_left + wa_width - phys_w - margin, wa_top + margin),
        "bottom-left" => (wa_left + margin, wa_top + wa_height - phys_h - margin),
        _ => (
            wa_left + wa_width - phys_w - margin,
            wa_top + wa_height - phys_h - margin,
        ),
    };
    (phys_x, phys_y, phys_w, phys_h)
}

pub fn normalize_ui_zoom_factor(scale_percent: f64) -> f64 {
    if !scale_percent.is_finite() {
        return 1.0;
    }
    (scale_percent / 100.0).clamp(0.75, 1.35)
}

pub const WEBVIEW2_BROWSER_ARGS: &str = "--js-flags=\"--max-old-space-size=512\" --disk-cache-size=33554432 --media-cache-size=33554432 --enable-gpu-rasterization --enable-zero-copy --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --disable-default-apps --disable-extensions --no-pings --disable-breakpad --disable-crash-reporter --disable-metrics --disable-metrics-reporting --disable-speech-api --disable-print-preview --enable-features=CalculateNativeWinOcclusion --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,TranslateUI,AutofillServerCommunication,OptimizationHints,MediaRouter,BackForwardCache,Prerender2,InterestFeedContentSuggestions,PaintHolding";

const BG_THROTTLE_INTERACTION_COOLDOWN_MS: u64 = 3_000;

static WEBVIEW2_BROWSER_PID: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
static UI_CALL_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static UI_AUDIO_PLAYING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static MAIN_WV_SUSPENDED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static HIDE_TO_TRAY_PENDING_EXIT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static LAST_WINDOW_INTERACTION_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static BG_QOS_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static UI_IS_LOCKED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static LAST_WV_RECOVERY_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static UI_QOS_IS_BG: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static MAIN_WV_LOW_MEM: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static NOTIF_WV_LOW_MEM: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn should_suspend_minimized_webview(
    call_active: bool,
    audio_playing: bool,
    is_minimized: bool,
) -> bool {
    !call_active && !audio_playing && is_minimized
}

pub fn should_allow_background_throttle(
    call_active: bool,
    now_ms: u64,
    last_interaction_ms: u64,
    cooldown_ms: u64,
) -> bool {
    if call_active {
        return false;
    }
    now_ms.saturating_sub(last_interaction_ms) >= cooldown_ms
}

pub fn mark_window_interaction() {
    use std::sync::atomic::Ordering;
    LAST_WINDOW_INTERACTION_MS.store(chrono_now(), Ordering::Relaxed);
}

pub fn set_ui_audio_playing_state(window: &tauri::WebviewWindow, active: bool) {
    use std::sync::atomic::Ordering;
    UI_AUDIO_PLAYING.store(active, Ordering::SeqCst);
    if active {
        BG_QOS_GEN.fetch_add(1, Ordering::SeqCst);
    }
    if active && MAIN_WV_SUSPENDED.load(Ordering::Acquire) {
        if let Some(main_win) = window.app_handle().get_webview_window("main") {
            resume_main_webview(&main_win);
        } else {
            resume_main_webview(window);
        }
    }
}

#[cfg(target_os = "windows")]
fn install_webview_process_failed_recovery(window: &tauri::WebviewWindow) {
    use std::sync::atomic::Ordering;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
    };
    use webview2_com::ProcessFailedEventHandler;

    let _ = window.with_webview(|wv| unsafe {
        let ctrl = wv.controller();
        let Ok(core) = ctrl.CoreWebView2() else {
            return;
        };
        let mut token: i64 = 0;
        let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
            if let Some(a) = args {
                let _ = a.ProcessFailedKind(&mut kind);
            }
            log_diag(&format!("WebView2 ProcessFailed detected (kind={:?})", kind));
            MAIN_WV_SUSPENDED.store(false, Ordering::SeqCst);
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            {
                let now = chrono_now();
                let prev = LAST_WV_RECOVERY_MS.load(Ordering::Relaxed);
                if now.saturating_sub(prev) >= 2500 {
                    LAST_WV_RECOVERY_MS.store(now, Ordering::Relaxed);
                    if let Some(wv2) = sender {
                        let _ = wv2.Reload();
                    }
                }
            }
            Ok(())
        }));
        let _ = core.add_ProcessFailed(&handler, &mut token);
    });
}

#[cfg(not(target_os = "windows"))]
fn install_webview_process_failed_recovery(_window: &tauri::WebviewWindow) {}

pub fn set_ui_call_active_state(window: &tauri::WebviewWindow, active: bool) {
    use std::sync::atomic::Ordering;
    UI_CALL_ACTIVE.store(active, Ordering::SeqCst);
    BG_QOS_GEN.fetch_add(1, Ordering::SeqCst);
    if active {
        HIDE_TO_TRAY_PENDING_EXIT.store(false, Ordering::SeqCst);
        if let Some(main_win) = window.app_handle().get_webview_window("main") {
            resume_main_webview(&main_win);
        } else {
            resume_main_webview(window);
        }
        tauri::async_runtime::spawn_blocking(|| {
            apply_ui_tree_background_qos(false);
        });
    } else if HIDE_TO_TRAY_PENDING_EXIT.swap(false, Ordering::AcqRel) {
        let hidden = window
            .app_handle()
            .get_webview_window("main")
            .map(|w| !w.is_visible().unwrap_or(true))
            .unwrap_or(false);
        if hidden {
            let _ = commands::ensure_daemon_running_sync();
            commands::exit_app_cleanly(window.app_handle());
        }
    }
}

#[cfg(target_os = "windows")]
pub fn suspend_main_webview(window: &tauri::WebviewWindow, expected_gen: u64) {
    use std::sync::atomic::Ordering;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;

    if UI_CALL_ACTIVE.load(Ordering::Acquire) || UI_AUDIO_PLAYING.load(Ordering::Acquire) {
        return;
    }
    if BG_QOS_GEN.load(Ordering::SeqCst) != expected_gen {
        return;
    }
    set_webview_memory_level(window, true);
    let _ = window.with_webview(move |wv| unsafe {
        if BG_QOS_GEN.load(Ordering::SeqCst) != expected_gen {
            return;
        }
        let ctrl = wv.controller();
        let _ = ctrl.SetIsVisible(false);
        if let Ok(core) = ctrl.CoreWebView2() {
            let mut pid: u32 = 0;
            if core.BrowserProcessId(&mut pid).is_ok() && pid != 0 {
                WEBVIEW2_BROWSER_PID.store(pid, Ordering::Relaxed);
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let wv3_cb = wv3.clone();
                let ctrl_cb = ctrl.clone();
                let handler = TrySuspendCompletedHandler::create(Box::new(move |err, ok| {
                    if err.is_ok() && ok {
                        if BG_QOS_GEN.load(Ordering::SeqCst) == expected_gen {
                            MAIN_WV_SUSPENDED.store(true, Ordering::SeqCst);
                        } else {
                            // Window resumed while TrySuspend was in flight — unfreeze immediately
                            let _ = ctrl_cb.SetIsVisible(true);
                            let _ = wv3_cb.Resume();
                            MAIN_WV_SUSPENDED.store(false, Ordering::SeqCst);
                        }
                    } else {
                        // TrySuspend rejected or failed — restore visibility so window never stays black
                        let _ = ctrl_cb.SetIsVisible(true);
                        MAIN_WV_SUSPENDED.store(false, Ordering::SeqCst);
                    }
                    Ok(())
                }));
                let _ = wv3.TrySuspend(&handler);
            } else {
                let _ = ctrl.SetIsVisible(true);
            }
        } else {
            let _ = ctrl.SetIsVisible(true);
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn suspend_main_webview(window: &tauri::WebviewWindow, _expected_gen: u64) {
    set_webview_memory_level(window, true);
}

#[cfg(target_os = "windows")]
pub fn resume_main_webview(window: &tauri::WebviewWindow) {
    use std::sync::atomic::Ordering;
    use tauri::Emitter;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows_core::Interface;

    BG_QOS_GEN.fetch_add(1, Ordering::SeqCst);
    let was_suspended = MAIN_WV_SUSPENDED.swap(false, Ordering::AcqRel);
    set_webview_memory_level(window, false);
    let _ = window.with_webview(|wv| unsafe {
        let ctrl = wv.controller();
        let _ = ctrl.SetIsVisible(true);
        if let Ok(core) = ctrl.CoreWebView2() {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
        }
    });
    if was_suspended {
        let _ = window.emit("mirage://resumed", ());
    }
}

#[cfg(not(target_os = "windows"))]
pub fn resume_main_webview(window: &tauri::WebviewWindow) {
    set_webview_memory_level(window, false);
}

#[cfg(target_os = "windows")]
pub fn set_webview_memory_level(window: &tauri::WebviewWindow, low: bool) {
    use std::sync::atomic::Ordering;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    let label = window.label();
    if low
        && label == "main"
        && !should_allow_background_throttle(
            UI_CALL_ACTIVE.load(Ordering::Acquire),
            chrono_now(),
            LAST_WINDOW_INTERACTION_MS.load(Ordering::Relaxed),
            BG_THROTTLE_INTERACTION_COOLDOWN_MS,
        )
    {
        return;
    }

    let state_slot = if label == "mirage-notif" {
        Some(&NOTIF_WV_LOW_MEM)
    } else if label == "main" {
        Some(&MAIN_WV_LOW_MEM)
    } else {
        None
    };

    let pid_known = WEBVIEW2_BROWSER_PID.load(Ordering::Relaxed) != 0;
    if let Some(slot) = state_slot {
        let prev = slot.swap(low, Ordering::AcqRel);
        if prev == low && pid_known {
            return;
        }
    }

    let _ = label;
    let _ = window.with_webview(move |wv| unsafe {
        if let Ok(core) = wv.controller().CoreWebView2() {
            let mut pid: u32 = 0;
            if core.BrowserProcessId(&mut pid).is_ok() && pid != 0 {
                let _ = WEBVIEW2_BROWSER_PID.compare_exchange(
                    0,
                    pid,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                );
            }
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let target = if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = wv19.SetMemoryUsageTargetLevel(target);
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn set_webview_memory_level(_window: &tauri::WebviewWindow, _low: bool) {}

#[cfg(target_os = "windows")]
pub fn trim_ui_tree_working_set() {
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, SetProcessWorkingSetSize,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const PROCESS_SET_QUOTA: u32 = 0x0100;

    if UI_CALL_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    unsafe {
        let root_pid = GetCurrentProcessId();
        let wv_pid = WEBVIEW2_BROWSER_PID.load(Ordering::Relaxed);
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
        if snap != INVALID_HANDLE_VALUE && !snap.is_null() {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    children_by_parent
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        let mut seen = HashSet::new();
        let mut stack = vec![root_pid];
        if wv_pid != 0 && wv_pid != root_pid {
            stack.push(wv_pid);
        }
        while let Some(pid) = stack.pop() {
            if !seen.insert(pid) {
                continue;
            }
            let proc_h = OpenProcess(
                PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            );
            if !proc_h.is_null() {
                let _ = SetProcessWorkingSetSize(proc_h, usize::MAX, usize::MAX);
                let _ = CloseHandle(proc_h);
            }
            if let Some(kids) = children_by_parent.get(&pid) {
                for &kid in kids {
                    if !seen.contains(&kid) {
                        stack.push(kid);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_ui_tree_working_set() {}

pub fn trim_ui_working_set_impl() {
    trim_ui_tree_working_set();
}

#[cfg(target_os = "windows")]
pub fn apply_ui_tree_background_qos(background: bool) {
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };

    static QOS_MUTEX: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    let _qos_guard = QOS_MUTEX
        .get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());

    if background && UI_CALL_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    if UI_QOS_IS_BG.swap(background, Ordering::AcqRel) == background {
        return;
    }

    #[repr(C)]
    struct ProcessPowerThrottlingState {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }

    #[repr(C)]
    struct MemoryPriorityInformation {
        memory_priority: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetProcessInformation(
            hprocess: *mut std::ffi::c_void,
            process_information_class: i32,
            process_information: *const std::ffi::c_void,
            process_information_size: u32,
        ) -> i32;
    }

    const PROCESS_MEMORY_PRIORITY_CLASS: i32 = 0;
    const PROCESS_POWER_THROTTLING_CLASS: i32 = 4;
    const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x1;
    const MEMORY_PRIORITY_LOW: u32 = 3;
    const MEMORY_PRIORITY_NORMAL: u32 = 5;

    let apply_to_handle = |proc_h: *mut std::ffi::c_void| unsafe {
        if proc_h.is_null() {
            return;
        }
        let prio = if background {
            BELOW_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let _ = SetPriorityClass(proc_h, prio);

        let throttling = ProcessPowerThrottlingState {
            version: 1,
            control_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            state_mask: if background {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        let _ = SetProcessInformation(
            proc_h,
            PROCESS_POWER_THROTTLING_CLASS,
            (&throttling as *const ProcessPowerThrottlingState).cast(),
            std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
        );

        let mem_prio = MemoryPriorityInformation {
            memory_priority: if background {
                MEMORY_PRIORITY_LOW
            } else {
                MEMORY_PRIORITY_NORMAL
            },
        };
        let _ = SetProcessInformation(
            proc_h,
            PROCESS_MEMORY_PRIORITY_CLASS,
            (&mem_prio as *const MemoryPriorityInformation).cast(),
            std::mem::size_of::<MemoryPriorityInformation>() as u32,
        );
    };

    unsafe {
        let root_pid = GetCurrentProcessId();
        let wv_pid = WEBVIEW2_BROWSER_PID.load(Ordering::Relaxed);
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
        if snap != INVALID_HANDLE_VALUE && !snap.is_null() {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    children_by_parent
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        let mut seen = HashSet::new();
        let mut stack = vec![root_pid];
        if wv_pid != 0 && wv_pid != root_pid {
            stack.push(wv_pid);
        }
        while let Some(pid) = stack.pop() {
            if !seen.insert(pid) {
                continue;
            }
            let proc_h = OpenProcess(
                PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            );
            if !proc_h.is_null() {
                apply_to_handle(proc_h);
                let _ = CloseHandle(proc_h);
            }
            if let Some(kids) = children_by_parent.get(&pid) {
                for &kid in kids {
                    if !seen.contains(&kid) {
                        stack.push(kid);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_ui_tree_background_qos(_background: bool) {}

#[cfg(target_os = "windows")]
struct SingleInstanceGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn find_responsive_mirage_window(
    candidate_pids: &std::collections::HashSet<u32>,
) -> Option<(windows_sys::Win32::Foundation::HWND, u32)> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindow, SendMessageTimeoutW,
        SMTO_ABORTIFHUNG, WM_NULL,
    };

    struct SearchState<'a> {
        pids: &'a std::collections::HashSet<u32>,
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
        if title == "Mirage Notification" || !title.starts_with("Mirage") {
            return 1;
        }
        let mut _res: usize = 0;
        let responsive =
            SendMessageTimeoutW(hwnd, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 3000, &mut _res) != 0;
        if !responsive {
            return 1;
        }
        state.best = Some((hwnd, pid, true));
        0
    }

    let mut state = SearchState {
        pids: candidate_pids,
        best: None,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), (&mut state as *mut SearchState<'_>) as isize);
    }
    state.best.map(|(hwnd, pid, _)| (hwnd, pid))
}

#[cfg(target_os = "windows")]
fn terminate_stale_mirage_instances(stale_pids: &std::collections::HashSet<u32>) {
    use std::collections::{HashMap, HashSet};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE,
    };

    if stale_pids.is_empty() {
        return;
    }

    unsafe {
        let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE && !snap.is_null() {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    children_by_parent
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        let mut all_targets: HashSet<u32> = stale_pids.clone();
        let mut stack: Vec<u32> = stale_pids.iter().copied().collect();
        while let Some(pid) = stack.pop() {
            if let Some(kids) = children_by_parent.get(&pid) {
                for &kid in kids {
                    if all_targets.insert(kid) {
                        stack.push(kid);
                    }
                }
            }
        }

        for pid in all_targets {
            let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                let _ = TerminateProcess(h, 1);
                let _ = WaitForSingleObject(h, 1500);
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn collect_other_mirage_ui_pids() -> std::collections::HashSet<u32> {
    use std::collections::HashSet;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;

    let mut out = HashSet::new();
    unsafe {
        let cur_pid = GetCurrentProcessId();
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if entry.th32ProcessID != 0 && entry.th32ProcessID != cur_pid {
                    let nul = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe = String::from_utf16_lossy(&entry.szExeFile[..nul]);
                    if exe.eq_ignore_ascii_case("Mirage.exe")
                        || exe.eq_ignore_ascii_case("tg-ui.exe")
                    {
                        out.insert(entry.th32ProcessID);
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(target_os = "windows")]
fn acquire_ui_single_instance_or_focus() -> Option<SingleInstanceGuard> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BringWindowToTop, IsIconic, SetForegroundWindow, ShowWindow,
        SW_RESTORE, SW_SHOW,
    };

    let mutex_name: Vec<u16> = "Local\\MirageUiSingleInstanceMutex_v1\0"
        .encode_utf16()
        .collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr());
        if handle.is_null() {
            return Some(SingleInstanceGuard(std::ptr::null_mut()));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let other_pids = collect_other_mirage_ui_pids();
            if let Some((hwnd, owner_pid)) = find_responsive_mirage_window(&other_pids) {
                let _ = AllowSetForegroundWindow(owner_pid);
                let show_cmd = if IsIconic(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                };
                let _ = ShowWindow(hwnd, show_cmd);
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
                let _ = CloseHandle(handle);
                return None;
            }
            // Existing mutex holder has no responsive UI window (hung or stale zombie) -> take over.
            terminate_stale_mirage_instances(&other_pids);
            let _ = CloseHandle(handle);
            std::thread::sleep(std::time::Duration::from_millis(150));
            let retry = CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr());
            if retry.is_null() {
                return Some(SingleInstanceGuard(std::ptr::null_mut()));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(retry);
                return None;
            }
            return Some(SingleInstanceGuard(retry));
        }
        Some(SingleInstanceGuard(handle))
    }
}

pub fn log_diag(msg: &str) {
    if !cfg!(debug_assertions) && std::env::var_os("MIRAGE_DIAG").is_none() {
        return;
    }
    use std::io::Write;
    let line = format!("[{}] {}\n", chrono_now(), msg);
    let mut paths = vec![
        std::path::PathBuf::from("tauri_diag.log"),
        std::path::PathBuf::from("dist_release/Mirage/tauri_diag.log"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            paths.push(p.join("tauri_diag.log"));
        }
    }
    for p in paths {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

fn chrono_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn install_ui_crash_hook() {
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
        let line = format!("[{}] mirage-ui panic at {loc}: {msg}\n", chrono_now());
        if let Some(dir) = commands::resolve_data_dir() {
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("crash.log"))
            {
                use std::io::Write as _;
                let _ = f.write_all(line.as_bytes());
            }
        }
        prev(info);
    }));
}

fn cache_cors_origin() -> &'static str {
    if cfg!(debug_assertions) {
        "*"
    } else {
        "http://tauri.localhost"
    }
}

fn build_cache_response(
    status: u16,
    mime: Option<&str>,
    cache_control: Option<&str>,
    etag: Option<&str>,
    body: Vec<u8>,
) -> tauri::http::Response<Vec<u8>> {
    let mut builder = tauri::http::Response::builder()
        .status(status)
        .header("Access-Control-Allow-Origin", cache_cors_origin())
        .header("X-Content-Type-Options", "nosniff");
    if let Some(m) = mime {
        builder = builder.header("Content-Type", m);
    }
    if let Some(cc) = cache_control {
        builder = builder.header("Cache-Control", cc);
    }
    if let Some(et) = etag {
        builder = builder.header("ETag", et);
    }
    builder.body(body).unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

pub fn run() {
    install_ui_crash_hook();
    #[cfg(target_os = "windows")]
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", WEBVIEW2_BROWSER_ARGS);
    }

    #[cfg(target_os = "windows")]
    let _single_instance = match acquire_ui_single_instance_or_focus() {
        Some(guard) => guard,
        None => return,
    };

    log_diag("run() started");
    let res = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("mirage-cache", |_ctx, request, responder| {
            if UI_IS_LOCKED.load(std::sync::atomic::Ordering::SeqCst) {
                responder.respond(build_cache_response(423, None, None, None, Vec::new()));
                return;
            }
            let is_head = request.method() == tauri::http::Method::HEAD;
            let path = request.uri().path().to_string();
            let query = request.uri().query().map(|q| q.to_string());
            let if_none_match = request
                .headers()
                .get("if-none-match")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string());
            tauri::async_runtime::spawn_blocking(move || {
                let cc = Some("public, max-age=31536000, immutable");
                if let Some((mime, etag)) =
                    commands::resolve_cached_file_head(&path, query.as_deref())
                {
                    if if_none_match.as_deref() == Some(etag.as_str()) {
                        responder.respond(build_cache_response(
                            304,
                            None,
                            cc,
                            Some(&etag),
                            Vec::new(),
                        ));
                        return;
                    }
                    if is_head {
                        responder.respond(build_cache_response(
                            200,
                            Some(mime),
                            cc,
                            Some(&etag),
                            Vec::new(),
                        ));
                        return;
                    }
                } else if is_head {
                    responder.respond(build_cache_response(404, None, None, None, Vec::new()));
                    return;
                }
                if let Some((bytes, mime, etag)) =
                    commands::resolve_cached_file_bytes_with_etag(&path, query.as_deref())
                {
                    responder.respond(build_cache_response(
                        200,
                        Some(mime),
                        cc,
                        Some(&etag),
                        bytes,
                    ));
                    return;
                }
                responder.respond(build_cache_response(404, None, None, None, Vec::new()));
            });
        })
        .setup(|app| {
            log_diag("setup() entered");
            let window = app
                .get_webview_window("main")
                .or_else(|| app.webview_windows().into_values().next());

            if let Some(window) = window {
                log_diag("setup(): window found");
                set_webview_memory_level(&window, false);
                install_webview_process_failed_recovery(&window);
                // Do NOT call apply_acrylic on Windows 11 - SetWindowCompositionAttribute crashes d3d11.dll with WebView2!
            } else {
                log_diag("setup(): NO window found!");
            }

            // Warm daemon asynchronously so setup() never blocks the Win32 UI message loop
            tauri::async_runtime::spawn_blocking(|| {
                let daemon_spawn = commands::ensure_daemon_running_sync();
                log_diag(&format!("setup(): background ensure_daemon_running res: {:?}", daemon_spawn));
            });

            log_diag("setup() completed successfully");
            Ok(())
        })
        .on_window_event(|window, event| {
            use std::sync::atomic::Ordering;
            use tauri::Emitter;

            let schedule_minimize_sleep = |app_h: tauri::AppHandle, win: tauri::Window| {
                let gen = BG_QOS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    if BG_QOS_GEN.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    if !win.is_minimized().unwrap_or(false)
                        || UI_CALL_ACTIVE.load(Ordering::Acquire)
                    {
                        return;
                    }
                    let _ = win.emit("mirage://prepare-sleep", ());
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    if BG_QOS_GEN.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    if win.is_minimized().unwrap_or(false)
                        && should_allow_background_throttle(
                            UI_CALL_ACTIVE.load(Ordering::Acquire),
                            chrono_now(),
                            LAST_WINDOW_INTERACTION_MS.load(Ordering::Relaxed),
                            BG_THROTTLE_INTERACTION_COOLDOWN_MS,
                        )
                    {
                        if let Some(wv_win) = app_h.get_webview_window("main") {
                            if should_suspend_minimized_webview(
                                UI_CALL_ACTIVE.load(Ordering::Acquire),
                                UI_AUDIO_PLAYING.load(Ordering::Acquire),
                                true,
                            ) {
                                suspend_main_webview(&wv_win, gen);
                                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                                if BG_QOS_GEN.load(Ordering::SeqCst) == gen
                                    && win.is_minimized().unwrap_or(false)
                                {
                                    let _ = tauri::async_runtime::spawn_blocking(|| {
                                        trim_ui_tree_working_set();
                                        apply_ui_tree_background_qos(true);
                                    })
                                    .await;
                                }
                            } else {
                                set_webview_memory_level(&wv_win, true);
                                let _ = tauri::async_runtime::spawn_blocking(|| {
                                    apply_ui_tree_background_qos(true);
                                })
                                .await;
                            }
                        }
                    }
                });
            };

            let schedule_blur_partial_sleep = |app_h: tauri::AppHandle, win: tauri::Window| {
                let gen = BG_QOS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                    if BG_QOS_GEN.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    if !win.is_focused().unwrap_or(true)
                        && !UI_CALL_ACTIVE.load(Ordering::Acquire)
                        && should_allow_background_throttle(
                            UI_CALL_ACTIVE.load(Ordering::Acquire),
                            chrono_now(),
                            LAST_WINDOW_INTERACTION_MS.load(Ordering::Relaxed),
                            BG_THROTTLE_INTERACTION_COOLDOWN_MS,
                        )
                    {
                        let _ = win.emit("mirage://prepare-sleep", ());
                        if let Some(wv_win) = app_h.get_webview_window("main") {
                            set_webview_memory_level(&wv_win, true);
                        }
                        let _ = tauri::async_runtime::spawn_blocking(|| {
                            apply_ui_tree_background_qos(true);
                        })
                        .await;
                    }
                });
            };

            match event {
                tauri::WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                    if commands::should_hide_to_tray_on_close(false) {
                        log_diag("on_window_event: CloseRequested -> hide to tray");
                        api.prevent_close();
                        commands::hide_main_window_to_tray(window.app_handle());
                    }
                }
                tauri::WindowEvent::Moved(_) if window.label() == "main" => {
                    mark_window_interaction();
                    commands::reposition_notif_window_if_visible(window.app_handle());
                }
                tauri::WindowEvent::Focused(true) if window.label() == "main" => {
                    mark_window_interaction();
                    HIDE_TO_TRAY_PENDING_EXIT.store(false, Ordering::SeqCst);
                    commands::reposition_notif_window_if_visible(window.app_handle());
                    BG_QOS_GEN.fetch_add(1, Ordering::SeqCst);
                    if let Some(wv_win) = window.app_handle().get_webview_window("main") {
                        resume_main_webview(&wv_win);
                    }
                    tauri::async_runtime::spawn_blocking(|| {
                        apply_ui_tree_background_qos(false);
                    });
                }
                tauri::WindowEvent::Resized(_) if window.label() == "main" => {
                    mark_window_interaction();
                    commands::reposition_notif_window_if_visible(window.app_handle());
                    if !window.is_minimized().unwrap_or(false) {
                        if MAIN_WV_SUSPENDED.load(Ordering::Acquire)
                            || MAIN_WV_LOW_MEM.load(Ordering::Acquire)
                        {
                            BG_QOS_GEN.fetch_add(1, Ordering::SeqCst);
                            if let Some(wv_win) = window.app_handle().get_webview_window("main") {
                                resume_main_webview(&wv_win);
                            }
                            tauri::async_runtime::spawn_blocking(|| {
                                apply_ui_tree_background_qos(false);
                            });
                        }
                    } else if !UI_CALL_ACTIVE.load(Ordering::Acquire) {
                        schedule_minimize_sleep(window.app_handle().clone(), window.clone());
                    }
                }
                tauri::WindowEvent::Focused(false)
                    if window.label() == "main" && !UI_CALL_ACTIVE.load(Ordering::Acquire) =>
                {
                    if window.is_minimized().unwrap_or(false) {
                        schedule_minimize_sleep(window.app_handle().clone(), window.clone());
                    } else {
                        schedule_blur_partial_sleep(window.app_handle().clone(), window.clone());
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_ipc_connection,
            commands::ensure_daemon_running,
            commands::load_custom_icons,
            commands::close_ui_and_release_ram,
            commands::window_close_app,
            commands::window_hide_to_tray,
            commands::start_window_drag,
            commands::set_call_active,
            commands::set_audio_playing,
            commands::set_ui_zoom,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::trim_ui_working_set,
            commands::show_desktop_notification,
            commands::get_desktop_notifications,
            commands::dismiss_desktop_notification,
            commands::dismiss_all_desktop_notifications,
            commands::dismiss_incoming_call_notification,
            commands::respond_incoming_call_from_notification,
            commands::notif_overlay_ready,
            commands::hide_desktop_notification_window,
            commands::open_chat_from_notification,
            commands::play_notification_sound,
            commands::preview_sound_file,
            commands::stop_sound_preview,
            commands::start_call_ringtone,
            commands::stop_call_ringtone,
            commands::append_scroll_diag,
            commands::open_external_url,
            commands::reveal_path_in_explorer,
            commands::set_ui_locked_state
        ])
        .run(tauri::generate_context!());

    log_diag(&format!("tauri run() exited with: {:?}", res.as_ref().map(|_| "Ok").map_err(|e| e.to_string())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step34_webview2_args_no_unstable_flags() {
        assert!(!WEBVIEW2_BROWSER_ARGS.contains("--in-process-gpu"));
        assert!(!WEBVIEW2_BROWSER_ARGS.contains("--renderer-process-limit=1"));
        assert!(!WEBVIEW2_BROWSER_ARGS.contains("IntensiveWakeUpThrottling"));
        assert!(WEBVIEW2_BROWSER_ARGS.contains("--max-old-space-size=512"));
        assert!(!WEBVIEW2_BROWSER_ARGS.contains("--lite-mode"));
        assert!(WEBVIEW2_BROWSER_ARGS.contains("TranslateUI"));
    }

    #[test]
    fn test_step39_tray_zero_ram_and_suspend_policies() {
        assert!(commands::should_exit_ui_process_on_tray_hide(false));
        assert!(!commands::should_exit_ui_process_on_tray_hide(true));
        assert!(should_suspend_minimized_webview(false, false, true));
        assert!(!should_suspend_minimized_webview(true, false, true));
        assert!(!should_suspend_minimized_webview(false, true, true));
        assert!(!should_suspend_minimized_webview(false, false, false));
    }

    #[test]
    fn test_step37_ui_zoom_factor_clamped() {
        assert!((normalize_ui_zoom_factor(100.0) - 1.0).abs() < 1e-6);
        assert!((normalize_ui_zoom_factor(50.0) - 0.75).abs() < 1e-6);
        assert!((normalize_ui_zoom_factor(200.0) - 1.35).abs() < 1e-6);
        assert!((normalize_ui_zoom_factor(115.0) - 1.15).abs() < 1e-6);
        assert!((normalize_ui_zoom_factor(f64::NAN) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_step36_close_hides_to_tray_policy() {
        assert!(commands::should_hide_to_tray_on_close(false));
        assert!(!commands::should_hide_to_tray_on_close(true));
    }

    #[test]
    fn test_step34_background_throttle_guard() {
        assert!(!should_allow_background_throttle(true, 100_000, 0, 3_000));
        assert!(!should_allow_background_throttle(false, 10_000, 8_500, 3_000));
        assert!(should_allow_background_throttle(false, 10_000, 7_000, 3_000));
        assert!(should_allow_background_throttle(false, 10_000, 0, 3_000));
    }

    #[test]
    fn test_step35_notif_topmost_policy_cs2_safe() {
        assert!(!should_notif_use_topmost(true, false));
        assert!(!should_notif_use_topmost(false, true));
        assert!(!should_notif_use_topmost(true, true));
        assert!(should_notif_use_topmost(false, false));
    }

    #[test]
    fn test_step35_notif_reposition_on_resolution_change() {
        // CS2 4:3/16:9 lowered resolution 1280x768 (work area height ~728)
        let (x_cs2, y_cs2, w_cs2, h_cs2) =
            compute_notif_rect_for_work_area(0, 0, 1280, 728, 360.0, 100.0, 1.0, "bottom-right");
        assert_eq!((x_cs2, y_cs2, w_cs2, h_cs2), (916, 624, 360, 100));

        // After Alt+Tab desktop restores native 1920x1080 (work area height ~1040)
        // Window MUST move to (1556, 936) instead of staying at (916, 624) in screen center!
        let (x_dt, y_dt, w_dt, h_dt) =
            compute_notif_rect_for_work_area(0, 0, 1920, 1040, 360.0, 100.0, 1.0, "bottom-right");
        assert_eq!((x_dt, y_dt, w_dt, h_dt), (1556, 936, 360, 100));
        assert_ne!(x_dt, x_cs2);
        assert_ne!(y_dt, y_cs2);
    }

    #[test]
    fn test_resolve_data_dir_prefers_existing_candidate() {
        let base = std::env::temp_dir().join(format!(
            "mirage_resolve_data_dir_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&base).expect("create temp dir");
        let prev = std::env::var_os("MIRAGE_DATA_DIR");
        unsafe {
            std::env::set_var("MIRAGE_DATA_DIR", &base);
        }
        let resolved = commands::resolve_data_dir().expect("resolved dir");
        match prev {
            Some(v) => unsafe { std::env::set_var("MIRAGE_DATA_DIR", v) },
            None => unsafe { std::env::remove_var("MIRAGE_DATA_DIR") },
        }
        let expected = std::fs::canonicalize(&base).unwrap_or_else(|_| base.clone());
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(resolved, expected);
    }

    #[test]
    fn test_step38_tauri_security_invariants() {
        assert!(!WEBVIEW2_BROWSER_ARGS.contains("--disable-gpu-shader-disk-cache"));
        assert!(WEBVIEW2_BROWSER_ARGS.contains("--enable-gpu-rasterization"));
        assert!(commands::is_safe_sound_filename("custom_ringtone.mp3"));
        assert!(!commands::is_safe_sound_filename("C:evil.wav"));
        assert!(!commands::is_safe_sound_filename("../evil.wav"));
        assert!(commands::reveal_path_in_explorer_inner(r"\\evil-server\share\secret".to_string()).is_err());
        assert!(commands::open_external_url("javascript:alert(1)".to_string()).is_err());
        assert!(commands::open_external_url("file:///C:/Windows/System32/calc.exe".to_string()).is_err());
    }

    #[test]
    fn test_step41_cache_containment_and_url_hardening() {
        let base = std::env::temp_dir().join(format!(
            "mirage_cache_containment_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let cache = base.join("cache");
        let lottie = cache.join("lottie");
        let avatars = cache.join("avatars");
        let docs = cache.join("docs");
        let vault_docs = base.join("media_vault").join("docs");
        let _ = std::fs::create_dir_all(&lottie);
        let _ = std::fs::create_dir_all(&avatars);
        let _ = std::fs::create_dir_all(&docs);
        let _ = std::fs::create_dir_all(&vault_docs);
        std::fs::write(base.join("mirage_ipc.json"), br#"{"token":"secret"}"#).unwrap();
        std::fs::write(docs.join("secret.json"), br#"{"bad":true}"#).unwrap();
        std::fs::write(lottie.join("123.json"), br#"{"v":"5.0"}"#).unwrap();
        std::fs::write(vault_docs.join("456.tgs"), b"\x1f\x8b\x08\x00dummy").unwrap();
        std::fs::write(avatars.join("test.jpg"), b"\xff\xd8\xff\xe0test").unwrap();

        assert!(commands::resolve_cached_file_target_in(&base, "../mirage_ipc.json", None).is_none());
        assert!(commands::resolve_cached_file_target_in(&base, "docs/secret.json", None).is_none());
        assert!(commands::resolve_cached_file_target_in(&base, "lottie/123.json", None).is_some());
        assert!(commands::resolve_cached_file_target_in(&base, "lottie/456.json", None).is_some());
        assert!(commands::resolve_cached_file_target_in(&base, "avatars/test.jpg", None).is_some());
        let _ = std::fs::remove_dir_all(&base);

        assert!(commands::validate_external_url("https://t.me/mirage").is_ok());
        assert!(commands::validate_external_url("tg://resolve?domain=mirage").is_ok());
        assert!(commands::validate_external_url("mailto:hi@mirage.app").is_ok());
        assert!(commands::validate_external_url("https://").is_err());
        assert!(commands::validate_external_url("http://evil.com\\calc.exe").is_err());
        assert!(commands::validate_external_url("https://a.com/foo bar").is_err());
        assert!(commands::validate_external_url("https://a.com/\"x\"").is_err());
        assert!(commands::validate_external_url("javascript:alert(1)").is_err());
    }
}
