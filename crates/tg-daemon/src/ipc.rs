use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as AxPath, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, get, patch, post};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_stream::wrappers::{BroadcastStream, ReceiverStream};
use tokio_stream::StreamExt;

use tg_core::ipc::{
    AddAccountRequest, AudioDenoiseRequest, AudioDenoiseResponse, AvailableReactionsResponse,
    BatchDeleteRequest, BatchDeleteResponse, BlockedPeerRecord, DaemonPushEvent, DaemonStatus,
    EditMessageRequest, ForwardMessagesRequest, ForwardMessagesResponse, GiftCatalogResponse,
    IpcConnectionInfo, LockStatusResponse, LogoutRequest, LogoutResponse, MessagesPageResponse,
    MuteChatRequest, MuteChatResponse, NotificationSoundUploadResponse, OpenPremiumBotRequest,
    OpenPremiumBotResponse, PinMessageRequest, PremiumPromoResponse,
    PrivacySecurityOverviewResponse, ProfileExtendedInfoResponse, ProfileShowcaseResponse,
    SaveScrollStateRequest, SendDocumentRequest, SendMediaRequest, SendMessageRequest,
    SendMessageResponse, SendReactionRequest, SendVoiceRequest, SetPasscodeRequest,
    StickerCatalogResponse, StorageCategoryStat, StorageClearRequest, StorageClearResponse,
    StorageStatsResponse, TranscribeAudioResponse, TrimRamResponse, UnlockRequest,
    UpdateAccountRequest, UploadNotificationSoundRequest, WebAuthorizationRecord,
};
use tg_core::metadata::{
    estimate_account_creation, hash_passcode, needs_passcode_rehash, verify_passcode,
    AccountMetadata,
};
use tg_core::models::{
    AccountProfile, AccountSlot, ActiveSessionRecord, CallLogRecord, ChatFolderRecord, ChatRecord,
    ChatScrollState, ContactRecord, GifItem, GlobalSearchResponse, MediaKind, MediaRecord,
    MessageEditRecord, MessageReactionRecord, MessageRecord, MusicTrack, PeerInfoDetails,
    SearchHit, StarGiftRecord, VaultItemRecord, WallpaperItem,
};
use tg_core::settings::MirageSettings;

use crate::accounts::AccountManager;
use crate::interceptor::EventProcessor;
use crate::outbound::OutboundCommand;

#[derive(Debug, Default)]
pub struct PasscodeRateLimit {
    pub failures: u32,
    pub locked_until: Option<std::time::Instant>,
}

impl PasscodeRateLimit {
    pub fn check_locked(&self, now: std::time::Instant) -> Option<std::time::Duration> {
        self.locked_until
            .and_then(|until| until.checked_duration_since(now))
    }

    pub fn record_failure(&mut self, now: std::time::Instant) -> std::time::Duration {
        self.failures = self.failures.saturating_add(1);
        let delay_ms: u64 = match self.failures {
            1 => 0,
            2 => 500,
            3 => 1_000,
            4 => 2_000,
            5 => 5_000,
            6 => 15_000,
            _ => 30_000,
        };
        let dur = std::time::Duration::from_millis(delay_ms);
        self.locked_until = if delay_ms > 0 { Some(now + dur) } else { None };
        dur
    }

    pub fn reset(&mut self) {
        self.failures = 0;
        self.locked_until = None;
    }
}

#[derive(Debug, Default)]
pub struct GlobalSearchCache {
    pub entries: HashMap<String, (std::time::Instant, GlobalSearchResponse)>,
    pub flood_wait_until: Option<std::time::Instant>,
}

impl GlobalSearchCache {
    const TTL_SECS: u64 = 150;
    const MAX_ENTRIES: usize = 64;

    pub fn get_fresh(&mut self, key: &str, now: std::time::Instant) -> Option<GlobalSearchResponse> {
        self.entries
            .retain(|_, (ts, _)| now.duration_since(*ts).as_secs() < Self::TTL_SECS);
        self.entries.get(key).map(|(_, resp)| {
            let mut r = resp.clone();
            r.from_cache = true;
            r
        })
    }

    pub fn insert(&mut self, key: String, resp: GlobalSearchResponse, now: std::time::Instant) {
        self.entries
            .retain(|_, (ts, _)| now.duration_since(*ts).as_secs() < Self::TTL_SECS);
        if self.entries.len() >= Self::MAX_ENTRIES {
            if let Some(oldest_k) = self
                .entries
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest_k);
            }
        }
        self.entries.insert(key, (now, resp));
    }

    pub fn remaining_flood_wait(&mut self, now: std::time::Instant) -> Option<u64> {
        if let Some(until) = self.flood_wait_until {
            if let Some(rem) = until.checked_duration_since(now) {
                return Some(rem.as_secs().max(1));
            }
            self.flood_wait_until = None;
        }
        None
    }
}

pub struct SharedDaemonState {
    pub processor: Mutex<EventProcessor>,
    pub events_tx: tokio::sync::broadcast::Sender<DaemonPushEvent>,
    pub token: String,
    pub telegram_connected: AtomicBool,
    pub accounts: Mutex<AccountManager>,
    pub is_locked: AtomicBool,
    pub outbound_tx: Mutex<Option<tokio::sync::mpsc::Sender<OutboundCommand>>>,
    pub tray_watch_tx: tokio::sync::watch::Sender<(bool, bool)>,
    pub tray_thread_id: AtomicU32,
    pub has_active_calls: AtomicBool,
    pub active_sse_clients: AtomicUsize,
    pub transcription_map: Mutex<HashMap<i64, (i64, i64)>>,
    pub transcription_cache: Mutex<HashMap<(i64, i64), TranscribeAudioResponse>>,
    pub transcription_pollers: Mutex<HashSet<(i64, i64)>>,
    pub auth_notify: Arc<tokio::sync::Notify>,
    pub auth_flow: tokio::sync::Mutex<Option<crate::mtproto::InteractiveAuthSession>>,
    pub session_unauthorized: AtomicBool,
    pub auth_flow_active: AtomicBool,
    pub media_roots_cache: Mutex<(PathBuf, PathBuf, Vec<PathBuf>)>,
    pub passcode_rate_limit: Mutex<PasscodeRateLimit>,
    pub has_authorized_session_cached: AtomicBool,
    pub has_api_credentials_cached: AtomicBool,
    pub global_search_cache: Mutex<GlobalSearchCache>,
    pub active_search_abort: Mutex<Option<tokio::task::AbortHandle>>,
    pub account_switch_lock: tokio::sync::Mutex<()>,
    pub account_generation: std::sync::atomic::AtomicU64,
    pub collector_cancel: Mutex<Option<tokio::sync::watch::Sender<bool>>>,
    pub connected_accounts: Mutex<HashSet<String>>,
    pub active_calls: Arc<Mutex<crate::calls::ActiveCallRegistry>>,
    pub reconnect_notify: Arc<tokio::sync::Notify>,
    pub outbound_ready_notify: Arc<tokio::sync::Notify>,
    pub allow_offline_mock_delivery: AtomicBool,
    pub passcode_verify_lock: tokio::sync::Mutex<()>,
}

fn compute_media_roots_snapshot(vault: &tg_storage::Vault) -> (PathBuf, PathBuf, Vec<PathBuf>) {
    let cache_root = vault.cache_root().to_path_buf();
    let media_root = vault.media_root().to_path_buf();
    let mut roots = Vec::with_capacity(2);
    if let Ok(r) = cache_root.canonicalize() {
        roots.push(r);
    }
    if let Ok(r) = media_root.canonicalize() {
        if !roots.contains(&r) {
            roots.push(r);
        }
    }
    if roots.is_empty() {
        roots.push(cache_root.clone());
    }
    (cache_root, media_root, roots)
}

fn compute_has_authorized_session_sync(accounts: &AccountManager) -> bool {
    let slot = accounts.active_account();
    let active_session = accounts.paths_for(&slot.id).1;
    if tg_storage::sqlite_session_has_authorized_user(&active_session) {
        return true;
    }
    slot.user_id.is_some()
        && active_session.exists()
        && std::fs::metadata(&active_session)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
}

impl SharedDaemonState {
    pub fn new(
        processor: EventProcessor,
        events_tx: tokio::sync::broadcast::Sender<DaemonPushEvent>,
        token: String,
        accounts: AccountManager,
        is_locked: bool,
    ) -> Self {
        let s = processor.settings();
        let show_tray = s.advanced.show_tray_icon;
        let ghost_on = s.ghost.is_ghost_active();
        let (tray_watch_tx, _) = tokio::sync::watch::channel((show_tray, ghost_on));
        let roots_snapshot = compute_media_roots_snapshot(processor.vault());
        let has_sess = compute_has_authorized_session_sync(&accounts);
        let has_creds = crate::config::DaemonConfig::from_env().is_ok();
        Self {
            processor: Mutex::new(processor),
            events_tx,
            token,
            telegram_connected: AtomicBool::new(false),
            accounts: Mutex::new(accounts),
            is_locked: AtomicBool::new(is_locked),
            outbound_tx: Mutex::new(None),
            tray_watch_tx,
            tray_thread_id: AtomicU32::new(0),
            has_active_calls: AtomicBool::new(false),
            active_sse_clients: AtomicUsize::new(0),
            transcription_map: Mutex::new(HashMap::new()),
            transcription_cache: Mutex::new(HashMap::new()),
            transcription_pollers: Mutex::new(HashSet::new()),
            auth_notify: Arc::new(tokio::sync::Notify::new()),
            auth_flow: tokio::sync::Mutex::new(None),
            session_unauthorized: AtomicBool::new(false),
            auth_flow_active: AtomicBool::new(false),
            media_roots_cache: Mutex::new(roots_snapshot),
            passcode_rate_limit: Mutex::new(PasscodeRateLimit::default()),
            has_authorized_session_cached: AtomicBool::new(has_sess),
            has_api_credentials_cached: AtomicBool::new(has_creds),
            global_search_cache: Mutex::new(GlobalSearchCache::default()),
            active_search_abort: Mutex::new(None),
            account_switch_lock: tokio::sync::Mutex::new(()),
            account_generation: std::sync::atomic::AtomicU64::new(1),
            collector_cancel: Mutex::new(None),
            connected_accounts: Mutex::new(HashSet::new()),
            active_calls: Arc::new(Mutex::new(crate::calls::ActiveCallRegistry::default())),
            reconnect_notify: Arc::new(tokio::sync::Notify::new()),
            outbound_ready_notify: Arc::new(tokio::sync::Notify::new()),
            allow_offline_mock_delivery: AtomicBool::new(cfg!(test)),
            passcode_verify_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn current_account_generation(&self) -> u64 {
        self.account_generation.load(Ordering::SeqCst)
    }

    pub fn bump_account_generation(&self) -> u64 {
        self.account_generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn cancel_active_collector(&self) {
        if let Some(tx) = self
            .collector_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            let _ = tx.send(true);
        }
    }

    pub async fn reset_account_scoped_state(&self) {
        *self.auth_flow.lock().await = None;
        self.auth_flow_active.store(false, Ordering::SeqCst);
        if let Some(handle) = self
            .active_search_abort
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            handle.abort();
        }
        {
            let mut sc = self
                .global_search_cache
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            sc.entries.clear();
            sc.flood_wait_until = None;
        }
        self.transcription_map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.transcription_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.transcription_pollers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }

    pub async fn discard_active_calls_before_switch(&self) {
        // Snapshot first WITHOUT clearing active_calls so mtproto's DiscardCall handler
        // finds the call in the shared registry and actually invokes phone::DiscardCall!
        let snapshot = {
            let reg = self
                .active_calls
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            reg.snapshot_all()
        };
        if snapshot.is_empty() {
            self.has_active_calls.store(false, Ordering::SeqCst);
            return;
        }
        let outbound_opt = self.clone_outbound();
        for st in &snapshot {
            if let Some(tx) = &outbound_opt {
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                let _ = tx
                    .send(OutboundCommand::DiscardCall {
                        call_id: st.call_id,
                        duration_secs: 0,
                        reason: Some("hangup".to_string()),
                        is_video: st.is_video,
                        reply: reply_tx,
                    })
                    .await;
                let _ = tokio::time::timeout(std::time::Duration::from_millis(1200), reply_rx).await;
            }
        }
        {
            let mut reg = self
                .active_calls
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let _ = reg.drain_all();
        }
        self.has_active_calls.store(false, Ordering::SeqCst);
        for st in snapshot {
            let _ = self.events_tx.send(DaemonPushEvent::PhoneCallUpdated(
                tg_core::ipc::CallSessionInfo {
                    call_id_str: st.call_id.to_string(),
                    access_hash_str: st.access_hash.to_string(),
                    peer_id: st.peer_id,
                    peer_title: st.peer_title.clone(),
                    is_outgoing: st.is_outgoing,
                    is_video: st.is_video,
                    state: "discarded".to_string(),
                    key_emojis: st.key_emojis.clone(),
                    connections: Vec::new(),
                    p2p_allowed: false,
                    protocol_version: None,
                    discard_reason: Some("account_switched".to_string()),
                },
            ));
        }
    }

    pub async fn wait_for_outbound(
        &self,
        max_wait: std::time::Duration,
    ) -> Option<tokio::sync::mpsc::Sender<OutboundCommand>> {
        if let Some(tx) = self.clone_outbound() {
            return Some(tx);
        }
        if self.allow_offline_mock_delivery.load(Ordering::Relaxed) {
            return None;
        }
        let start_gen = self.current_account_generation();
        self.reconnect_notify.notify_one();
        self.auth_notify.notify_one();
        let deadline = tokio::time::Instant::now() + max_wait;
        loop {
            if let Some(tx) = self.clone_outbound() {
                return Some(tx);
            }
            if self.current_account_generation() != start_gen {
                return None;
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return None;
            }
            let rem = (deadline - now).min(std::time::Duration::from_millis(500));
            let _ = tokio::time::timeout(rem, self.outbound_ready_notify.notified()).await;
        }
    }

    pub fn refresh_auth_flags(&self) {
        let has_sess = {
            let acc = self.lock_accounts();
            compute_has_authorized_session_sync(&acc)
        };
        let has_creds = crate::config::DaemonConfig::from_env().is_ok();
        self.has_authorized_session_cached
            .store(has_sess, Ordering::Relaxed);
        self.has_api_credentials_cached
            .store(has_creds, Ordering::Relaxed);
    }

    pub fn media_roots_snapshot(&self) -> (PathBuf, PathBuf, Vec<PathBuf>) {
        self.media_roots_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn refresh_media_roots_from_vault(&self, vault: &tg_storage::Vault) {
        let next = compute_media_roots_snapshot(vault);
        let mut guard = self
            .media_roots_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *guard = next;
    }

    pub fn has_authorized_session(&self) -> bool {
        if self.telegram_connected.load(Ordering::Relaxed) {
            return true;
        }
        if self.session_unauthorized.load(Ordering::Relaxed) {
            return false;
        }
        self.has_authorized_session_cached.load(Ordering::Relaxed)
    }

    pub fn wake_tray_thread(&self) {
        #[cfg(windows)]
        {
            let tid = self.tray_thread_id.load(Ordering::SeqCst);
            if tid != 0 {
                use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_APP + 1, 0, 0);
                }
            }
        }
    }

    pub fn notify_tray_settings(&self, settings: &MirageSettings) {
        let ghost_on = settings.ghost.is_ghost_active();
        let _ = self
            .tray_watch_tx
            .send((settings.advanced.show_tray_icon, ghost_on));
        self.wake_tray_thread();
    }

    pub fn lock_processor(&self) -> std::sync::MutexGuard<'_, EventProcessor> {
        self.processor.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn lock_accounts(&self) -> std::sync::MutexGuard<'_, AccountManager> {
        self.accounts.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn lock_outbound(&self) -> std::sync::MutexGuard<'_, Option<tokio::sync::mpsc::Sender<OutboundCommand>>> {
        self.outbound_tx.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn clone_outbound(&self) -> Option<tokio::sync::mpsc::Sender<OutboundCommand>> {
        self.outbound_tx
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn set_has_active_calls(&self, active: bool) {
        let prev = self.has_active_calls.swap(active, Ordering::SeqCst);
        if prev != active {
            crate::memory::apply_daemon_qos(!active);
        }
    }
}

pub fn generate_ipc_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn write_connection_info(data_dir: &Path, info: &IpcConnectionInfo) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    let target = data_dir.join("mirage_ipc.json");
    let json = serde_json::to_string_pretty(info)?;
    crate::config::atomic_write_file(&target, json.as_bytes())?;
    Ok(target)
}

async fn lock_middleware(
    State(state): State<Arc<SharedDaemonState>>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        let path = req.uri().path();
        let is_allowed = path == "/health"
            || path == "/api/security/lock-status"
            || path == "/api/security/unlock";

        if !is_allowed {
            return Err(StatusCode::LOCKED);
        }
    }

    Ok(next.run(req).await)
}

fn is_allowed_host_header(host: &str) -> bool {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return false;
    }
    let (host_only, port_opt) = if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((h, after)) = rest.split_once(']') else {
            return false;
        };
        if after.is_empty() {
            (h, None)
        } else if let Some(p) = after.strip_prefix(':') {
            (h, Some(p))
        } else {
            return false;
        }
    } else if let Some((h, p)) = trimmed.split_once(':') {
        (h, Some(p))
    } else {
        (trimmed, None)
    };
    if let Some(port_str) = port_opt {
        if port_str.parse::<u16>().is_err() {
            return false;
        }
    }
    host_only.eq_ignore_ascii_case("127.0.0.1")
        || host_only.eq_ignore_ascii_case("localhost")
        || host_only == "::1"
}

fn is_allowed_origin_header(origin: &str) -> bool {
    let o = origin.trim();
    if o.is_empty() || o == "null" {
        return false;
    }
    let allowed = [
        "http://tauri.localhost",
        "https://tauri.localhost",
        "tauri://localhost",
        "http://localhost:1420",
        "http://127.0.0.1:1420",
        "http://localhost:5173",
        "http://127.0.0.1:5173",
    ];
    allowed.iter().any(|a| o.eq_ignore_ascii_case(a))
}

fn is_query_token_allowed_path(path: &str) -> bool {
    path == "/api/events"
        || path == "/api/profile/avatar"
        || path == "/api/settings/notification-sound"
        || path == "/api/settings/call-ringtone"
        || path.starts_with("/api/media/")
        || path.starts_with("/api/documents/")
        || path.starts_with("/api/lottie/")
        || path.starts_with("/api/avatars/")
        || path.starts_with("/api/peer-photos/")
        || (path.starts_with("/api/stories/")
            && (path.ends_with("/thumb") || path.ends_with("/full")))
        || path.starts_with("/api/wallpapers/")
        || path.starts_with("/api/music/")
        || (path.starts_with("/api/accounts/") && path.ends_with("/avatar"))
        || (path.starts_with("/api/chats/")
            && (path.ends_with("/media")
                || path.ends_with("/thumb")
                || path.contains("/photos/")))
}

async fn auth_middleware(
    State(state): State<Arc<SharedDaemonState>>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let Some(host_hdr) = req.headers().get(header::HOST) else {
        return Err(StatusCode::FORBIDDEN);
    };
    let Ok(host_str) = host_hdr.to_str() else {
        return Err(StatusCode::FORBIDDEN);
    };
    if !is_allowed_host_header(host_str) {
        return Err(StatusCode::FORBIDDEN);
    }
    if let Some(origin_hdr) = req.headers().get(header::ORIGIN) {
        let Ok(origin_str) = origin_hdr.to_str() else {
            return Err(StatusCode::FORBIDDEN);
        };
        if !is_allowed_origin_header(origin_str) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    if req.uri().path() == "/health" {
        return Ok(next.run(req).await);
    }

    // 1. Check x-mirage-token header
    if let Some(token_hdr) = req.headers().get("x-mirage-token") {
        if let Ok(tok) = token_hdr.to_str() {
            if tg_core::metadata::constant_time_eq(tok.as_bytes(), state.token.as_bytes()) {
                return Ok(next.run(req).await);
            }
        }
    }

    // 2. Check Authorization: Bearer <token>
    if let Some(auth_hdr) = req.headers().get(header::AUTHORIZATION) {
        if let Ok(val) = auth_hdr.to_str() {
            if let Some(tok) = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer ")) {
                if tg_core::metadata::constant_time_eq(
                    tok.trim().as_bytes(),
                    state.token.as_bytes(),
                ) {
                    return Ok(next.run(req).await);
                }
            }
        }
    }

    // 3. Check query param ?token=... ONLY for GET stream/SSE/media routes
    if *req.method() == Method::GET && is_query_token_allowed_path(req.uri().path()) {
        if let Some(query) = req.uri().query() {
            for pair in query.split('&') {
                let mut parts = pair.splitn(2, '=');
                if let (Some(k), Some(v)) = (parts.next(), parts.next()) {
                    if k == "token"
                        && tg_core::metadata::constant_time_eq(v.as_bytes(), state.token.as_bytes())
                    {
                        return Ok(next.run(req).await);
                    }
                }
            }
        }
    }

    Err(StatusCode::UNAUTHORIZED)
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "app": "Mirage"
    }))
}

async fn status_handler(State(state): State<Arc<SharedDaemonState>>) -> Json<DaemonStatus> {
    let ghost_mode_active = {
        let guard = state.lock_processor();
        guard.settings().ghost.is_ghost_active()
    };
    let telegram_connected = state.telegram_connected.load(Ordering::Relaxed);
    let has_session = state.has_authorized_session();
    let auth_in_progress = state.auth_flow_active.load(Ordering::Relaxed);
    let has_api_credentials = state.has_api_credentials_cached.load(Ordering::Relaxed);
    let needs_auth =
        !telegram_connected && (!has_api_credentials || !has_session || auth_in_progress);

    Json(DaemonStatus {
        app_name: tg_core::APP_NAME.to_string(),
        version: tg_core::CORE_VERSION.to_string(),
        pid: std::process::id(),
        working_set_bytes: crate::memory::get_working_set_bytes(),
        ghost_mode_active,
        telegram_connected,
        needs_auth,
        has_api_credentials,
    })
}

#[derive(Deserialize)]
struct AuthConfigRequest {
    api_id: Option<i32>,
    api_hash: Option<String>,
    proxy_url: Option<String>,
}

#[derive(Deserialize)]
struct AuthPhoneRequest {
    phone: String,
}

#[derive(Deserialize)]
struct AuthCodeRequest {
    code: String,
}

#[derive(Deserialize)]
struct AuthPasswordRequest {
    password: String,
}

#[derive(Deserialize)]
struct PrivacyRuleUpdateRequest {
    key: String,
    level: String,
    #[serde(default)]
    allow_user_ids_str: Option<Vec<String>>,
    #[serde(default)]
    disallow_user_ids_str: Option<Vec<String>>,
    #[serde(default)]
    allow_chat_ids_str: Option<Vec<String>>,
    #[serde(default)]
    disallow_chat_ids_str: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct AccountTtlUpdateRequest {
    days: i32,
}

#[derive(Deserialize)]
struct Update2FaRequest {
    current_password: Option<String>,
    new_password: Option<String>,
    hint: Option<String>,
    email: Option<String>,
}

#[derive(Deserialize)]
struct SendLoginEmailRequest {
    email: String,
}

#[derive(Deserialize)]
struct VerifyLoginEmailRequest {
    code: String,
}

#[derive(Deserialize)]
struct CreateGroupRequest {
    title: String,
    #[serde(default)]
    user_ids_str: Vec<String>,
}

#[derive(Deserialize)]
struct CreateChannelRequest {
    title: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    megagroup: bool,
}

#[derive(Deserialize)]
struct DefaultTtlUpdateRequest {
    period: i32,
}

#[derive(Deserialize)]
struct GlobalPrivacyUpdateRequest {
    new_noncontact_peers_require_premium: bool,
}

#[derive(Deserialize)]
struct UnblockUserRequest {
    user_id: i64,
}

#[derive(Deserialize)]
struct UpdateBirthdayRequest {
    day: Option<i32>,
    month: Option<i32>,
    year: Option<i32>,
    #[serde(default)]
    clear: bool,
}

#[derive(Deserialize)]
struct UpdatePersonalChannelRequest {
    channel_id: Option<i64>,
}

#[derive(Deserialize)]
struct TranslateMessageRequest {
    #[serde(default)]
    chat_id: i64,
    #[serde(default)]
    message_id: i64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    to_lang: String,
}

#[derive(Deserialize)]
struct SendGiftRequest {
    peer_id: i64,
    gift_id: Option<String>,
    premium_months: Option<i32>,
    message: Option<String>,
    #[serde(default)]
    hide_name: bool,
}

async fn get_privacy_overview_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<PrivacySecurityOverviewResponse>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::FetchPrivacyOverview { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let res = tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(res))
}

fn parse_opt_i64_list(raw: Option<Vec<String>>) -> Result<Option<Vec<i64>>, (StatusCode, String)> {
    let Some(items) = raw else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(items.len());
    for s in items {
        let parsed = s
            .trim()
            .parse::<i64>()
            .map_err(|_| (StatusCode::BAD_REQUEST, format!("Invalid peer id: {s}")))?;
        out.push(parsed);
    }
    Ok(Some(out))
}

async fn set_privacy_rule_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<PrivacyRuleUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let allow_user_ids = parse_opt_i64_list(req.allow_user_ids_str)?;
    let disallow_user_ids = parse_opt_i64_list(req.disallow_user_ids_str)?;
    let allow_chat_ids = parse_opt_i64_list(req.allow_chat_ids_str)?;
    let disallow_chat_ids = parse_opt_i64_list(req.disallow_chat_ids_str)?;

    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SetPrivacyRule {
        key: req.key,
        level: req.level,
        allow_user_ids,
        disallow_user_ids,
        allow_chat_ids,
        disallow_chat_ids,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn set_default_ttl_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<DefaultTtlUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SetDefaultHistoryTtl {
        period: req.period,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn set_global_privacy_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<GlobalPrivacyUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SetGlobalPrivacyNoncontactPremium {
        require_premium: req.new_noncontact_peers_require_premium,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn get_blocked_peers_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<Vec<BlockedPeerRecord>>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::FetchBlockedPeers { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let res = tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(res))
}

async fn unblock_user_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<UnblockUserRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UnblockUser {
        user_id: req.user_id,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn get_web_sessions_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<Vec<WebAuthorizationRecord>>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::FetchWebAuthorizations { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let res = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(res))
}

async fn reset_web_session_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(hash_str): AxPath<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let hash = hash_str.parse::<i64>().map_err(|_| StatusCode::BAD_REQUEST)?;
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::ResetWebAuthorization {
        hash,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn reset_all_web_sessions_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::ResetAllWebAuthorizations { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn set_account_ttl_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AccountTtlUpdateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SetAccountTtl {
        days: req.days,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn update_2fa_password_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<Update2FaRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::Update2FaPassword {
        current_password: req.current_password,
        new_password: req.new_password,
        hint: req.hint,
        email: req.email,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn send_login_email_code_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<SendLoginEmailRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if req.email.trim().is_empty() || !req.email.contains('@') {
        return Err((StatusCode::BAD_REQUEST, "Введите корректный email".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SendLoginEmailCode {
        email: req.email,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let email_pattern = tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "email_pattern": email_pattern,
    })))
}

async fn verify_login_email_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<VerifyLoginEmailRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if req.code.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Введите код подтверждения".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::VerifyLoginEmail {
        code: req.code,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn create_group_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<CreateGroupRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let title = req.title.trim().to_string();
    if title.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Введите название группы".to_string()));
    }
    let mut user_ids = Vec::with_capacity(req.user_ids_str.len());
    for raw in req.user_ids_str {
        if let Ok(id) = raw.trim().parse::<i64>() {
            user_ids.push(id);
        }
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::CreateGroup {
        title,
        user_ids,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let chat_id = tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "chat_id": chat_id,
        "chat_id_str": chat_id.to_string(),
    })))
}

async fn create_channel_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<CreateChannelRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let title = req.title.trim().to_string();
    if title.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Введите название канала".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::CreateChannel {
        title,
        about: req.about,
        megagroup: req.megagroup,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let chat_id = tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "chat_id": chat_id,
        "chat_id_str": chat_id.to_string(),
    })))
}

async fn get_profile_extended_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<ProfileExtendedInfoResponse>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::FetchProfileExtended { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let res = tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(res))
}

async fn update_birthday_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<UpdateBirthdayRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UpdateBirthday {
        day: req.day,
        month: req.month,
        year: req.year,
        clear: req.clear,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn update_personal_channel_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<UpdatePersonalChannelRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UpdatePersonalChannel {
        channel_id: req.channel_id,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn translate_message_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<TranslateMessageRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::TranslateMessageText {
        chat_id: req.chat_id,
        message_id: req.message_id,
        text: req.text,
        to_lang: req.to_lang,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let translated = tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "translated_text": translated })))
}

async fn get_gift_catalog_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<GiftCatalogResponse>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::FetchGiftCatalog { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let res = tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(res))
}

async fn send_gift_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<SendGiftRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let gift_id_num = req
        .gift_id
        .as_deref()
        .and_then(|s| s.trim().parse::<i64>().ok());
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SendGift {
        peer_id: req.peer_id,
        gift_id: gift_id_num,
        premium_months: req.premium_months,
        message: req.message,
        hide_name: req.hide_name,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(15), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

fn build_interactive_auth_config(
    state: &SharedDaemonState,
) -> Result<crate::config::DaemonConfig, (StatusCode, String)> {
    let (data_dir, session_path) = {
        let acc = state.lock_accounts();
        let slot = acc.active_account();
        let (_, sess, _) = acc.paths_for(&slot.id);
        (acc.data_dir.clone(), sess)
    };
    let settings_proxy = {
        let proc = state.lock_processor();
        proc.settings()
            .network
            .proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let mut cfg = crate::config::DaemonConfig::from_env().map_err(|_| {
        (
            StatusCode::PRECONDITION_REQUIRED,
            "Не заданы TG_API_ID / TG_API_HASH. Откройте Настройки на экране входа.".to_string(),
        )
    })?;
    cfg.data_dir = data_dir;
    cfg.session_path = session_path;
    if let Some(proxy) = settings_proxy {
        cfg.proxy_url = Some(proxy);
    }
    Ok(cfg)
}

async fn auth_state_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Json<serde_json::Value> {
    let telegram_connected = state.telegram_connected.load(Ordering::Relaxed);
    let has_session = state.has_authorized_session();
    let auth_in_progress = state.auth_flow_active.load(Ordering::Relaxed);
    let has_api_credentials = state.has_api_credentials_cached.load(Ordering::Relaxed);
    let proxy_url = {
        let proc = state.lock_processor();
        proc.settings()
            .network
            .proxy_url
            .clone()
            .or_else(|| {
                crate::config::read_env_or_override("TG_PROXY_URL")
                    .filter(|s| !s.trim().is_empty())
            })
    };
    Json(serde_json::json!({
        "has_api_credentials": has_api_credentials,
        "has_session": has_session,
        "telegram_connected": telegram_connected,
        "needs_auth": !telegram_connected && (!has_api_credentials || !has_session || auth_in_progress),
        "proxy_url": proxy_url,
    }))
}

type AuthJsonErr = (StatusCode, Json<serde_json::Value>);

fn auth_err_json(
    status: StatusCode,
    code: Option<&str>,
    wait_seconds: Option<u32>,
    message: impl Into<String>,
) -> AuthJsonErr {
    (
        status,
        Json(serde_json::json!({
            "error": message.into(),
            "error_code": code,
            "wait_seconds": wait_seconds,
        })),
    )
}

fn auth_err_from_anyhow(default_status: StatusCode, err: anyhow::Error) -> AuthJsonErr {
    if let Some(rpc) = err.downcast_ref::<crate::mtproto::AuthRpcError>() {
        let status = if rpc.code.as_deref() == Some("FLOOD_WAIT") {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            default_status
        };
        return auth_err_json(
            status,
            rpc.code.as_deref(),
            rpc.wait_seconds,
            rpc.message.clone(),
        );
    }
    let msg = err.to_string();
    let (code, wait_secs, human) = crate::mtproto::classify_auth_rpc_error(&msg);
    let status = if code == Some("FLOOD_WAIT") {
        StatusCode::TOO_MANY_REQUESTS
    } else {
        default_status
    };
    auth_err_json(status, code, wait_secs, human)
}

async fn auth_config_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AuthConfigRequest>,
) -> Result<Json<serde_json::Value>, AuthJsonErr> {
    let data_dir = {
        let acc = state.lock_accounts();
        acc.data_dir.clone()
    };
    crate::config::save_env_credentials(
        &data_dir,
        req.api_id,
        req.api_hash.as_deref(),
        req.proxy_url.as_deref(),
    )
    .map_err(|e| {
        auth_err_json(
            StatusCode::BAD_REQUEST,
            Some("INVALID_API_CREDENTIALS"),
            None,
            e.to_string(),
        )
    })?;

    if let Some(proxy) = req.proxy_url {
        let trimmed = proxy.trim().to_string();
        let mut proc = state.lock_processor();
        let mut next = proc.settings().clone();
        next.network.proxy_url = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        let now_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let _ = proc.vault().save_settings(&next, now_ts);
        let _ = proc.reload_settings();
    }

    {
        let mut flow = state.auth_flow.lock().await;
        *flow = None;
    }
    state.auth_flow_active.store(false, Ordering::SeqCst);
    state.refresh_auth_flags();
    state.auth_notify.notify_waiters();

    let has_creds = state.has_api_credentials_cached.load(Ordering::Relaxed);
    let has_sess = state.has_authorized_session();
    let telegram_connected = state.telegram_connected.load(Ordering::Relaxed);
    let needs_auth = !telegram_connected && (!has_creds || !has_sess);

    let _ = state.events_tx.send(DaemonPushEvent::AuthStateChanged {
        needs_auth,
        has_api_credentials: has_creds,
    });

    Ok(Json(serde_json::json!({
        "ok": true,
        "has_api_credentials": has_creds,
        "has_session": has_sess,
        "needs_auth": needs_auth,
    })))
}

async fn ensure_auth_flow_session(
    state: &Arc<SharedDaemonState>,
    reset: bool,
) -> Result<(), AuthJsonErr> {
    let cfg = build_interactive_auth_config(state).map_err(|(st, msg)| {
        auth_err_json(st, Some("MISSING_API_CREDENTIALS"), None, msg)
    })?;
    let mut flow = state.auth_flow.lock().await;
    if reset || flow.is_none() {
        *flow = None;
        let session = crate::mtproto::InteractiveAuthSession::open(&cfg)
            .await
            .map_err(|e| {
                auth_err_json(
                    StatusCode::BAD_GATEWAY,
                    Some("TELEGRAM_CONNECT_FAILED"),
                    None,
                    format!("Ошибка подключения к Telegram: {e}"),
                )
            })?;
        *flow = Some(session);
        state.auth_flow_active.store(true, Ordering::SeqCst);
    }
    Ok(())
}

async fn run_qr_step_with_retry(
    state: &Arc<SharedDaemonState>,
) -> Result<crate::mtproto::AuthFlowPollResult, AuthJsonErr> {
    ensure_auth_flow_session(state, false).await?;
    let first_attempt = {
        let mut flow = state.auth_flow.lock().await;
        let sess = flow.as_mut().ok_or_else(|| {
            auth_err_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                Some("AUTH_SESSION_UNAVAILABLE"),
                None,
                "Auth session unavailable",
            )
        })?;
        sess.start_or_poll_qr().await
    };

    let res = match first_attempt {
        Ok(r) => r,
        Err(err) => {
            if err.downcast_ref::<crate::mtproto::AuthRpcError>().is_some() {
                return Err(auth_err_from_anyhow(StatusCode::BAD_GATEWAY, err));
            }
            // Transport drop: reset auth session once and retry
            ensure_auth_flow_session(state, true).await?;
            let mut flow = state.auth_flow.lock().await;
            let sess = flow.as_mut().ok_or_else(|| {
                auth_err_json(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Some("AUTH_SESSION_UNAVAILABLE"),
                    None,
                    "Auth session unavailable",
                )
            })?;
            sess.start_or_poll_qr()
                .await
                .map_err(|e| auth_err_from_anyhow(StatusCode::BAD_GATEWAY, e))?
        }
    };

    if res.state == "authorized" {
        let mut flow = state.auth_flow.lock().await;
        *flow = None;
        state.session_unauthorized.store(false, Ordering::SeqCst);
        state.auth_flow_active.store(false, Ordering::SeqCst);
        state
            .has_authorized_session_cached
            .store(true, Ordering::SeqCst);
        state.auth_notify.notify_waiters();
    }
    Ok(res)
}

async fn auth_qr_start_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<crate::mtproto::AuthFlowPollResult>, AuthJsonErr> {
    let res = run_qr_step_with_retry(&state).await?;
    Ok(Json(res))
}

async fn auth_qr_poll_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<crate::mtproto::AuthFlowPollResult>, AuthJsonErr> {
    let res = run_qr_step_with_retry(&state).await?;
    Ok(Json(res))
}

async fn auth_phone_code_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AuthPhoneRequest>,
) -> Result<Json<crate::mtproto::AuthFlowPollResult>, AuthJsonErr> {
    if req.phone.trim().is_empty() {
        return Err(auth_err_json(
            StatusCode::BAD_REQUEST,
            Some("PHONE_NUMBER_INVALID"),
            None,
            "Введите номер телефона",
        ));
    }
    ensure_auth_flow_session(&state, false).await?;
    let mut flow = state.auth_flow.lock().await;
    let sess = flow.as_mut().ok_or_else(|| {
        auth_err_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            Some("AUTH_SESSION_UNAVAILABLE"),
            None,
            "Auth session unavailable",
        )
    })?;
    let res = sess
        .request_phone_code(&req.phone)
        .await
        .map_err(|e| auth_err_from_anyhow(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(res))
}

async fn auth_phone_verify_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AuthCodeRequest>,
) -> Result<Json<crate::mtproto::AuthFlowPollResult>, AuthJsonErr> {
    let mut flow = state.auth_flow.lock().await;
    let sess = flow.as_mut().ok_or_else(|| {
        auth_err_json(
            StatusCode::BAD_REQUEST,
            Some("NO_PENDING_CODE"),
            None,
            "Сначала запросите код",
        )
    })?;
    let res = sess
        .verify_phone_code(&req.code)
        .await
        .map_err(|e| auth_err_from_anyhow(StatusCode::BAD_REQUEST, e))?;
    if res.state == "authorized" {
        *flow = None;
        state.session_unauthorized.store(false, Ordering::SeqCst);
        state.auth_flow_active.store(false, Ordering::SeqCst);
        state
            .has_authorized_session_cached
            .store(true, Ordering::SeqCst);
        state.auth_notify.notify_waiters();
    }
    Ok(Json(res))
}

async fn auth_password_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AuthPasswordRequest>,
) -> Result<Json<crate::mtproto::AuthFlowPollResult>, AuthJsonErr> {
    let mut flow = state.auth_flow.lock().await;
    let sess = flow.as_mut().ok_or_else(|| {
        auth_err_json(
            StatusCode::BAD_REQUEST,
            Some("AUTH_SESSION_EXPIRED"),
            None,
            "Сессия входа истекла, начните заново",
        )
    })?;
    let res = sess
        .verify_password(&req.password)
        .await
        .map_err(|e| auth_err_from_anyhow(StatusCode::BAD_REQUEST, e))?;
    if res.state == "authorized" {
        *flow = None;
        state.session_unauthorized.store(false, Ordering::SeqCst);
        state.auth_flow_active.store(false, Ordering::SeqCst);
        state
            .has_authorized_session_cached
            .store(true, Ordering::SeqCst);
        state.auth_notify.notify_waiters();
    }
    Ok(Json(res))
}

const CLEARABLE_CACHE_BUCKETS: &[(&str, &str)] = &[
    ("photos", "Фотографии"),
    ("videos", "Видео и кружки"),
    ("voice", "Голосовые сообщения"),
    ("media", "Прочий медиа-кэш"),
    ("docs", "Документы и стикеры"),
    ("doc_thumbs", "Превью стикеров и эмодзи"),
    ("avatars", "Аватары чатов и профилей"),
    ("thumbs", "Миниатюры медиа"),
    ("lottie", "Стикеры и эмодзи (TGS)"),
    ("webpages", "Превью ссылок"),
    ("stories", "Истории"),
    ("album_art", "Обложки музыки"),
    ("uploads", "Временные файлы загрузок"),
];

fn dir_stats_sync(path: &Path) -> (u64, u64) {
    if !path.exists() {
        return (0, 0);
    }
    if path.is_file() {
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        return (len, 1);
    }
    let mut total_bytes = 0u64;
    let mut total_files = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                total_bytes = total_bytes.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
                total_files = total_files.saturating_add(1);
            }
        }
    }
    (total_bytes, total_files)
}

fn copy_dir_recursive_sync(src: &Path, dst: &Path) -> std::io::Result<()> {
    if !src.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_recursive_sync(&entry.path(), &target)?;
        } else if ft.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn clear_cache_buckets_sync(data_dir: &Path, requested: &[String]) -> (u64, Vec<String>) {
    let cache_root = data_dir.join("cache");
    if !cache_root.exists() {
        return (0, Vec::new());
    }
    let Ok(canon_cache_root) = std::fs::canonicalize(&cache_root) else {
        return (0, Vec::new());
    };
    let mut freed = 0u64;
    let mut cleared = Vec::new();
    for (id, _) in CLEARABLE_CACHE_BUCKETS {
        if !requested.is_empty() && !requested.iter().any(|r| r == id) {
            continue;
        }
        let bucket = cache_root.join(id);
        if !bucket.exists() {
            continue;
        }
        let Ok(canon_bucket) = std::fs::canonicalize(&bucket) else {
            continue;
        };
        if !canon_bucket.starts_with(&canon_cache_root) || canon_bucket == canon_cache_root {
            continue;
        }
        let (bytes, _) = dir_stats_sync(&canon_bucket);
        if std::fs::remove_dir_all(&canon_bucket).is_ok() {
            let _ = std::fs::create_dir_all(&bucket);
            freed = freed.saturating_add(bytes);
            cleared.push((*id).to_string());
        }
    }
    (freed, cleared)
}

async fn auth_logout_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<LogoutRequest>,
) -> Result<Json<LogoutResponse>, (StatusCode, String)> {
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx.send(OutboundCommand::LogOut { reply: reply_tx }).await.is_ok() {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(4), reply_rx).await;
        }
    }

    *state.lock_outbound() = None;
    state.telegram_connected.store(false, Ordering::SeqCst);
    state.session_unauthorized.store(true, Ordering::SeqCst);
    state
        .has_authorized_session_cached
        .store(false, Ordering::SeqCst);
    state.auth_flow_active.store(false, Ordering::SeqCst);
    {
        let mut flow = state.auth_flow.lock().await;
        *flow = None;
    }

    {
        let proc = state.lock_processor();
        proc.vault().shrink_idle_memory_passive();
    }

    let (data_dir, db_path, session_path, media_root) = {
        let acc = state.lock_accounts();
        let active = acc.active_account();
        let (db, sess, media) = acc.paths_for(&active.id);
        (acc.data_dir.clone(), db, sess, media)
    };

    let archive_vault = req.archive_vault;
    let clear_cache = req.clear_cache;
    let (freed_bytes, archive_path) = tokio::task::spawn_blocking(move || {
        let mut archived_to: Option<String> = None;
        if archive_vault {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let arch_dir = data_dir.join(format!("vault_archive_{ts}"));
            if std::fs::create_dir_all(&arch_dir).is_ok() {
                for suffix in ["", "-wal", "-shm"] {
                    let src = PathBuf::from(format!("{}{}", db_path.display(), suffix));
                    if src.exists() {
                        if let Some(name) = src.file_name() {
                            let _ = std::fs::copy(&src, arch_dir.join(name));
                        }
                    }
                }
                let _ = copy_dir_recursive_sync(&media_root, &arch_dir.join("media_vault"));
                archived_to = Some(arch_dir.display().to_string());
            }
        }

        for suffix in ["", "-wal", "-shm"] {
            let s_file = PathBuf::from(format!("{}{}", session_path.display(), suffix));
            if s_file.exists() {
                let _ = std::fs::remove_file(&s_file);
            }
        }

        let freed = if clear_cache {
            let all_buckets: Vec<String> = CLEARABLE_CACHE_BUCKETS
                .iter()
                .map(|(k, _)| (*k).to_string())
                .collect();
            clear_cache_buckets_sync(&data_dir, &all_buckets).0
        } else {
            0
        };
        (freed, archived_to)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let has_creds = state.has_api_credentials_cached.load(Ordering::Relaxed);
    let _ = state.events_tx.send(DaemonPushEvent::ConnectionStatusChanged {
        telegram_connected: false,
    });
    let _ = state.events_tx.send(DaemonPushEvent::AuthStateChanged {
        needs_auth: true,
        has_api_credentials: has_creds,
    });
    state.auth_notify.notify_waiters();

    Ok(Json(LogoutResponse {
        ok: true,
        freed_bytes,
        archive_path,
    }))
}

async fn storage_stats_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<StorageStatsResponse>, StatusCode> {
    let (data_dir, db_path, media_root) = {
        let acc = state.lock_accounts();
        let active = acc.active_account();
        let (db, _, media) = acc.paths_for(&active.id);
        (acc.data_dir.clone(), db, media)
    };
    let stats = tokio::task::spawn_blocking(move || {
        let cache_root = data_dir.join("cache");
        let mut categories = Vec::new();
        let mut clearable_bytes = 0u64;
        for (id, label) in CLEARABLE_CACHE_BUCKETS {
            let (bytes, files_count) = dir_stats_sync(&cache_root.join(id));
            clearable_bytes = clearable_bytes.saturating_add(bytes);
            categories.push(StorageCategoryStat {
                id: (*id).to_string(),
                label: (*label).to_string(),
                bytes,
                files_count,
                clearable: true,
            });
        }

        let mut db_bytes = 0u64;
        let mut db_files = 0u64;
        for suffix in ["", "-wal", "-shm"] {
            let p = PathBuf::from(format!("{}{}", db_path.display(), suffix));
            let (b, f) = dir_stats_sync(&p);
            db_bytes = db_bytes.saturating_add(b);
            db_files = db_files.saturating_add(f);
        }
        let (mv_bytes, mv_files) = dir_stats_sync(&media_root);
        let vault_protected_bytes = db_bytes.saturating_add(mv_bytes);
        categories.push(StorageCategoryStat {
            id: "vault_db".to_string(),
            label: "База Сейфа удалёнок (SQLite)".to_string(),
            bytes: db_bytes,
            files_count: db_files,
            clearable: false,
        });
        categories.push(StorageCategoryStat {
            id: "media_vault".to_string(),
            label: "Сохранённые медиа Сейфа".to_string(),
            bytes: mv_bytes,
            files_count: mv_files,
            clearable: false,
        });

        StorageStatsResponse {
            total_bytes: clearable_bytes.saturating_add(vault_protected_bytes),
            clearable_bytes,
            vault_protected_bytes,
            categories,
        }
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(stats))
}

async fn storage_clear_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<StorageClearRequest>,
) -> Result<Json<StorageClearResponse>, StatusCode> {
    let data_dir = state.lock_accounts().data_dir.clone();
    let requested = req.categories;
    let (freed_bytes, cleared_categories) =
        tokio::task::spawn_blocking(move || clear_cache_buckets_sync(&data_dir, &requested))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(StorageClearResponse {
        ok: true,
        freed_bytes,
        cleared_categories,
    }))
}

#[derive(Deserialize)]
pub struct ChatsQuery {
    pub limit: Option<usize>,
}

async fn list_chats_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<ChatsQuery>,
) -> Result<Json<Vec<ChatRecord>>, StatusCode> {
    let limit = query.limit.unwrap_or(2000).min(5000);
    tokio::task::spawn_blocking(move || {
        let guard = state.lock_processor();
        guard.vault().list_chats(limit)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn mark_all_chats_read_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let (count, targets, allow_server_read) = {
        let mut guard = state.lock_processor();
        let allow_server_read = crate::interceptor::GhostPolicy::should_send_read_receipt(guard.settings());
        let targets: Vec<(i64, i32)> = if allow_server_read {
            guard
                .vault()
                .list_chats(500)
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.unread_count > 0)
                .map(|c| {
                    let max_id = c
                        .last_message_id
                        .and_then(|id| i32::try_from(id).ok())
                        .unwrap_or(0);
                    (c.chat_id, max_id)
                })
                .collect()
        } else {
            Vec::new()
        };
        let count = guard
            .vault_mut()
            .mark_all_chats_read()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        (count, targets, allow_server_read)
    };
    if allow_server_read && !targets.is_empty() {
        if let Some(tx) = state.clone_outbound() {
            tokio::spawn(async move {
                for (chat_id, max_id) in targets {
                    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                    if tx
                        .send(OutboundCommand::MarkChatRead {
                            chat_id,
                            max_id,
                            force: true,
                            reply: reply_tx,
                        })
                        .await
                        .is_err()
                    {
                        break;
                    }
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(4), reply_rx).await;
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                }
            });
        }
    }
    Ok(Json(serde_json::json!({ "marked_chats": count })))
}

async fn get_chat_metadata_handler(
    AxPath(chat_id): AxPath<i64>,
) -> Json<AccountMetadata> {
    let meta = estimate_account_creation(chat_id);
    Json(meta)
}

#[derive(Deserialize)]
pub struct MessagesQuery {
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub offset_id: Option<i64>,
    pub before_id: Option<i64>,
    pub after_id: Option<i64>,
    pub around_id: Option<i64>,
    pub refresh: Option<bool>,
}

async fn get_scroll_state_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<ChatScrollState>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let guard = st.lock_processor();
        guard.vault().get_chat_scroll_state(chat_id)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn put_scroll_state_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<SaveScrollStateRequest>,
) -> Result<Json<ChatScrollState>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let guard = st.lock_processor();
        guard.vault().save_chat_scroll_state(
            chat_id,
            req.anchor_message_id,
            req.anchor_offset_px,
            req.at_bottom,
            now,
        )
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn list_messages_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Query(query): Query<MessagesQuery>,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0);

    // Bidirectional anchor restore pagination branch (?around_id=...)
    if let Some(around_id) = query.around_id {
        let before_count = (limit / 2).max(12);
        let after_count = limit.saturating_sub(before_count).max(12);
        let st = Arc::clone(&state);
        let (mut rows, mut has_more_older, mut has_more_newer, missing_channel_meta) =
            tokio::task::spawn_blocking(move || {
                let guard = st.lock_processor();
                let (rows, older, newer) = guard
                    .vault()
                    .list_messages_around(chat_id, around_id, before_count, after_count)?;
                let missing_meta = guard
                    .vault()
                    .get_chat(chat_id)
                    .ok()
                    .flatten()
                    .is_some_and(|c| matches!(c.chat_type, tg_core::models::ChatType::Channel))
                    && rows.iter().any(|m| m.views.is_none());
                Ok::<_, tg_storage::StorageError>((rows, older, newer, missing_meta))
            })
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let contains_anchor = rows.iter().any(|m| m.message_id == around_id);
        if (!contains_anchor || (rows.len() < before_count && has_more_older) || missing_channel_meta)
            && state.telegram_connected.load(Ordering::SeqCst)
        {
            if let Some(tx) = state.clone_outbound() {
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                let cmd = OutboundCommand::FetchOlderHistory {
                    chat_id,
                    before_id: around_id.saturating_add(15),
                    limit: limit.max(40),
                    reply: reply_tx,
                };
                if tx.send(cmd).await.is_ok() {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await;
                    let guard = state.lock_processor();
                    if let Ok(updated) = guard
                        .vault()
                        .list_messages_around(chat_id, around_id, before_count, after_count)
                    {
                        rows = updated.0;
                        has_more_older = updated.1;
                        has_more_newer = updated.2;
                    }
                }
            }
        }

        return Ok(Json(MessagesPageResponse {
            messages: rows,
            has_more: has_more_older,
            has_more_older,
            has_more_newer,
        })
        .into_response());
    }

    // Forward pagination branch (?after_id=...)
    if let Some(after_id) = query.after_id {
        let st = Arc::clone(&state);
        let mut rows = tokio::task::spawn_blocking(move || {
            let guard = st.lock_processor();
            guard.vault().list_messages_after(chat_id, after_id, limit + 1)
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if rows.len() < limit && state.telegram_connected.load(Ordering::SeqCst) {
            if let Some(tx) = state.clone_outbound() {
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                let cmd = OutboundCommand::FetchChatHistory {
                    chat_id,
                    limit: limit.max(50),
                    offset_id: None,
                    reply: reply_tx,
                };
                if tx.send(cmd).await.is_ok() {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), reply_rx).await;
                    let guard = state.lock_processor();
                    if let Ok(updated) = guard
                        .vault()
                        .list_messages_after(chat_id, after_id, limit + 1)
                    {
                        rows = updated;
                    }
                }
            }
        }
        let has_more_newer = rows.len() > limit;
        if has_more_newer {
            rows.truncate(limit);
        }
        return Ok(Json(MessagesPageResponse {
            messages: rows,
            has_more: false,
            has_more_older: true,
            has_more_newer,
        })
        .into_response());
    }

    // Infinite scroll upward pagination branch (?before_id=...)
    if let Some(before_id) = query.before_id {
        let st = Arc::clone(&state);
        let mut rows = tokio::task::spawn_blocking(move || {
            let guard = st.lock_processor();
            guard
                .vault()
                .list_messages_before(chat_id, Some(before_id), limit + 1)
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let mut fetched_remote_count = 0usize;
        if rows.len() < limit && state.telegram_connected.load(Ordering::SeqCst) {
            if let Some(tx) = state.clone_outbound() {
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                let cmd = OutboundCommand::FetchOlderHistory {
                    chat_id,
                    before_id,
                    limit,
                    reply: reply_tx,
                };
                if tx.send(cmd).await.is_ok() {
                    if let Ok(Ok(Ok(fetched))) =
                        tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx).await
                    {
                        fetched_remote_count = fetched.len();
                        let guard = state.lock_processor();
                        rows = guard
                            .vault()
                            .list_messages_before(chat_id, Some(before_id), limit + 1)
                            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                    }
                }
            }
        }

        let has_more =
            rows.len() > limit || (rows.len() == limit && fetched_remote_count > 0);
        if rows.len() > limit {
            rows.truncate(limit);
        }
        rows.sort_by(|a, b| a.sent_at.cmp(&b.sent_at).then(a.message_id.cmp(&b.message_id)));

        return Ok(Json(MessagesPageResponse {
            messages: rows,
            has_more,
            has_more_older: has_more,
            has_more_newer: true,
        })
        .into_response());
    }

    let cursor_id = query.offset_id;
    let st = Arc::clone(&state);
    let local_messages = tokio::task::spawn_blocking(move || {
        let guard = st.lock_processor();
        if cursor_id.is_some() {
            guard.vault().list_messages_before(chat_id, cursor_id, limit)
        } else {
            guard.vault().list_messages(chat_id, limit, offset)
        }
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let should_fetch_remote = if let Some(_off_id) = cursor_id {
        local_messages.len() < limit
    } else if query.refresh == Some(false) {
        // Stage 1 (fast local snapshot): NEVER block UI for 6s when SQLite already has messages!
        offset == 0 && local_messages.is_empty()
    } else {
        offset == 0 && (local_messages.len() < 15 || query.refresh.unwrap_or(false))
    };

    if should_fetch_remote {
        let outbound_tx_opt = state.clone_outbound();
        if let Some(tx) = outbound_tx_opt {
            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            let cmd = OutboundCommand::FetchChatHistory {
                chat_id,
                limit: limit.max(40),
                offset_id: cursor_id.map(|id| id as i32),
                reply: reply_tx,
            };
            if tx.send(cmd).await.is_ok() {
                let wait_secs = if local_messages.is_empty() { 14 } else { 6 };
                if let Ok(Ok(Ok(fetched_count))) =
                    tokio::time::timeout(std::time::Duration::from_secs(wait_secs), reply_rx).await
                {
                    if fetched_count > 0 {
                        let guard = state.lock_processor();
                        let updated = if cursor_id.is_some() {
                            guard.vault().list_messages_before(chat_id, cursor_id, limit)
                        } else {
                            guard.vault().list_messages(chat_id, limit, offset)
                        };
                        return updated
                            .map(|msgs| Json(msgs).into_response())
                            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
                    }
                }
            }
        }
    }

    Ok(Json(local_messages).into_response())
}

async fn get_edits_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
) -> Result<Json<Vec<MessageEditRecord>>, StatusCode> {
    let guard = state.lock_processor();
    guard
        .vault()
        .get_edit_history(chat_id, message_id)
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn get_media_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
) -> Result<Json<Vec<MediaRecord>>, StatusCode> {
    let guard = state.lock_processor();
    guard
        .vault()
        .list_media_for_message(chat_id, message_id)
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[derive(Deserialize)]
struct BatchMediaRequest {
    chat_id: i64,
    message_ids: Vec<i64>,
}

async fn batch_media_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<BatchMediaRequest>,
) -> Result<Json<HashMap<i64, Vec<MediaRecord>>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let chat_id = req.chat_id;
    let ids: Vec<i64> = req.message_ids.into_iter().take(120).collect();
    tokio::task::spawn_blocking(move || {
        let guard = state.lock_processor();
        guard.vault().list_media_for_messages(chat_id, &ids)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

pub fn parse_byte_range(range_header: Option<&str>, total_len: u64) -> Result<Option<(u64, u64)>, StatusCode> {
    let Some(hdr) = range_header else {
        return Ok(None);
    };
    let Some(spec) = hdr.trim().strip_prefix("bytes=") else {
        return Err(StatusCode::RANGE_NOT_SATISFIABLE);
    };
    if total_len == 0 {
        return Err(StatusCode::RANGE_NOT_SATISFIABLE);
    }
    let first_range = spec.split(',').next().unwrap_or("").trim();
    let (start_str, end_str) = first_range
        .split_once('-')
        .ok_or(StatusCode::RANGE_NOT_SATISFIABLE)?;

    if start_str.is_empty() {
        let suffix: u64 = end_str
            .parse()
            .map_err(|_| StatusCode::RANGE_NOT_SATISFIABLE)?;
        if suffix == 0 {
            return Err(StatusCode::RANGE_NOT_SATISFIABLE);
        }
        let start = total_len.saturating_sub(suffix);
        return Ok(Some((start, total_len - 1)));
    }

    let start: u64 = start_str
        .parse()
        .map_err(|_| StatusCode::RANGE_NOT_SATISFIABLE)?;
    if start >= total_len {
        return Err(StatusCode::RANGE_NOT_SATISFIABLE);
    }
    let end = if end_str.is_empty() {
        total_len - 1
    } else {
        let parsed: u64 = end_str
            .parse()
            .map_err(|_| StatusCode::RANGE_NOT_SATISFIABLE)?;
        parsed.min(total_len - 1)
    };
    if start > end {
        return Err(StatusCode::RANGE_NOT_SATISFIABLE);
    }
    Ok(Some((start, end)))
}

const IMMUTABLE_CACHE_CONTROL: &str = "public, max-age=31536000, immutable";

fn is_active_content_mime(mime: &str) -> bool {
    let base = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let safe_inline = matches!(
        base.as_str(),
        "image/jpeg"
            | "image/jpg"
            | "image/png"
            | "image/webp"
            | "image/gif"
            | "video/mp4"
            | "video/webm"
            | "application/json"
            | "application/x-tgsticker"
            | "application/octet-stream"
    ) || base.starts_with("audio/");
    !safe_inline
}

async fn stream_file_with_range(
    path: &Path,
    allowed_roots: &[PathBuf],
    mime: &str,
    cache_control: &str,
    headers: &HeaderMap,
) -> Result<Response, StatusCode> {
    if allowed_roots.is_empty() {
        tracing::warn!("stream_file_with_range rejected: empty allowed_roots");
        return Err(StatusCode::FORBIDDEN);
    }
    let canonical_path = tokio::fs::canonicalize(path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    if !allowed_roots
        .iter()
        .any(|root| canonical_path.starts_with(root))
    {
        tracing::warn!("Path traversal attempt rejected: {}", path.display());
        return Err(StatusCode::FORBIDDEN);
    }

    let force_download = is_active_content_mime(mime);
    let safe_mime = if force_download {
        "application/octet-stream"
    } else {
        mime
    };

    let mut file = tokio::fs::File::open(&canonical_path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let meta = file
        .metadata()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total_len = meta.len();
    let mtime_tag = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| format!("{}-{}", d.as_secs(), d.subsec_nanos()))
        .unwrap_or_else(|| "0-0".to_string());
    let etag = format!("W/\"{total_len}-{mtime_tag}\"");

    let range_hdr = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    if range_hdr.is_none() {
        if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
            if inm.trim() == etag || inm.trim() == "*" {
                return Response::builder()
                    .status(StatusCode::NOT_MODIFIED)
                    .header(header::ETAG, &etag)
                    .header(header::CACHE_CONTROL, cache_control)
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                    .body(axum::body::Body::empty())
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
            }
        }
    }
    let parsed_range = match parse_byte_range(range_hdr, total_len) {
        Ok(r) => r,
        Err(status) => {
            return Response::builder()
                .status(status)
                .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
                .body(axum::body::Body::empty())
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let (status, start, end) = match parsed_range {
        Some((s, e)) => (StatusCode::PARTIAL_CONTENT, s, e),
        None => {
            if total_len == 0 {
                let mut empty_builder = Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, safe_mime)
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                    .header(header::CONTENT_LENGTH, "0")
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::ETAG, &etag)
                    .header(header::CACHE_CONTROL, cache_control);
                if force_download {
                    empty_builder = empty_builder.header(header::CONTENT_DISPOSITION, "attachment");
                }
                return empty_builder
                    .body(axum::body::Body::empty())
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
            }
            (StatusCode::OK, 0, total_len - 1)
        }
    };

    let content_len = end - start + 1;
    if start > 0 {
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }

    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(4);
    tokio::spawn(async move {
        let mut remaining = content_len;
        let mut buf = vec![0u8; 64 * 1024];
        while remaining > 0 {
            let max_read = (buf.len() as u64).min(remaining) as usize;
            match file.read(&mut buf[..max_read]).await {
                Ok(0) => break,
                Ok(n) => {
                    remaining -= n as u64;
                    if tx.send(Ok(buf[..n].to_vec())).await.is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    break;
                }
            }
        }
    });

    let body = axum::body::Body::from_stream(ReceiverStream::new(rx));
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, safe_mime)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::REFERRER_POLICY, "no-referrer")
        .header(header::CONTENT_LENGTH, content_len.to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, cache_control);

    if force_download {
        builder = builder.header(header::CONTENT_DISPOSITION, "attachment");
    }

    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total_len}"),
        );
    }

    builder
        .body(body)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn effective_media_mime(kind: Option<MediaKind>, mime: Option<&str>, path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let m = mime.unwrap_or("").trim().to_ascii_lowercase();
    if !m.is_empty() && m != "application/octet-stream" {
        return m;
    }

    match (kind, ext.as_str()) {
        (_, "mp4") | (Some(MediaKind::RoundVideo), _) | (Some(MediaKind::Video), _) => {
            if ext == "webm" {
                "video/webm".to_string()
            } else {
                "video/mp4".to_string()
            }
        }
        (_, "webm") => "video/webm".to_string(),
        (_, "tgs") => "application/x-tgsticker".to_string(),
        (_, "webp") => "image/webp".to_string(),
        (_, "jpg" | "jpeg") | (Some(MediaKind::Photo), _) => "image/jpeg".to_string(),
        (_, "png") => "image/png".to_string(),
        (_, "gif") => "image/gif".to_string(),
        (_, "wav") => "audio/wav".to_string(),
        (_, "ogg" | "opus") | (Some(MediaKind::Voice), _) => "audio/ogg".to_string(),
        (_, "mp3") | (Some(MediaKind::Audio), _) => "audio/mpeg".to_string(),
        (_, "m4a") => "audio/mp4".to_string(),
        _ => "application/octet-stream".to_string(),
    }
}

async fn serve_media_bytes_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(media_id): AxPath<i64>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let (_, _, allowed_roots) = state.media_roots_snapshot();
    let record = {
        let guard = state.lock_processor();
        guard
            .vault()
            .get_media_by_id(media_id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?
    };

    let path = PathBuf::from(&record.local_path);
    let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    let mime = effective_media_mime(Some(record.kind), record.mime_type.as_deref(), &path);

    stream_file_with_range(
        &path,
        &allowed_roots,
        &mime,
        IMMUTABLE_CACHE_CONTROL,
        &headers,
    )
    .await
}

#[derive(Deserialize, Default)]
pub struct AvatarSizeQuery {
    pub size: Option<String>,
}

async fn serve_avatar_impl(
    state: Arc<SharedDaemonState>,
    chat_id: i64,
    requested_photo_id: Option<i64>,
    size_query: Option<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let size_norm = tg_core::normalize_avatar_size(size_query.as_deref().unwrap_or("small"));
    let big = size_norm == "big";
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    // STEP 1 (0 ms): read SQLite photo_id briefly under lock, then run FS probes outside the mutex!
    let (cache_root, media_root, allowed_roots) = state.media_roots_snapshot();
    let (effective_photo_id, no_avatar_cached) = {
        let guard = state.lock_processor();
        let v = guard.vault();
        let pid = requested_photo_id.or_else(|| {
            v.get_peer_photo(chat_id)
                .ok()
                .flatten()
                .and_then(|(pid, _)| pid)
        });
        let no_av = if requested_photo_id.is_none() {
            v.has_recent_no_avatar(chat_id, 1800, now)
        } else {
            false
        };
        (pid, no_av)
    };
    let size_owned = size_norm.to_string();
    let cached_path = tokio::task::spawn_blocking(move || {
        effective_photo_id
            .and_then(|pid| {
                tg_storage::vault::find_cached_avatar_by_photo_in_root(
                    &cache_root,
                    chat_id,
                    pid,
                    &size_owned,
                )
            })
            .or_else(|| {
                if requested_photo_id.is_none() && !big {
                    tg_storage::vault::find_cached_avatar_fallback_in_root(
                        &cache_root,
                        &media_root,
                        chat_id,
                    )
                } else {
                    None
                }
            })
    })
    .await
    .ok()
    .flatten();
    let no_avatar_cached = cached_path.is_none() && no_avatar_cached;

    if let Some(avatar_path) = cached_path {
        let mime = effective_media_mime(Some(MediaKind::Photo), None, &avatar_path);
        return stream_file_with_range(
            &avatar_path,
            &allowed_roots,
            &mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    if no_avatar_cached {
        return Err(StatusCode::NOT_FOUND);
    }

    // STEP 2: coalesced MTProto download & atomic write to data/cache/avatars/{prefix}/{peer_id}_{photo_id}_{size}.jpg
    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadAvatar {
                chat_id,
                photo_id: requested_photo_id,
                big,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some(path)))) =
                tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await
            {
                if tokio::fs::metadata(&path).await.map(|m| m.len() > 0).unwrap_or(false) {
                    let mime = effective_media_mime(Some(MediaKind::Photo), None, &path);
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &mime,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}

async fn get_chat_avatar_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Query(query): Query<AvatarSizeQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    serve_avatar_impl(state, chat_id, None, query.size, headers).await
}

async fn get_chat_avatar_by_photo_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((peer_id, photo_id)): AxPath<(i64, i64)>,
    Query(query): Query<AvatarSizeQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    serve_avatar_impl(state, peer_id, Some(photo_id), query.size, headers).await
}

async fn get_profile_avatar_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<AvatarSizeQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let me_user_id = {
        let accounts = state.lock_accounts();
        accounts.active_account().user_id.unwrap_or(0)
    };

    if me_user_id == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    let current_photo_id = {
        let proc = state.lock_processor();
        proc.vault()
            .get_chat(me_user_id)
            .ok()
            .flatten()
            .and_then(|c| c.photo_id)
    };

    serve_avatar_impl(state, me_user_id, current_photo_id, query.size, headers).await
}

fn find_cached_account_avatar(
    cache_root: &Path,
    media_root: &Path,
    uid: i64,
    want_big: bool,
) -> Option<PathBuf> {
    let prefix = tg_core::cache_avatar_prefix(uid);
    let sharded_dir = cache_root.join("avatars").join(&prefix);
    let primary_suffix = if want_big { "_big.jpg" } else { "_small.jpg" };
    let fallback_suffix = if want_big { "_small.jpg" } else { "_big.jpg" };
    let uid_prefix = format!("{uid}_");

    let pick_newest = |dir: &Path, name_prefix: &str, name_suffix: &str| -> Option<PathBuf> {
        let entries = std::fs::read_dir(dir).ok()?;
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.starts_with(name_prefix) || !fname.ends_with(name_suffix) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() == 0 {
                continue;
            }
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(prev_t, _)| mtime > *prev_t) {
                best = Some((mtime, path));
            }
        }
        best.map(|(_, p)| p)
    };

    if sharded_dir.is_dir() {
        if let Some(p) = pick_newest(&sharded_dir, &uid_prefix, primary_suffix) {
            return Some(p);
        }
        if let Some(p) = pick_newest(&sharded_dir, &uid_prefix, fallback_suffix) {
            return Some(p);
        }
    }

    let avatars_dir = cache_root.join("avatars");
    if avatars_dir.is_dir() {
        let p_prefix = format!("p_{uid}_");
        let p_primary = if want_big { "_hd.jpg" } else { "_sm.jpg" };
        let p_fallback = if want_big { "_sm.jpg" } else { "_hd.jpg" };
        if let Some(p) = pick_newest(&avatars_dir, &p_prefix, p_primary) {
            return Some(p);
        }
        if let Some(p) = pick_newest(&avatars_dir, &p_prefix, p_fallback) {
            return Some(p);
        }
    }

    for cand in [
        avatars_dir.join(format!("{uid}.jpg")),
        media_root.join("avatars").join(format!("{uid}.jpg")),
    ] {
        if let Ok(meta) = std::fs::metadata(&cand) {
            if meta.is_file() && meta.len() > 0 {
                return Some(cand);
            }
        }
    }

    None
}

async fn get_account_avatar_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(id): AxPath<String>,
    Query(query): Query<AvatarSizeQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if !crate::accounts::is_valid_account_id(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }

    let (slot, db_path, media_root) = {
        let accounts = state.lock_accounts();
        let slot = accounts
            .list_accounts()
            .into_iter()
            .find(|a| a.id == id)
            .ok_or(StatusCode::NOT_FOUND)?;
        let (db_path, _, media_root) = accounts.paths_for(&id);
        (slot, db_path, media_root)
    };

    if slot.is_active {
        return get_profile_avatar_handler(State(state), Query(query), headers).await;
    }

    let uid = slot.user_id.ok_or(StatusCode::NOT_FOUND)?;
    if uid == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    let want_big = query.size.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("big"));
    let base_dir = db_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| media_root.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from(".")));
    let cache_root = base_dir.join("cache");
    let mut allowed_roots = Vec::new();
    for root in [&cache_root, &media_root] {
        if let Ok(c) = std::fs::canonicalize(root) {
            allowed_roots.push(c);
        } else {
            allowed_roots.push(root.clone());
        }
    }

    let cache_clone = cache_root.clone();
    let media_clone = media_root.clone();
    let found = tokio::task::spawn_blocking(move || {
        find_cached_account_avatar(&cache_clone, &media_clone, uid, want_big)
    })
    .await
    .ok()
    .flatten();

    let Some(avatar_path) = found else {
        return Err(StatusCode::NOT_FOUND);
    };
    let mime = effective_media_mime(Some(MediaKind::Photo), None, &avatar_path);
    stream_file_with_range(
        &avatar_path,
        &allowed_roots,
        &mime,
        IMMUTABLE_CACHE_CONTROL,
        &headers,
    )
    .await
}

async fn upload_profile_avatar_handler(
    State(state): State<Arc<SharedDaemonState>>,
    body: Bytes,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if body.is_empty() || body.len() > 16 * 1024 * 1024 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let Some((_mime, ext)) = sniff_wallpaper_image(&body) else {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    };

    let tmp_dir = {
        let guard = state.lock_processor();
        guard.vault().cache_root().join("uploads")
    };
    tokio::fs::create_dir_all(&tmp_dir)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let tmp_path = tmp_dir.join(format!("avatar_{}.{ext}", uuid::Uuid::new_v4().simple()));
    tokio::fs::write(&tmp_path, &body)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let outbound_tx_opt = state.clone_outbound();
    let mut new_photo_id: Option<String> = None;
    let mut delivered = false;
    let mut dispatched = false;
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::UploadProfilePhoto {
                file_path: tmp_path.clone(),
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            dispatched = true;
            if let Ok(Ok(Ok(pid_opt))) =
                tokio::time::timeout(std::time::Duration::from_secs(30), reply_rx).await
            {
                new_photo_id = pid_opt;
                delivered = true;
            }
        }
    }
    if !dispatched {
        let _ = tokio::fs::remove_file(&tmp_path).await;
    }

    if !delivered {
        return Err(StatusCode::BAD_GATEWAY);
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "photo_id_str": new_photo_id,
    })))
}

async fn get_message_media_bytes_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    // STEP 1 (0 ms): serve immediately from data/cache/ or legacy media_files without holding lock_processor during FS stat
    let (cache_root, _media_root, allowed_roots) = state.media_roots_snapshot();
    let existing_media = {
        let guard = state.lock_processor();
        guard
            .vault()
            .list_media_for_message(chat_id, message_id)
            .unwrap_or_default()
    };
    let cached_direct = tokio::task::spawn_blocking(move || {
        tg_storage::vault::find_cached_message_media_in_root(&cache_root, chat_id, message_id)
    })
    .await
    .ok()
    .flatten();

    if let Some((p, kind_opt)) = cached_direct {
        let rec_mime = existing_media.first().and_then(|r| r.mime_type.as_deref());
        let mime = effective_media_mime(kind_opt, rec_mime, &p);
        return stream_file_with_range(
            &p,
            &allowed_roots,
            &mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    for rec in existing_media {
        let p = PathBuf::from(&rec.local_path);
        let len = tokio::fs::metadata(&p).await.map(|m| m.len()).unwrap_or(0);
        if len > 0 {
            let mime = effective_media_mime(Some(rec.kind), rec.mime_type.as_deref(), &p);
            return stream_file_with_range(
                &p,
                &allowed_roots,
                &mime,
                IMMUTABLE_CACHE_CONTROL,
                &headers,
            )
            .await;
        }
    }

    // STEP 2: coalesced MTProto download
    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadMessageMedia {
                chat_id,
                message_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some((path, mime))))) =
                tokio::time::timeout(std::time::Duration::from_secs(35), reply_rx).await
            {
                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                if len > 0 {
                    let effective = effective_media_mime(None, Some(&mime), &path);
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &effective,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}

async fn get_message_thumb_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    // STEP 1 (0 ms): serve cached thumbnail or full cached photo immediately from disk (FS probes off mutex!)
    let (cache_root, media_root, allowed_roots) = state.media_roots_snapshot();
    let existing_media = {
        let guard = state.lock_processor();
        guard
            .vault()
            .list_media_for_message(chat_id, message_id)
            .unwrap_or_default()
    };
    let (thumb_hit, media_hit) = tokio::task::spawn_blocking(move || {
        (
            tg_storage::vault::find_cached_message_thumb_in_root(
                &cache_root,
                &media_root,
                chat_id,
                message_id,
            ),
            tg_storage::vault::find_cached_message_media_in_root(
                &cache_root,
                chat_id,
                message_id,
            ),
        )
    })
    .await
    .unwrap_or((None, None));

    if let Some(thumb_path) = thumb_hit {
        let mime = effective_media_mime(Some(MediaKind::Photo), None, &thumb_path);
        return stream_file_with_range(
            &thumb_path,
            &allowed_roots,
            &mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    if let Some((p, Some(MediaKind::Photo))) = media_hit {
        let mime = effective_media_mime(Some(MediaKind::Photo), None, &p);
        return stream_file_with_range(
            &p,
            &allowed_roots,
            &mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    for rec in existing_media {
        if matches!(rec.kind, MediaKind::Photo) {
            let p = PathBuf::from(&rec.local_path);
            if tokio::fs::metadata(&p)
                .await
                .map(|m| m.len() > 0)
                .unwrap_or(false)
            {
                let mime = effective_media_mime(Some(rec.kind), rec.mime_type.as_deref(), &p);
                return stream_file_with_range(
                    &p,
                    &allowed_roots,
                    &mime,
                    IMMUTABLE_CACHE_CONTROL,
                    &headers,
                )
                .await;
            }
        }
    }

    // STEP 2: Lazy download thumbnail from MTProto
    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadMessageThumb {
                chat_id,
                message_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some(path)))) =
                tokio::time::timeout(std::time::Duration::from_secs(16), reply_rx).await
            {
                if tokio::fs::metadata(&path)
                    .await
                    .map(|m| m.len() > 0)
                    .unwrap_or(false)
                {
                    let mime = effective_media_mime(Some(MediaKind::Photo), None, &path);
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &mime,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}

async fn serve_document_bytes_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(document_id): AxPath<i64>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let (cache_root, media_root, allowed_roots) = state.media_roots_snapshot();
    let cached_doc = tokio::task::spawn_blocking(move || {
        tg_storage::vault::find_cached_document_in_root(&cache_root, &media_root, document_id)
    })
    .await
    .ok()
    .flatten();

    if let Some((candidate, mime)) = cached_doc {
        return stream_file_with_range(
            &candidate,
            &allowed_roots,
            mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadDocument {
                document_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some((path, mime))))) =
                tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await
            {
                if tokio::fs::metadata(&path).await.map(|m| m.len() > 0).unwrap_or(false) {
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &mime,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}

async fn serve_document_thumb_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(document_id): AxPath<i64>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let (cache_root, media_root, allowed_roots) = state.media_roots_snapshot();
    let (cached_thumb, cached_doc) = tokio::task::spawn_blocking(move || {
        (
            tg_storage::vault::find_cached_document_thumb_in_root(
                &cache_root,
                &media_root,
                document_id,
            ),
            tg_storage::vault::find_cached_document_in_root(
                &cache_root,
                &media_root,
                document_id,
            ),
        )
    })
    .await
    .unwrap_or((None, None));

    if let Some((candidate, mime)) = cached_thumb {
        return stream_file_with_range(
            &candidate,
            &allowed_roots,
            mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    if let Some((candidate, mime)) = cached_doc {
        if mime.starts_with("image/") {
            return stream_file_with_range(
                &candidate,
                &allowed_roots,
                mime,
                IMMUTABLE_CACHE_CONTROL,
                &headers,
            )
            .await;
        }
    }

    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadDocumentThumb {
                document_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some((path, mime))))) =
                tokio::time::timeout(std::time::Duration::from_secs(16), reply_rx).await
            {
                if tokio::fs::metadata(&path).await.map(|m| m.len() > 0).unwrap_or(false) {
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &mime,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}

async fn serve_lottie_json_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(document_id): AxPath<i64>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let (cache_root, media_root, allowed_roots) = state.media_roots_snapshot();
    let (cr1, mr1) = (cache_root.clone(), media_root.clone());
    let (unpacked_path, cached_doc) = tokio::task::spawn_blocking(move || {
        (
            tg_storage::vault::find_or_unpack_lottie_json_in_root(&cr1, &mr1, document_id),
            tg_storage::vault::find_cached_document_in_root(&cr1, &mr1, document_id),
        )
    })
    .await
    .unwrap_or((None, None));

    if let Some(json_path) = unpacked_path {
        return stream_file_with_range(
            &json_path,
            &allowed_roots,
            "application/json",
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    if let Some((raw_path, mime)) = cached_doc {
        return stream_file_with_range(
            &raw_path,
            &allowed_roots,
            mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadDocument {
                document_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some((path, mime))))) =
                tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await
            {
                let (cr2, mr2) = (cache_root.clone(), media_root.clone());
                let unpacked_after = tokio::task::spawn_blocking(move || {
                    tg_storage::vault::find_or_unpack_lottie_json_in_root(&cr2, &mr2, document_id)
                })
                .await
                .ok()
                .flatten();
                if let Some(json_path) = unpacked_after {
                    return stream_file_with_range(
                        &json_path,
                        &allowed_roots,
                        "application/json",
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
                if tokio::fs::metadata(&path).await.map(|m| m.len() > 0).unwrap_or(false) {
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &mime,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}

async fn get_available_reactions_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<AvailableReactionsResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let cached = {
        let guard = state.lock_processor();
        guard
            .vault()
            .get_available_reactions()
            .ok()
            .flatten()
    };

    if let Some((hash, mut reactions, updated_at)) = cached {
        if !reactions.is_empty() {
            for r in &mut reactions {
                if r.static_icon_url.is_none() {
                    r.static_icon_url = r.static_icon_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
                if r.appear_url.is_none() {
                    r.appear_url = r.appear_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
                if r.select_url.is_none() {
                    r.select_url = r.select_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
                if r.activate_url.is_none() {
                    r.activate_url = r.activate_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
                if r.effect_url.is_none() {
                    r.effect_url = r.effect_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
                if r.center_icon_url.is_none() {
                    r.center_icon_url = r.center_icon_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
                if r.around_url.is_none() {
                    r.around_url = r.around_doc_id.map(|id| format!("/api/lottie/{id}"));
                }
            }
            if now.saturating_sub(updated_at) >= 21_600 {
                if let Some(tx) = state.clone_outbound() {
                    tokio::spawn(async move {
                        let (reply_tx, _reply_rx) = tokio::sync::oneshot::channel();
                        let _ = tx
                            .send(OutboundCommand::FetchAvailableReactions {
                                hash,
                                reply: reply_tx,
                            })
                            .await;
                    });
                }
            }
            return Ok(Json(AvailableReactionsResponse { hash, reactions }));
        }
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchAvailableReactions {
                hash: 0,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(resp))) =
                tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await
            {
                return Ok(Json(resp));
            }
        }
    }

    Ok(Json(AvailableReactionsResponse::default()))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub chat_id: Option<i64>,
    pub include_deleted: Option<bool>,
    pub limit: Option<usize>,
}

async fn search_messages_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<SearchHit>>, StatusCode> {
    let q = query.q.unwrap_or_default();
    let include_deleted = query.include_deleted.unwrap_or(true);
    let limit = query.limit.unwrap_or(30).clamp(1, 200);
    let chat_id = query.chat_id;

    tokio::task::spawn_blocking(move || {
        let guard = state.lock_processor();
        guard
            .vault()
            .search_messages(&q, chat_id, include_deleted, limit)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn get_settings_handler(State(state): State<Arc<SharedDaemonState>>) -> Json<MirageSettings> {
    let guard = state.lock_processor();
    let mut settings = guard.settings().clone();
    settings.privacy.passcode_hash = None;
    settings.privacy.passcode_salt = None;
    Json(settings)
}

async fn update_settings_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(mut new_settings): Json<MirageSettings>,
) -> Result<Json<MirageSettings>, StatusCode> {
    if let Some(ref p) = new_settings.network.proxy_url {
        if crate::config::validate_proxy_url(p).is_err() {
            return Err(StatusCode::BAD_REQUEST);
        }
    }

    let (proxy_changed, hide_online_changed, new_hide_online) = {
        let mut guard = state.lock_processor();
        let prev_proxy = guard
            .settings()
            .network
            .proxy_url
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let prev_hide_online = !crate::interceptor::GhostPolicy::should_send_online(guard.settings());
        // Passcode and custom sound paths can ONLY be changed via dedicated upload/passcode routes
        new_settings.privacy.passcode_enabled = guard.settings().privacy.passcode_enabled;
        new_settings.privacy.passcode_hash = guard.settings().privacy.passcode_hash.clone();
        new_settings.privacy.passcode_salt = guard.settings().privacy.passcode_salt.clone();
        new_settings.advanced.custom_notification_sound =
            guard.settings().advanced.custom_notification_sound.clone();
        new_settings.advanced.custom_notification_sound_name = guard
            .settings()
            .advanced
            .custom_notification_sound_name
            .clone();
        new_settings.advanced.custom_call_ringtone =
            guard.settings().advanced.custom_call_ringtone.clone();
        new_settings.advanced.custom_call_ringtone_name =
            guard.settings().advanced.custom_call_ringtone_name.clone();
        new_settings.advanced.notification_sound_volume =
            new_settings.advanced.notification_sound_volume.min(100);
        new_settings.advanced.call_ringtone_volume =
            new_settings.advanced.call_ringtone_volume.min(100);
        new_settings.advanced.notification_mode =
            new_settings.advanced.normalized_notification_mode().to_string();
        let dedupe_ids = |ids: &mut Vec<i64>| {
            let mut seen = HashSet::with_capacity(ids.len().min(5000));
            ids.retain(|id| seen.len() < 5000 && seen.insert(*id));
        };
        dedupe_ids(&mut new_settings.advanced.notification_whitelist_ids);
        dedupe_ids(&mut new_settings.advanced.notification_muted_ids);

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        guard
            .vault_mut()
            .save_settings(&new_settings, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        guard
            .reload_settings()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let next_proxy = guard
            .settings()
            .network
            .proxy_url
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let next_hide_online = !crate::interceptor::GhostPolicy::should_send_online(guard.settings());
        (
            prev_proxy != next_proxy,
            prev_hide_online != next_hide_online,
            next_hide_online,
        )
    };

    let mut sanitized = new_settings.clone();
    sanitized.privacy.passcode_hash = None;
    sanitized.privacy.passcode_salt = None;

    state.notify_tray_settings(&sanitized);
    let _ = state
        .events_tx
        .send(DaemonPushEvent::SettingsUpdated(sanitized.clone()));
    if proxy_changed {
        if let Some(tx) = state.clone_outbound() {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                tx.send(OutboundCommand::Reconnect),
            )
            .await;
        }
        state.auth_notify.notify_waiters();
    }
    if hide_online_changed {
        if let Some(tx) = state.clone_outbound() {
            let want_offline =
                new_hide_online || state.active_sse_clients.load(Ordering::Relaxed) == 0;
            let (reply_tx, _reply_rx) = tokio::sync::oneshot::channel();
            let _ = tx
                .send(OutboundCommand::UpdateOnlineStatus {
                    offline: want_offline,
                    reply: reply_tx,
                })
                .await;
        }
    }
    Ok(Json(sanitized))
}

async fn trim_ram_handler(State(state): State<Arc<SharedDaemonState>>) -> Json<TrimRamResponse> {
    if state.has_active_calls.load(Ordering::Acquire) {
        let ws = crate::memory::get_working_set_bytes();
        return Json(TrimRamResponse {
            before_bytes: ws,
            after_bytes: ws,
            trimmed: false,
        });
    }
    let resp = tokio::task::spawn_blocking(move || {
        {
            let guard = state.lock_processor();
            guard.vault().shrink_idle_memory();
        }
        crate::memory::trim_working_set()
    })
    .await
    .unwrap_or_else(|_| {
        let ws = crate::memory::get_working_set_bytes();
        TrimRamResponse {
            before_bytes: ws,
            after_bytes: ws,
            trimmed: false,
        }
    });
    Json(resp)
}

struct TrackedSseStream<S> {
    inner: S,
    state: Arc<SharedDaemonState>,
}

impl<S> Drop for TrackedSseStream<S> {
    fn drop(&mut self) {
        self.state
            .active_sse_clients
            .fetch_sub(1, Ordering::Relaxed);
    }
}

impl<S: tokio_stream::Stream + Unpin> tokio_stream::Stream for TrackedSseStream<S> {
    type Item = S::Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.inner).poll_next(cx)
    }
}

async fn events_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    const MAX_SSE_CLIENTS: usize = 24;
    let prev = state.active_sse_clients.fetch_add(1, Ordering::Relaxed);
    if prev >= MAX_SSE_CLIENTS {
        state.active_sse_clients.fetch_sub(1, Ordering::Relaxed);
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let rx = state.events_tx.subscribe();
    let sse_state = state.clone();
    let inner = BroadcastStream::new(rx).filter_map(move |msg| {
        let locked = sse_state.is_locked.load(Ordering::Relaxed);
        match msg {
            Ok(event) => {
                if locked
                    && !matches!(
                        event,
                        DaemonPushEvent::AccountSwitched(_) | DaemonPushEvent::AuthStateChanged { .. }
                    )
                {
                    return None;
                }
                match serde_json::to_string(&event) {
                    Ok(json) => Some(Ok(Event::default().data(json))),
                    Err(_) => None,
                }
            }
            Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(n)) => {
                if locked {
                    return None;
                }
                tracing::warn!("SSE broadcast lagged by {n} events; notifying client to resync");
                let ev = DaemonPushEvent::ResyncRequired { lagged: n };
                serde_json::to_string(&ev)
                    .ok()
                    .map(|json| Ok(Event::default().data(json)))
            }
        }
    });
    let stream = TrackedSseStream {
        inner,
        state: state.clone(),
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

// Multi-account handlers
async fn list_accounts_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Json<Vec<AccountSlot>> {
    let guard = state.lock_accounts();
    Json(guard.list_accounts())
}

async fn add_account_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AddAccountRequest>,
) -> Result<Json<AccountSlot>, StatusCode> {
    let slot = {
        let mut guard = state.lock_accounts();
        guard.add_account(req).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    };

    let (db_path, _, media_root) = {
        let guard = state.lock_accounts();
        guard.paths_for(&slot.id)
    };
    tokio::task::spawn_blocking(move || tg_storage::Vault::open(&db_path, &media_root))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(slot))
}

async fn activate_account_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<AccountSlot>, StatusCode> {
    if !crate::accounts::is_valid_account_id(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let _switch_guard = state.account_switch_lock.lock().await;

    // Validate account exists BEFORE tearing down active calls / collector
    {
        let guard = state.lock_accounts();
        if !guard.accounts.iter().any(|a| a.id == id) {
            return Err(StatusCode::NOT_FOUND);
        }
    }

    // 1. Atomically discard any active call on the previous account BEFORE switching Vault/MTProto
    state.discard_active_calls_before_switch().await;

    // 2. Bump account epoch & cancel active MTProto collector BEFORE mutating Vault
    state.bump_account_generation();
    let old_outbound = state.lock_outbound().take();
    if let Some(tx) = old_outbound {
        let _ = tx.try_send(OutboundCommand::Reconnect);
    }
    state.cancel_active_collector();
    state.reset_account_scoped_state().await;

    let slot = {
        let mut guard = state.lock_accounts();
        guard
            .activate_account(&id)
            .map_err(|_| StatusCode::NOT_FOUND)?
    };

    let (db_path, _, media_root) = {
        let guard = state.lock_accounts();
        guard.paths_for(&id)
    };

    let max_auto = {
        let guard = state.lock_processor();
        guard.max_auto_media_bytes()
    };

    let new_processor = tokio::task::spawn_blocking(move || -> anyhow::Result<EventProcessor> {
        let vault = tg_storage::Vault::open(&db_path, &media_root)?;
        Ok(EventProcessor::new(vault, max_auto)?)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let new_is_locked = new_processor.settings().privacy.passcode_enabled;
    let new_settings = new_processor.settings().clone();

    {
        let mut proc_guard = state.lock_processor();
        state.refresh_media_roots_from_vault(new_processor.vault());
        *proc_guard = new_processor;
    }
    state.is_locked.store(new_is_locked, Ordering::SeqCst);
    state.session_unauthorized.store(false, Ordering::SeqCst);
    state.telegram_connected.store(false, Ordering::SeqCst);
    state.refresh_auth_flags();
    state.notify_tray_settings(&new_settings);
    let has_sess = state.has_authorized_session();
    let has_creds = state.has_api_credentials_cached.load(Ordering::Relaxed);

    let _ = state
        .events_tx
        .send(DaemonPushEvent::AccountSwitched(slot.clone()));
    let _ = state.events_tx.send(DaemonPushEvent::AuthStateChanged {
        needs_auth: !has_creds || !has_sess,
        has_api_credentials: has_creds,
    });
    state.auth_notify.notify_waiters();
    state.reconnect_notify.notify_waiters();

    Ok(Json(slot))
}

async fn update_account_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(id): AxPath<String>,
    Json(req): Json<UpdateAccountRequest>,
) -> Result<Json<AccountSlot>, StatusCode> {
    if !crate::accounts::is_valid_account_id(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut guard = state.lock_accounts();
    guard
        .update_account(&id, req)
        .map(Json)
        .map_err(|_| StatusCode::BAD_REQUEST)
}

async fn remove_account_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(id): AxPath<String>,
) -> Result<StatusCode, StatusCode> {
    if !crate::accounts::is_valid_account_id(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let _switch_guard = state.account_switch_lock.lock().await;

    // Validate removable BEFORE tearing down active calls / collector
    let is_removing_active = {
        let guard = state.lock_accounts();
        if guard.accounts.len() <= 1 || !guard.accounts.iter().any(|a| a.id == id) {
            return Err(StatusCode::BAD_REQUEST);
        }
        guard.active_account().id == id
    };

    if is_removing_active {
        state.discard_active_calls_before_switch().await;
        state.bump_account_generation();
        let old_outbound = state.lock_outbound().take();
        if let Some(tx) = old_outbound {
            let _ = tx.try_send(OutboundCommand::Reconnect);
        }
        state.cancel_active_collector();
        state.reset_account_scoped_state().await;
    }

    let (removed, switched_slot) = {
        let mut guard = state.lock_accounts();
        let prev_active_id = guard.active_account().id;
        let removed = guard
            .remove_account_entry(&id)
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        let next_active = guard.active_account();
        let switched = if removed && prev_active_id != next_active.id {
            let paths = guard.paths_for(&next_active.id);
            Some((next_active, paths.0, paths.2))
        } else {
            None
        };
        (removed, switched)
    };
    state
        .connected_accounts
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&id);

    if let Some((slot, db_path, media_root)) = switched_slot {
        let max_auto = {
            let guard = state.lock_processor();
            guard.max_auto_media_bytes()
        };
        let new_processor = tokio::task::spawn_blocking(move || -> anyhow::Result<EventProcessor> {
            let vault = tg_storage::Vault::open(&db_path, &media_root)?;
            Ok(EventProcessor::new(vault, max_auto)?)
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let new_is_locked = new_processor.settings().privacy.passcode_enabled;
        let new_settings = new_processor.settings().clone();
        {
            let mut proc_guard = state.lock_processor();
            state.refresh_media_roots_from_vault(new_processor.vault());
            *proc_guard = new_processor;
        }
        state.is_locked.store(new_is_locked, Ordering::SeqCst);
        state.session_unauthorized.store(false, Ordering::SeqCst);
        state.telegram_connected.store(false, Ordering::SeqCst);
        state.refresh_auth_flags();
        state.notify_tray_settings(&new_settings);
        let has_sess = state.has_authorized_session();
        let has_creds = state.has_api_credentials_cached.load(Ordering::Relaxed);
        let _ = state
            .events_tx
            .send(DaemonPushEvent::AccountSwitched(slot));
        let _ = state.events_tx.send(DaemonPushEvent::AuthStateChanged {
            needs_auth: !has_creds || !has_sess,
            has_api_credentials: has_creds,
        });
        state.auth_notify.notify_waiters();
        state.reconnect_notify.notify_waiters();
    } else if removed {
        state.refresh_auth_flags();
    }

    if removed {
        let state_cl = state.clone();
        let id_cl = id.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let acc = state_cl.lock_accounts();
            acc.cleanup_removed_account_dir(&id_cl);
        })
        .await;
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

async fn get_profile_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Json<AccountProfile> {
    let active = {
        let guard = state.lock_accounts();
        guard.active_account()
    };

    let (is_local_prem, user_id, photo_id_str, avatar_stripped_thumb, emoji_status_doc_id_str) = {
        let guard = state.lock_processor();
        if let Some(uid) = active.user_id {
            let peer_photo = guard.vault().get_peer_photo(uid).ok().flatten();
            let self_chat = guard.vault().get_chat(uid).ok().flatten();
            let pid_opt = peer_photo
                .as_ref()
                .and_then(|(pid, _)| *pid)
                .or_else(|| self_chat.as_ref().and_then(|c| c.photo_id));
            let thumb_opt = peer_photo
                .and_then(|(_, raw)| {
                    raw.and_then(|bytes| {
                        if bytes.starts_with(b"data:") {
                            String::from_utf8(bytes).ok()
                        } else {
                            tg_core::stripped_thumb_to_data_uri(&bytes)
                        }
                    })
                })
                .or_else(|| self_chat.as_ref().and_then(|c| c.avatar_stripped_thumb.clone()));
            let emoji_doc = if active.is_premium {
                self_chat.and_then(|c| c.emoji_status_doc_id_str)
            } else {
                None
            };
            (
                guard.settings().theme.local_telegram_premium,
                uid,
                pid_opt.map(|id| id.to_string()),
                thumb_opt,
                emoji_doc,
            )
        } else {
            (
                guard.settings().theme.local_telegram_premium,
                0,
                None,
                None,
                None,
            )
        }
    };

    let meta = estimate_account_creation(user_id);

    let dc_id = active.dc_id.unwrap_or(2);
    Json(AccountProfile {
        account_id: active.id,
        user_id,
        full_name: active.display_name,
        username: active.username,
        phone_masked: active.phone_masked,
        bio: if state.telegram_connected.load(Ordering::Relaxed) {
            None
        } else {
            Some("Локальный режим Mirage Vault".to_string())
        },
        dc_id,
        dc_label: Some(crate::mtproto::dc_location_label(dc_id)),
        is_premium: active.is_premium,
        local_premium_enabled: is_local_prem,
        estimated_created: meta.estimated_created,
        saved_messages_chat_id: user_id,
        photo_id_str,
        avatar_stripped_thumb,
        emoji_status_doc_id_str,
        profile_backdrop: None,
    })
}

// Folders handlers
async fn list_folders_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<Vec<ChatFolderRecord>>, StatusCode> {
    let guard = state.lock_processor();
    guard
        .vault()
        .list_folders()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn upsert_folder_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(folder): Json<ChatFolderRecord>,
) -> Result<Json<ChatFolderRecord>, StatusCode> {
    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    let max_folders: usize = if is_premium { 30 } else { 10 };
    {
        let guard = state.lock_processor();
        let existing = guard.vault().list_folders().unwrap_or_default();
        let is_new = !existing.iter().any(|f| f.id == folder.id);
        if is_new && existing.len() >= max_folders {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::UpsertDialogFilter {
                folder: folder.clone(),
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
                Ok(Ok(Ok(_))) => {}
                Ok(Ok(Err(e))) => {
                    let msg = e.to_string();
                    if msg.contains("PREMIUM_ACCOUNT_REQUIRED") || msg.contains("FILTERS_TOO_MUCH") {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    if !state.allow_offline_mock_delivery.load(Ordering::Relaxed) {
                        return Err(StatusCode::BAD_GATEWAY);
                    }
                }
                _ if !state.allow_offline_mock_delivery.load(Ordering::Relaxed) => {
                    return Err(StatusCode::GATEWAY_TIMEOUT);
                }
                _ => {}
            }
        }
    }

    {
        let guard = state.lock_processor();
        guard
            .vault()
            .upsert_folder(&folder)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }

    let all = {
        let guard = state.lock_processor();
        guard.vault().list_folders().unwrap_or_default()
    };
    let _ = state.events_tx.send(DaemonPushEvent::FoldersUpdated(all));

    Ok(Json(folder))
}

async fn delete_folder_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(id): AxPath<i32>,
) -> Result<StatusCode, StatusCode> {
    let deleted = {
        let guard = state.lock_processor();
        guard
            .vault()
            .delete_folder(id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    };

    if deleted {
        if let Some(tx) = state.clone_outbound() {
            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            if tx
                .send(OutboundCommand::DeleteDialogFilter {
                    folder_id: id,
                    reply: reply_tx,
                })
                .await
                .is_ok()
            {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await;
            }
        }
    }

    let all = {
        let guard = state.lock_processor();
        guard.vault().list_folders().unwrap_or_default()
    };
    let _ = state.events_tx.send(DaemonPushEvent::FoldersUpdated(all));

    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

// Security & Sessions handlers
async fn list_sessions_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Json<Vec<ActiveSessionRecord>> {
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchAuthorizations { reply: reply_tx })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(sessions))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                return Json(sessions);
            }
        }
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let current = ActiveSessionRecord {
        hash: 0,
        hash_str: "0".to_string(),
        device_model: std::env::consts::OS.to_string(),
        platform: std::env::consts::ARCH.to_string(),
        system_version: "Local Session".to_string(),
        app_name: format!("{} v{}", tg_core::APP_NAME, tg_core::CORE_VERSION),
        ip: "127.0.0.1".to_string(),
        country: "Local".to_string(),
        current: true,
        date_active: now,
    };

    Json(vec![current])
}

async fn terminate_session_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(hash_str): AxPath<String>,
) -> Result<StatusCode, StatusCode> {
    let hash = hash_str.parse::<i64>().map_err(|_| StatusCode::BAD_REQUEST)?;
    if hash == 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::ResetAuthorization {
                hash,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            match tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await {
                Ok(Ok(Ok(true))) => return Ok(StatusCode::NO_CONTENT),
                _ => return Err(StatusCode::BAD_GATEWAY),
            }
        }
    }
    Err(StatusCode::SERVICE_UNAVAILABLE)
}

async fn terminate_all_other_sessions_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::TerminateAllOtherSessions { reply: reply_tx })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let ok = tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx)
        .await
        .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(Json(serde_json::json!({ "ok": ok })))
}

async fn get_lock_status_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Json<LockStatusResponse> {
    let guard = state.lock_processor();
    let passcode_enabled = guard.settings().privacy.passcode_enabled;
    let locked = state.is_locked.load(Ordering::SeqCst);
    Json(LockStatusResponse {
        passcode_enabled,
        locked,
    })
}

async fn set_passcode_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<SetPasscodeRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if req.current_passcode.as_deref().is_some_and(|s| s.len() > 256)
        || req.new_passcode.as_deref().is_some_and(|s| s.len() > 256)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let _verify_guard = state
        .passcode_verify_lock
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let now_inst = std::time::Instant::now();
    {
        let rl = state
            .passcode_rate_limit
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if rl.check_locked(now_inst).is_some() {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
    }

    let current_check = {
        let guard = state.lock_processor();
        let priv_cfg = &guard.settings().privacy;
        if priv_cfg.passcode_enabled {
            Some((
                priv_cfg.passcode_salt.clone().unwrap_or_default(),
                priv_cfg.passcode_hash.clone().unwrap_or_default(),
            ))
        } else {
            None
        }
    };

    if let Some((salt, expected)) = current_check {
        let attempt = req.current_passcode.clone().unwrap_or_default();
        let ok = tokio::task::spawn_blocking(move || verify_passcode(&attempt, &salt, &expected))
            .await
            .unwrap_or(false);
        if !ok {
            let delay = {
                let mut rl = state
                    .passcode_rate_limit
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                rl.record_failure(std::time::Instant::now())
            };
            if !delay.is_zero() {
                tokio::time::sleep(delay.min(std::time::Duration::from_millis(500))).await;
            }
            return Err(StatusCode::FORBIDDEN);
        }
    }

    {
        let mut rl = state
            .passcode_rate_limit
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        rl.reset();
    }

    let new_passcode_opt = req.new_passcode.clone();
    let computed_hash = if let Some(ref new_code) = new_passcode_opt {
        if new_code.trim().is_empty() {
            return Err(StatusCode::BAD_REQUEST);
        }
        let code_clone = new_code.clone();
        let salt = uuid::Uuid::new_v4().to_string();
        let salt_clone = salt.clone();
        let hash = tokio::task::spawn_blocking(move || hash_passcode(&code_clone, &salt_clone))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Some((salt, hash))
    } else {
        None
    };

    let sanitized = {
        let mut guard = state.lock_processor();
        let mut new_settings = guard.settings().clone();
        if let Some((salt, hash)) = computed_hash {
            new_settings.privacy.passcode_enabled = true;
            new_settings.privacy.passcode_salt = Some(salt);
            new_settings.privacy.passcode_hash = Some(hash);
            state.is_locked.store(false, Ordering::SeqCst);
        } else {
            new_settings.privacy.passcode_enabled = false;
            new_settings.privacy.passcode_salt = None;
            new_settings.privacy.passcode_hash = None;
            state.is_locked.store(false, Ordering::SeqCst);
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        guard
            .vault_mut()
            .save_settings(&new_settings, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        guard
            .reload_settings()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let mut sanitized = new_settings;
        sanitized.privacy.passcode_hash = None;
        sanitized.privacy.passcode_salt = None;
        sanitized
    };

    let _ = state
        .events_tx
        .send(DaemonPushEvent::SettingsUpdated(sanitized));

    Ok(Json(serde_json::json!({ "success": true })))
}

async fn unlock_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<UnlockRequest>,
) -> Result<StatusCode, StatusCode> {
    if req.passcode.len() > 256 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let _verify_guard = state
        .passcode_verify_lock
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let now_inst = std::time::Instant::now();
    {
        let rl = state
            .passcode_rate_limit
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if rl.check_locked(now_inst).is_some() {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
    }

    let check_data = {
        let guard = state.lock_processor();
        let priv_cfg = &guard.settings().privacy;

        if !priv_cfg.passcode_enabled {
            state.is_locked.store(false, Ordering::SeqCst);
            return Ok(StatusCode::OK);
        }

        (
            priv_cfg.passcode_salt.clone().unwrap_or_default(),
            priv_cfg.passcode_hash.clone().unwrap_or_default(),
        )
    };

    let attempt = req.passcode.clone();
    let (salt_cl, expected_cl) = (check_data.0.clone(), check_data.1.clone());
    let valid = tokio::task::spawn_blocking(move || verify_passcode(&attempt, &salt_cl, &expected_cl))
        .await
        .unwrap_or(false);

    if valid {
        {
            let mut rl = state
                .passcode_rate_limit
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            rl.reset();
        }
        if needs_passcode_rehash(&check_data.1) {
            let code_cl = req.passcode;
            let new_salt = uuid::Uuid::new_v4().to_string();
            let new_salt_cl = new_salt.clone();
            if let Ok(new_hash) =
                tokio::task::spawn_blocking(move || hash_passcode(&code_cl, &new_salt_cl)).await
            {
                let mut guard = state.lock_processor();
                let mut next = guard.settings().clone();
                next.privacy.passcode_salt = Some(new_salt);
                next.privacy.passcode_hash = Some(new_hash);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                let _ = guard.vault_mut().save_settings(&next, now);
                let _ = guard.reload_settings();
            }
        }
        state.is_locked.store(false, Ordering::SeqCst);
        Ok(StatusCode::OK)
    } else {
        let delay = {
            let mut rl = state
                .passcode_rate_limit
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            rl.record_failure(std::time::Instant::now())
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay.min(std::time::Duration::from_millis(500))).await;
        }
        Err(StatusCode::FORBIDDEN)
    }
}

async fn lock_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<StatusCode, StatusCode> {
    let guard = state.lock_processor();
    if guard.settings().privacy.passcode_enabled {
        state.is_locked.store(true, Ordering::SeqCst);
        Ok(StatusCode::OK)
    } else {
        Err(StatusCode::BAD_REQUEST)
    }
}

#[cfg(test)]
pub fn generate_demo_wav(track_id: &str) -> Vec<u8> {
    let sample_rate = 22050u32;
    let duration_secs = 3.5f32;
    let total_samples = (sample_rate as f32 * duration_secs) as usize;
    let data_len = (total_samples * 2) as u32;
    let file_size = 36 + data_len;

    let mut wav = Vec::with_capacity((44 + data_len) as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());

    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());

    let base_freq = if track_id.contains("profile") { 261.63 } else { 220.0 };
    let f1 = base_freq;
    let f2 = base_freq * 1.2599;
    let f3 = base_freq * 1.4983;
    let f4 = base_freq * 1.8877;

    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        let attack = (t / 0.15).min(1.0);
        let decay = (-t * 0.75).exp();
        let env = attack * decay;

        let tone = (
            (2.0 * std::f32::consts::PI * f1 * t).sin()
            + 0.8 * (2.0 * std::f32::consts::PI * f2 * t).sin()
            + 0.6 * (2.0 * std::f32::consts::PI * f3 * t).sin()
            + 0.4 * (2.0 * std::f32::consts::PI * f4 * t).sin()
        ) * 0.25 * env;

        let sample_val = (tone * 28000.0).clamp(-32767.0, 32767.0) as i16;
        wav.extend_from_slice(&sample_val.to_le_bytes());
    }

    wav
}

#[cfg(test)]
pub fn build_demo_sticker_catalog(effective_premium: bool) -> StickerCatalogResponse {
    use tg_core::models::StickerItem;
    let mk_sticker = |id: i64, emoji: &str, pack: &str, format: &str, is_premium: bool| StickerItem {
        document_id: id,
        document_id_str: id.to_string(),
        emoji: emoji.to_string(),
        pack_title: pack.to_string(),
        pack_short_name: None,
        format: format.to_string(),
        is_premium,
        preview_url: None,
        full_url: None,
        text_color: false,
    };
    let mk_gif = |id: i64, title: &str| GifItem {
        document_id: id,
        document_id_str: id.to_string(),
        title: title.to_string(),
        mime_type: "video/mp4".to_string(),
        preview_url: None,
    };
    StickerCatalogResponse {
        stickers: vec![
            mk_sticker(51001, "🔥", "Mirage Liquid Glass", "webp", false),
            mk_sticker(51002, "💎", "Mirage Liquid Glass", "webp", true),
            mk_sticker(51003, "✨", "Mirage Liquid Glass", "webp", false),
            mk_sticker(51004, "🚀", "Mirage Liquid Glass", "tgs", false),
            mk_sticker(51005, "🍸", "Mirage Liquid Glass", "webm", true),
            mk_sticker(51006, "❤️", "Mirage Liquid Glass", "webp", false),
        ],
        custom_emojis: vec![
            mk_sticker(5432101, "💎", "Liquid Premium Emojis", "emoji", true),
            mk_sticker(5432102, "🔥", "Liquid Premium Emojis", "emoji", true),
            mk_sticker(5432103, "⚡", "Liquid Premium Emojis", "emoji", true),
            mk_sticker(5432104, "🌟", "Liquid Premium Emojis", "emoji", true),
            mk_sticker(5432105, "🧊", "Liquid Premium Emojis", "emoji", true),
            mk_sticker(5432106, "🦄", "Liquid Premium Emojis", "emoji", true),
        ],
        gifs: vec![
            mk_gif(61001, "Liquid Waves"),
            mk_gif(61002, "Glass Sphere"),
            mk_gif(61003, "Neon Pulse"),
            mk_gif(61004, "Cyber Rain"),
        ],
        effective_premium,
    }
}

#[cfg(test)]
pub fn build_demo_profile_showcase() -> ProfileShowcaseResponse {
    let profile_music = Some(MusicTrack {
        id: "profile_saved_music_1".to_string(),
        title: "Mirage Ambient (Liquid Glass)".to_string(),
        artist: "Mirage Audio".to_string(),
        duration_secs: 4,
        url: "/api/audio/demo-track/profile".to_string(),
        cover_url: None,
        chat_id: None,
        message_id: None,
        is_profile_track: true,
        size_bytes: Some(128_000),
    });

    let gifts = vec![
        StarGiftRecord {
            id: 8001,
            title: "Cosmic Star".to_string(),
            emoji: "⭐".to_string(),
            stars_cost: 50,
            is_unique: true,
            unique_number: Some(142),
            backdrop_color: "#433159".to_string(),
            backdrop_center_color: Some("#6F4C8C".to_string()),
            backdrop_edge_color: Some("#2D1D3D".to_string()),
            backdrop_pattern_color: Some("#E5B4FF".to_string()),
            backdrop_text_color: Some("#FFFFFF".to_string()),
            model_name: Some("Nebula Glass".to_string()),
            model_rarity_permille: Some(30),
            pattern_name: Some("Constellation".to_string()),
            pattern_rarity_permille: Some(5),
            backdrop_name: Some("Grape Violet".to_string()),
            backdrop_rarity_permille: Some(15),
            availability_issued: Some(1420),
            availability_total: Some(5000),
            from_name: Some("Алиса".to_string()),
            received_at: 1700000000,
            saved_to_profile: true,
            ..Default::default()
        },
        StarGiftRecord {
            id: 8002,
            title: "Liquid Diamond".to_string(),
            emoji: "💎".to_string(),
            stars_cost: 100,
            is_unique: false,
            unique_number: None,
            backdrop_color: "#14253d".to_string(),
            from_name: Some("Durov".to_string()),
            received_at: 1700500000,
            saved_to_profile: true,
            ..Default::default()
        },
        StarGiftRecord {
            id: 8003,
            title: "Neon Cocktail".to_string(),
            emoji: "🍸".to_string(),
            stars_cost: 25,
            is_unique: true,
            unique_number: Some(777),
            backdrop_color: "#2d1633".to_string(),
            from_name: Some("Lead Engineer".to_string()),
            received_at: 1701000000,
            saved_to_profile: true,
            ..Default::default()
        },
        StarGiftRecord {
            id: 8004,
            title: "Golden Trophy".to_string(),
            emoji: "🏆".to_string(),
            stars_cost: 250,
            is_unique: false,
            unique_number: None,
            backdrop_color: "#2e2512".to_string(),
            from_name: None,
            received_at: 1701500000,
            saved_to_profile: false,
            ..Default::default()
        },
    ];

    let tracks = vec![
        MusicTrack {
            id: "profile_saved_music_1".to_string(),
            title: "Mirage Ambient (Liquid Glass)".to_string(),
            artist: "Mirage Audio".to_string(),
            duration_secs: 4,
            url: "/api/audio/demo-track/profile".to_string(),
            cover_url: None,
            chat_id: None,
            message_id: None,
            is_profile_track: true,
            size_bytes: Some(128_000),
        },
        MusicTrack {
            id: "track_demo_synthwave".to_string(),
            title: "Cyberpunk Rain".to_string(),
            artist: "Synthwave Lab".to_string(),
            duration_secs: 4,
            url: "/api/audio/demo-track/synthwave".to_string(),
            cover_url: None,
            chat_id: Some(7770001),
            message_id: Some(101),
            is_profile_track: false,
            size_bytes: Some(256_000),
        },
    ];

    ProfileShowcaseResponse {
        profile_music,
        gifts,
        tracks,
        bio: None,
        profile_backdrop: None,
        name_color: None,
    }
}

async fn send_message_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<SendMessageRequest>,
) -> Result<Json<SendMessageResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    let has_custom_emoji_req = req
        .custom_emoji_ids
        .as_ref()
        .is_some_and(|ids| !ids.is_empty())
        || req.text.contains("tg://emoji?id=");
    if has_custom_emoji_req && !is_premium {
        return Err(StatusCode::FORBIDDEN);
    }

    let mut final_text = req.text.clone();
    let used_local_premium_fallback = false;
    if is_premium {
        if let Some(custom_ids) = &req.custom_emoji_ids {
            for doc_id in custom_ids {
                let tag = format!("tg://emoji?id={doc_id}");
                if !final_text.contains(&tag) {
                    let encoded = tg_core::premium::encode_local_premium_emoji("✨", *doc_id);
                    if final_text.trim().is_empty() {
                        final_text = encoded;
                    } else {
                        final_text.push(' ');
                        final_text.push_str(&encoded);
                    }
                }
            }
        }
    }

    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    // Try sending over live outbound MTProto channel (wait up to 10s if VPN/reconnect is completing)
    let outbound_tx_opt = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await;
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::SendText {
            chat_id,
            text: final_text.clone(),
            reply_to_msg_id: req.reply_to_msg_id,
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await {
                Ok(Ok(Ok(msg_record))) => {
                    return Ok(Json(SendMessageResponse {
                        message: msg_record,
                        delivered_to_telegram: true,
                        used_local_premium_fallback,
                    }));
                }
                Ok(Ok(Err(e))) if !allow_mock => {
                    let em = e.to_string();
                    tracing::warn!("SendText failed for chat {chat_id}: {em}");
                    if em.contains("FLOOD_WAIT") {
                        return Err(StatusCode::TOO_MANY_REQUESTS);
                    }
                    if em.contains("PREMIUM_ACCOUNT_REQUIRED") || em.contains("CHAT_WRITE_FORBIDDEN") {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    return Err(StatusCode::BAD_GATEWAY);
                }
                Err(_) if !allow_mock => {
                    tracing::warn!("SendText timed out after 20s for chat {chat_id}");
                    return Err(StatusCode::GATEWAY_TIMEOUT);
                }
                Ok(Err(_)) if !allow_mock => {
                    return Err(StatusCode::SERVICE_UNAVAILABLE);
                }
                _ => {}
            }
        } else if !allow_mock {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    } else if !allow_mock {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    // Fallback: local delivery into Vault
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let msg_id = {
        let mut proc = state.lock_processor();
        let existing = proc
            .vault_mut()
            .list_messages(chat_id, 1, 0)
            .unwrap_or_default();
        let max_id = existing.first().map(|m| m.message_id).unwrap_or(0);
        if max_id > 0 {
            max_id + 1
        } else {
            (now % 100_000_000) * 10 + 1
        }
    };

    let (active_user_id, active_name) = {
        let acc_guard = state.lock_accounts();
        let active = acc_guard.active_account();
        (active.user_id, active.display_name.clone())
    };

    let (media_kind, media_file_name) = if let Some(doc_id) = req.sticker_document_id {
        (Some(MediaKind::Sticker), Some(format!("sticker_{}.webp", doc_id)))
    } else {
        (None, None)
    };

    let msg_record = MessageRecord {
        chat_id,
        message_id: msg_id,
        sender_id: active_user_id.or(Some(7770001)),
        sender_name: Some(active_name),
        text: final_text,
        reply_to_msg_id: req.reply_to_msg_id,
        sent_at: now,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: req.sticker_document_id.is_some(),
        media_kind,
        media_file_name,
        ..Default::default()
    };

    {
        let mut proc = state.lock_processor();
        let _ = proc.handle_event(crate::interceptor::IncomingEvent::NewMessage(
            msg_record.clone(),
        ));
    }
    let _ = state
        .events_tx
        .send(DaemonPushEvent::NewMessage(msg_record.clone()));

    Ok(Json(SendMessageResponse {
        message: msg_record,
        delivered_to_telegram: false,
        used_local_premium_fallback,
    }))
}

async fn audio_denoise_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<AudioDenoiseRequest>,
) -> Result<Json<AudioDenoiseResponse>, (StatusCode, String)> {
    let raw_b64 = req.wav_base64.trim();
    if raw_b64.len() > 14 * 1024 * 1024 {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Audio payload exceeds maximum 10 MB".to_string()));
    }

    use base64::prelude::*;
    let wav_bytes = BASE64_STANDARD
        .decode(raw_b64)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid base64 audio: {e}")))?;

    if wav_bytes.len() > 10 * 1024 * 1024 {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Decoded WAV exceeds maximum 10 MB".to_string()));
    }

    let level = req.level.unwrap_or_else(|| {
        let guard = state.lock_processor();
        guard.settings().audio.rnnoise_level
    });

    let (denoised_wav, stats) = tokio::task::spawn_blocking(move || {
        tg_audio::denoise_wav_bytes(&wav_bytes, level)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Audio denoise worker panicked: {e}")))?
    .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("Audio denoise failed: {e}")))?;

    let wav_base64 = BASE64_STANDARD.encode(&denoised_wav);

    Ok(Json(AudioDenoiseResponse {
        wav_base64,
        frames_processed: stats.frames_processed,
        input_rms: stats.input_rms,
        output_rms: stats.output_rms,
        avg_vad_prob: stats.avg_vad_prob,
    }))
}

fn extract_wav_pcm16_samples(wav_bytes: &[u8]) -> Vec<i16> {
    if wav_bytes.len() < 12 || &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Vec::new();
    }
    let mut pos = 12usize;
    while pos + 8 <= wav_bytes.len() {
        let id = &wav_bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            wav_bytes[pos + 4],
            wav_bytes[pos + 5],
            wav_bytes[pos + 6],
            wav_bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        if id == b"data" {
            let data_end = data_start.saturating_add(size).min(wav_bytes.len());
            let slice = &wav_bytes[data_start..data_end];
            return slice
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect();
        }
        let padded = size.saturating_add(size & 1);
        match data_start.checked_add(padded) {
            Some(next) if next > pos => pos = next,
            _ => break,
        }
    }
    Vec::new()
}

fn resolve_ffmpeg_executable() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local = dir.join(bin_name);
            if local.is_file() {
                return Some(local);
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.as_os_str().is_empty() || dir == Path::new(".") {
                continue;
            }
            let cand = dir.join(bin_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

async fn transcode_wav_to_ogg_opus(wav_bytes: Vec<u8>) -> Option<Vec<u8>> {
    use tokio::io::AsyncWriteExt as _;
    let ffmpeg_exe = resolve_ffmpeg_executable()?;
    let mut cmd = tokio::process::Command::new(ffmpeg_exe);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "wav",
        "-i",
        "pipe:0",
        "-c:a",
        "libopus",
        "-b:a",
        "32k",
        "-vbr",
        "on",
        "-application",
        "voip",
        "-f",
        "ogg",
        "pipe:1",
    ])
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true);

    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd.spawn().ok()?;
    let stdin_task = child.stdin.take().map(|mut stdin| {
        tokio::spawn(async move {
            let _ = stdin.write_all(&wav_bytes).await;
            let _ = stdin.shutdown().await;
        })
    });

    let output = tokio::time::timeout(std::time::Duration::from_secs(30), child.wait_with_output())
        .await;
    if let Some(t) = stdin_task {
        t.abort();
    }
    let output = output.ok()?.ok()?;
    if output.status.success() && output.stdout.starts_with(b"OggS") {
        Some(output.stdout)
    } else {
        None
    }
}

async fn send_voice_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<SendVoiceRequest>,
) -> Result<Json<SendMessageResponse>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }

    use base64::prelude::*;
    let mut waveform_5bit: Option<Vec<u8>> = req
        .waveform_5bit_base64
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|b64| BASE64_STANDARD.decode(b64).ok())
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= 256);

    let (voice_bytes, ext, mime_type) = if let Some(ogg_b64) = req
        .ogg_base64
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if ogg_b64.len() > 14 * 1024 * 1024 {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "Audio payload exceeds maximum 10 MB".to_string(),
            ));
        }
        let ogg_bytes = BASE64_STANDARD
            .decode(ogg_b64)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid ogg base64: {e}")))?;
        if ogg_bytes.len() > 10 * 1024 * 1024 {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "Decoded OGG exceeds maximum 10 MB".to_string(),
            ));
        }
        if !ogg_bytes.starts_with(b"OggS") {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "Payload is not a valid OGG container".to_string(),
            ));
        }
        (ogg_bytes, "ogg", "audio/ogg")
    } else {
        let raw_b64 = req.wav_base64.trim();
        if raw_b64.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                "Missing ogg_base64 or wav_base64 payload".to_string(),
            ));
        }
        if raw_b64.len() > 14 * 1024 * 1024 {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "Audio payload exceeds maximum 10 MB".to_string(),
            ));
        }

        let wav_bytes = BASE64_STANDARD
            .decode(raw_b64)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid base64: {e}")))?;

        if wav_bytes.len() > 10 * 1024 * 1024 {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "Decoded WAV exceeds maximum 10 MB".to_string(),
            ));
        }

        let rnnoise_level = {
            let guard = state.lock_processor();
            guard.settings().audio.rnnoise_level
        };

        let (denoised_wav, _stats) = tokio::task::spawn_blocking(move || {
            tg_audio::denoise_wav_bytes(&wav_bytes, rnnoise_level)
        })
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Audio denoise worker panicked: {e}"),
            )
        })?
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("Audio denoise failed: {e}")))?;

        if waveform_5bit.is_none() {
            let pcm = extract_wav_pcm16_samples(&denoised_wav);
            if !pcm.is_empty() {
                let bars = tg_core::compute_waveform_from_pcm16(&pcm, 63);
                waveform_5bit = Some(tg_core::encode_waveform_5bit(&bars));
            }
        }

        let transcoded = transcode_wav_to_ogg_opus(denoised_wav.clone()).await;

        if let Some(ogg_bytes) = transcoded {
            (ogg_bytes, "ogg", "audio/ogg")
        } else {
            (denoised_wav, "wav", "audio/wav")
        }
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let msg_id = {
        let mut proc = state.lock_processor();
        let existing = proc
            .vault_mut()
            .list_messages(chat_id, 1, 0)
            .unwrap_or_default();
        let max_id = existing.first().map(|m| m.message_id).unwrap_or(0);
        if max_id > 0 {
            max_id + 1
        } else {
            (now % 100_000_000) * 10 + 1
        }
    };

    let media_record = {
        let guard = state.lock_processor();
        guard
            .vault()
            .save_media_bytes(
                chat_id,
                msg_id,
                tg_core::models::MediaKind::Voice,
                Some(&format!("voice.{ext}")),
                Some(mime_type),
                false,
                now,
                &voice_bytes,
            )
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to save media: {e}")))?
    };

    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    let outbound_tx_opt = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await;
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::SendVoice {
            chat_id,
            file_path: PathBuf::from(&media_record.local_path),
            mime_type: mime_type.to_string(),
            duration_secs: req.duration_secs,
            waveform: waveform_5bit.clone(),
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(120), reply_rx).await {
                Ok(Ok(Ok(sent_msg))) => {
                    let real_id = sent_record_id(&sent_msg, msg_id);
                    let final_media = {
                        let guard = state.lock_processor();
                        guard
                            .vault()
                            .register_existing_media(
                                chat_id,
                                real_id,
                                tg_core::models::MediaKind::Voice,
                                Path::new(&media_record.local_path),
                                Some(&format!("voice_{real_id}.{ext}")),
                                Some(mime_type),
                                false,
                                now,
                                voice_bytes.len() as i64,
                            )
                            .unwrap_or(media_record)
                    };
                    let _ = state.events_tx.send(DaemonPushEvent::MediaSaved(final_media));
                    return Ok(Json(SendMessageResponse {
                        message: sent_msg,
                        delivered_to_telegram: true,
                        used_local_premium_fallback: false,
                    }));
                }
                Ok(Ok(Err(e))) if !allow_mock => {
                    return Err((StatusCode::BAD_GATEWAY, format!("Telegram voice send failed: {e}")));
                }
                Err(_) if !allow_mock => {
                    return Err((StatusCode::GATEWAY_TIMEOUT, "Telegram voice send timed out".to_string()));
                }
                Ok(Err(_)) if !allow_mock => {
                    return Err((StatusCode::SERVICE_UNAVAILABLE, "Telegram disconnected".to_string()));
                }
                _ => {}
            }
        } else if !allow_mock {
            return Err((StatusCode::SERVICE_UNAVAILABLE, "Telegram disconnected".to_string()));
        }
    } else if !allow_mock {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "No connection to Telegram".to_string()));
    }

    let (active_user_id, active_name) = {
        let acc_guard = state.lock_accounts();
        let active = acc_guard.active_account();
        (active.user_id, active.display_name.clone())
    };

    let msg_record = MessageRecord {
        chat_id,
        message_id: msg_id,
        sender_id: active_user_id.or(Some(7770001)),
        sender_name: Some(active_name),
        text: String::new(),
        reply_to_msg_id: None,
        sent_at: now,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: true,
        media_kind: Some(MediaKind::Voice),
        media_file_name: Some(format!("voice_{}.{ext}", msg_id)),
        media_duration_secs: Some(req.duration_secs.max(1)),
        media_size_bytes: Some(voice_bytes.len() as i64),
        voice_waveform: waveform_5bit.as_deref().map(tg_core::decode_waveform_5bit),
        ..Default::default()
    };

    {
        let mut proc = state.lock_processor();
        let _ = proc.handle_event(crate::interceptor::IncomingEvent::NewMessage(
            msg_record.clone(),
        ));
    }

    let _ = state
        .events_tx
        .send(DaemonPushEvent::NewMessage(msg_record.clone()));
    let _ = state
        .events_tx
        .send(DaemonPushEvent::MediaSaved(media_record));

    Ok(Json(SendMessageResponse {
        message: msg_record,
        delivered_to_telegram: false,
        used_local_premium_fallback: false,
    }))
}

fn sent_record_id(msg: &MessageRecord, default_id: i64) -> i64 {
    if msg.message_id > 0 {
        msg.message_id
    } else {
        default_id
    }
}

async fn batch_delete_messages_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<BatchDeleteRequest>,
) -> Result<Json<BatchDeleteResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let requested = req.message_ids.len();
    let chunks_sent = if requested == 0 {
        0
    } else {
        req.message_ids.chunks(100).len()
    };
    let mut delivered_to_telegram = false;

    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::BatchDelete {
            chat_id,
            message_ids: req.message_ids.clone(),
            revoke_for_all: req.revoke_for_all,
            reply: reply_tx,
        };
        if tokio::time::timeout(std::time::Duration::from_secs(3), tx.send(cmd))
            .await
            .is_ok_and(|r| r.is_ok())
        {
            if let Ok(Ok(Ok(chunks))) =
                tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await
            {
                delivered_to_telegram = chunks > 0;
            }
        }
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    // Self-initiated delete physically removes messages from local vault + FTS5
    // so they don't stay in the chat with "deleted by peer" marker.
    let marked_local = {
        let mut proc = state.lock_processor();
        proc.vault_mut()
            .hard_delete_messages(chat_id, &req.message_ids)
            .unwrap_or(0)
    };

    let _ = state.events_tx.send(DaemonPushEvent::MessagesDeleted {
        chat_id: Some(chat_id),
        message_ids: req.message_ids,
        deleted_at: now,
        hard_delete: true,
    });

    Ok(Json(BatchDeleteResponse {
        requested,
        marked_local,
        chunks_sent,
        delivered_to_telegram,
    }))
}

#[derive(Deserialize)]
pub struct VaultItemsQuery {
    pub filter: Option<String>,
    pub limit: Option<usize>,
}

async fn list_vault_items_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<VaultItemsQuery>,
) -> Result<Json<Vec<VaultItemRecord>>, StatusCode> {
    let limit = query.limit.unwrap_or(200).min(1000);
    let guard = state.lock_processor();
    guard
        .vault()
        .list_vault_items(query.filter.as_deref(), limit)
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[derive(Deserialize)]
pub struct ChatMediaQuery {
    pub kinds: Option<String>,
    pub limit: Option<usize>,
}

async fn list_chat_media_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Query(query): Query<ChatMediaQuery>,
) -> Result<Json<Vec<MediaRecord>>, StatusCode> {
    let limit = query.limit.unwrap_or(100).min(500);
    let parsed_kinds: Option<Vec<MediaKind>> = query.kinds.as_ref().map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(MediaKind::from_str_lossy)
            .collect()
    });
    let guard = state.lock_processor();
    guard
        .vault()
        .list_chat_media(chat_id, parsed_kinds.as_deref(), limit)
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[derive(Deserialize)]
struct SharedTabQuery {
    tab: Option<String>,
    limit: Option<usize>,
    offset_id: Option<i32>,
}

async fn get_chat_shared_tab_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Query(query): Query<SharedTabQuery>,
) -> Result<Json<tg_core::ipc::SharedTabResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tab = query.tab.unwrap_or_else(|| "media".to_string());
    let limit = query.limit.unwrap_or(200).clamp(1, 200);
    let offset_id = query.offset_id.unwrap_or(0).max(0);
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchChatSharedTab {
                chat_id,
                tab: tab.clone(),
                limit,
                offset_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(page))) =
                tokio::time::timeout(std::time::Duration::from_secs(18), reply_rx).await
            {
                if !page.items.is_empty() || offset_id > 0 {
                    return Ok(Json(page));
                }
            }
        }
    }

    if offset_id > 0 {
        return Ok(Json(tg_core::ipc::SharedTabResponse {
            items: Vec::new(),
            total_count: None,
            has_more: false,
            next_offset_id: None,
        }));
    }

    // Fallback to local SQLite vault scan ONLY for initial page (offset_id == 0)
    let local_all = {
        let guard = state.lock_processor();
        guard
            .vault()
            .list_messages(chat_id, 600, 0)
            .unwrap_or_default()
    };
    let filtered: Vec<MessageRecord> = local_all
        .into_iter()
        .rev()
        .filter(|m| match tab.as_str() {
            "media" => {
                m.has_media
                    && matches!(
                        m.media_kind,
                        Some(MediaKind::Photo | MediaKind::Video | MediaKind::Gif | MediaKind::RoundVideo)
                    )
            }
            "files" => m.has_media && matches!(m.media_kind, Some(MediaKind::Document)),
            "music" => m.has_media && matches!(m.media_kind, Some(MediaKind::Audio)),
            "voice" => {
                m.has_media && matches!(m.media_kind, Some(MediaKind::Voice | MediaKind::RoundVideo))
            }
            "links" => {
                let low = m.text.to_ascii_lowercase();
                m.web_page.is_some()
                    || m.entities.iter().any(|e| e.kind == "url" || e.kind == "text_url")
                    || low.contains("http://")
                    || low.contains("https://")
                    || low.contains("t.me/")
                    || low.contains("www.")
            }
            _ => false,
        })
        .take(limit)
        .collect();
    let next_offset_id = filtered.last().map(|m| m.message_id);
    Ok(Json(tg_core::ipc::SharedTabResponse {
        items: filtered,
        total_count: None,
        has_more: false,
        next_offset_id,
    }))
}

async fn get_peer_photos_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<Vec<tg_core::models::PeerPhotoRecord>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchPeerPhotos {
                chat_id,
                limit: 60,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(photos))) =
                tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await
            {
                return Ok(Json(photos));
            }
        }
    }
    Ok(Json(Vec::new()))
}

async fn get_peer_photo_bytes_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, photo_id)): AxPath<(i64, i64)>,
    Query(query): Query<AvatarSizeQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let big = tg_core::normalize_avatar_size(query.size.as_deref().unwrap_or("big")) == "big";
    let size_tag = if big { "hd" } else { "sm" };
    let (cache_root, _media_root, allowed_roots) = state.media_roots_snapshot();
    let candidate = cache_root
        .join("avatars")
        .join(format!("p_{chat_id}_{photo_id}_{size_tag}.jpg"));
    let cached_path = if tokio::fs::metadata(&candidate)
        .await
        .map(|m| m.len() > 0)
        .unwrap_or(false)
    {
        Some(candidate)
    } else {
        None
    };
    if let Some(p) = cached_path {
        return stream_file_with_range(
            &p,
            &allowed_roots,
            "image/jpeg",
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadPeerPhoto {
                chat_id,
                photo_id,
                big,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some(path)))) =
                tokio::time::timeout(std::time::Duration::from_secs(14), reply_rx).await
            {
                return stream_file_with_range(
                    &path,
                    &allowed_roots,
                    "image/jpeg",
                    IMMUTABLE_CACHE_CONTROL,
                    &headers,
                )
                .await;
            }
        }
    }
    Err(StatusCode::NOT_FOUND)
}

async fn mark_chat_read_local_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let guard = state.lock_processor();
    let changed = guard
        .vault()
        .mark_chat_read_local(chat_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(serde_json::json!({ "chat_id": chat_id, "cleared": changed })))
}

#[derive(Deserialize, Default)]
struct MarkChatReadBody {
    #[serde(default)]
    max_id: Option<i64>,
    #[serde(default)]
    max_id_str: Option<String>,
    #[serde(default)]
    force: bool,
}

async fn mark_chat_read_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    body: Option<Json<MarkChatReadBody>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let body_val = body.map(|b| b.0).unwrap_or_default();
    let requested_max_id = body_val
        .max_id_str
        .as_deref()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .or(body_val.max_id)
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0);
    let force = body_val.force;

    let send_receipt = {
        let guard = state.lock_processor();
        force || crate::interceptor::GhostPolicy::should_send_read_receipt(guard.settings())
    };
    if !send_receipt {
        return Ok(Json(serde_json::json!({
            "chat_id": chat_id,
            "chat_id_str": chat_id.to_string(),
            "cleared": false,
            "read_in_telegram": false,
            "blocked_by_ghost": true
        })));
    }

    let mut changed = {
        let guard = state.lock_processor();
        guard
            .vault()
            .mark_chat_read_local(chat_id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    };

    let mut read_in_telegram = false;
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::MarkChatRead {
                chat_id,
                max_id: requested_max_id,
                force,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(ok))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                read_in_telegram = ok;
            }
        }
    }
    if read_in_telegram && requested_max_id > 0 {
        let updated = {
            let guard = state.lock_processor();
            guard
                .vault()
                .update_chat_read_inbox(chat_id, requested_max_id as i64, Some(0))
                .ok()
                .flatten()
        };
        if let Some(ch) = updated {
            changed = true;
            let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
        }
    }
    Ok(Json(serde_json::json!({
        "chat_id": chat_id,
        "chat_id_str": chat_id.to_string(),
        "cleared": changed,
        "read_in_telegram": read_in_telegram,
        "blocked_by_ghost": false
    })))
}

#[derive(Deserialize, Default)]
struct MarkContentsReadBody {
    #[serde(default)]
    message_ids: Vec<i64>,
    #[serde(default)]
    message_ids_str: Vec<String>,
    #[serde(default)]
    force: bool,
}

async fn mark_messages_contents_read_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(body): Json<MarkContentsReadBody>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let mut ids: Vec<i32> = Vec::new();
    for s in &body.message_ids_str {
        if let Ok(v) = s.trim().parse::<i32>() {
            if v > 0 && !ids.contains(&v) {
                ids.push(v);
            }
        }
    }
    for &v64 in &body.message_ids {
        if let Ok(v) = i32::try_from(v64) {
            if v > 0 && !ids.contains(&v) {
                ids.push(v);
            }
        }
    }
    if ids.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let allow_contents = {
        let guard = state.lock_processor();
        body.force || crate::interceptor::GhostPolicy::should_send_read_contents(guard.settings())
    };
    if !allow_contents {
        return Ok(Json(serde_json::json!({
            "chat_id": chat_id,
            "chat_id_str": chat_id.to_string(),
            "message_ids": ids,
            "read_in_telegram": false,
            "blocked_by_ghost": true
        })));
    }

    let mut read_in_telegram = false;
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::ReadMessageContents {
                chat_id,
                message_ids: ids.clone(),
                force: body.force,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(ok))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                read_in_telegram = ok;
            }
        }
    }
    Ok(Json(serde_json::json!({
        "chat_id": chat_id,
        "chat_id_str": chat_id.to_string(),
        "message_ids": ids,
        "read_in_telegram": read_in_telegram,
        "blocked_by_ghost": false
    })))
}

#[derive(Deserialize)]
struct SetPresenceBody {
    online: bool,
}

async fn set_presence_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<SetPresenceBody>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let allow_online = {
        let guard = state.lock_processor();
        crate::interceptor::GhostPolicy::should_send_online(guard.settings())
    };
    let effective_online = req.online && allow_online;
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::UpdateOnlineStatus {
                offline: !effective_online,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(is_online))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                return Ok(Json(serde_json::json!({ "ok": true, "online": is_online })));
            }
        }
    }
    Ok(Json(serde_json::json!({ "ok": true, "online": effective_online })))
}

#[derive(Deserialize, Default)]
struct SendTypingBody {
    #[serde(default)]
    cancel: bool,
}

async fn send_typing_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    body: Option<Json<SendTypingBody>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let allow_typing = {
        let guard = state.lock_processor();
        crate::interceptor::GhostPolicy::should_send_typing(guard.settings())
    };
    if !allow_typing {
        return Ok(Json(serde_json::json!({ "ok": true, "sent": false })));
    }
    let cancel = body.map(|b| b.0.cancel).unwrap_or(false);
    let mut sent = false;
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::SendTyping {
                chat_id,
                cancel,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(ok))) =
                tokio::time::timeout(std::time::Duration::from_secs(4), reply_rx).await
            {
                sent = ok;
            }
        }
    }
    Ok(Json(serde_json::json!({ "ok": true, "sent": sent })))
}

async fn get_chat_participants_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<Vec<tg_core::models::GroupMemberRecord>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchChatParticipants {
                chat_id,
                limit: 100,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(members))) =
                tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await
            {
                return Ok(Json(members));
            }
        }
    }
    Ok(Json(Vec::new()))
}

#[derive(Deserialize, Default)]
struct JoinChatBody {
    #[serde(default)]
    username: Option<String>,
}

async fn join_chat_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    body: Option<Json<JoinChatBody>>,
) -> Result<Json<ChatRecord>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let username = body.and_then(|b| b.0.username);
    let tx = state
        .clone_outbound()
        .ok_or((StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::JoinChannel {
        chat_id,
        username,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Outbound closed".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(chat))) => Ok(Json(chat)),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_REQUEST, e.to_string())),
        _ => Err((StatusCode::GATEWAY_TIMEOUT, "JoinChannel timed out".to_string())),
    }
}

async fn leave_chat_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::LeaveChat {
        chat_id,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(left))) => Ok(Json(serde_json::json!({ "left": left, "chat_id": chat_id }))),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

#[derive(Deserialize)]
struct ArchiveChatRequest {
    archived: bool,
}

async fn archive_chat_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<ArchiveChatRequest>,
) -> Result<Json<serde_json::Value>, AuthJsonErr> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(auth_err_json(
            StatusCode::LOCKED,
            Some("LOCKED"),
            None,
            "Приложение заблокировано код-паролем",
        ));
    }
    let tx = state.clone_outbound().ok_or_else(|| {
        auth_err_json(
            StatusCode::SERVICE_UNAVAILABLE,
            Some("TELEGRAM_OFFLINE"),
            None,
            "Нет подключения к Telegram (проверьте API-ключи и сеть)",
        )
    })?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::ArchiveChat {
        chat_id,
        archived: req.archived,
        reply: reply_tx,
    })
    .await
    .map_err(|_| {
        auth_err_json(
            StatusCode::SERVICE_UNAVAILABLE,
            Some("TELEGRAM_OFFLINE"),
            None,
            "Нет подключения к Telegram (проверьте API-ключи и сеть)",
        )
    })?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(archived))) => Ok(Json(serde_json::json!({ "archived": archived, "chat_id": chat_id }))),
        Ok(Ok(Err(e))) => Err(auth_err_json(
            StatusCode::BAD_GATEWAY,
            Some("ARCHIVE_FAILED"),
            None,
            format!("Не удалось изменить статус архива: {e}"),
        )),
        Ok(Err(_)) | Err(_) => Err(auth_err_json(
            StatusCode::BAD_GATEWAY,
            Some("ARCHIVE_TIMEOUT"),
            None,
            "Таймаут ответа от Telegram при изменении архива",
        )),
    }
}

#[derive(Deserialize)]
struct BlockPeerRequest {
    blocked: bool,
}

async fn block_peer_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<BlockPeerRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::BlockPeer {
        chat_id,
        blocked: req.blocked,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(blocked))) => Ok(Json(serde_json::json!({ "blocked": blocked, "chat_id": chat_id }))),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

async fn get_chat_info_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<PeerInfoDetails>, StatusCode> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    if let Some((cached_json, cached_at)) = {
        let guard = state.lock_processor();
        guard.vault().get_peer_info_cache_entry(chat_id).ok().flatten()
    } {
        if now.saturating_sub(cached_at) < 86_400 {
            if let Ok(parsed) = serde_json::from_str::<PeerInfoDetails>(&cached_json) {
                // Stale-While-Revalidate: return in 1ms and silently refresh in background if > 90s old
                if now.saturating_sub(cached_at) > 90 {
                    if let Some(tx) = state.clone_outbound() {
                        tokio::spawn(async move {
                            let (reply_tx, _reply_rx) = tokio::sync::oneshot::channel();
                            let _ = tx
                                .send(OutboundCommand::FetchChatInfo {
                                    chat_id,
                                    reply: reply_tx,
                                })
                                .await;
                        });
                    }
                }
                return Ok(Json(parsed));
            }
        }
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchChatInfo {
                chat_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(info))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                return Ok(Json(info));
            }
        }
    }

    let guard = state.lock_processor();
    let chat = guard
        .vault()
        .get_chat(chat_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if let Some(c) = chat {
        Ok(Json(PeerInfoDetails {
            chat_id: c.chat_id,
            title: c.title,
            username: c.username,
            bio: None,
            phone: None,
            participants_count: c.participants_count,
            online_count: None,
            verified: c.is_verified,
            is_bot: c.is_bot,
            common_chats_count: None,
            is_online: c.is_online,
            is_premium: c.is_premium,
            emoji_status_doc_id_str: c.emoji_status_doc_id_str,
            profile_backdrop: c.profile_backdrop,
            ..Default::default()
        }))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

async fn get_peer_gifts_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<Vec<StarGiftRecord>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    if let Some((cached_json, cached_at)) = {
        let guard = state.lock_processor();
        guard.vault().get_peer_gifts_cache_entry(chat_id).ok().flatten()
    } {
        if now.saturating_sub(cached_at) < 86_400 {
            if let Ok(parsed) = serde_json::from_str::<Vec<StarGiftRecord>>(&cached_json) {
                if now.saturating_sub(cached_at) > 120 {
                    if let Some(tx) = state.clone_outbound() {
                        tokio::spawn(async move {
                            let (reply_tx, _reply_rx) = tokio::sync::oneshot::channel();
                            let _ = tx
                                .send(OutboundCommand::FetchPeerGifts {
                                    chat_id,
                                    limit: 80,
                                    reply: reply_tx,
                                })
                                .await;
                        });
                    }
                }
                return Ok(Json(parsed));
            }
        }
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchPeerGifts {
                chat_id,
                limit: 80,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(gifts))) =
                tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await
            {
                return Ok(Json(gifts));
            }
        }
        return Ok(Json(Vec::new()));
    }

    Ok(Json(Vec::new()))
}

async fn get_peer_saved_music_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
) -> Result<Json<Vec<MusicTrack>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchPeerSavedMusic {
                chat_id,
                limit: 80,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(tracks))) =
                tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await
            {
                return Ok(Json(tracks));
            }
        }
    }

    Ok(Json(Vec::new()))
}

async fn mute_chat_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<MuteChatRequest>,
) -> Result<Json<MuteChatResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::MuteChat {
                chat_id,
                muted: req.muted,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(muted))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                return Ok(Json(MuteChatResponse {
                    chat_id,
                    is_muted: muted,
                    delivered_to_telegram: true,
                }));
            }
        }
    }

    let updated_chat = {
        let guard = state.lock_processor();
        guard
            .vault()
            .update_chat_mute(chat_id, req.muted)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        guard.vault().get_chat(chat_id).ok().flatten()
    };
    if let Some(ch) = updated_chat {
        let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
    }

    Ok(Json(MuteChatResponse {
        chat_id,
        is_muted: req.muted,
        delivered_to_telegram: false,
    }))
}

#[derive(Debug, Deserialize)]
struct BulkMuteChatsRequest {
    muted: bool,
}

async fn bulk_mute_chats_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<BulkMuteChatsRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let st = Arc::clone(&state);
    let muted = req.muted;
    let (updated, chat_ids) = tokio::task::spawn_blocking(move || {
        let guard = st.lock_processor();
        let count = guard.vault().set_all_chats_muted(muted)?;
        let ids: Vec<i64> = guard
            .vault()
            .list_chats(200)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.chat_id)
            .collect();
        Ok::<_, tg_storage::StorageError>((count, ids))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if let Some(tx) = state.clone_outbound() {
        let ev_tx = state.events_tx.clone();
        let st_bg = Arc::clone(&state);
        tokio::spawn(async move {
            for cid in chat_ids.into_iter().take(120) {
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                if tx
                    .send(OutboundCommand::MuteChat {
                        chat_id: cid,
                        muted,
                        reply: reply_tx,
                    })
                    .await
                    .is_err()
                {
                    break;
                }
                let _ = tokio::time::timeout(std::time::Duration::from_secs(3), reply_rx).await;
                if let Ok(Some(ch)) = {
                    let g = st_bg.lock_processor();
                    g.vault().get_chat(cid)
                } {
                    let _ = ev_tx.send(DaemonPushEvent::ChatUpdated(ch));
                }
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            }
        });
    }

    Ok(Json(serde_json::json!({
        "ok": true,
        "updated": updated,
        "muted": req.muted,
    })))
}

async fn list_contacts_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<Vec<ContactRecord>>, StatusCode> {
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchContacts { reply: reply_tx })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(contacts))) =
                tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx).await
            {
                return Ok(Json(contacts));
            }
        }
    }

    // Fallback to locally known private chats when offline
    let guard = state.lock_processor();
    let chats = guard
        .vault()
        .list_chats(500)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let fallback: Vec<ContactRecord> = chats
        .into_iter()
        .filter(|c| c.chat_type == tg_core::models::ChatType::Private)
        .map(|c| ContactRecord {
            user_id: c.chat_id,
            full_name: c.title,
            username: c.username,
            phone: None,
            is_mutual: false,
            is_bot: false,
            is_premium: false,
            status_text: "локальный контакт".to_string(),
            is_online: false,
        })
        .collect();
    Ok(Json(fallback))
}

#[derive(Deserialize)]
pub struct GlobalPeerSearchQuery {
    pub q: Option<String>,
    pub limit: Option<usize>,
}

async fn search_contacts_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<GlobalPeerSearchQuery>,
) -> Result<Json<Vec<ChatRecord>>, StatusCode> {
    let q = query.q.unwrap_or_default().trim().to_string();
    let limit = query.limit.unwrap_or(20).min(50);
    if q.is_empty() {
        return Ok(Json(Vec::new()));
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::SearchGlobalPeers {
                query: q.clone(),
                limit,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(found))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                return Ok(Json(found));
            }
        }
    }

    let q_low = q.to_lowercase();
    let guard = state.lock_processor();
    let chats = guard
        .vault()
        .list_chats(500)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        chats
            .into_iter()
            .filter(|c| {
                c.title.to_lowercase().contains(&q_low)
                    || c.username
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&q_low)
            })
            .take(limit)
            .collect(),
    ))
}

#[derive(Deserialize)]
pub struct GlobalSearchQuery {
    pub q: Option<String>,
    pub limit: Option<usize>,
    pub local_only: Option<bool>,
    pub include_messages: Option<bool>,
}

async fn global_search_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<GlobalSearchQuery>,
) -> Result<Json<GlobalSearchResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let q = query.q.unwrap_or_default().trim().to_string();
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let local_only = query.local_only.unwrap_or(false);
    let include_messages = query.include_messages.unwrap_or(true);
    if q.is_empty() {
        return Ok(Json(GlobalSearchResponse {
            query: q,
            ..Default::default()
        }));
    }

    // 1. Fast local SQLite layer (< 10ms)
    let q_low = q.to_lowercase();
    let q_clean = q_low.trim_start_matches('@');
    let (local_chats, local_messages) = {
        let guard = state.lock_processor();
        let all_chats = guard
            .vault()
            .list_chats(500)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let matched_chats: Vec<ChatRecord> = all_chats
            .into_iter()
            .filter(|c| {
                c.title.to_lowercase().contains(&q_low)
                    || c.username
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(q_clean)
            })
            .take(limit)
            .collect();
        let matched_msgs = if include_messages {
            guard
                .vault()
                .search_messages(&q, None, false, limit)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        (matched_chats, matched_msgs)
    };

    if local_only || !crate::mtproto::should_run_remote_global_search(&q) {
        return Ok(Json(GlobalSearchResponse {
            query: q,
            local_chats,
            local_messages,
            remote_skipped: true,
            ..Default::default()
        }));
    }

    let cache_key = format!("{}|{}|{}", q_low, limit, include_messages);
    let now = std::time::Instant::now();
    {
        let mut cache = state
            .global_search_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(mut cached) = cache.get_fresh(&cache_key, now) {
            cached.local_chats = local_chats;
            cached.local_messages = local_messages;
            return Ok(Json(cached));
        }
        if let Some(rem) = cache.remaining_flood_wait(now) {
            return Ok(Json(GlobalSearchResponse {
                query: q,
                local_chats,
                local_messages,
                flood_wait_secs: Some(rem),
                remote_skipped: true,
                ..Default::default()
            }));
        }
    }

    let Some(tx) = state.clone_outbound() else {
        return Ok(Json(GlobalSearchResponse {
            query: q,
            local_chats,
            local_messages,
            remote_skipped: true,
            ..Default::default()
        }));
    };

    // Cancel stale in-flight global search task
    let q_remote = q.clone();
    let search_task = tokio::spawn(async move {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::SearchGlobal {
                query: q_remote,
                limit,
                include_messages,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return None;
        }
        tokio::time::timeout(std::time::Duration::from_secs(7), reply_rx)
            .await
            .ok()
            .and_then(|r| r.ok())
            .and_then(|r| r.ok())
    });
    {
        let mut abort_guard = state
            .active_search_abort
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(prev) = abort_guard.replace(search_task.abort_handle()) {
            prev.abort();
        }
    }

    let remote_res = search_task.await.ok().flatten();
    let mut resp = GlobalSearchResponse {
        query: q,
        local_chats,
        local_messages,
        ..Default::default()
    };

    if let Some(r) = remote_res {
        resp.my_results = r.my_results;
        resp.global_results = r.global_results;
        resp.global_messages = r.global_messages;
        resp.flood_wait_secs = r.flood_wait_secs;
        let now_after = std::time::Instant::now();
        let mut cache = state
            .global_search_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(secs) = r.flood_wait_secs {
            cache.flood_wait_until =
                Some(now_after + std::time::Duration::from_secs(secs.min(600)));
        } else {
            cache.insert(cache_key, resp.clone(), now_after);
        }
    }

    Ok(Json(resp))
}

#[derive(Deserialize)]
pub struct CallsQuery {
    pub missed_only: Option<bool>,
    pub limit: Option<usize>,
}

async fn list_calls_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<CallsQuery>,
) -> Json<Vec<CallLogRecord>> {
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchCallHistory {
                limit: query.limit.unwrap_or(40).min(50),
                missed_only: query.missed_only.unwrap_or(false),
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(calls))) =
                tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx).await
            {
                return Json(calls);
            }
        }
    }
    Json(Vec::new())
}

async fn start_call_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::StartCallRequest>,
) -> Result<Json<tg_core::ipc::CallSessionInfo>, (StatusCode, String)> {
    let tx = state.clone_outbound().ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Telegram MTProto не подключён".to_string(),
    ))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::StartCall {
        peer_id: req.peer_id,
        is_video: req.is_video,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Daemon offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await {
        Ok(Ok(Ok(session))) => Ok(Json(session)),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        _ => Err((StatusCode::GATEWAY_TIMEOUT, "Call request timeout".to_string())),
    }
}

async fn accept_call_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::AcceptCallRequest>,
) -> Result<Json<tg_core::ipc::CallSessionInfo>, (StatusCode, String)> {
    let tx = state.clone_outbound().ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Telegram MTProto не подключён".to_string(),
    ))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::AcceptCall {
        call_id: req.call_id,
        is_video: req.is_video,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Daemon offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await {
        Ok(Ok(Ok(session))) => Ok(Json(session)),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        _ => Err((StatusCode::GATEWAY_TIMEOUT, "Accept call timeout".to_string())),
    }
}

async fn discard_call_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::DiscardCallRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state.clone_outbound().ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Telegram MTProto не подключён".to_string(),
    ))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::DiscardCall {
        call_id: req.call_id,
        duration_secs: req.duration_secs,
        reason: req.reason,
        is_video: req.is_video,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Daemon offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx).await {
        Ok(Ok(Ok(_))) => Ok(Json(serde_json::json!({ "ok": true }))),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        _ => Err((StatusCode::GATEWAY_TIMEOUT, "Discard call timeout".to_string())),
    }
}

async fn send_call_signaling_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::SendCallSignalingRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD
        .decode(req.data_base64.trim())
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid base64: {e}")))?;
    let tx = state.clone_outbound().ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Telegram MTProto не подключён".to_string(),
    ))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SendCallSignaling {
        call_id: req.call_id,
        data,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Daemon offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(8), reply_rx).await {
        Ok(Ok(Ok(_))) => Ok(Json(serde_json::json!({ "ok": true }))),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        _ => Err((StatusCode::GATEWAY_TIMEOUT, "Signaling timeout".to_string())),
    }
}

#[derive(Deserialize)]
struct CallDiagRequest {
    line: String,
}

async fn call_diag_handler(Json(req): Json<CallDiagRequest>) -> Json<serde_json::Value> {
    let clean: String = req.line.chars().take(600).collect();
    let _ = tokio::task::spawn_blocking(move || {
        crate::calls::append_call_diag(&format!("UI {clean}"));
    })
    .await;
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
pub struct UploadMediaQuery {
    pub filename: Option<String>,
    pub mime: Option<String>,
    pub caption: Option<String>,
    pub reply_to_msg_id: Option<i64>,
    pub reply_to_id: Option<i64>,
    pub as_photo: Option<bool>,
    pub compress: Option<bool>,
    #[serde(default)]
    pub upload_id: Option<String>,
}

async fn upload_media_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Query(query): Query<UploadMediaQuery>,
    body: axum::body::Body,
) -> Result<Json<SendMessageResponse>, (StatusCode, String)> {
    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    #[allow(non_snake_case)]
    let MAX_UPLOAD_BYTES: u64 = if is_premium {
        4 * 1024 * 1024 * 1024
    } else {
        2 * 1024 * 1024 * 1024
    };
    let start_epoch = state.current_account_generation();
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }

    let send_opts = SendMediaRequest {
        caption: query.caption.clone(),
        reply_to_id: query.reply_to_id.or(query.reply_to_msg_id),
        compress: query.compress.or(query.as_photo).unwrap_or(false),
    };

    let file_name = tg_storage::Vault::sanitize_media_filename(query.filename.as_deref());
    let mime_type = query
        .mime
        .clone()
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let caption = send_opts.caption.unwrap_or_default();
    let as_photo = send_opts.compress;
    let upload_id = query
        .upload_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(96).collect::<String>());

    let kind = if as_photo && mime_type.starts_with("image/") && !mime_type.contains("gif") {
        MediaKind::Photo
    } else if mime_type.contains("gif") {
        MediaKind::Gif
    } else if mime_type.starts_with("video/") {
        MediaKind::Video
    } else if mime_type.starts_with("audio/") {
        MediaKind::Audio
    } else if mime_type == "image/webp" || mime_type == "application/x-tgsticker" {
        MediaKind::Sticker
    } else {
        MediaKind::Document
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let (mut msg_id, local_path) = {
        let guard = state.lock_processor();
        let existing = guard
            .vault()
            .list_messages(chat_id, 1, 0)
            .unwrap_or_default();
        let max_id = existing.first().map(|m| m.message_id).unwrap_or(0);
        let id = if max_id > 0 {
            max_id + 1
        } else {
            (now % 100_000_000) * 10 + 1
        };
        let path = guard.vault().media_file_path(chat_id, id, Some(&file_name));
        (id, path)
    };

    let parent_dir = local_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| state.media_roots_snapshot().1);
    tokio::fs::create_dir_all(&parent_dir)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Create media dir failed: {e}")))?;

    struct PartFileCleanup(Option<PathBuf>);
    impl Drop for PartFileCleanup {
        fn drop(&mut self) {
            if let Some(p) = self.0.take() {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    let part_path = parent_dir.join(format!("upload_{}.part", uuid::Uuid::new_v4().simple()));
    let mut part_guard = PartFileCleanup(Some(part_path.clone()));

    let mut out_file = tokio::io::BufWriter::with_capacity(
        256 * 1024,
        tokio::fs::File::create(&part_path)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Create media file failed: {e}")))?,
    );
    let mut written_bytes: u64 = 0;
    let mut stream = body.into_data_stream();
    use tokio::io::AsyncWriteExt as _;
    while let Some(chunk_res) = stream.next().await {
        let chunk = match chunk_res {
            Ok(c) => c,
            Err(e) => {
                drop(out_file);
                return Err((StatusCode::BAD_REQUEST, format!("Stream body failed: {e}")));
            }
        };
        if chunk.is_empty() {
            continue;
        }
        written_bytes = written_bytes.saturating_add(chunk.len() as u64);
        if written_bytes > MAX_UPLOAD_BYTES {
            drop(out_file);
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "File exceeds maximum 4 GB".to_string(),
            ));
        }
        if let Err(e) = out_file.write_all(&chunk).await {
            drop(out_file);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Write media failed: {e}"),
            ));
        }
    }
    out_file
        .flush()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Flush media failed: {e}")))?;
    drop(out_file);

    if written_bytes == 0 {
        return Err((StatusCode::BAD_REQUEST, "Empty file body".to_string()));
    }

    let unique_final_path = if tokio::fs::try_exists(&local_path).await.unwrap_or(false) {
        let stem = local_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("upload");
        let ext = local_path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext.is_empty() {
            parent_dir.join(format!("{stem}_{}", uuid::Uuid::new_v4().simple()))
        } else {
            parent_dir.join(format!("{stem}_{}.{ext}", uuid::Uuid::new_v4().simple()))
        }
    } else {
        local_path
    };

    tokio::fs::rename(&part_path, &unique_final_path)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Finalize media file failed: {e}")))?;
    part_guard.0 = Some(unique_final_path.clone());

    let media_record = {
        let guard = state.lock_processor();
        guard
            .vault()
            .register_existing_media(
                chat_id,
                msg_id,
                kind,
                &unique_final_path,
                Some(&file_name),
                Some(&mime_type),
                false,
                now,
                written_bytes as i64,
            )
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Save media failed: {e}")))?
    };
    part_guard.0 = None;

    if state.current_account_generation() != start_epoch {
        return Err((StatusCode::CONFLICT, "Account switched during upload".to_string()));
    }
    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    if let Some(tx) = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await
    {
        if state.current_account_generation() != start_epoch {
            return Err((StatusCode::CONFLICT, "Account switched during upload".to_string()));
        }
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::SendMediaFile {
            chat_id,
            file_path: PathBuf::from(&media_record.local_path),
            file_name: file_name.clone(),
            mime_type: mime_type.clone(),
            caption: caption.clone(),
            as_photo,
            reply_to_msg_id: send_opts.reply_to_id,
            upload_id: upload_id.clone(),
            reply: reply_tx,
        };
        let timeout_secs = ((written_bytes / (1024 * 1024)).max(1) * 4).clamp(120, 3600);
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), reply_rx).await {
                Ok(Ok(Ok(sent_msg))) => {
                    let real_id = sent_record_id(&sent_msg, msg_id);
                    if state.current_account_generation() == start_epoch {
                        let guard = state.lock_processor();
                        let _ = guard.vault().register_existing_media(
                            chat_id,
                            real_id,
                            kind,
                            Path::new(&media_record.local_path),
                            Some(&file_name),
                            Some(&mime_type),
                            false,
                            now,
                            written_bytes as i64,
                        );
                    }
                    return Ok(Json(SendMessageResponse {
                        message: sent_msg,
                        delivered_to_telegram: true,
                        used_local_premium_fallback: false,
                    }));
                }
                Ok(Ok(Err(e))) if !allow_mock => {
                    return Err((StatusCode::BAD_GATEWAY, format!("Telegram upload failed: {e}")));
                }
                Err(_) if !allow_mock => {
                    return Err((StatusCode::GATEWAY_TIMEOUT, "Telegram upload timed out".to_string()));
                }
                Ok(Err(_)) if !allow_mock => {
                    return Err((StatusCode::SERVICE_UNAVAILABLE, "Telegram disconnected".to_string()));
                }
                _ => {}
            }
        } else if !allow_mock {
            return Err((StatusCode::SERVICE_UNAVAILABLE, "Telegram disconnected".to_string()));
        }
    } else if !allow_mock {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "No connection to Telegram".to_string()));
    }

    msg_id = sent_record_id(
        &MessageRecord {
            message_id: msg_id,
            ..Default::default()
        },
        msg_id,
    );

    let (active_user_id, active_name) = {
        let acc_guard = state.lock_accounts();
        let active = acc_guard.active_account();
        (active.user_id, active.display_name.clone())
    };

    let msg_record = MessageRecord {
        chat_id,
        message_id: msg_id,
        sender_id: active_user_id,
        sender_name: Some(active_name),
        text: caption,
        reply_to_msg_id: send_opts.reply_to_id,
        sent_at: now,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: true,
        media_kind: Some(kind),
        media_file_name: Some(file_name),
        media_size_bytes: Some(written_bytes as i64),
        ..Default::default()
    };
    {
        let mut proc = state.lock_processor();
        let _ = proc.handle_event(crate::interceptor::IncomingEvent::NewMessage(
            msg_record.clone(),
        ));
    }
    let _ = state
        .events_tx
        .send(DaemonPushEvent::NewMessage(msg_record.clone()));
    let _ = state
        .events_tx
        .send(DaemonPushEvent::MediaSaved(media_record));

    Ok(Json(SendMessageResponse {
        message: msg_record,
        delivered_to_telegram: false,
        used_local_premium_fallback: false,
    }))
}

async fn send_document_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<SendDocumentRequest>,
) -> Result<Json<SendMessageResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    if let Some(tx) = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await
    {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::SendDocument {
            chat_id,
            document_id: req.document_id,
            emoji: req.emoji.clone(),
            reply_to_msg_id: req.reply_to_msg_id,
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await {
                Ok(Ok(Ok(sent_msg))) => {
                    return Ok(Json(SendMessageResponse {
                        message: sent_msg,
                        delivered_to_telegram: true,
                        used_local_premium_fallback: false,
                    }));
                }
                Ok(Ok(Err(e))) if !allow_mock => {
                    if e.to_string().contains("PREMIUM_ACCOUNT_REQUIRED") {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    return Err(StatusCode::BAD_GATEWAY);
                }
                Err(_) if !allow_mock => return Err(StatusCode::GATEWAY_TIMEOUT),
                Ok(Err(_)) if !allow_mock => return Err(StatusCode::SERVICE_UNAVAILABLE),
                _ => {}
            }
        } else if !allow_mock {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    } else if !allow_mock {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let msg_id = {
        let guard = state.lock_processor();
        let existing = guard
            .vault()
            .list_messages(chat_id, 1, 0)
            .unwrap_or_default();
        existing
            .first()
            .map(|m| m.message_id + 1)
            .unwrap_or((now % 100_000_000) * 10 + 1)
    };
    let (active_user_id, active_name) = {
        let acc = state.lock_accounts();
        let a = acc.active_account();
        (a.user_id, a.display_name.clone())
    };
    let ext = match req.kind {
        MediaKind::Gif => "mp4",
        MediaKind::Sticker => "webp",
        _ => "bin",
    };
    let msg_record = MessageRecord {
        chat_id,
        message_id: msg_id,
        sender_id: active_user_id,
        sender_name: Some(active_name),
        text: req.emoji.unwrap_or_default(),
        reply_to_msg_id: req.reply_to_msg_id,
        sent_at: now,
        edited_at: None,
        is_outgoing: true,
        is_deleted: false,
        deleted_at: None,
        has_media: true,
        media_kind: Some(req.kind),
        media_file_name: Some(format!("doc_{}.{}", req.document_id, ext)),
        document_id_str: Some(req.document_id.to_string()),
        ..Default::default()
    };
    {
        let mut proc = state.lock_processor();
        let _ = proc.handle_event(crate::interceptor::IncomingEvent::NewMessage(
            msg_record.clone(),
        ));
    }
    let _ = state
        .events_tx
        .send(DaemonPushEvent::NewMessage(msg_record.clone()));

    Ok(Json(SendMessageResponse {
        message: msg_record,
        delivered_to_telegram: false,
        used_local_premium_fallback: false,
    }))
}

pub fn apply_reaction_toggle(
    existing: &[MessageReactionRecord],
    emoji: Option<&str>,
    custom_emoji_id: Option<i64>,
    remove: bool,
    max_reactions: usize,
) -> Vec<MessageReactionRecord> {
    let cap = max_reactions.max(1);
    let mut out = existing.to_vec();
    if remove {
        let has_target = emoji.is_some_and(|s| !s.trim().is_empty()) || custom_emoji_id.is_some();
        for item in &mut out {
            let matches_target = if !has_target {
                true
            } else if let Some(cid) = custom_emoji_id {
                item.custom_emoji_id == Some(cid)
            } else {
                item.custom_emoji_id.is_none()
                    && emoji.map(str::trim) == Some(item.emoji.as_str())
            };
            if item.chosen && matches_target {
                item.chosen = false;
                item.count = (item.count - 1).max(0);
            }
        }
        out.retain(|r| r.count > 0);
        return out;
    }

    let clean_emoji = emoji
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    if clean_emoji.is_none() && custom_emoji_id.is_none() {
        return out;
    }

    if let Some(pos) = out.iter().position(|r| {
        if let Some(cid) = custom_emoji_id {
            r.custom_emoji_id == Some(cid)
        } else {
            r.custom_emoji_id.is_none() && clean_emoji.as_deref() == Some(r.emoji.as_str())
        }
    }) {
        if out[pos].chosen {
            out[pos].chosen = false;
            out[pos].count = (out[pos].count - 1).max(0);
        } else {
            let mut chosen_count = out.iter().filter(|r| r.chosen).count();
            for (idx, item) in out.iter_mut().enumerate() {
                if chosen_count < cap {
                    break;
                }
                if idx != pos && item.chosen {
                    item.chosen = false;
                    item.count = (item.count - 1).max(0);
                    chosen_count -= 1;
                }
            }
            out[pos].chosen = true;
            out[pos].count += 1;
        }
    } else {
        let mut chosen_count = out.iter().filter(|r| r.chosen).count();
        for item in &mut out {
            if chosen_count < cap {
                break;
            }
            if item.chosen {
                item.chosen = false;
                item.count = (item.count - 1).max(0);
                chosen_count -= 1;
            }
        }
        out.push(MessageReactionRecord {
            emoji: clean_emoji.unwrap_or_else(|| "✨".to_string()),
            custom_emoji_id,
            custom_emoji_id_str: custom_emoji_id.map(|id| id.to_string()),
            custom_emoji_url: custom_emoji_id.map(|id| format!("/api/documents/{id}")),
            count: 1,
            chosen: true,
        });
    }

    out.retain(|r| r.count > 0);
    out
}

async fn edit_message_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
    Json(req): Json<EditMessageRequest>,
) -> Result<Json<MessageRecord>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if req.text.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    if req.text.contains("tg://emoji?id=") && !is_premium {
        return Err(StatusCode::FORBIDDEN);
    }

    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    if let Some(tx) = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await
    {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::EditMessage {
            chat_id,
            message_id,
            text: req.text.clone(),
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await {
                Ok(Ok(Ok(updated))) => return Ok(Json(updated)),
                Ok(Ok(Err(e))) if !allow_mock => {
                    if e.to_string().contains("PREMIUM_ACCOUNT_REQUIRED") {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    return Err(StatusCode::BAD_GATEWAY);
                }
                Err(_) if !allow_mock => return Err(StatusCode::GATEWAY_TIMEOUT),
                Ok(Err(_)) if !allow_mock => return Err(StatusCode::SERVICE_UNAVAILABLE),
                _ => {}
            }
        } else if !allow_mock {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    } else if !allow_mock {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let updated = {
        let mut proc = state.lock_processor();
        let save_history = proc.settings().ghost.save_edit_history;
        let exists = proc
            .vault()
            .get_message(chat_id, message_id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .is_some();
        if !exists {
            return Err(StatusCode::NOT_FOUND);
        }
        let _ = proc
            .vault_mut()
            .update_message_text(chat_id, message_id, &req.text, now, save_history)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        proc.vault()
            .get_message(chat_id, message_id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?
    };

    let _ = state.events_tx.send(DaemonPushEvent::MessageEdited {
        chat_id,
        message_id,
        new_text: req.text,
        edited_at: now,
    });

    Ok(Json(updated))
}

async fn forward_messages_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(from_chat_id): AxPath<i64>,
    Json(req): Json<ForwardMessagesRequest>,
) -> Result<Json<ForwardMessagesResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if req.message_ids.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    if let Some(tx) = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await
    {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::ForwardMessages {
            from_chat_id,
            to_chat_id: req.to_chat_id,
            message_ids: req.message_ids.clone(),
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await {
                Ok(Ok(Ok(messages))) => {
                    return Ok(Json(ForwardMessagesResponse {
                        messages,
                        delivered_to_telegram: true,
                    }));
                }
                Ok(Ok(Err(_))) if !allow_mock => return Err(StatusCode::BAD_GATEWAY),
                Err(_) if !allow_mock => return Err(StatusCode::GATEWAY_TIMEOUT),
                Ok(Err(_)) if !allow_mock => return Err(StatusCode::SERVICE_UNAVAILABLE),
                _ => {}
            }
        } else if !allow_mock {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    } else if !allow_mock {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let (active_user_id, active_name) = {
        let acc_guard = state.lock_accounts();
        let active = acc_guard.active_account();
        (active.user_id, active.display_name.clone())
    };

    let mut forwarded = Vec::new();
    let updated_chat = {
        let mut proc = state.lock_processor();
        let existing = proc
            .vault()
            .list_messages(req.to_chat_id, 1, 0)
            .unwrap_or_default();
        let mut next_id = existing
            .first()
            .map(|m| m.message_id + 1)
            .unwrap_or_else(|| (now % 100_000_000) * 10 + 1);

        for &mid in &req.message_ids {
            let Some(src) = proc
                .vault()
                .get_message(from_chat_id, mid)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            else {
                continue;
            };
            let new_msg = MessageRecord {
                chat_id: req.to_chat_id,
                message_id: next_id,
                sender_id: active_user_id.or(src.sender_id),
                sender_name: Some(active_name.clone()),
                text: src.text.clone(),
                reply_to_msg_id: None,
                sent_at: now,
                edited_at: None,
                is_outgoing: true,
                is_deleted: false,
                deleted_at: None,
                has_media: src.has_media,
                media_kind: src.media_kind,
                media_file_name: src.media_file_name.clone(),
                media_duration_secs: src.media_duration_secs,
                media_size_bytes: src.media_size_bytes,
                reactions: Vec::new(),
                ..Default::default()
            };
            next_id += 1;
            let _ = proc.handle_event(crate::interceptor::IncomingEvent::NewMessage(
                new_msg.clone(),
            ));
            forwarded.push(new_msg);
        }
        proc.vault().get_chat(req.to_chat_id).ok().flatten()
    };

    for m in &forwarded {
        let _ = state.events_tx.send(DaemonPushEvent::NewMessage(m.clone()));
    }
    if let Some(chat) = updated_chat {
        let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(chat));
    }

    Ok(Json(ForwardMessagesResponse {
        messages: forwarded,
        delivered_to_telegram: false,
    }))
}

async fn pin_message_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
    Json(req): Json<PinMessageRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let mut delivered_to_telegram = false;
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::PinMessage {
            chat_id,
            message_id,
            silent: req.silent,
            unpin: req.unpin,
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            if let Ok(Ok(Ok(()))) =
                tokio::time::timeout(std::time::Duration::from_secs(6), reply_rx).await
            {
                delivered_to_telegram = true;
            }
        }
    }

    if !delivered_to_telegram {
        let _ = state.events_tx.send(DaemonPushEvent::MessagePinned {
            chat_id,
            message_id,
            unpinned: req.unpin,
        });
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "delivered_to_telegram": delivered_to_telegram,
        "unpinned": req.unpin,
    })))
}

async fn send_reaction_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
    Json(req): Json<SendReactionRequest>,
) -> Result<Json<Vec<MessageReactionRecord>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    if !req.remove && req.custom_emoji_id.is_some() && !is_premium {
        return Err(StatusCode::FORBIDDEN);
    }

    let allow_mock = state.allow_offline_mock_delivery.load(Ordering::Relaxed);
    if let Some(tx) = state
        .wait_for_outbound(std::time::Duration::from_secs(10))
        .await
    {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let cmd = OutboundCommand::SendReaction {
            chat_id,
            message_id,
            emoji: req.emoji.clone(),
            custom_emoji_id: req.custom_emoji_id,
            remove: req.remove,
            reply: reply_tx,
        };
        if tx.send(cmd).await.is_ok() {
            match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
                Ok(Ok(Ok(updated))) => return Ok(Json(updated)),
                Ok(Ok(Err(e))) if !allow_mock => {
                    if e.to_string().contains("PREMIUM_ACCOUNT_REQUIRED") {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    return Err(StatusCode::BAD_GATEWAY);
                }
                Err(_) if !allow_mock => return Err(StatusCode::GATEWAY_TIMEOUT),
                Ok(Err(_)) if !allow_mock => return Err(StatusCode::SERVICE_UNAVAILABLE),
                _ => {}
            }
        } else if !allow_mock {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    } else if !allow_mock {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    let max_reactions = {
        let acc = state.lock_accounts();
        if acc.active_account().is_premium {
            3usize
        } else {
            1usize
        }
    };

    let updated = {
        let proc = state.lock_processor();
        let existing = proc
            .vault()
            .get_message(chat_id, message_id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;
        let next = apply_reaction_toggle(
            &existing.reactions,
            req.emoji.as_deref(),
            req.custom_emoji_id,
            req.remove,
            max_reactions,
        );
        proc.vault()
            .update_message_reactions(chat_id, message_id, &next)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        next
    };

    let _ = state.events_tx.send(DaemonPushEvent::MessageReactionsUpdated {
        chat_id,
        message_id,
        reactions: updated.clone(),
    });

    Ok(Json(updated))
}

#[derive(Deserialize, Default)]
struct CatalogQuery {
    refresh: Option<bool>,
}

async fn get_stickers_catalog_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<CatalogQuery>,
) -> Result<Json<StickerCatalogResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let effective_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };

    if query.refresh != Some(true) {
        if let Some((cached_json, updated_at)) = {
            let proc = state.lock_processor();
            proc.vault().get_sticker_catalog_cache().ok().flatten()
        } {
            if let Ok(mut cached) = serde_json::from_str::<StickerCatalogResponse>(&cached_json) {
                cached.effective_premium = effective_premium;
                let has_real_data = !cached.stickers.is_empty()
                    || !cached.custom_emojis.is_empty()
                    || !cached.gifs.is_empty();
                if has_real_data {
                    if !cached.custom_emojis.is_empty() {
                        if let Some(tx) = state.clone_outbound() {
                            let document_ids: Vec<i64> = cached
                                .custom_emojis
                                .iter()
                                .take(320)
                                .map(|item| item.document_id)
                                .collect();
                            tokio::spawn(async move {
                                let _ = tx
                                    .send(OutboundCommand::WarmDocumentMeta { document_ids })
                                    .await;
                            });
                        }
                    }
                    if now.saturating_sub(updated_at) > 300 {
                        if let Some(tx) = state.clone_outbound() {
                            tokio::spawn(async move {
                                let (reply_tx, _reply_rx) = tokio::sync::oneshot::channel();
                                let _ = tx
                                    .send(OutboundCommand::FetchStickersAndGifs { reply: reply_tx })
                                    .await;
                            });
                        }
                    }
                    return Ok(Json(cached));
                }
            }
        }
    }

    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchStickersAndGifs { reply: reply_tx })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(catalog))) =
                tokio::time::timeout(std::time::Duration::from_secs(60), reply_rx).await
            {
                return Ok(Json(catalog));
            }
        }
    }

    // Return clean empty catalog when MTProto is still warming up — NEVER fake placeholder packs!
    Ok(Json(StickerCatalogResponse {
        stickers: Vec::new(),
        custom_emojis: Vec::new(),
        gifs: Vec::new(),
        effective_premium,
    }))
}

async fn fave_sticker_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::FaveStickerRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tx.send(OutboundCommand::FaveSticker {
            document_id: req.document_id,
            unfave: req.unfave,
            reply: reply_tx,
        }),
    )
    .await
    .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(ok))) => Ok(Json(serde_json::json!({ "ok": ok }))),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

#[derive(Deserialize, Default)]
struct GifSearchQuery {
    q: Option<String>,
    limit: Option<usize>,
}

async fn search_gifs_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<GifSearchQuery>,
) -> Result<Json<Vec<GifItem>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let q = query.q.unwrap_or_default();
    let limit = query.limit.unwrap_or(30).clamp(1, 60);
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::SearchGifs {
                query: q,
                limit,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(gifs))) =
                tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await
            {
                return Ok(Json(gifs));
            }
        }
    }
    Ok(Json(Vec::new()))
}

async fn export_chat_history_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(chat_id): AxPath<i64>,
    Json(req): Json<tg_core::ipc::ChatExportRequest>,
) -> Result<Json<tg_core::ipc::ChatExportResponse>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::ExportChatHistory {
                chat_id,
                req: req.clone(),
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            match tokio::time::timeout(std::time::Duration::from_secs(120), reply_rx).await {
                Ok(Ok(Ok(res))) => return Ok(Json(res)),
                Ok(Ok(Err(e))) => return Err((StatusCode::BAD_GATEWAY, e.to_string())),
                _ => return Err((StatusCode::GATEWAY_TIMEOUT, "Export timed out".to_string())),
            }
        }
    }

    // Local-only offline export fallback directly from SQLite Vault (FS search & bundle generation off-mutex!)
    let limit_msgs = req.limit_messages.unwrap_or(2_000).clamp(1, 50_000);
    let (chat_title, messages, cache_root) = {
        let proc = state.lock_processor();
        let v = proc.vault();
        let title = v
            .get_chat(chat_id)
            .ok()
            .flatten()
            .map(|c| c.title)
            .unwrap_or_else(|| format!("Chat_{chat_id}"));
        let msgs = v
            .list_all_messages_chronological(chat_id, limit_msgs)
            .unwrap_or_default();
        (title, msgs, v.cache_root().to_path_buf())
    };
    let out = tokio::task::spawn_blocking(move || -> anyhow::Result<tg_core::ipc::ChatExportResponse> {
        let mut local_media_sources = std::collections::HashMap::new();
        for m in &messages {
            if m.has_media && crate::export::should_include_media_kind(&req, m.media_kind) {
                if let Some((p, _)) =
                    tg_storage::vault::find_cached_message_media_in_root(&cache_root, chat_id, m.message_id)
                {
                    local_media_sources.insert(m.message_id, p);
                }
            }
        }
        let fallback_root = cache_root
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| cache_root.clone());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let base_exports = crate::export::resolve_base_exports_dir(&fallback_root);
        let safe_folder = crate::export::sanitize_export_folder_name(&chat_title, chat_id);
        let export_dir = base_exports.join(format!("ChatExport_{safe_folder}_{now}"));
        crate::export::write_export_bundle(
            &export_dir,
            chat_id,
            &chat_title,
            &req,
            &messages,
            &local_media_sources,
        )
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct StickerSetByDocQuery {
    chat_id: Option<i64>,
    message_id: Option<i64>,
}

async fn get_sticker_set_by_doc_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(document_id): AxPath<i64>,
    Query(query): Query<StickerSetByDocQuery>,
) -> Result<Json<tg_core::ipc::StickerSetDetailsResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchStickerSetByDoc {
                document_id,
                chat_id: query.chat_id,
                message_id: query.message_id,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            match tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await {
                Ok(Ok(Ok(details))) => return Ok(Json(details)),
                Ok(Ok(Err(e))) => {
                    tracing::debug!("FetchStickerSetByDoc({document_id}) failed: {e}");
                    return Err(StatusCode::NOT_FOUND);
                }
                _ => return Err(StatusCode::GATEWAY_TIMEOUT),
            }
        }
    }

    Err(StatusCode::SERVICE_UNAVAILABLE)
}

async fn install_sticker_set_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::StickerSetInstallRequest>,
) -> Result<Json<tg_core::ipc::StickerSetInstallResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SetStickerSetInstalled {
        set_id: req.id,
        access_hash: req.access_hash,
        short_name: req.short_name,
        install: true,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(installed))) => Ok(Json(tg_core::ipc::StickerSetInstallResponse { installed })),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

async fn uninstall_sticker_set_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::StickerSetInstallRequest>,
) -> Result<Json<tg_core::ipc::StickerSetInstallResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SetStickerSetInstalled {
        set_id: req.id,
        access_hash: req.access_hash,
        short_name: req.short_name,
        install: false,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(installed))) => Ok(Json(tg_core::ipc::StickerSetInstallResponse { installed })),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

async fn get_profile_showcase_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<ProfileShowcaseResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let outbound_tx_opt = state.clone_outbound();
    if let Some(tx) = outbound_tx_opt {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchProfileShowcase { reply: reply_tx })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(showcase))) =
                tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await
            {
                return Ok(Json(showcase));
            }
        }
    }

    let tracks = {
        let guard = state.lock_processor();
        guard.vault().list_audio_tracks(50).unwrap_or_default()
    };
    Ok(Json(ProfileShowcaseResponse {
        profile_music: tracks.first().cloned(),
        gifts: Vec::new(),
        tracks,
        bio: None,
        profile_backdrop: None,
        name_color: None,
    }))
}

async fn update_profile_color_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::UpdateProfileColorRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    if !is_premium {
        return Err((
            StatusCode::FORBIDDEN,
            "PREMIUM_ACCOUNT_REQUIRED".to_string(),
        ));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UpdateProfileColor {
        for_profile: req.for_profile,
        color_id: req.color_id,
        background_emoji_id: req.background_emoji_id,
        collectible_id: req.collectible_id,
        reset: req.reset,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(ok))) => Ok(Json(serde_json::json!({ "ok": ok }))),
        Ok(Ok(Err(e))) => {
            let msg = e.to_string();
            if msg.contains("PREMIUM_ACCOUNT_REQUIRED") {
                Err((
                    StatusCode::FORBIDDEN,
                    "PREMIUM_ACCOUNT_REQUIRED".to_string(),
                ))
            } else {
                Err((StatusCode::BAD_GATEWAY, msg))
            }
        }
        Ok(Err(_)) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string())),
        Err(_) => Err((StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string())),
    }
}

fn parse_premium_bot_start_param(bot_url: Option<&str>) -> Option<String> {
    let raw = bot_url?.trim();
    if raw.is_empty() {
        return None;
    }
    let query = raw.split_once('?')?.1.split('#').next().unwrap_or("");
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "start" {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

async fn get_premium_promo_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<PremiumPromoResponse>, (StatusCode, String)> {
    let Some(tx) = state.clone_outbound() else {
        return Ok(Json(PremiumPromoResponse {
            status_text: String::new(),
            period_options: Vec::new(),
        }));
    };
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    if tx
        .send(OutboundCommand::GetPremiumPromo { reply: reply_tx })
        .await
        .is_err()
    {
        return Ok(Json(PremiumPromoResponse {
            status_text: String::new(),
            period_options: Vec::new(),
        }));
    }
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(resp))) => Ok(Json(resp)),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        _ => Err((StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string())),
    }
}

async fn open_premium_bot_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<OpenPremiumBotRequest>,
) -> Result<Json<OpenPremiumBotResponse>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let start_param = parse_premium_bot_start_param(req.bot_url.as_deref());
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::OpenPremiumBot {
        start_param,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let resp = tokio::time::timeout(std::time::Duration::from_secs(15), reply_rx)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string()))?
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string()))?
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(resp))
}

async fn update_profile_info_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::UpdateProfileInfoRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UpdateProfileInfo {
        first_name: req.first_name,
        last_name: req.last_name,
        about: req.about,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(ok))) => Ok(Json(serde_json::json!({ "ok": ok }))),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

async fn update_emoji_status_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::UpdateEmojiStatusRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let is_premium = {
        let acc = state.lock_accounts();
        acc.active_account().is_premium
    };
    if !req.clear && !is_premium {
        return Err(StatusCode::FORBIDDEN);
    }
    let tx = state.clone_outbound().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UpdateEmojiStatus {
        document_id: req.document_id,
        collectible_id: req.collectible_id,
        clear: req.clear,
        reply: reply_tx,
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(ok))) => Ok(Json(serde_json::json!({ "ok": ok }))),
        Ok(Ok(Err(e))) if e.to_string().contains("PREMIUM_ACCOUNT_REQUIRED") => {
            Err(StatusCode::FORBIDDEN)
        }
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

async fn toggle_star_gift_visibility_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::ToggleStarGiftVisibilityRequest>,
) -> Result<Json<tg_core::ipc::ToggleStarGiftVisibilityResponse>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::SaveStarGift {
        msg_id: req.msg_id,
        saved_id: req.saved_id,
        slug: req.slug,
        peer_id: req.peer_id,
        unsave: req.unsave,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await {
        Ok(Ok(Ok(saved_to_profile))) => {
            Ok(Json(tg_core::ipc::ToggleStarGiftVisibilityResponse { saved_to_profile }))
        }
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        Ok(Err(_)) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string())),
        Err(_) => Err((StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string())),
    }
}

async fn get_background_emojis_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<tg_core::ipc::BackgroundEmojisResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchBackgroundEmojis { reply: reply_tx })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(resp))) =
                tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await
            {
                return Ok(Json(resp));
            }
        }
    }
    Ok(Json(tg_core::ipc::BackgroundEmojisResponse::default()))
}

#[derive(Deserialize, Default)]
struct CheckUsernameQuery {
    username: Option<String>,
}

async fn check_username_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<CheckUsernameQuery>,
) -> Result<Json<tg_core::ipc::CheckUsernameResponse>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::CheckUsername {
        username: query.username.unwrap_or_default(),
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), reply_rx).await {
        Ok(Ok(Ok(resp))) => Ok(Json(resp)),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        Ok(Err(_)) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string())),
        Err(_) => Err((StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string())),
    }
}

async fn update_username_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::UpdateUsernameRequest>,
) -> Result<Json<tg_core::ipc::UpdateUsernameResponse>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::UpdateUsername {
        username: req.username,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await {
        Ok(Ok(Ok(username))) => Ok(Json(tg_core::ipc::UpdateUsernameResponse { username })),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_REQUEST, e.to_string())),
        Ok(Err(_)) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string())),
        Err(_) => Err((StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string())),
    }
}

#[derive(Deserialize, Default)]
struct StoriesPagingQuery {
    offset_id: Option<i32>,
    limit: Option<i32>,
}

async fn get_stories_archive_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<StoriesPagingQuery>,
) -> Result<Json<tg_core::ipc::StoriesListResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchStoriesArchive {
                offset_id: query.offset_id.unwrap_or(0),
                limit: query.limit.unwrap_or(60).clamp(1, 100),
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(resp))) =
                tokio::time::timeout(std::time::Duration::from_secs(15), reply_rx).await
            {
                return Ok(Json(resp));
            }
        }
    }
    Ok(Json(tg_core::ipc::StoriesListResponse::default()))
}

async fn get_pinned_stories_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(peer_id): AxPath<i64>,
    Query(query): Query<StoriesPagingQuery>,
) -> Result<Json<tg_core::ipc::StoriesListResponse>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::FetchPinnedStories {
                peer_id,
                offset_id: query.offset_id.unwrap_or(0),
                limit: query.limit.unwrap_or(40).clamp(1, 100),
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(resp))) =
                tokio::time::timeout(std::time::Duration::from_secs(15), reply_rx).await
            {
                return Ok(Json(resp));
            }
        }
    }
    Ok(Json(tg_core::ipc::StoriesListResponse::default()))
}

async fn toggle_story_pinned_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<tg_core::ipc::ToggleStoryPinnedRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, "Locked".to_string()));
    }
    let tx = state
        .clone_outbound()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::ToggleStoryPinned {
        story_id: req.story_id,
        pinned: req.pinned,
        reply: reply_tx,
    })
    .await
    .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Offline".to_string()))?;
    match tokio::time::timeout(std::time::Duration::from_secs(12), reply_rx).await {
        Ok(Ok(Ok(ok))) => Ok(Json(serde_json::json!({ "ok": ok, "pinned": req.pinned }))),
        Ok(Ok(Err(e))) => Err((StatusCode::BAD_GATEWAY, e.to_string())),
        Ok(Err(_)) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Channel error".to_string())),
        Err(_) => Err((StatusCode::GATEWAY_TIMEOUT, "Timeout".to_string())),
    }
}

async fn serve_story_media_impl(
    state: Arc<SharedDaemonState>,
    story_id: i32,
    thumb: bool,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let (cache_root, _media_root, allowed_roots) = state.media_roots_snapshot();
    let stories_dir = cache_root.join("stories");
    let candidates: &[(&str, &str)] = if thumb {
        &[("thumb.jpg", "image/jpeg"), ("thumb.webp", "image/webp")]
    } else {
        &[
            ("full.jpg", "image/jpeg"),
            ("full.mp4", "video/mp4"),
            ("full.webp", "image/webp"),
        ]
    };
    for (suffix, mime) in candidates {
        let p = stories_dir.join(format!("story_{story_id}_{suffix}"));
        if tokio::fs::metadata(&p)
            .await
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            return stream_file_with_range(
                &p,
                &allowed_roots,
                mime,
                IMMUTABLE_CACHE_CONTROL,
                &headers,
            )
            .await;
        }
    }

    if let Some(tx) = state.clone_outbound() {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(OutboundCommand::DownloadStoryMedia {
                story_id,
                thumb,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Ok(Ok(Some((path, mime))))) =
                tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await
            {
                if tokio::fs::metadata(&path)
                    .await
                    .map(|m| m.len() > 0)
                    .unwrap_or(false)
                {
                    let eff = effective_media_mime(None, Some(&mime), &path);
                    return stream_file_with_range(
                        &path,
                        &allowed_roots,
                        &eff,
                        IMMUTABLE_CACHE_CONTROL,
                        &headers,
                    )
                    .await;
                }
            }
        }
    }
    Err(StatusCode::NOT_FOUND)
}

async fn serve_story_thumb_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(story_id): AxPath<i32>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    serve_story_media_impl(state, story_id, true, headers).await
}

async fn serve_story_full_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(story_id): AxPath<i32>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    serve_story_media_impl(state, story_id, false, headers).await
}

#[derive(Debug, Deserialize)]
struct AlbumArtQuery {
    artist: Option<String>,
    title: Option<String>,
}

fn strip_bracketed_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    for ch in input.chars() {
        if ch.is_control() {
            out.push(' ');
            continue;
        }
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn clean_album_art_part(raw: Option<&str>) -> String {
    let Some(s) = raw else {
        return String::new();
    };
    let stripped = strip_bracketed_tags(s);
    let collapsed = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.to_ascii_lowercase().contains("telegram audio") {
        return String::new();
    }
    collapsed.chars().take(160).collect()
}

pub fn sanitize_album_art_query(
    artist: Option<&str>,
    title: Option<&str>,
) -> Option<(String, String)> {
    let clean_artist = clean_album_art_part(artist);
    let clean_title = clean_album_art_part(title);
    if clean_title.is_empty() && clean_artist.is_empty() {
        return None;
    }
    let term = match (clean_artist.is_empty(), clean_title.is_empty()) {
        (false, false) => format!("{clean_artist} {clean_title}"),
        (false, true) => clean_artist.clone(),
        (true, false) => clean_title.clone(),
        (true, true) => return None,
    };
    let key = format!(
        "{}__{}",
        clean_artist.to_lowercase(),
        clean_title.to_lowercase()
    );
    Some((term, key))
}

pub fn validate_mzstatic_art_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.contains('@')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let rest = trimmed.strip_prefix("https://")?;
    let host = rest.split(['/', '?']).next().unwrap_or("");
    if host.is_empty() || host.contains(':') {
        return None;
    }
    let host_lower = host.to_ascii_lowercase();
    if !host_lower.ends_with(".mzstatic.com") || host_lower.len() <= ".mzstatic.com".len() {
        return None;
    }
    if !host_lower
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn detect_image_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff {
        return Some(("jpg", "image/jpeg"));
    }
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some(("png", "image/png"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("webp", "image/webp"));
    }
    None
}

fn percent_encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else if *b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push_str(&format!("{:02X}", b));
        }
    }
    out
}

fn resolve_system_curl_bin() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let p = PathBuf::from(root).join("System32").join("curl.exe");
            if p.is_file() {
                return p;
            }
        }
        PathBuf::from(r"C:\Windows\System32\curl.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("curl")
    }
}

fn run_curl_bytes(url: &str, proxy_url: Option<&str>) -> Option<Vec<u8>> {
    let mut cmd = std::process::Command::new(resolve_system_curl_bin());
    cmd.args([
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--max-redirs",
        "0",
        "--max-time",
        "5",
        "--max-filesize",
        "524288",
    ]);
    if let Some(proxy) = proxy_url {
        let trimmed = proxy.trim();
        if !trimmed.is_empty() {
            if crate::config::validate_proxy_url(trimmed).is_err() {
                // Never bypass a configured proxy silently
                return None;
            }
            // Upgrade socks5:// -> socks5h:// (case-insensitive) to avoid local DNS leaks
            let safe_proxy = if trimmed.len() >= 9 && trimmed[..9].eq_ignore_ascii_case("socks5://") {
                format!("socks5h://{}", &trimmed[9..])
            } else {
                trimmed.to_string()
            };
            cmd.args(["--proxy", &safe_proxy]);
        }
    }
    cmd.arg(url);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() || output.stdout.is_empty() || output.stdout.len() > 524_288 {
        return None;
    }
    Some(output.stdout)
}

fn find_cached_album_art_file(art_dir: &Path, hex_key: &str) -> Option<(PathBuf, &'static str)> {
    for (ext, mime) in [
        ("jpg", "image/jpeg"),
        ("png", "image/png"),
        ("webp", "image/webp"),
    ] {
        let p = art_dir.join(format!("{hex_key}.{ext}"));
        if let Ok(meta) = std::fs::metadata(&p) {
            if meta.is_file() && meta.len() > 0 && meta.len() <= 524_288 {
                return Some((p, mime));
            }
        }
    }
    None
}

async fn serve_album_art_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Query(query): Query<AlbumArtQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }

    let Some((term, norm_key)) =
        sanitize_album_art_query(query.artist.as_deref(), query.title.as_deref())
    else {
        return Err(StatusCode::NOT_FOUND);
    };

    let mut hasher = Sha256::new();
    hasher.update(norm_key.as_bytes());
    let hex_key = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();

    let (cache_root, _media_root, allowed_roots) = state.media_roots_snapshot();
    let art_dir = cache_root.join("album_art");

    let (art_dir_check, hex_check) = (art_dir.clone(), hex_key.clone());
    let cache_probe = tokio::task::spawn_blocking(move || {
        if let Some(hit) = find_cached_album_art_file(&art_dir_check, &hex_check) {
            return Ok(Some(hit));
        }
        let miss_path = art_dir_check.join(format!("{hex_check}.miss"));
        if let Ok(meta) = std::fs::metadata(&miss_path) {
            if let Ok(modified) = meta.modified() {
                if modified.elapsed().unwrap_or_default() < std::time::Duration::from_secs(86_400) {
                    return Err(());
                }
            }
        }
        Ok(None)
    })
    .await;

    match cache_probe {
        Ok(Ok(Some((path, mime)))) => {
            return stream_file_with_range(
                &path,
                &allowed_roots,
                mime,
                IMMUTABLE_CACHE_CONTROL,
                &headers,
            )
            .await;
        }
        Ok(Err(())) => return Err(StatusCode::NOT_FOUND),
        _ => {}
    }

    let proxy_url = {
        let guard = state.lock_processor();
        guard
            .settings()
            .network
            .proxy_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                crate::config::read_env_or_override("TG_PROXY_URL").filter(|s| !s.trim().is_empty())
            })
    };

    let downloaded = tokio::task::spawn_blocking(move || -> Option<(PathBuf, &'static str)> {
        let _ = std::fs::create_dir_all(&art_dir);
        let search_url = format!(
            "https://itunes.apple.com/search?media=music&entity=song&limit=1&term={}",
            percent_encode_query_component(&term)
        );
        let write_miss = || {
            let miss_path = art_dir.join(format!("{hex_key}.miss"));
            let _ = std::fs::write(&miss_path, b"miss");
        };

        let search_bytes = run_curl_bytes(&search_url, proxy_url.as_deref())?;
        let Ok(json_val) = serde_json::from_slice::<serde_json::Value>(&search_bytes) else {
            write_miss();
            return None;
        };
        let raw_art = json_val
            .get("results")
            .and_then(|r| r.as_array())
            .and_then(|arr| arr.first())
            .and_then(|item| {
                item.get("artworkUrl100")
                    .and_then(|v| v.as_str())
                    .map(|s| s.replace("100x100bb", "256x256bb"))
                    .or_else(|| {
                        item.get("artworkUrl60")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
            });
        let Some(raw_art_url) = raw_art else {
            write_miss();
            return None;
        };
        let Some(safe_art_url) = validate_mzstatic_art_url(&raw_art_url) else {
            write_miss();
            return None;
        };
        let img_bytes = run_curl_bytes(&safe_art_url, proxy_url.as_deref())?;
        let Some((ext, mime)) = detect_image_magic(&img_bytes) else {
            write_miss();
            return None;
        };

        let final_path = art_dir.join(format!("{hex_key}.{ext}"));
        if crate::config::atomic_write_file(&final_path, &img_bytes).is_ok() {
            let _ = std::fs::remove_file(art_dir.join(format!("{hex_key}.miss")));
            return Some((final_path, mime));
        }
        None
    })
    .await
    .ok()
    .flatten();

    if let Some((path, mime)) = downloaded {
        return stream_file_with_range(
            &path,
            &allowed_roots,
            mime,
            IMMUTABLE_CACHE_CONTROL,
            &headers,
        )
        .await;
    }

    Err(StatusCode::NOT_FOUND)
}

fn wallpapers_dir_for(state: &SharedDaemonState) -> PathBuf {
    let guard = state.lock_processor();
    let cache_root = guard.vault().cache_root();
    cache_root
        .parent()
        .unwrap_or(cache_root)
        .join("wallpapers")
}

pub fn sanitize_wallpaper_filename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 160
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.starts_with('.')
    {
        return None;
    }
    let ok = trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if ok {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn sniff_wallpaper_image(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 8 && &bytes[0..4] == b"\x89PNG" {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    None
}

async fn list_wallpapers_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<Vec<WallpaperItem>>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let dir = wallpapers_dir_for(&state);
    let mut items = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            if sanitize_wallpaper_filename(&name).is_none() {
                continue;
            }
            let Ok(meta) = entry.metadata().await else {
                continue;
            };
            if !meta.is_file() || meta.len() == 0 {
                continue;
            }
            let created_at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            items.push(WallpaperItem {
                id: name.clone(),
                name: name.clone(),
                url: format!("/api/wallpapers/{name}"),
                size_bytes: meta.len(),
                created_at,
            });
        }
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.name.cmp(&a.name)));
    Ok(Json(items))
}

async fn upload_wallpaper_handler(
    State(state): State<Arc<SharedDaemonState>>,
    body: Bytes,
) -> Result<Json<WallpaperItem>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    if body.is_empty() || body.len() > 24 * 1024 * 1024 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let Some((_mime, ext)) = sniff_wallpaper_image(&body) else {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    };
    let dir = wallpapers_dir_for(&state);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let filename = format!("wp_{now}_{}.{ext}", &uid[..8]);
    let target = dir.join(&filename);
    tokio::fs::write(&target, &body)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(WallpaperItem {
        id: filename.clone(),
        name: filename.clone(),
        url: format!("/api/wallpapers/{filename}"),
        size_bytes: body.len() as u64,
        created_at: now,
    }))
}

async fn serve_wallpaper_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(filename): AxPath<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let Some(clean) = sanitize_wallpaper_filename(&filename) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let dir = wallpapers_dir_for(&state);
    let target = dir.join(&clean);
    let lower = clean.to_ascii_lowercase();
    let mime = if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        "image/jpeg"
    };
    let roots: Vec<PathBuf> = tokio::fs::canonicalize(&dir).await.into_iter().collect();
    stream_file_with_range(&target, &roots, mime, IMMUTABLE_CACHE_CONTROL, &headers).await
}

async fn delete_wallpaper_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath(filename): AxPath<String>,
) -> Result<StatusCode, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let Some(clean) = sanitize_wallpaper_filename(&filename) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let dir = wallpapers_dir_for(&state);
    let Ok(canon_dir) = tokio::fs::canonicalize(&dir).await else {
        return Err(StatusCode::NOT_FOUND);
    };
    let target = dir.join(&clean);
    let Ok(canon_target) = tokio::fs::canonicalize(&target).await else {
        return Err(StatusCode::NOT_FOUND);
    };
    if !canon_target.starts_with(&canon_dir) || canon_target == canon_dir {
        return Err(StatusCode::FORBIDDEN);
    }
    if tokio::fs::remove_file(&canon_target).await.is_ok() {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

fn sounds_dir_for(state: &SharedDaemonState) -> PathBuf {
    state.lock_accounts().data_dir.join("sounds")
}

fn sound_ext_and_mime(file_name: &str) -> Option<(&'static str, &'static str)> {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())?
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp3" => Some(("mp3", "audio/mpeg")),
        "wav" => Some(("wav", "audio/wav")),
        "ogg" | "opus" => Some(("ogg", "audio/ogg")),
        "m4a" => Some(("m4a", "audio/mp4")),
        "flac" => Some(("flac", "audio/flac")),
        "aac" => Some(("aac", "audio/aac")),
        "webm" => Some(("webm", "audio/webm")),
        _ => None,
    }
}

async fn remove_existing_custom_sounds_with_prefix(dir: &Path, prefix: &str) {
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.starts_with(prefix) {
                    let _ = tokio::fs::remove_file(&p).await;
                }
            }
        }
    }
}

async fn upload_notification_sound_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<UploadNotificationSoundRequest>,
) -> Result<Json<NotificationSoundUploadResponse>, (StatusCode, Json<serde_json::Value>)> {
    use base64::Engine as _;
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, Json(serde_json::json!({ "error": "Locked" }))));
    }
    let clean_orig = Path::new(req.file_name.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(['/', '\\', '\0']))
        .map(|s| s.chars().take(120).collect::<String>())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Некорректное имя файла" })),
            )
        })?;

    let Some((ext, _mime)) = sound_ext_and_mime(&clean_orig) else {
        return Err((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(serde_json::json!({ "error": "Поддерживаются MP3, WAV, OGG, M4A, FLAC, AAC" })),
        ));
    };

    let b64_payload = req
        .data_base64
        .split_once("base64,")
        .map(|(_, b)| b)
        .unwrap_or(&req.data_base64)
        .trim();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64_payload)
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Некорректные аудиоданные base64" })),
            )
        })?;
    if decoded.is_empty() || decoded.len() > 10 * 1024 * 1024 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Размер файла должен быть от 1 байта до 10 МБ" })),
        ));
    }

    let dir = sounds_dir_for(&state);
    tokio::fs::create_dir_all(&dir).await.map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Не удалось создать папку sounds" })),
        )
    })?;
    remove_existing_custom_sounds_with_prefix(&dir, "custom_notif.").await;

    let stored_name = format!("custom_notif.{ext}");
    let target = dir.join(&stored_name);
    tokio::fs::write(&target, &decoded).await.map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Не удалось сохранить аудиофайл" })),
        )
    })?;

    let sanitized = {
        let mut guard = state.lock_processor();
        let mut s = guard.settings().clone();
        s.advanced.custom_notification_sound = Some(stored_name.clone());
        s.advanced.custom_notification_sound_name = Some(clean_orig.clone());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        guard.vault_mut().save_settings(&s, now).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Ошибка сохранения настроек" })),
            )
        })?;
        guard.reload_settings().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Ошибка перезагрузки настроек" })),
            )
        })?;
        s.privacy.passcode_hash = None;
        s.privacy.passcode_salt = None;
        s
    };

    state.notify_tray_settings(&sanitized);
    let _ = state
        .events_tx
        .send(DaemonPushEvent::SettingsUpdated(sanitized));

    Ok(Json(NotificationSoundUploadResponse {
        ok: true,
        file_name: stored_name,
        display_name: clean_orig,
        url: "/api/settings/notification-sound".to_string(),
    }))
}

async fn serve_notification_sound_handler(
    State(state): State<Arc<SharedDaemonState>>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let stored = {
        let guard = state.lock_processor();
        guard.settings().advanced.custom_notification_sound.clone()
    };
    let Some(fname) = stored.filter(|f| crate::notifications::is_safe_sound_filename(f)) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let Some((_, mime)) = sound_ext_and_mime(&fname) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let dir = sounds_dir_for(&state);
    let target = dir.join(&fname);
    let roots: Vec<PathBuf> = tokio::fs::canonicalize(&dir).await.into_iter().collect();
    stream_file_with_range(&target, &roots, mime, "no-store", &headers).await
}

async fn delete_notification_sound_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let dir = sounds_dir_for(&state);
    remove_existing_custom_sounds_with_prefix(&dir, "custom_notif.").await;

    let sanitized = {
        let mut guard = state.lock_processor();
        let mut s = guard.settings().clone();
        s.advanced.custom_notification_sound = None;
        s.advanced.custom_notification_sound_name = None;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        guard
            .vault_mut()
            .save_settings(&s, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        guard
            .reload_settings()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        s.privacy.passcode_hash = None;
        s.privacy.passcode_salt = None;
        s
    };

    state.notify_tray_settings(&sanitized);
    let _ = state
        .events_tx
        .send(DaemonPushEvent::SettingsUpdated(sanitized));

    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn upload_call_ringtone_handler(
    State(state): State<Arc<SharedDaemonState>>,
    Json(req): Json<UploadNotificationSoundRequest>,
) -> Result<Json<NotificationSoundUploadResponse>, (StatusCode, Json<serde_json::Value>)> {
    use base64::Engine as _;
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, Json(serde_json::json!({ "error": "Locked" }))));
    }
    let clean_orig = Path::new(req.file_name.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(['/', '\\', '\0']))
        .map(|s| s.chars().take(120).collect::<String>())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Некорректное имя файла" })),
            )
        })?;

    let Some((ext, _mime)) = sound_ext_and_mime(&clean_orig) else {
        return Err((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(serde_json::json!({ "error": "Поддерживаются MP3, WAV, OGG, M4A, FLAC, AAC" })),
        ));
    };

    let b64_payload = req
        .data_base64
        .split_once("base64,")
        .map(|(_, b)| b)
        .unwrap_or(&req.data_base64)
        .trim();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64_payload)
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Некорректные аудиоданные base64" })),
            )
        })?;
    if decoded.is_empty() || decoded.len() > 15 * 1024 * 1024 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Размер файла должен быть от 1 байта до 15 МБ" })),
        ));
    }

    let dir = sounds_dir_for(&state);
    tokio::fs::create_dir_all(&dir).await.map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Не удалось создать папку sounds" })),
        )
    })?;
    remove_existing_custom_sounds_with_prefix(&dir, "custom_ringtone.").await;

    let stored_name = format!("custom_ringtone.{ext}");
    let target = dir.join(&stored_name);
    tokio::fs::write(&target, &decoded).await.map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Не удалось сохранить аудиофайл" })),
        )
    })?;

    let sanitized = {
        let mut guard = state.lock_processor();
        let mut s = guard.settings().clone();
        s.advanced.custom_call_ringtone = Some(stored_name.clone());
        s.advanced.custom_call_ringtone_name = Some(clean_orig.clone());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        guard.vault_mut().save_settings(&s, now).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Ошибка сохранения настроек" })),
            )
        })?;
        guard.reload_settings().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Ошибка перезагрузки настроек" })),
            )
        })?;
        s.privacy.passcode_hash = None;
        s.privacy.passcode_salt = None;
        s
    };

    state.notify_tray_settings(&sanitized);
    let _ = state
        .events_tx
        .send(DaemonPushEvent::SettingsUpdated(sanitized));

    Ok(Json(NotificationSoundUploadResponse {
        ok: true,
        file_name: stored_name,
        display_name: clean_orig,
        url: "/api/settings/call-ringtone".to_string(),
    }))
}

async fn serve_call_ringtone_handler(
    State(state): State<Arc<SharedDaemonState>>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let stored = {
        let guard = state.lock_processor();
        guard.settings().advanced.custom_call_ringtone.clone()
    };
    let Some(fname) = stored.filter(|f| crate::notifications::is_safe_sound_filename(f)) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let Some((_, mime)) = sound_ext_and_mime(&fname) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let dir = sounds_dir_for(&state);
    let target = dir.join(&fname);
    let roots: Vec<PathBuf> = tokio::fs::canonicalize(&dir).await.into_iter().collect();
    stream_file_with_range(&target, &roots, mime, "no-store", &headers).await
}

async fn delete_call_ringtone_handler(
    State(state): State<Arc<SharedDaemonState>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err(StatusCode::LOCKED);
    }
    let dir = sounds_dir_for(&state);
    remove_existing_custom_sounds_with_prefix(&dir, "custom_ringtone.").await;

    let sanitized = {
        let mut guard = state.lock_processor();
        let mut s = guard.settings().clone();
        s.advanced.custom_call_ringtone = None;
        s.advanced.custom_call_ringtone_name = None;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        guard
            .vault_mut()
            .save_settings(&s, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        guard
            .reload_settings()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        s.privacy.passcode_hash = None;
        s.privacy.passcode_salt = None;
        s
    };

    state.notify_tray_settings(&sanitized);
    let _ = state
        .events_tx
        .send(DaemonPushEvent::SettingsUpdated(sanitized));

    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn transcribe_audio_handler(
    State(state): State<Arc<SharedDaemonState>>,
    AxPath((chat_id, message_id)): AxPath<(i64, i64)>,
) -> Result<Json<TranscribeAudioResponse>, (StatusCode, Json<serde_json::Value>)> {
    if state.is_locked.load(Ordering::SeqCst) {
        return Err((StatusCode::LOCKED, Json(serde_json::json!({ "error": "Locked" }))));
    }
    {
        let cache = state
            .transcription_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(hit) = cache.get(&(chat_id, message_id)) {
            if !hit.pending && !hit.text.is_empty() {
                return Ok(Json(hit.clone()));
            }
        }
    }

    let Some(tx) = state.clone_outbound() else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Нет подключения к Telegram" })),
        ));
    };
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    tx.send(OutboundCommand::TranscribeAudio {
        chat_id,
        message_id,
        reply: reply_tx,
    })
    .await
    .map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Канал MTProto недоступен" })),
        )
    })?;

    match tokio::time::timeout(std::time::Duration::from_secs(20), reply_rx).await {
        Ok(Ok(Ok(resp))) => {
            let final_resp = {
                let mut cache = state
                    .transcription_cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if let Some(existing) = cache.get(&(chat_id, message_id)) {
                    if !existing.pending && !existing.text.is_empty() && resp.pending {
                        existing.clone()
                    } else {
                        if !resp.text.is_empty() || !resp.pending {
                            if cache.len() >= 256 {
                                if let Some(oldest) = cache.keys().next().copied() {
                                    cache.remove(&oldest);
                                }
                            }
                            cache.insert((chat_id, message_id), resp.clone());
                        }
                        resp
                    }
                } else {
                    if !resp.text.is_empty() || !resp.pending {
                        if cache.len() >= 256 {
                            if let Some(oldest) = cache.keys().next().copied() {
                                cache.remove(&oldest);
                            }
                        }
                        cache.insert((chat_id, message_id), resp.clone());
                    }
                    resp
                }
            };
            Ok(Json(final_resp))
        }
        Ok(Ok(Err(msg))) => {
            let status = if msg.contains("Premium") {
                StatusCode::FORBIDDEN
            } else if msg.contains("Слишком много") {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::BAD_REQUEST
            };
            Err((status, Json(serde_json::json!({ "error": msg }))))
        }
        _ => Err((
            StatusCode::GATEWAY_TIMEOUT,
            Json(serde_json::json!({ "error": "Таймаут расшифровки Telegram" })),
        )),
    }
}

pub fn build_router(state: Arc<SharedDaemonState>) -> axum::Router {
    let cors = tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::predicate(|origin: &axum::http::HeaderValue, _| {
            if let Ok(origin_str) = origin.to_str() {
                if origin_str == "tauri://localhost"
                    || origin_str == "http://tauri.localhost"
                    || origin_str == "https://tauri.localhost"
                {
                    return true;
                }
                #[cfg(debug_assertions)]
                {
                    let is_local_origin = |prefix: &str| {
                        origin_str == prefix
                            || origin_str
                                .strip_prefix(prefix)
                                .and_then(|rest| rest.strip_prefix(':'))
                                .is_some_and(|port| port.parse::<u16>().is_ok())
                    };
                    if is_local_origin("http://localhost")
                        || is_local_origin("http://127.0.0.1")
                        || is_local_origin("https://localhost")
                        || is_local_origin("https://127.0.0.1")
                    {
                        return true;
                    }
                }
            }
            false
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::RANGE,
            header::IF_NONE_MATCH,
            axum::http::HeaderName::from_static("x-mirage-token"),
        ]);

    axum::Router::new()
        .route("/health", get(health_handler))
        .route("/api/status", get(status_handler))
        .route("/api/auth/state", get(auth_state_handler))
        .route("/api/auth/config", post(auth_config_handler))
        .route("/api/auth/qr/start", post(auth_qr_start_handler))
        .route("/api/auth/qr/poll", post(auth_qr_poll_handler))
        .route("/api/auth/phone/code", post(auth_phone_code_handler))
        .route("/api/auth/phone/verify", post(auth_phone_verify_handler))
        .route("/api/auth/password", post(auth_password_handler))
        .route("/api/auth/logout", post(auth_logout_handler))
        .route("/api/chats", get(list_chats_handler))
        .route("/api/chats/create-group", post(create_group_handler))
        .route("/api/chats/create-channel", post(create_channel_handler))
        .route("/api/chats/mark-all-read", post(mark_all_chats_read_handler))
        .route("/api/avatars/{peer_id}/{photo_id}", get(get_chat_avatar_by_photo_handler))
        .route("/api/avatars/{peer_id}", get(get_chat_avatar_handler))
        .route("/api/chats/{chat_id}/avatar", get(get_chat_avatar_handler))
        .route("/api/chats/{chat_id}/metadata", get(get_chat_metadata_handler))
        .route("/api/chats/{chat_id}/info", get(get_chat_info_handler))
        .route("/api/chats/{chat_id}/shared", get(get_chat_shared_tab_handler))
        .route("/api/chats/{chat_id}/photos", get(get_peer_photos_handler))
        .route("/api/chats/{chat_id}/photos/{photo_id}", get(get_peer_photo_bytes_handler))
        .route("/api/chats/{chat_id}/read-local", post(mark_chat_read_local_handler))
        .route("/api/chats/{chat_id}/read", post(mark_chat_read_handler))
        .route(
            "/api/chats/{chat_id}/read-contents",
            post(mark_messages_contents_read_handler),
        )
        .route("/api/chats/{chat_id}/typing", post(send_typing_handler))
        .route("/api/account/presence", post(set_presence_handler))
        .route(
            "/api/chats/{chat_id}/participants",
            get(get_chat_participants_handler),
        )
        .route("/api/chats/{chat_id}/join", post(join_chat_handler))
        .route("/api/chats/{chat_id}/leave", post(leave_chat_handler))
        .route("/api/chats/{chat_id}/archive", post(archive_chat_handler))
        .route("/api/chats/{chat_id}/block", post(block_peer_handler))
        .route("/api/chats/{chat_id}/gifts", get(get_peer_gifts_handler))
        .route("/api/chats/{chat_id}/music", get(get_peer_saved_music_handler))
        .route("/api/chats/{chat_id}/mute", post(mute_chat_handler))
        .route("/api/chats/{chat_id}/media-all", get(list_chat_media_handler))
        .route(
            "/api/chats/{chat_id}/scroll-state",
            get(get_scroll_state_handler).put(put_scroll_state_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages",
            get(list_messages_handler).post(send_message_handler),
        )
        .route(
            "/api/chats/{chat_id}/media",
            post(upload_media_handler).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/chats/{chat_id}/document",
            post(send_document_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}",
            patch(edit_message_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/forward",
            post(forward_messages_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/pin",
            post(pin_message_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/reaction",
            post(send_reaction_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/edits",
            get(get_edits_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/media",
            get(get_message_media_bytes_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/thumb",
            get(get_message_thumb_handler),
        )
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/media-records",
            get(get_media_handler),
        )
        .route("/api/media/batch", post(batch_media_handler))
        .route("/api/media/{media_id}", get(serve_media_bytes_handler))
        .route("/api/documents/{document_id}", get(serve_document_bytes_handler))
        .route("/api/documents/{document_id}/thumb", get(serve_document_thumb_handler))
        .route("/api/lottie/{document_id}", get(serve_lottie_json_handler))
        .route("/api/reactions/available", get(get_available_reactions_handler))
        .route("/api/search", get(search_messages_handler))
        .route("/api/search/global", get(global_search_handler))
        .route("/api/vault/items", get(list_vault_items_handler))
        .route("/api/contacts", get(list_contacts_handler))
        .route("/api/contacts/search", get(search_contacts_handler))
        .route("/api/calls", get(list_calls_handler))
        .route("/api/calls/start", post(start_call_handler))
        .route("/api/calls/accept", post(accept_call_handler))
        .route("/api/calls/discard", post(discard_call_handler))
        .route("/api/calls/signaling", post(send_call_signaling_handler))
        .route("/api/calls/diag", post(call_diag_handler))
        .route(
            "/api/settings",
            get(get_settings_handler).put(update_settings_handler),
        )
        .route("/api/system/trim-ram", post(trim_ram_handler))
        .route("/api/events", get(events_handler))
        // Multi-account
        .route(
            "/api/accounts",
            get(list_accounts_handler).post(add_account_handler),
        )
        .route(
            "/api/accounts/{id}/activate",
            post(activate_account_handler),
        )
        .route(
            "/api/accounts/{id}",
            patch(update_account_handler).delete(remove_account_handler),
        )
        .route(
            "/api/accounts/{id}/avatar",
            get(get_account_avatar_handler),
        )
        .route("/api/profile", get(get_profile_handler))
        .route("/api/profile/update", post(update_profile_info_handler))
        .route("/api/profile/color", post(update_profile_color_handler))
        .route(
            "/api/profile/emoji-status",
            post(update_emoji_status_handler),
        )
        .route(
            "/api/profile/avatar",
            get(get_profile_avatar_handler)
                .post(upload_profile_avatar_handler)
                .layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        // Folders
        .route(
            "/api/folders",
            get(list_folders_handler).put(upsert_folder_handler),
        )
        .route("/api/folders/{id}", delete(delete_folder_handler))
        // Security & Passcode
        .route("/api/security/sessions", get(list_sessions_handler))
        .route(
            "/api/security/sessions/others",
            delete(terminate_all_other_sessions_handler),
        )
        .route("/api/security/sessions/{hash}", delete(terminate_session_handler))
        .route("/api/security/2fa", post(update_2fa_password_handler))
        .route(
            "/api/security/email/send-code",
            post(send_login_email_code_handler),
        )
        .route(
            "/api/security/email/verify",
            post(verify_login_email_handler),
        )
        .route("/api/security/lock-status", get(get_lock_status_handler))
        .route("/api/security/passcode", post(set_passcode_handler))
        .route("/api/security/unlock", post(unlock_handler))
        .route("/api/security/lock", post(lock_handler))
        .route("/api/storage/stats", get(storage_stats_handler))
        .route("/api/storage/clear", post(storage_clear_handler))
        // Stickers, GIFs, Export, Showcase & Audio
        .route("/api/stickers/catalog", get(get_stickers_catalog_handler))
        .route("/api/gifs/search", get(search_gifs_handler))
        .route("/api/chats/{chat_id}/export", post(export_chat_history_handler))
        .route(
            "/api/stickers/set-by-doc/{document_id}",
            get(get_sticker_set_by_doc_handler),
        )
        .route("/api/stickers/set/install", post(install_sticker_set_handler))
        .route(
            "/api/stickers/set/uninstall",
            post(uninstall_sticker_set_handler),
        )
        .route("/api/stickers/fave", post(fave_sticker_handler))
        .route("/api/profile/showcase", get(get_profile_showcase_handler))
        .route("/api/profile/extended", get(get_profile_extended_handler))
        .route("/api/profile/birthday", post(update_birthday_handler))
        .route("/api/profile/personal-channel", post(update_personal_channel_handler))
        .route(
            "/api/profile/gifts/visibility",
            post(toggle_star_gift_visibility_handler),
        )
        .route(
            "/api/profile/background-emojis",
            get(get_background_emojis_handler),
        )
        .route("/api/profile/username/check", get(check_username_handler))
        .route("/api/profile/username", post(update_username_handler))
        .route("/api/stories/archive", get(get_stories_archive_handler))
        .route(
            "/api/stories/pinned/{peer_id}",
            get(get_pinned_stories_handler),
        )
        .route("/api/stories/toggle-pinned", post(toggle_story_pinned_handler))
        .route("/api/stories/{story_id}/thumb", get(serve_story_thumb_handler))
        .route("/api/stories/{story_id}/media", get(serve_story_full_handler))
        .route("/api/privacy/overview", get(get_privacy_overview_handler))
        .route("/api/privacy/rule", post(set_privacy_rule_handler))
        .route("/api/privacy/default-ttl", post(set_default_ttl_handler))
        .route("/api/privacy/account-ttl", post(set_account_ttl_handler))
        .route("/api/privacy/global", post(set_global_privacy_handler))
        .route("/api/privacy/blocked", get(get_blocked_peers_handler))
        .route("/api/privacy/unblock", post(unblock_user_handler))
        .route(
            "/api/privacy/web-sessions",
            get(get_web_sessions_handler).delete(reset_all_web_sessions_handler),
        )
        .route("/api/privacy/web-sessions/{hash}", delete(reset_web_session_handler))
        .route("/api/messages/translate", post(translate_message_handler))
        .route("/api/gifts/catalog", get(get_gift_catalog_handler))
        .route("/api/gifts/send", post(send_gift_handler))
        .route("/api/premium/promo", get(get_premium_promo_handler))
        .route("/api/premium/open-bot", post(open_premium_bot_handler))
        .route(
            "/api/wallpapers",
            get(list_wallpapers_handler)
                .post(upload_wallpaper_handler)
                .layer(DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .route(
            "/api/wallpapers/{filename}",
            get(serve_wallpaper_handler).delete(delete_wallpaper_handler),
        )
        .route("/api/audio/denoise", post(audio_denoise_handler))
        .route("/api/music/album-art", get(serve_album_art_handler))
        .route("/api/chats/{chat_id}/voice", post(send_voice_handler))
        .route(
            "/api/chats/{chat_id}/messages/{message_id}/transcribe",
            post(transcribe_audio_handler),
        )
        .route(
            "/api/settings/notification-sound",
            get(serve_notification_sound_handler)
                .post(upload_notification_sound_handler)
                .delete(delete_notification_sound_handler)
                .layer(DefaultBodyLimit::max(15 * 1024 * 1024)),
        )
        .route(
            "/api/settings/call-ringtone",
            get(serve_call_ringtone_handler)
                .post(upload_call_ringtone_handler)
                .delete(delete_call_ringtone_handler)
                .layer(DefaultBodyLimit::max(28 * 1024 * 1024)),
        )
        .route("/api/notifications/bulk-mute", post(bulk_mute_chats_handler))
        .route(
            "/api/chats/{chat_id}/messages/batch-delete",
            post(batch_delete_messages_handler),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            lock_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(cors)
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(state)
}

pub async fn run_ipc_server(
    state: Arc<SharedDaemonState>,
    data_dir: PathBuf,
    port: u16,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> anyhow::Result<()> {
    let bind_addr = format!("127.0.0.1:{}", port);
    let listener = match tokio::net::TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) if port != 0 => {
            tracing::warn!("Failed to bind to {bind_addr} ({e}), falling back to 127.0.0.1:0");
            tokio::net::TcpListener::bind("127.0.0.1:0").await?
        }
        Err(e) => return Err(e.into()),
    };

    let local_addr = listener.local_addr()?;
    let assigned_port = local_addr.port();

    let info = IpcConnectionInfo {
        host: "127.0.0.1".to_string(),
        port: assigned_port,
        token: state.token.clone(),
        pid: std::process::id(),
    };

    let ipc_file = write_connection_info(&data_dir, &info)?;
    tracing::info!(
        "Mirage IPC server running on http://127.0.0.1:{} (token file: {})",
        assigned_port,
        ipc_file.display()
    );

    let router = build_router(state.clone());
    let shutdown_signal = async move {
        while shutdown_rx.changed().await.is_ok() {
            if *shutdown_rx.borrow() {
                break;
            }
        }
    };

    let serve_res = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal)
        .await;

    let _ = std::fs::remove_file(&ipc_file);
    serve_res?;
    tracing::info!("Mirage IPC server terminated gracefully");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[test]
    fn test_parse_byte_range_cases() {
        assert_eq!(parse_byte_range(None, 100), Ok(None));
        assert_eq!(parse_byte_range(Some("bytes=0-3"), 10), Ok(Some((0, 3))));
        assert_eq!(parse_byte_range(Some("bytes=5-"), 10), Ok(Some((5, 9))));
        assert_eq!(parse_byte_range(Some("bytes=-4"), 10), Ok(Some((6, 9))));
        assert_eq!(parse_byte_range(Some("bytes=0-999"), 10), Ok(Some((0, 9))));
        assert_eq!(
            parse_byte_range(Some("bytes=10-12"), 10),
            Err(StatusCode::RANGE_NOT_SATISFIABLE)
        );
        assert_eq!(
            parse_byte_range(Some("bytes=5-2"), 10),
            Err(StatusCode::RANGE_NOT_SATISFIABLE)
        );
    }

    #[tokio::test]
    async fn test_http_range_206_vault_items_and_media_upload() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("ipc_ext.db");
        let media_root = tmp.path().join("media");
        let mut vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 4242,
                chat_type: tg_core::models::ChatType::Private,
                title: "Elena".to_string(),
                username: Some("elena".to_string()),
                unread_count: 0,
                last_message_id: Some(1),
                updated_at: 100,
                ..Default::default()
            })
            .expect("upsert chat");

        vault
            .save_message(&MessageRecord {
                chat_id: 4242,
                message_id: 1,
                sender_id: Some(4242),
                sender_name: Some("Elena".to_string()),
                text: "Deleted secret".to_string(),
                sent_at: 100,
                ..Default::default()
            })
            .expect("save msg");
        vault
            .mark_messages_deleted(4242, &[1], 200)
            .expect("mark deleted");

        let media_rec = vault
            .save_media_bytes(
                4242,
                2,
                MediaKind::Video,
                Some("clip.mp4"),
                Some("video/mp4"),
                false,
                250,
                b"0123456789ABCDEF",
            )
            .expect("save video");

        vault
            .save_message(&MessageRecord {
                chat_id: 4242,
                message_id: 2,
                sender_id: Some(4242),
                sender_name: Some("Elena".to_string()),
                text: String::new(),
                sent_at: 250,
                has_media: true,
                media_kind: Some(MediaKind::Video),
                media_file_name: Some("clip.mp4".to_string()),
                media_duration_secs: Some(18),
                media_size_bytes: Some(16),
                ..Default::default()
            })
            .expect("save video msg");

        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(16);
        let token = "test-range-tok".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = Arc::new(SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state);

        // 1. HTTP Range 206 Partial Content
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!("/api/media/{}", media_rec.id))
            .header("X-Mirage-Token", &token)
            .header("Range", "bytes=4-7")
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            res.headers().get("content-range").unwrap().to_str().unwrap(),
            "bytes 4-7/16"
        );
        let chunk = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&chunk[..], b"4567");

        // 2. Single-query Vault items endpoint
        let req_v = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/vault/items?filter=deleted")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_v = app.clone().oneshot(req_v).await.unwrap();
        assert_eq!(res_v.status(), StatusCode::OK);
        let v_bytes = res_v.into_body().collect().await.unwrap().to_bytes();
        let items: Vec<VaultItemRecord> = serde_json::from_slice(&v_bytes).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].chat_title, "Elena");

        // 3. Upload media locally via POST /api/chats/{chat_id}/media
        let req_up = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/4242/media?filename=test_photo.png&mime=image%2Fpng&as_photo=true")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::from(b"PNGDATA123".to_vec()))
            .unwrap();
        let res_up = app.clone().oneshot(req_up).await.unwrap();
        assert_eq!(res_up.status(), StatusCode::OK);
        let up_bytes = res_up.into_body().collect().await.unwrap().to_bytes();
        let sent: SendMessageResponse = serde_json::from_slice(&up_bytes).unwrap();
        assert!(sent.message.has_media);
        assert_eq!(sent.message.media_kind, Some(MediaKind::Photo));
        assert_eq!(sent.message.media_size_bytes, Some(10));

        // 4. Thumbnail endpoint returns uploaded photo bytes non-empty and media-all lists both items
        let req_thumb = Request::builder().header("Host", "127.0.0.1:17420")
            .uri(format!("/api/chats/4242/messages/{}/thumb", sent.message.message_id))
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_thumb = app.clone().oneshot(req_thumb).await.unwrap();
        assert_eq!(res_thumb.status(), StatusCode::OK);
        let thumb_bytes = res_thumb.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&thumb_bytes[..], b"PNGDATA123");

        let req_mall = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/4242/media-all")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_mall = app.clone().oneshot(req_mall).await.unwrap();
        assert_eq!(res_mall.status(), StatusCode::OK);
        let mall_bytes = res_mall.into_body().collect().await.unwrap().to_bytes();
        let mall: Vec<MediaRecord> = serde_json::from_slice(&mall_bytes).unwrap();
        assert!(mall.len() >= 2);
        assert!(mall.iter().any(|m| m.message_id == 2 && m.duration_secs == Some(18)));
    }

    #[tokio::test]
    async fn test_ipc_chat_interactions_and_lock_guard() {
        use axum::http::{Request, StatusCode};
        use http_body_util::BodyExt;
        use tg_core::ipc::{ForwardMessagesResponse, MessagesPageResponse};
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("interactions.db");
        let media_root = tmp.path().join("media");
        let mut vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 1001,
                chat_type: tg_core::models::ChatType::Private,
                title: "Алиса".to_string(),
                updated_at: 1000,
                ..Default::default()
            })
            .expect("upsert 1001");
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 2002,
                chat_type: tg_core::models::ChatType::Group,
                title: "Target Chat".to_string(),
                updated_at: 1000,
                ..Default::default()
            })
            .expect("upsert 2002");

        for mid in 1..=5 {
            vault
                .save_message(&MessageRecord {
                    chat_id: 1001,
                    message_id: mid,
                    sender_id: Some(1),
                    sender_name: Some("Me".to_string()),
                    text: format!("message {mid}"),
                    sent_at: 1000 + mid,
                    is_outgoing: true,
                    ..Default::default()
                })
                .expect("save msg");
        }

        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).expect("processor");
        let (events_tx, _) = tokio::sync::broadcast::channel(32);
        let token = "test-interactions-tok".to_string();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = Arc::new(SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state.clone());

        // 1. PATCH /api/chats/1001/messages/3 edits text and preserves old text in edit history
        let req_edit = Request::builder().header("Host", "127.0.0.1:17420")
            .method("PATCH")
            .uri("/api/chats/1001/messages/3")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                serde_json::to_vec(&EditMessageRequest {
                    text: "edited message 3".to_string(),
                })
                .unwrap(),
            ))
            .unwrap();
        let res_edit = app.clone().oneshot(req_edit).await.unwrap();
        assert_eq!(res_edit.status(), StatusCode::OK);
        let edited: MessageRecord = serde_json::from_slice(
            &res_edit.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(edited.text, "edited message 3");
        assert!(edited.edited_at.is_some());

        // 2. POST /api/chats/1001/messages/3/reaction adds & toggles off reaction
        let req_react = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/1001/messages/3/reaction")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                serde_json::to_vec(&SendReactionRequest {
                    emoji: Some("🔥".to_string()),
                    custom_emoji_id: None,
                    remove: false,
                })
                .unwrap(),
            ))
            .unwrap();
        let res_react = app.clone().oneshot(req_react).await.unwrap();
        assert_eq!(res_react.status(), StatusCode::OK);
        let reactions: Vec<MessageReactionRecord> = serde_json::from_slice(
            &res_react.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(reactions.len(), 1);
        assert_eq!(reactions[0].emoji, "🔥");
        assert!(reactions[0].chosen);

        // 3. POST /api/chats/1001/messages/forward copies into chat 2002
        let req_fwd = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/1001/messages/forward")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                serde_json::to_vec(&ForwardMessagesRequest {
                    to_chat_id: 2002,
                    message_ids: vec![3, 4],
                })
                .unwrap(),
            ))
            .unwrap();
        let res_fwd = app.clone().oneshot(req_fwd).await.unwrap();
        assert_eq!(res_fwd.status(), StatusCode::OK);
        let fwd_resp: ForwardMessagesResponse = serde_json::from_slice(
            &res_fwd.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(fwd_resp.messages.len(), 2);
        assert_eq!(fwd_resp.messages[0].chat_id, 2002);
        assert_eq!(fwd_resp.messages[0].text, "edited message 3");

        // 4. POST /api/chats/1001/messages/3/pin
        let req_pin = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/1001/messages/3/pin")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                serde_json::to_vec(&PinMessageRequest {
                    silent: true,
                    unpin: false,
                })
                .unwrap(),
            ))
            .unwrap();
        let res_pin = app.clone().oneshot(req_pin).await.unwrap();
        assert_eq!(res_pin.status(), StatusCode::OK);

        // 5. GET /api/chats/1001/messages?before_id=5&limit=2 -> { messages: [3, 4], has_more: true }
        let req_page1 = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/1001/messages?before_id=5&limit=2")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_page1 = app.clone().oneshot(req_page1).await.unwrap();
        assert_eq!(res_page1.status(), StatusCode::OK);
        let page1: MessagesPageResponse = serde_json::from_slice(
            &res_page1.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert!(page1.has_more);
        assert_eq!(
            page1.messages.iter().map(|m| m.message_id).collect::<Vec<_>>(),
            vec![3, 4]
        );
        assert_eq!(page1.messages[0].reactions[0].emoji, "🔥");
        assert!(page1.has_more_older);
        assert!(page1.has_more_newer);

        // 5b. PUT/GET /api/chats/1001/scroll-state + ?around_id + ?after_id
        let req_put_scroll = Request::builder().header("Host", "127.0.0.1:17420")
            .method("PUT")
            .uri("/api/chats/1001/scroll-state")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                r#"{"anchor_message_id":3,"anchor_offset_px":-12.5,"at_bottom":false}"#,
            ))
            .unwrap();
        let res_put_scroll = app.clone().oneshot(req_put_scroll).await.unwrap();
        assert_eq!(res_put_scroll.status(), StatusCode::OK);

        let req_get_scroll = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/1001/scroll-state")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_get_scroll = app.clone().oneshot(req_get_scroll).await.unwrap();
        assert_eq!(res_get_scroll.status(), StatusCode::OK);
        let saved_scroll: ChatScrollState = serde_json::from_slice(
            &res_get_scroll.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(saved_scroll.anchor_message_id, Some(3));
        assert!(!saved_scroll.at_bottom);

        let req_around = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/1001/messages?around_id=3&limit=24")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_around = app.clone().oneshot(req_around).await.unwrap();
        assert_eq!(res_around.status(), StatusCode::OK);
        let page_around: MessagesPageResponse = serde_json::from_slice(
            &res_around.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(page_around.messages.len(), 5);
        assert!(!page_around.has_more_older);
        assert!(!page_around.has_more_newer);

        let req_after = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/1001/messages?after_id=3&limit=1")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_after = app.clone().oneshot(req_after).await.unwrap();
        assert_eq!(res_after.status(), StatusCode::OK);
        let page_after: MessagesPageResponse = serde_json::from_slice(
            &res_after.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(
            page_after.messages.iter().map(|m| m.message_id).collect::<Vec<_>>(),
            vec![4]
        );
        assert!(page_after.has_more_newer);

        // 5c. POST /api/chats/1001/mute toggles is_muted in SQLite + channel /gifts stays []
        let req_mute = Request::builder().header("Host", "127.0.0.1:17420")
            .method("POST")
            .uri("/api/chats/1001/mute")
            .header("X-Mirage-Token", &token)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(r#"{"muted":true}"#))
            .unwrap();
        let res_mute = app.clone().oneshot(req_mute).await.unwrap();
        assert_eq!(res_mute.status(), StatusCode::OK);
        let mute_resp: MuteChatResponse = serde_json::from_slice(
            &res_mute.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert!(mute_resp.is_muted);
        assert!(state
            .lock_processor()
            .vault()
            .get_chat(1001)
            .unwrap()
            .unwrap()
            .is_muted);

        let _ = state.lock_processor().vault().upsert_chat(&ChatRecord {
            chat_id: -100777,
            chat_type: tg_core::models::ChatType::Channel,
            title: "Channel Test".to_string(),
            updated_at: 1000,
            can_send_messages: false,
            ..Default::default()
        });
        let req_chan_gifts = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/chats/-100777/gifts")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_chan_gifts = app.clone().oneshot(req_chan_gifts).await.unwrap();
        assert_eq!(res_chan_gifts.status(), StatusCode::OK);
        let chan_gifts: Vec<StarGiftRecord> = serde_json::from_slice(
            &res_chan_gifts.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert!(chan_gifts.is_empty());

        // 5d. Persistent disk cache /api/avatars/{peer_id} + Cache-Control immutable + negative cache
        let cache_av_path = state.lock_processor().vault().cache_avatar_path(1001);
        std::fs::write(&cache_av_path, b"\xFF\xD8\xFF\xE0AVATARDATA").expect("write avatar cache");
        let req_av = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/avatars/1001")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_av = app.clone().oneshot(req_av).await.unwrap();
        assert_eq!(res_av.status(), StatusCode::OK);
        assert_eq!(
            res_av.headers().get(header::CACHE_CONTROL).unwrap().to_str().unwrap(),
            "public, max-age=31536000, immutable"
        );
        let av_bytes = res_av.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&av_bytes[..], b"\xFF\xD8\xFF\xE0AVATARDATA");

        state
            .lock_processor()
            .vault()
            .set_avatar_cache_state(999999, false, 9_999_999_999)
            .expect("seed no_avatar");
        let req_no_av = Request::builder().header("Host", "127.0.0.1:17420")
            .uri("/api/avatars/999999")
            .header("X-Mirage-Token", &token)
            .body(axum::body::Body::empty())
            .unwrap();
        let res_no_av = app.clone().oneshot(req_no_av).await.unwrap();
        assert_eq!(res_no_av.status(), StatusCode::NOT_FOUND);

        // 5e. Block 1 & 2: photo_id sharded avatar cache, HTTP 206 video Range streaming, AvailableReactions + gunzip .tgs -> /api/lottie/{id}
        state
            .lock_processor()
            .vault()
            .upsert_peer_photo(1001, Some(777888999), None, 1_733_000_000)
            .expect("upsert peer photo");
        let small_p = state
            .lock_processor()
            .vault()
            .cache_avatar_path_by_photo(1001, 777888999, "small");
        let big_p = state
            .lock_processor()
            .vault()
            .cache_avatar_path_by_photo(1001, 777888999, "big");
        std::fs::write(&small_p, b"SMALL_AVATAR").unwrap();
        std::fs::write(&big_p, b"BIG_AVATAR_BYTES").unwrap();

        let res_av_small = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/avatars/1001/777888999?size=small")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_av_small.status(), StatusCode::OK);
        assert_eq!(
            &res_av_small.into_body().collect().await.unwrap().to_bytes()[..],
            b"SMALL_AVATAR"
        );

        let res_av_big = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/avatars/1001/777888999?size=big")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_av_big.status(), StatusCode::OK);
        assert_eq!(
            &res_av_big.into_body().collect().await.unwrap().to_bytes()[..],
            b"BIG_AVATAR_BYTES"
        );

        // Video 206 Partial Content streaming test
        let vid_path = state.lock_processor().vault().cache_message_media_path(
            1001,
            3,
            MediaKind::Video,
            Some("clip.mp4"),
            Some("video/mp4"),
        );
        let mut fake_mp4 = vec![0u8; 4096];
        for (idx, b) in fake_mp4.iter_mut().enumerate() {
            *b = (idx % 251) as u8;
        }
        std::fs::write(&vid_path, &fake_mp4).unwrap();
        let res_vid = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/chats/1001/messages/3/media")
                    .header("X-Mirage-Token", &token)
                    .header("Range", "bytes=100-399")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_vid.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            res_vid.headers().get(header::ACCEPT_RANGES).unwrap().to_str().unwrap(),
            "bytes"
        );
        assert_eq!(
            res_vid.headers().get(header::CONTENT_RANGE).unwrap().to_str().unwrap(),
            "bytes 100-399/4096"
        );
        let slice_bytes = res_vid.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&slice_bytes[..], &fake_mp4[100..=399]);

        // AvailableReactions + gunzip .tgs -> JSON /api/lottie/{doc_id}
        {
            let guard = state.lock_processor();
            guard
                .vault()
                .save_available_reactions(
                    99,
                    &[tg_core::models::AvailableReactionRecord {
                        emoji: "🔥".to_string(),
                        title: "Fire".to_string(),
                        center_icon_doc_id: Some(777001),
                        center_icon_doc_id_str: Some("777001".to_string()),
                        around_doc_id: Some(777002),
                        around_doc_id_str: Some("777002".to_string()),
                        ..Default::default()
                    }],
                    9_999_999_999,
                )
                .unwrap();
            let tgs_path = guard.vault().cache_root().join("docs").join("777001.tgs");
            let tgs_bytes = tg_core::gzip_tgs_bytes(br#"{"v":"5.7.4","fr":60,"op":20}"#).unwrap();
            std::fs::write(&tgs_path, tgs_bytes).unwrap();
        }
        let res_avail = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/reactions/available")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_avail.status(), StatusCode::OK);
        let avail_body: AvailableReactionsResponse = serde_json::from_slice(
            &res_avail.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(avail_body.hash, 99);
        assert_eq!(
            avail_body.reactions[0].center_icon_url.as_deref(),
            Some("/api/lottie/777001")
        );

        let res_lottie = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/lottie/777001")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_lottie.status(), StatusCode::OK);
        assert_eq!(
            res_lottie.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),
            "application/json"
        );
        let lottie_bytes = res_lottie.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&lottie_bytes[..], br#"{"v":"5.7.4","fr":60,"op":20}"#);

        // 6. Locked daemon -> 423 LOCKED on all endpoints
        state.is_locked.store(true, Ordering::SeqCst);
        for (method, uri, body) in [
            ("PATCH", "/api/chats/1001/messages/3", Some(r#"{"text":"x"}"#)),
            ("POST", "/api/chats/1001/messages/3/reaction", Some(r#"{"emoji":"👍"}"#)),
            ("POST", "/api/chats/1001/messages/forward", Some(r#"{"to_chat_id":2002,"message_ids":[3]}"#)),
            ("POST", "/api/chats/1001/messages/3/pin", Some(r#"{"silent":true,"unpin":false}"#)),
            ("GET", "/api/chats/1001/messages?before_id=5&limit=2", None),
            ("GET", "/api/chats/1001/messages?around_id=3&limit=24", None),
            ("GET", "/api/chats/1001/scroll-state", None),
            ("PUT", "/api/chats/1001/scroll-state", Some(r#"{"anchor_message_id":null,"anchor_offset_px":0,"at_bottom":true}"#)),
            ("POST", "/api/chats/1001/mute", Some(r#"{"muted":false}"#)),
            ("GET", "/api/reactions/available", None),
            ("GET", "/api/lottie/777001", None),
        ] {
            let mut builder = Request::builder().header("Host", "127.0.0.1:17420")
                .method(method)
                .uri(uri)
                .header("X-Mirage-Token", &token);
            let req = if let Some(b) = body {
                builder = builder.header("Content-Type", "application/json");
                builder.body(axum::body::Body::from(b.as_bytes().to_vec())).unwrap()
            } else {
                builder.body(axum::body::Body::empty()).unwrap()
            };
            let res = app.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::LOCKED, "expected 423 on {method} {uri}");
        }
    }

    #[tokio::test]
    async fn wallpaper_gallery_upload_list_serve_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let vault = tg_storage::Vault::open(dir.path().join("wp.db"), dir.path().join("media")).unwrap();
        let processor = EventProcessor::new(vault, 20 * 1024 * 1024).unwrap();
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(dir.path()).unwrap();
        let token = "wp-token".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state);

        // Sanitizer blocks path traversal
        assert!(sanitize_wallpaper_filename("../secret.jpg").is_none());
        assert!(sanitize_wallpaper_filename("a/b.png").is_none());
        assert_eq!(
            sanitize_wallpaper_filename("wp_123_abc.png").as_deref(),
            Some("wp_123_abc.png")
        );

        // Valid minimal PNG header + payload
        let png_bytes: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];
        let upload_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/wallpapers")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::from(png_bytes.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(upload_res.status(), StatusCode::OK);
        let uploaded: WallpaperItem = serde_json::from_slice(
            &upload_res.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert!(uploaded.url.starts_with("/api/wallpapers/wp_"));
        assert!(uploaded.url.ends_with(".png"));

        // List returns uploaded wallpaper
        let list_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/wallpapers")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_res.status(), StatusCode::OK);
        let listed: Vec<WallpaperItem> = serde_json::from_slice(
            &list_res.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, uploaded.name);

        // Serve returns exact bytes with image/png
        let get_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri(&uploaded.url)
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_res.status(), StatusCode::OK);
        assert_eq!(
            get_res.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),
            "image/png"
        );
        let served = get_res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&served[..], &png_bytes[..]);

        // Delete removes wallpaper
        let del_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("DELETE")
                    .uri(&uploaded.url)
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn test_step31_notification_sound_and_transcribe_cache() {
        use base64::Engine as _;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("notif.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");
        let processor = EventProcessor::new(vault, 1024 * 1024).expect("processor");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let token = "notif-token".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state.clone());

        let fake_wav = b"RIFF\x24\x00\x00\x00WAVEfmt ";
        let req_body = serde_json::json!({
            "file_name": "ping.wav",
            "data_base64": base64::engine::general_purpose::STANDARD.encode(fake_wav),
        });
        let up_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/settings/notification-sound")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(req_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(up_res.status(), StatusCode::OK);
        let up_json: NotificationSoundUploadResponse =
            serde_json::from_slice(&up_res.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(up_json.file_name, "custom_notif.wav");
        assert_eq!(up_json.display_name, "ping.wav");

        let get_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/settings/notification-sound")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_res.status(), StatusCode::OK);
        assert_eq!(
            get_res
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap(),
            "audio/wav"
        );
        let got_bytes = get_res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&got_bytes[..], fake_wav);

        // Cached transcription returns immediately without outbound MTProto
        state.transcription_cache.lock().unwrap().insert(
            (42, 100),
            TranscribeAudioResponse {
                transcription_id: 9911,
                text: "Готовый текст".to_string(),
                pending: false,
                trial_remains_num: None,
                trial_remains_until_date: None,
            },
        );
        let tr_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/42/messages/100/transcribe")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(tr_res.status(), StatusCode::OK);
        let tr_json: TranscribeAudioResponse =
            serde_json::from_slice(&tr_res.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(tr_json.text, "Готовый текст");
        assert!(!tr_json.pending);

        let del_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("DELETE")
                    .uri("/api/settings/notification-sound")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_step35_call_ringtone_upload_serve_delete() {
        use base64::Engine as _;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("ring.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");
        let processor = EventProcessor::new(vault, 1024 * 1024).expect("processor");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let token = "ring-token".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state.clone());

        // First upload notification sound to verify ringtone upload/delete does not clobber it
        let notif_wav = b"RIFF\x24\x00\x00\x00WAVEfmt ";
        let up_notif = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/settings/notification-sound")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({
                            "file_name": "notif.wav",
                            "data_base64": base64::engine::general_purpose::STANDARD.encode(notif_wav),
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(up_notif.status(), StatusCode::OK);

        let fake_mp3 = b"ID3\x03\x00\x00\x00\x00\x00\x00ringtone-bytes";
        let up_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/settings/call-ringtone")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({
                            "file_name": "cs_ring.mp3",
                            "data_base64": base64::engine::general_purpose::STANDARD.encode(fake_mp3),
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(up_res.status(), StatusCode::OK);
        let up_json: NotificationSoundUploadResponse =
            serde_json::from_slice(&up_res.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(up_json.file_name, "custom_ringtone.mp3");
        assert_eq!(up_json.display_name, "cs_ring.mp3");
        assert_eq!(up_json.url, "/api/settings/call-ringtone");

        let get_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/settings/call-ringtone")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_res.status(), StatusCode::OK);
        assert_eq!(
            get_res.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),
            "audio/mpeg"
        );
        let served = get_res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&served[..], fake_mp3);

        let del_res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("DELETE")
                    .uri("/api/settings/call-ringtone")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::OK);

        // Notification sound must still be intact
        let notif_still = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri("/api/settings/notification-sound")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(notif_still.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_step35_mark_chat_read_respects_ghost_policy() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("read.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");
        let processor = EventProcessor::new(vault, 1024 * 1024).expect("processor");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let token = "read-token".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let (out_tx, mut out_rx) = tokio::sync::mpsc::channel(8);
        *state.lock_outbound() = Some(out_tx);
        let app = build_router(state.clone());

        // 1. Default (Ghost OFF): sends MarkChatRead outbound
        let responder = tokio::spawn(async move {
            if let Some(OutboundCommand::MarkChatRead {
                chat_id,
                max_id,
                force,
                reply,
            }) = out_rx.recv().await
            {
                assert_eq!(chat_id, 1001);
                assert_eq!(max_id, 55);
                assert!(!force);
                let _ = reply.send(Ok(true));
            }
            out_rx
        });
        let res_off = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/1001/read")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"max_id":55}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_off.status(), StatusCode::OK);
        let body_off: serde_json::Value =
            serde_json::from_slice(&res_off.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(body_off["read_in_telegram"], true);
        let mut out_rx = responder.await.unwrap();

        // 2. Ghost ON (hide_read_receipts = true): MUST NOT send MarkChatRead outbound
        {
            let mut proc = state.lock_processor();
            let mut s = proc.settings().clone();
            s.ghost.hide_read_receipts = true;
            proc.vault_mut().save_settings(&s, 1700000100).unwrap();
            proc.reload_settings().unwrap();
        }
        let res_on = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/1001/read")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"max_id":56}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_on.status(), StatusCode::OK);
        let body_on: serde_json::Value =
            serde_json::from_slice(&res_on.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(body_on["read_in_telegram"], false);
        assert!(out_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn test_step35_presence_respects_ghost_policy() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("presence.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");
        let processor = EventProcessor::new(vault, 1024 * 1024).expect("processor");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let token = "pres-token".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let (out_tx, mut out_rx) = tokio::sync::mpsc::channel(8);
        *state.lock_outbound() = Some(out_tx);
        let app = build_router(state.clone());

        // Ghost OFF -> online: true sends offline: false
        let h1 = tokio::spawn(async move {
            let cmd = out_rx.recv().await.unwrap();
            match cmd {
                OutboundCommand::UpdateOnlineStatus { offline, reply } => {
                    assert!(!offline);
                    let _ = reply.send(Ok(true));
                }
                _ => panic!("expected UpdateOnlineStatus"),
            }
            out_rx
        });
        let r1 = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/account/presence")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"online":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::OK);
        let mut out_rx = h1.await.unwrap();

        // Ghost ON (hide_online_status = true) -> online: true MUST send offline: true
        {
            let mut proc = state.lock_processor();
            let mut s = proc.settings().clone();
            s.ghost.hide_online_status = true;
            proc.vault_mut().save_settings(&s, 1700000101).unwrap();
            proc.reload_settings().unwrap();
        }
        let h2 = tokio::spawn(async move {
            let cmd = out_rx.recv().await.unwrap();
            match cmd {
                OutboundCommand::UpdateOnlineStatus { offline, reply } => {
                    assert!(offline);
                    let _ = reply.send(Ok(false));
                }
                _ => panic!("expected UpdateOnlineStatus"),
            }
        });
        let r2 = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/account/presence")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"online":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2.status(), StatusCode::OK);
        let b2: serde_json::Value =
            serde_json::from_slice(&r2.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(b2["online"], false);
        h2.await.unwrap();
    }

    #[tokio::test]
    async fn test_step35_send_voice_accepts_ogg_opus_and_waveform() {
        use base64::Engine as _;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("voice_ogg.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");
        let processor = EventProcessor::new(vault, 1024 * 1024).expect("processor");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let token = "voice-token".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state.clone());

        let fake_ogg = b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00OpusHead-test";
        let wf = tg_core::encode_waveform_5bit(&[3, 12, 24, 31, 16, 8, 2]);
        let res = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/777/voice")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({
                            "ogg_base64": base64::engine::general_purpose::STANDARD.encode(fake_ogg),
                            "waveform_5bit_base64": base64::engine::general_purpose::STANDARD.encode(&wf),
                            "duration_secs": 4,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let sent: SendMessageResponse =
            serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(sent.message.media_kind, Some(MediaKind::Voice));
        assert!(sent
            .message
            .media_file_name
            .as_deref()
            .is_some_and(|n| n.ends_with(".ogg")));
        assert!(sent.message.voice_waveform.is_some());

        let proc = state.lock_processor();
        let records = proc
            .vault()
            .list_media_for_message(777, sent.message.message_id)
            .unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].mime_type.as_deref(), Some("audio/ogg"));
        assert!(records[0].local_path.ends_with(".ogg"));
    }

    #[test]
    fn test_step35_reaction_limit_enforced_by_premium() {
        // Non-premium: max 1 chosen reaction at a time
        let mut r: Vec<MessageReactionRecord> = Vec::new();
        r = apply_reaction_toggle(&r, Some("❤️"), None, false, 1);
        assert_eq!(r.iter().filter(|x| x.chosen).count(), 1);
        r = apply_reaction_toggle(&r, Some("🔥"), None, false, 1);
        assert_eq!(r.iter().filter(|x| x.chosen).count(), 1);
        assert_eq!(r[0].emoji, "🔥");

        // Premium: max 3 chosen reactions at a time (never 7!)
        let mut rp: Vec<MessageReactionRecord> = Vec::new();
        for em in ["❤️", "🔥", "👍", "😂", "👎", "😭", "🎉"] {
            rp = apply_reaction_toggle(&rp, Some(em), None, false, 3);
            assert!(rp.iter().filter(|x| x.chosen).count() <= 3);
        }
        assert_eq!(rp.iter().filter(|x| x.chosen).count(), 3);

        // Removing specific emoji only removes that one
        rp = apply_reaction_toggle(&rp, Some("👎"), None, true, 3);
        assert_eq!(rp.iter().filter(|x| x.chosen).count(), 2);

        // UploadProgress event serde roundtrip
        let ev = DaemonPushEvent::UploadProgress {
            upload_id: "u_1".to_string(),
            chat_id: 42,
            file_name: "movie.mkv".to_string(),
            uploaded_bytes: 1024 * 1024,
            total_bytes: 4 * 1024 * 1024,
            speed_bps: 512 * 1024,
            phase: "uploading".to_string(),
        };
        let j = serde_json::to_string(&ev).unwrap();
        let back: DaemonPushEvent = serde_json::from_str(&j).unwrap();
        assert_eq!(ev, back);
    }

    #[test]
    fn test_parse_premium_bot_start_param() {
        assert_eq!(
            parse_premium_bot_start_param(Some("https://t.me/PremiumBot?start=promo_12m")),
            Some("promo_12m".to_string())
        );
        assert_eq!(
            parse_premium_bot_start_param(Some("tg://resolve?domain=PremiumBot&start=xyz")),
            Some("xyz".to_string())
        );
        assert_eq!(parse_premium_bot_start_param(None), None);
    }

    #[tokio::test]
    async fn test_step38_security_guards_passcode_traversal_and_env() {
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("sec_test.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("open vault");
        let mut settings = tg_core::settings::MirageSettings::default();
        settings.privacy.passcode_enabled = true;
        settings.privacy.passcode_salt = Some("salt123".to_string());
        settings.privacy.passcode_hash = Some(tg_core::metadata::hash_passcode("9999", "salt123"));
        vault.save_settings(&settings, 1000).expect("save settings");

        let proc = EventProcessor::new(vault, 10 * 1024 * 1024).expect("proc");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let acc = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let state = Arc::new(SharedDaemonState::new(
            proc,
            tx,
            "tok_sec".to_string(),
            acc,
            false,
        ));
        let app = build_router(state.clone());

        // 1. PUT /api/settings MUST NOT disable passcode_enabled or overwrite hash
        let mut spoofed = tg_core::settings::MirageSettings::default();
        spoofed.privacy.passcode_enabled = false;
        spoofed.privacy.passcode_hash = Some("attacker_hash".to_string());
        let req = Request::builder().header("Host", "127.0.0.1:17420")
            .method("PUT")
            .uri("/api/settings")
            .header("X-Mirage-Token", "tok_sec")
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&spoofed).unwrap()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        {
            let guard = state.lock_processor();
            assert!(guard.settings().privacy.passcode_enabled);
            assert_eq!(
                guard.settings().privacy.passcode_hash.as_deref(),
                Some(tg_core::metadata::hash_passcode("9999", "salt123").as_str())
            );
        }

        // 2. stream_file_with_range MUST fail-closed on empty allowed_roots & outside paths
        let outside_file = tmp.path().join("secret.txt");
        std::fs::write(&outside_file, b"topsecret").unwrap();
        let err_empty = stream_file_with_range(
            &outside_file,
            &[],
            "text/plain",
            "no-store",
            &HeaderMap::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(err_empty, StatusCode::FORBIDDEN);
        let (_, _, allowed) = state.media_roots_snapshot();
        let err_outside = stream_file_with_range(
            &outside_file,
            &allowed,
            "text/plain",
            "no-store",
            &HeaderMap::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(err_outside, StatusCode::FORBIDDEN);

        // 3. save_env_credentials MUST reject CRLF injection
        assert!(crate::config::save_env_credentials(
            tmp.path(),
            None,
            Some("abc\nTG_DATA_DIR=/evil"),
            None
        )
        .is_err());
        assert!(crate::config::save_env_credentials(
            tmp.path(),
            None,
            None,
            Some("file:///etc/passwd")
        )
        .is_err());

        // 4. auth_middleware rejects ?token= on POST and bad Host headers
        let res_post_q = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/system/trim-ram?token=tok_sec")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_post_q.status(), StatusCode::UNAUTHORIZED);

        let res_bad_host = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .header("Host", "evil.attacker.com:17420")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_bad_host.status(), StatusCode::FORBIDDEN);

        // 5. HTML/SVG media served with nosniff + attachment + octet-stream
        let html_rec = {
            let guard = state.lock_processor();
            guard
                .vault()
                .save_media_bytes(
                    99,
                    1,
                    MediaKind::Document,
                    Some("payload.html"),
                    Some("text/html"),
                    false,
                    100,
                    b"<script>alert(1)</script>",
                )
                .unwrap()
        };
        let res_html = app
            .clone()
            .oneshot(
                Request::builder().header("Host", "127.0.0.1:17420")
                    .uri(format!("/api/media/{}", html_rec.id))
                    .header("X-Mirage-Token", "tok_sec")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_html.status(), StatusCode::OK);
        assert_eq!(
            res_html.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        assert_eq!(
            res_html.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/octet-stream"
        );
        assert_eq!(
            res_html.headers().get(header::CONTENT_DISPOSITION).unwrap(),
            "attachment"
        );

        // 6. Passcode rate limiter escalates after failures and resets on success
        let mut rl = PasscodeRateLimit::default();
        let now = std::time::Instant::now();
        assert_eq!(rl.record_failure(now), std::time::Duration::from_millis(0));
        assert_eq!(rl.record_failure(now), std::time::Duration::from_millis(500));
        assert!(rl.check_locked(now).is_some());
        rl.reset();
        assert!(rl.check_locked(now).is_none());

        // 7. Album art sanitizer & mzstatic URL validator block SSRF / dirty strings
        assert_eq!(
            sanitize_album_art_query(Some("  K3NT4! (feat. X) "), Some(" I can't do this [Live] ")),
            Some(("K3NT4! I can't do this".to_string(), "k3nt4!__i can't do this".to_string()))
        );
        assert_eq!(sanitize_album_art_query(Some("Telegram Audio"), Some("")), None);
        assert!(validate_mzstatic_art_url("https://is1-ssl.mzstatic.com/image/thumb/Music/256x256bb.jpg").is_some());
        assert!(validate_mzstatic_art_url("http://is1-ssl.mzstatic.com/image/a.jpg").is_none());
        assert!(validate_mzstatic_art_url("https://127.0.0.1/evil.jpg").is_none());
        assert!(validate_mzstatic_art_url("https://evil.com/.mzstatic.com/x.jpg").is_none());
        assert!(validate_mzstatic_art_url("file:///C:/secret.jpg").is_none());
    }

    #[tokio::test]
    async fn test_step41_storage_clear_preserves_vault_and_missing_host_forbidden() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("mirage.db");
        let media_root = tmp.path().join("media_vault");
        std::fs::create_dir_all(&media_root).unwrap();
        let vault_sample = media_root.join("deleted_secret.jpg");
        std::fs::write(&vault_sample, b"keep-me").unwrap();

        let cache_media = tmp.path().join("cache").join("media");
        let cache_avatars = tmp.path().join("cache").join("avatars");
        std::fs::create_dir_all(&cache_media).unwrap();
        std::fs::create_dir_all(&cache_avatars).unwrap();
        std::fs::write(cache_media.join("temp1.jpg"), vec![7u8; 2048]).unwrap();
        std::fs::write(cache_avatars.join("av1.jpg"), vec![9u8; 512]).unwrap();

        let vault = tg_storage::Vault::open(&db_path, &media_root).unwrap();
        let processor = EventProcessor::new(vault, 10 * 1024 * 1024).unwrap();
        let (events_tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).unwrap();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            events_tx,
            "tok_step41".to_string(),
            accounts,
            false,
        ));
        let app = build_router(state.clone());

        // 1. Missing Host header MUST be rejected fail-closed (403)
        let res_no_host = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_no_host.status(), StatusCode::FORBIDDEN);

        // 2. Storage stats lists both clearable cache & protected Vault
        let res_stats = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri("/api/storage/stats")
                    .header("X-Mirage-Token", "tok_step41")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_stats.status(), StatusCode::OK);
        let stats_bytes = axum::body::to_bytes(res_stats.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let stats: StorageStatsResponse = serde_json::from_slice(&stats_bytes).unwrap();
        assert!(stats.clearable_bytes >= 2560);
        assert!(stats.vault_protected_bytes > 0);

        // 3. Clearing cache/media removes only cache/media and preserves media_vault & mirage.db & cache/avatars
        let res_clear = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/storage/clear")
                    .header("X-Mirage-Token", "tok_step41")
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"categories":["media","vault_db"]}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_clear.status(), StatusCode::OK);
        let clr_bytes = axum::body::to_bytes(res_clear.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let clr: StorageClearResponse = serde_json::from_slice(&clr_bytes).unwrap();
        assert_eq!(clr.cleared_categories, vec!["media".to_string()]);
        assert_eq!(clr.freed_bytes, 2048);
        assert!(!cache_media.join("temp1.jpg").exists());
        assert!(cache_avatars.join("av1.jpg").exists());
        assert!(vault_sample.exists());
        assert!(db_path.exists());
    }

    #[tokio::test]
    async fn test_step42_force_read_contents_and_global_search() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("step42.db");
        let media_root = tmp.path().join("media");
        let vault = tg_storage::Vault::open(&db_path, &media_root).expect("vault");
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 2002,
                chat_type: tg_core::models::ChatType::Private,
                title: "Rust News Channel".to_string(),
                username: Some("rust_news".to_string()),
                unread_count: 3,
                last_message_id: Some(90),
                updated_at: 1700000100,
                ..Default::default()
            })
            .unwrap();
        let processor = EventProcessor::new(vault, 1024 * 1024).expect("processor");
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = AccountManager::load_or_init(tmp.path()).expect("accounts");
        let token = "tok42".to_string();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            tx,
            token.clone(),
            accounts,
            false,
        ));
        let (out_tx, mut out_rx) = tokio::sync::mpsc::channel(8);
        *state.lock_outbound() = Some(out_tx);
        let app = build_router(state.clone());

        // Enable Ghost Mode master switch
        {
            let mut proc = state.lock_processor();
            let mut s = proc.settings().clone();
            s.ghost.ghost_mode_enabled = true;
            proc.vault_mut().save_settings(&s, 1700000200).unwrap();
            proc.reload_settings().unwrap();
        }

        // 1. Normal read blocked by Ghost Mode (does NOT clear local unread!)
        let res_blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/2002/read")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"max_id":90}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let b1: serde_json::Value =
            serde_json::from_slice(&res_blocked.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(b1["blocked_by_ghost"], true);
        assert_eq!(b1["cleared"], false);
        assert_eq!(
            state.lock_processor().vault().get_chat(2002).unwrap().unwrap().unread_count,
            3
        );

        // 2. Force read bypasses Ghost Mode
        let responder = tokio::spawn(async move {
            while let Some(cmd) = out_rx.recv().await {
                match cmd {
                    OutboundCommand::MarkChatRead {
                        chat_id,
                        max_id,
                        force,
                        reply,
                    } => {
                        assert_eq!(chat_id, 2002);
                        assert_eq!(max_id, 90);
                        assert!(force);
                        let _ = reply.send(Ok(true));
                    }
                    OutboundCommand::ReadMessageContents {
                        chat_id,
                        message_ids,
                        force,
                        reply,
                    } => {
                        assert_eq!(chat_id, 2002);
                        assert_eq!(message_ids, vec![88]);
                        assert!(!force);
                        let _ = reply.send(Ok(true));
                        break;
                    }
                    _ => {}
                }
            }
        });
        let res_force = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/2002/read")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"max_id_str":"90","force":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let b2: serde_json::Value =
            serde_json::from_slice(&res_force.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(b2["read_in_telegram"], true);
        assert_eq!(b2["cleared"], true);

        // 3. read-contents blocked when Ghost ON, allowed when Ghost OFF
        let res_vc_blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/2002/read-contents")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"message_ids_str":["88"]}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let b3: serde_json::Value = serde_json::from_slice(
            &res_vc_blocked.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(b3["blocked_by_ghost"], true);

        {
            let mut proc = state.lock_processor();
            let mut s = proc.settings().clone();
            s.ghost.ghost_mode_enabled = false;
            proc.vault_mut().save_settings(&s, 1700000201).unwrap();
            proc.reload_settings().unwrap();
        }
        let res_vc_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .method("POST")
                    .uri("/api/chats/2002/read-contents")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(r#"{"message_ids_str":["88"]}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let b4: serde_json::Value =
            serde_json::from_slice(&res_vc_ok.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(b4["read_in_telegram"], true);
        responder.await.unwrap();

        // 4. /api/search/global returns fast local matches when query is short (< 3 chars)
        let res_search = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri("/api/search/global?q=ru")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_search.status(), StatusCode::OK);
        let gs: GlobalSearchResponse = serde_json::from_slice(
            &res_search.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert!(gs.remote_skipped);
        assert_eq!(gs.local_chats.len(), 1);
        assert_eq!(gs.local_chats[0].chat_id, 2002);
    }

    #[tokio::test]
    async fn test_step43_account_avatar_endpoint() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("mirage.db");
        let media_root = dir.path().join("media_vault");
        let vault = tg_storage::Vault::open(&db_path, &media_root).unwrap();
        let processor = EventProcessor::new(vault, 1024 * 1024).unwrap();
        let (events_tx, _) = tokio::sync::broadcast::channel(16);
        let mut accounts = crate::accounts::AccountManager::load_or_init(dir.path()).unwrap();
        let second = accounts
            .add_account(tg_core::ipc::AddAccountRequest {
                display_name: "Second".to_string(),
                username: None,
                background_sync_24_7: false,
            })
            .unwrap();
        let second_uid: i64 = 900_000_002;
        if let Some(slot) = accounts.accounts.iter_mut().find(|a| a.id == second.id) {
            slot.user_id = Some(second_uid);
        }
        accounts.save().unwrap();
        let (sec_db, _, _) = accounts.paths_for(&second.id);
        let sec_cache = sec_db.parent().unwrap().join("cache");
        let rel = tg_core::cache_avatar_rel_path(second_uid, 998877, "small");
        let av_file = sec_cache.join(rel);
        std::fs::create_dir_all(av_file.parent().unwrap()).unwrap();
        std::fs::write(&av_file, b"\xFF\xD8\xFF\xE0INACTIVE_AV").unwrap();

        let token = generate_ipc_token();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));
        let app = build_router(state.clone());

        let res_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri(format!("/api/accounts/{}/avatar", second.id))
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_ok.status(), StatusCode::OK);
        let bytes = res_ok.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&bytes[..], b"\xFF\xD8\xFF\xE0INACTIVE_AV");

        let res_404 = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri("/api/accounts/nonexistent_slot/avatar")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_404.status(), StatusCode::NOT_FOUND);

        let res_400 = app
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri("/api/accounts/bad!id/avatar")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_400.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn test_step43_byok_requires_api_credentials_even_with_session() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("mirage.db");
        let media_root = dir.path().join("media_vault");
        let vault = tg_storage::Vault::open(&db_path, &media_root).unwrap();
        let processor = EventProcessor::new(vault, 1024 * 1024).unwrap();
        let (events_tx, _) = tokio::sync::broadcast::channel(16);
        let accounts = crate::accounts::AccountManager::load_or_init(dir.path()).unwrap();
        let token = generate_ipc_token();
        let state = Arc::new(SharedDaemonState::new(
            processor,
            events_tx,
            token.clone(),
            accounts,
            false,
        ));
        state
            .has_authorized_session_cached
            .store(true, Ordering::SeqCst);
        state
            .has_api_credentials_cached
            .store(false, Ordering::SeqCst);
        let app = build_router(state);

        let res_st = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri("/api/status")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_st.status(), StatusCode::OK);
        let st_json: serde_json::Value =
            serde_json::from_slice(&res_st.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(st_json["has_api_credentials"], false);
        assert_eq!(st_json["needs_auth"], true);

        let res_auth = app
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .uri("/api/auth/state")
                    .header("X-Mirage-Token", &token)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_auth.status(), StatusCode::OK);
        let auth_json: serde_json::Value =
            serde_json::from_slice(&res_auth.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(auth_json["has_session"], true);
        assert_eq!(auth_json["has_api_credentials"], false);
        assert_eq!(auth_json["needs_auth"], true);
    }

    #[tokio::test]
    async fn test_step45_prod_delivery_rejects_without_telegram_and_gates_premium() {
        let tmp = tempfile::tempdir().unwrap();
        let vault = tg_storage::Vault::open(tmp.path().join("m.db"), tmp.path().join("media")).unwrap();
        let proc = EventProcessor::new(vault, 1024 * 1024).unwrap();
        let accounts = crate::accounts::AccountManager::load_or_init(tmp.path()).unwrap();
        let (tx, _rx) = tokio::sync::broadcast::channel(16);
        let token = "tok45".to_string();
        let state = Arc::new(SharedDaemonState::new(proc, tx, token.clone(), accounts, false));
        // Explicitly enable strict production delivery (no silent fake local fallback)
        state.allow_offline_mock_delivery.store(false, Ordering::SeqCst);
        let app = build_router(state.clone());

        // 1. Non-premium custom emoji must be rejected with 403 Forbidden
        let res_prem = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .header("Host", "127.0.0.1:17420")
                    .header("X-Mirage-Token", &token)
                    .header("Content-Type", "application/json")
                    .uri("/api/chats/100/messages")
                    .body(axum::body::Body::from(
                        r#"{"text":"[🔥](tg://emoji?id=5368324170671202286)","reply_to_msg_id":null,"custom_emoji_ids":["5368324170671202286"]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_prem.status(), StatusCode::FORBIDDEN);

        // 2. Bad Origin header rejected with 403 even on /health
        let res_origin = app
            .clone()
            .oneshot(
                Request::builder()
                    .header("Host", "127.0.0.1:17420")
                    .header("Origin", "https://evil.example")
                    .uri("/health")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_origin.status(), StatusCode::FORBIDDEN);

        // 3. Active MIME allowlist rejects MHTML / PDF / mathml+xml
        assert!(is_active_content_mime("multipart/related"));
        assert!(is_active_content_mime("application/pdf"));
        assert!(is_active_content_mime("application/mathml+xml"));
        assert!(!is_active_content_mime("image/webp"));
        assert!(!is_active_content_mime("audio/ogg"));

        // 4. Account generation increments monotonically
        let g1 = state.current_account_generation();
        let g2 = state.bump_account_generation();
        assert_eq!(g2, g1 + 1);
    }
}
