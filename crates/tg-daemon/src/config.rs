use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone)]
struct RuntimeEnvOverrides {
    api_id: Option<String>,
    api_hash: Option<String>,
    proxy_url: Option<Option<String>>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct StoredCredentials {
    #[serde(default)]
    api_id: Option<i32>,
    #[serde(default)]
    api_hash: Option<String>,
    #[serde(default)]
    proxy_url: Option<String>,
}

static RUNTIME_ENV_OVERRIDES: OnceLock<RwLock<RuntimeEnvOverrides>> = OnceLock::new();

fn runtime_overrides() -> &'static RwLock<RuntimeEnvOverrides> {
    RUNTIME_ENV_OVERRIDES.get_or_init(|| RwLock::new(RuntimeEnvOverrides::default()))
}

pub fn read_env_or_override(key: &str) -> Option<String> {
    if let Ok(guard) = runtime_overrides().read() {
        match key {
            "TG_API_ID" => {
                if let Some(ref v) = guard.api_id {
                    return Some(v.clone());
                }
            }
            "TG_API_HASH" => {
                if let Some(ref v) = guard.api_hash {
                    return Some(v.clone());
                }
            }
            "TG_PROXY_URL" => {
                if let Some(ref opt) = guard.proxy_url {
                    return opt.clone();
                }
            }
            _ => {}
        }
    }
    std::env::var(key).ok()
}

pub fn validate_api_id(api_id: i32) -> Result<i32> {
    if api_id <= 0 {
        anyhow::bail!("TG_API_ID must be a positive 32-bit integer (1..=2147483647)");
    }
    Ok(api_id)
}

pub fn validate_api_hash(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.chars().any(|c| c.is_control()) {
        anyhow::bail!("TG_API_HASH contains invalid control characters");
    }
    if trimmed.len() != 32 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        anyhow::bail!("TG_API_HASH must be a 32-character hex string");
    }
    Ok(trimmed.to_ascii_lowercase())
}

pub fn validate_api_credentials(api_id: i32, api_hash: &str) -> Result<(i32, String)> {
    let id = validate_api_id(api_id)?;
    let hash = validate_api_hash(api_hash)?;
    Ok((id, hash))
}

#[cfg(windows)]
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).context("Payload too large for DPAPI")?,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        anyhow::bail!("CryptProtectData failed: {}", std::io::Error::last_os_error());
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let protected = slice.to_vec();
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(protected)
}

#[cfg(not(windows))]
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>> {
    Ok(plain.to_vec())
}

#[cfg(windows)]
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).context("Cipher payload too large for DPAPI")?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        anyhow::bail!(
            "CryptUnprotectData failed: {}",
            std::io::Error::last_os_error()
        );
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
    let plain = slice.to_vec();
    for b in slice.iter_mut() {
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(plain)
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
    Ok(cipher.to_vec())
}

fn dpapi_credentials_path(data_dir: &Path) -> PathBuf {
    data_dir.join("credentials.dpapi")
}

fn load_dpapi_credentials(data_dir: &Path) -> Result<Option<StoredCredentials>> {
    let path = dpapi_credentials_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path)?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let b64 = trimmed.strip_prefix("dpapi:v1:").unwrap_or(trimmed);
    let cipher = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .context("Invalid base64 in credentials.dpapi")?;
    let plain = dpapi_unprotect(&cipher)?;
    let creds: StoredCredentials =
        serde_json::from_slice(&plain).context("Invalid JSON inside credentials.dpapi")?;
    Ok(Some(creds))
}

pub(crate) fn atomic_write_file(target: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp_name = format!(
        ".{}.{}.tmp",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("mirage"),
        uuid::Uuid::new_v4()
    );
    let tmp = target.with_file_name(tmp_name);
    {
        use std::io::Write;
        let write_res = (|| -> std::io::Result<()> {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(data)?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_res {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
        const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
        extern "system" {
            fn MoveFileExW(
                lp_existing_file_name: *const u16,
                lp_new_file_name: *const u16,
                dw_flags: u32,
            ) -> i32;
        }
        let src: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dst: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut last_err = None;
        for attempt in 0..8 {
            let ok = unsafe {
                MoveFileExW(
                    src.as_ptr(),
                    dst.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            };
            if ok != 0 {
                return Ok(());
            }
            let err = std::io::Error::last_os_error();
            let retryable = matches!(err.raw_os_error(), Some(5 | 32 | 33));
            last_err = Some(err);
            if retryable && attempt < 7 {
                let delay_ms = (20u64 << attempt.min(4)).min(160);
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            } else {
                break;
            }
        }
        let _ = std::fs::remove_file(&tmp);
        Err(anyhow::anyhow!(
            "atomic_write_file MoveFileExW failed for {:?}: {:?}",
            target,
            last_err
        ))
    }

    #[cfg(not(windows))]
    {
        if let Err(err) = std::fs::rename(&tmp, target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
        Ok(())
    }
}

fn save_dpapi_credentials(data_dir: &Path, creds: &StoredCredentials) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let json = serde_json::to_vec(creds)?;
    let cipher = dpapi_protect(&json)?;
    let encoded = format!(
        "dpapi:v1:{}",
        base64::engine::general_purpose::STANDARD.encode(cipher)
    );
    let path = dpapi_credentials_path(data_dir);
    atomic_write_file(&path, encoded.as_bytes())
}

pub fn apply_dpapi_credentials_from_dir(data_dir: &Path) -> bool {
    if let Ok(Some(creds)) = load_dpapi_credentials(data_dir) {
        if let Ok(mut guard) = runtime_overrides().write() {
            if let Some(id) = creds.api_id.filter(|&v| v > 0) {
                guard.api_id = Some(id.to_string());
            }
            if let Some(hash) = creds.api_hash.filter(|h| !h.trim().is_empty()) {
                guard.api_hash = Some(hash);
            }
            match creds.proxy_url {
                Some(proxy) => {
                    let p = proxy.trim().to_string();
                    guard.proxy_url = Some(if p.is_empty() { None } else { Some(p) });
                }
                None => {
                    guard.proxy_url = Some(None);
                }
            }
        }
        return true;
    }
    false
}

#[derive(Debug, Clone)]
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

pub fn resolve_data_dir() -> PathBuf {
    let normalize = |p: PathBuf| -> PathBuf {
        if let Ok(abs) = std::fs::canonicalize(&p) {
            return abs;
        }
        if p.is_absolute() {
            return p;
        }
        std::env::current_dir()
            .map(|cwd| cwd.join(&p))
            .unwrap_or(p)
    };

    if let Ok(env_dir) = std::env::var("MIRAGE_DATA_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            return normalize(PathBuf::from(trimmed));
        }
    }

    fn is_dir_writable(dir: &Path) -> bool {
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
        let probe = dir.join(format!(".mirage_probe_{}", uuid::Uuid::new_v4()));
        if std::fs::write(&probe, b"ok").is_ok() {
            let _ = std::fs::remove_file(&probe);
            true
        } else {
            false
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let exe_data = exe_dir.join("data");
            if exe_data.exists() && is_dir_writable(&exe_data) {
                return normalize(exe_data);
            }
        }
    }

    #[cfg(not(debug_assertions))]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                let exe_data = exe_dir.join("data");
                if is_dir_writable(&exe_data) {
                    return normalize(exe_data);
                }
            }
        }
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            return normalize(PathBuf::from(local_app_data).join("Mirage").join("data"));
        }
    }

    #[cfg(debug_assertions)]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                let exe_name = exe
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let in_cargo_workspace = PathBuf::from("Cargo.toml").exists();
                if exe_name == "tg-daemon" && !in_cargo_workspace {
                    return normalize(exe_dir.join("data"));
                }
            }
        }
    }

    let cwd_data = PathBuf::from("data");
    if cwd_data.exists() {
        return normalize(cwd_data);
    }

    normalize(cwd_data)
}

impl DaemonConfig {
    pub fn from_pairs(
        api_id: i32,
        api_hash: String,
        proxy_url: Option<String>,
        data_dir: PathBuf,
        max_auto_media_mb: u64,
    ) -> Self {
        let db_path = data_dir.join("mirage.db");
        let session_path = data_dir.join("mirage.session");
        let media_root = data_dir.join("media_vault");
        let max_auto_media_bytes = max_auto_media_mb * 1024 * 1024;

        Self {
            api_id,
            api_hash,
            proxy_url,
            data_dir,
            db_path,
            session_path,
            media_root,
            max_auto_media_bytes,
        }
    }

    pub fn load_env_if_needed() {
        let data_dir = resolve_data_dir();
        // 1. Highest priority: user-saved DPAPI credentials in data_dir (overrides stale .env files)
        let _ = apply_dpapi_credentials_from_dir(&data_dir);

        let missing_creds = || {
            read_env_or_override("TG_API_ID").is_none()
                || read_env_or_override("TG_API_HASH").is_none()
        };

        // 2. Fallback: <data_dir>/.env
        if missing_creds() {
            let data_env = data_dir.join(".env");
            if data_env.exists() {
                let _ = dotenvy::from_path(&data_env);
            }
        }

        // 3. Fallback: <exe_dir>/.env and <exe_dir>/data/.env
        if missing_creds() {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(exe_dir) = exe.parent() {
                    let exe_data_env = exe_dir.join("data").join(".env");
                    if exe_data_env.exists() {
                        let _ = dotenvy::from_path(&exe_data_env);
                    }
                    if missing_creds() {
                        let env_file = exe_dir.join(".env");
                        if env_file.exists() {
                            let _ = dotenvy::from_path(&env_file);
                        }
                    }
                }
            }
        }

        // 4. Dev-only fallback: CWD .env (never walk up parent dirs in portable release builds!)
        #[cfg(debug_assertions)]
        if missing_creds() {
            let _ = dotenvy::dotenv();
        }
    }

    pub fn from_env() -> Result<Self> {
        Self::load_env_if_needed();

        let api_id_str = read_env_or_override("TG_API_ID").ok_or_else(|| {
            anyhow!("Missing TG_API_ID in environment or .env file. Please set TG_API_ID (e.g. from https://my.telegram.org)")
        })?;
        let api_id: i32 = api_id_str
            .trim()
            .parse()
            .context("TG_API_ID must be a valid integer")?;
        validate_api_id(api_id)?;

        let api_hash_raw = read_env_or_override("TG_API_HASH").ok_or_else(|| {
            anyhow!("Missing TG_API_HASH in environment or .env file. Please set TG_API_HASH (e.g. from https://my.telegram.org)")
        })?;
        let api_hash = validate_api_hash(&api_hash_raw)?;

        let proxy_url = read_env_or_override("TG_PROXY_URL")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let data_dir = resolve_data_dir();

        let max_auto_media_mb: u64 = std::env::var("MIRAGE_MAX_AUTO_MEDIA_MB")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(25);

        Ok(Self::from_pairs(
            api_id,
            api_hash,
            proxy_url,
            data_dir,
            max_auto_media_mb,
        ))
    }
}

pub fn save_env_credentials(
    data_dir: &Path,
    api_id: Option<i32>,
    api_hash: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let mut stored = match load_dpapi_credentials(data_dir) {
        Ok(Some(c)) => c,
        Ok(None) => StoredCredentials::default(),
        Err(e) => {
            tracing::warn!(
                error = %e,
                "Existing credentials.dpapi could not be decrypted; resetting with new credentials"
            );
            StoredCredentials::default()
        }
    };

    if let Some(id) = api_id {
        let valid_id = validate_api_id(id)?;
        stored.api_id = Some(valid_id);
        if let Ok(mut guard) = runtime_overrides().write() {
            guard.api_id = Some(valid_id.to_string());
        }
    }
    if let Some(hash) = api_hash {
        let valid_hash = validate_api_hash(hash)?;
        stored.api_hash = Some(valid_hash.clone());
        if let Ok(mut guard) = runtime_overrides().write() {
            guard.api_hash = Some(valid_hash);
        }
    }
    if let Some(proxy) = proxy_url {
        let trimmed = proxy.trim().to_string();
        if trimmed.contains(['\r', '\n', '\0']) {
            anyhow::bail!("TG_PROXY_URL contains invalid control characters");
        }
        if trimmed.is_empty() {
            stored.proxy_url = None;
            if let Ok(mut guard) = runtime_overrides().write() {
                guard.proxy_url = Some(None);
            }
        } else {
            validate_proxy_url(&trimmed)?;
            stored.proxy_url = Some(trimmed.clone());
            if let Ok(mut guard) = runtime_overrides().write() {
                guard.proxy_url = Some(Some(trimmed));
            }
        }
    }

    save_dpapi_credentials(data_dir, &stored)?;

    // Scrub plaintext secrets from legacy <data_dir>/.env if present
    let legacy_env = data_dir.join(".env");
    if legacy_env.exists() {
        if let Ok(raw) = std::fs::read_to_string(&legacy_env) {
            let kept: Vec<&str> = raw
                .lines()
                .filter(|l| {
                    let t = l.trim_start();
                    !(t.starts_with("TG_API_ID=")
                        || t.starts_with("TG_API_HASH=")
                        || t.starts_with("TG_PROXY_URL="))
                })
                .collect();
            if kept.is_empty() {
                let _ = std::fs::remove_file(&legacy_env);
            } else {
                let _ = std::fs::write(&legacy_env, format!("{}\n", kept.join("\n")));
            }
        }
    }
    Ok(())
}

pub fn validate_proxy_url(raw: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        anyhow::bail!("Proxy URL contains invalid control characters");
    }
    let low = trimmed.to_ascii_lowercase();
    if !(low.starts_with("socks5://")
        || low.starts_with("socks5h://")
        || low.starts_with("http://")
        || low.starts_with("https://"))
    {
        anyhow::bail!("Proxy URL must start with socks5://, socks5h://, http://, or https://");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step41_validate_api_credentials() {
        assert!(validate_api_credentials(0, "0123456789abcdef0123456789abcdef").is_err());
        assert!(validate_api_credentials(-5, "0123456789abcdef0123456789abcdef").is_err());
        assert!(validate_api_credentials(12345, "short").is_err());
        assert!(validate_api_credentials(12345, "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz").is_err());
        assert!(validate_api_hash("your_api_hash_here").is_err());
        assert!(validate_api_hash("").is_err());
        let (id, hash) =
            validate_api_credentials(123456, "  0123456789ABCDEF0123456789abcdef  ").expect("valid");
        assert_eq!(id, 123456);
        assert_eq!(hash, "0123456789abcdef0123456789abcdef");
    }

    #[test]
    fn test_step41_dpapi_roundtrip_and_credentials_file() {
        let secret = b"mirage_dpapi_secret_payload_1234";
        let protected = dpapi_protect(secret).expect("dpapi protect");
        #[cfg(windows)]
        assert_ne!(protected.as_slice(), secret);
        let unprotected = dpapi_unprotect(&protected).expect("dpapi unprotect");
        assert_eq!(unprotected.as_slice(), secret);

        let dir = tempfile::tempdir().expect("tempdir");
        save_env_credentials(
            dir.path(),
            Some(998877),
            Some("0123456789abcdef0123456789abcdef"),
            Some("socks5://127.0.0.1:1080"),
        )
        .expect("save dpapi credentials");

        let dpapi_file = dir.path().join("credentials.dpapi");
        assert!(dpapi_file.exists());
        let raw = std::fs::read_to_string(&dpapi_file).expect("read dpapi");
        assert!(raw.starts_with("dpapi:v1:"));
        #[cfg(windows)]
        assert!(!raw.contains("0123456789abcdef0123456789abcdef"));
        assert!(!dir.path().join(".env").exists());

        let loaded = load_dpapi_credentials(dir.path())
            .expect("load dpapi")
            .expect("some creds");
        assert_eq!(loaded.api_id, Some(998877));
        assert_eq!(
            loaded.api_hash.as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            loaded.proxy_url.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
    }
}
