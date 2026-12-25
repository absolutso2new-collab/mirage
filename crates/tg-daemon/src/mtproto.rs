use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use grammers_client::media::{Attribute, Downloadable, Media, PhotoSize};
use grammers_client::message::InputMessage;
use grammers_client::peer::{Group, Peer, User};
use grammers_client::sender::{ConnectionParams, SenderPool, UpdatesConfiguration};
use grammers_client::update::{Message, MessageDeletion, Update};
use grammers_client::{Client, SignInError};
use grammers_session::storages::SqliteSession;
use grammers_session::types::{PeerAuth, PeerId, PeerInfo, PeerKind, PeerRef};
use grammers_session::Session;
use grammers_tl_types as tl;
use grammers_tl_types::{Deserializable, Serializable};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use tokio::sync::Semaphore;

use tg_core::ipc::{
    AvailableReactionsResponse, BackgroundEmojiPack, BackgroundEmojisResponse, BirthdayInfo,
    BlockedPeerRecord, ChannelSummaryItem, CheckUsernameResponse, DaemonPushEvent, GiftCatalogItem,
    GiftCatalogResponse, PrivacyExceptionPeer, PrivacyRuleSummary,
    PrivacySecurityOverviewResponse, PrivacySecuritySummary, ProfileExtendedInfoResponse,
    ProfileShowcaseResponse, SharedTabResponse, StickerCatalogResponse, StoriesListResponse,
    WebAuthorizationRecord,
};
use tg_core::models::{
    ActiveSessionRecord, AvailableReactionRecord, CallLogRecord, ChatFolderRecord, ChatRecord,
    ChatType, ContactRecord, GifItem, MediaKind, MessageEntityRecord, MessageReactionRecord,
    MessageRecord, MusicTrack, PeerInfoDetails, PinnedMessageSummary, ProfileBackdropInfo,
    SearchHit, ServiceActionRecord, StarGiftRecord, StickerItem, StoryItemRecord,
    WebPagePreviewRecord,
};
use tg_storage::{PeerDirectoryEntry, Vault};

use crate::config::DaemonConfig;
use crate::interceptor::{EventProcessor, GhostPolicy, IncomingEvent, ProcessOutcome};
use crate::ipc::SharedDaemonState;
use crate::outbound::GlobalSearchRemoteResult;

pub const MAX_PEERS_CACHE_ENTRIES: usize = 8192;
const MAX_DOC_CACHE_ENTRIES: usize = 4096;
const NO_AVATAR_TTL_SECS: i64 = 1800;
const AVATAR_CONCURRENCY: usize = 32;
const MEDIA_CONCURRENCY: usize = 24;
const DOC_CONCURRENCY: usize = 44;
const PER_DC_CONCURRENCY: usize = 20;

/// Parses lightweight Telegram Desktop markdown (`**bold**`, `__italic__`, `~~strike~~`,
/// `||spoiler||`, `` `code` ``) into clean text + UTF-16 `tl::enums::MessageEntity` list.
fn parse_markdown_to_mtproto_entities(input: &str) -> (String, Vec<tl::enums::MessageEntity>) {
    let markers: &[(&str, &str)] = &[
        ("**", "bold"),
        ("__", "italic"),
        ("~~", "strike"),
        ("||", "spoiler"),
        ("`", "code"),
    ];
    let mut out = String::with_capacity(input.len());
    let mut entities: Vec<tl::enums::MessageEntity> = Vec::new();
    let mut pos = 0usize;
    let bytes = input.as_bytes();
    let mut utf16_len = 0i32;

    while pos < bytes.len() {
        let rest = &input[pos..];
        let mut matched = false;
        // Custom emoji markdown [alt](tg://emoji?id=1234567890) -> MessageEntityCustomEmoji
        if rest.starts_with('[') {
            if let Some(close_bracket) = rest.find("](tg://emoji?id=") {
                let alt = &rest[1..close_bracket];
                let after_prefix = &rest[close_bracket + "](tg://emoji?id=".len()..];
                if let Some(close_paren) = after_prefix.find(')') {
                    let id_str = after_prefix[..close_paren].trim();
                    if !alt.is_empty() {
                        if let Ok(doc_id) = id_str.parse::<i64>() {
                            let alt_utf16: i32 = alt.chars().map(|c| c.len_utf16() as i32).sum();
                            if alt_utf16 > 0 {
                                let offset = utf16_len;
                                out.push_str(alt);
                                utf16_len += alt_utf16;
                                entities.push(tl::enums::MessageEntity::CustomEmoji(
                                    tl::types::MessageEntityCustomEmoji {
                                        offset,
                                        length: alt_utf16,
                                        document_id: doc_id,
                                    },
                                ));
                                pos += close_bracket + "](tg://emoji?id=".len() + close_paren + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }
        // Fenced code block ```lang\ncode``` -> MessageEntityPre
        if let Some(after_open) = rest.strip_prefix("```") {
            if let Some(close_rel) = after_open.find("```") {
                if close_rel > 0 {
                    let block = &after_open[..close_rel];
                    let (lang, code_body) = if let Some(nl) = block.find('\n') {
                        let first_line = block[..nl].trim();
                        if !first_line.is_empty()
                            && first_line.len() <= 24
                            && first_line.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '#'))
                        {
                            (first_line.to_string(), &block[nl + 1..])
                        } else {
                            (String::new(), block)
                        }
                    } else {
                        (String::new(), block)
                    };
                    let inner_utf16: i32 = code_body.chars().map(|c| c.len_utf16() as i32).sum();
                    if inner_utf16 > 0 {
                        let offset = utf16_len;
                        out.push_str(code_body);
                        utf16_len += inner_utf16;
                        entities.push(tl::enums::MessageEntity::Pre(tl::types::MessageEntityPre {
                            offset,
                            length: inner_utf16,
                            language: lang,
                        }));
                        pos += 3 + close_rel + 3;
                        continue;
                    }
                }
            }
        }
        let prev_is_word = out.chars().next_back().is_some_and(|c| c.is_alphanumeric());
        for &(delim, kind) in markers {
            if kind == "italic" && prev_is_word {
                continue;
            }
            if let Some(after_open) = rest.strip_prefix(delim) {
                if let Some(close_rel) = after_open.find(delim) {
                    if close_rel > 0 {
                        let after_close = &after_open[close_rel + delim.len()..];
                        if kind == "italic" && after_close.chars().next().is_some_and(|c| c.is_alphanumeric()) {
                            continue;
                        }
                        let inner = &after_open[..close_rel];
                        if !inner.contains('\n') || kind == "spoiler" {
                            let inner_utf16: i32 =
                                inner.chars().map(|c| c.len_utf16() as i32).sum();
                            let offset = utf16_len;
                            out.push_str(inner);
                            utf16_len += inner_utf16;
                            let ent = match kind {
                                "bold" => tl::enums::MessageEntity::Bold(tl::types::MessageEntityBold {
                                    offset,
                                    length: inner_utf16,
                                }),
                                "italic" => tl::enums::MessageEntity::Italic(tl::types::MessageEntityItalic {
                                    offset,
                                    length: inner_utf16,
                                }),
                                "strike" => tl::enums::MessageEntity::Strike(tl::types::MessageEntityStrike {
                                    offset,
                                    length: inner_utf16,
                                }),
                                "spoiler" => tl::enums::MessageEntity::Spoiler(tl::types::MessageEntitySpoiler {
                                    offset,
                                    length: inner_utf16,
                                }),
                                _ => tl::enums::MessageEntity::Code(tl::types::MessageEntityCode {
                                    offset,
                                    length: inner_utf16,
                                }),
                            };
                            entities.push(ent);
                            pos += delim.len() + close_rel + delim.len();
                            matched = true;
                            break;
                        }
                    }
                }
            }
        }
        if !matched {
            if let Some(ch) = rest.chars().next() {
                out.push(ch);
                utf16_len += ch.len_utf16() as i32;
                pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    (out, entities)
}

/// Recovers a revoked guest DC auth key on `SESSION_REVOKED` with a 60s cooldown so
/// concurrent download tasks never trigger a reconnect storm.
fn maybe_recover_revoked_guest_dc(ctx: &MtprotoCtx, dc_id: Option<i32>, err_str: &str) -> bool {
    if !err_str.contains("SESSION_REVOKED") {
        return false;
    }
    static LAST_GUEST_DC_RECOVERY_SECS: std::sync::atomic::AtomicI64 =
        std::sync::atomic::AtomicI64::new(0);
    let now = unix_now();
    let prev = LAST_GUEST_DC_RECOVERY_SECS.load(Ordering::Relaxed);
    if now.saturating_sub(prev) < 60 {
        return true;
    }
    if LAST_GUEST_DC_RECOVERY_SECS
        .compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
        .is_err()
    {
        return true;
    }
    let sess_path = {
        let accs = ctx.state.lock_accounts();
        let active_id = accs.active_account().id.clone();
        accs.paths_for(&active_id).1
    };
    if tg_storage::clear_guest_dc_auth_key(&sess_path, dc_id) {
        tracing::warn!(
            dc_id = ?dc_id,
            "Cleared revoked guest DC auth_key; triggering clean reconnect for re-authorization"
        );
        if let Some(tx) = ctx.state.clone_outbound() {
            let _ = tx.try_send(crate::outbound::OutboundCommand::Reconnect);
        }
    }
    true
}

async fn maybe_force_offline_in_ghost(c: &MtprotoCtx) {
    let should_force_offline = {
        let proc = c.state.lock_processor();
        !crate::interceptor::GhostPolicy::should_send_online(proc.settings())
    };
    if should_force_offline {
        let _ = c
            .client
            .invoke(&tl::functions::account::UpdateStatus { offline: true })
            .await;
    }
}

fn detect_mime_and_ext_from_bytes(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B {
        return Some(("application/x-tgsticker", "tgs"));
    }
    if bytes.len() >= 4 && bytes[0] == 0x1A && bytes[1] == 0x45 && bytes[2] == 0xDF && bytes[3] == 0xA3
    {
        return Some(("video/webm", "webm"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if bytes.len() >= 8 && &bytes[0..4] == b"\x89PNG" {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        return Some(("video/mp4", "mp4"));
    }
    None
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn prompt(message: &str) -> Result<String> {
    use std::io::Write;
    print!("{}", message);
    std::io::stdout().flush()?;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    Ok(input.trim().to_string())
}

#[derive(Debug, Clone)]
struct MediaInspect {
    kind: MediaKind,
    file_name: String,
    mime_type: String,
    is_ttl: bool,
    size_bytes: Option<usize>,
    duration_secs: Option<i32>,
    sticker_emoji: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    voice_waveform: Option<Vec<u8>>,
}

pub fn dc_location_label(dc_id: i32) -> String {
    match dc_id {
        1 => "DC1, Miami, US".to_string(),
        2 => "DC2, Amsterdam, NL".to_string(),
        3 => "DC3, Miami, US".to_string(),
        4 => "DC4, Amsterdam, NL".to_string(),
        5 => "DC5, Singapore, SG".to_string(),
        other => format!("DC{other}"),
    }
}

pub fn rgb_i32_to_hex(color: i32) -> String {
    format!("#{:06X}", color & 0x00FF_FFFF)
}

pub fn format_phone_human(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return raw.trim().to_string();
    }
    // Russian / KZ (+7 XXX XXX XXXX) and US/CA (+1 XXX XXX XXXX) 11-digit format
    if digits.len() == 11 && (digits.starts_with('7') || digits.starts_with('1')) {
        return format!(
            "+{} {} {} {}",
            &digits[0..1],
            &digits[1..4],
            &digits[4..7],
            &digits[7..11]
        );
    }
    if digits.len() >= 10 {
        let cc_len = digits.len().saturating_sub(9).min(3);
        let cc = &digits[..cc_len];
        let rest = &digits[cc_len..];
        let mut grouped = format!("+{cc}");
        let mut i = 0;
        while i < rest.len() {
            let end = (i + 3).min(rest.len());
            grouped.push(' ');
            grouped.push_str(&rest[i..end]);
            i = end;
        }
        return grouped;
    }
    format!("+{digits}")
}

/// Official Telegram Desktop dark profile color palettes (color_id 0..=15)
type OfficialProfileColorMap = HashMap<i32, (Vec<String>, Option<String>)>;

static OFFICIAL_PROFILE_COLORS: std::sync::OnceLock<std::sync::RwLock<OfficialProfileColorMap>> =
    std::sync::OnceLock::new();
static OFFICIAL_NAME_COLORS: std::sync::OnceLock<std::sync::RwLock<HashMap<i32, Vec<String>>>> =
    std::sync::OnceLock::new();

fn official_profile_colors_map() -> &'static std::sync::RwLock<OfficialProfileColorMap> {
    OFFICIAL_PROFILE_COLORS.get_or_init(|| std::sync::RwLock::new(HashMap::new()))
}

fn official_name_colors_map() -> &'static std::sync::RwLock<HashMap<i32, Vec<String>>> {
    OFFICIAL_NAME_COLORS.get_or_init(|| std::sync::RwLock::new(HashMap::new()))
}

fn cache_official_name_colors(options: &[tl::enums::help::PeerColorOption]) {
    let Ok(mut map) = official_name_colors_map().write() else {
        return;
    };
    for opt_enum in options {
        let tl::enums::help::PeerColorOption::Option(opt) = opt_enum;
        let color_set = opt.dark_colors.as_ref().or(opt.colors.as_ref());
        if let Some(tl::enums::help::PeerColorSet::Set(set)) = color_set {
            let cols: Vec<String> = set.colors.iter().map(|&c| rgb_i32_to_hex(c)).collect();
            if !cols.is_empty() {
                map.insert(opt.color_id, cols);
            }
        }
    }
}

fn name_color_palette_by_id(color_id: i32) -> (Vec<String>, Option<String>) {
    if let Ok(map) = official_name_colors_map().read() {
        if let Some(cols) = map.get(&color_id) {
            if !cols.is_empty() {
                return (cols.clone(), Some(cols[0].clone()));
            }
        }
    }
    let cols: Vec<String> = match color_id.rem_euclid(21) {
        0 => vec!["#e06154"],
        1 => vec!["#d8853c"],
        2 => vec!["#9b6fe0"],
        3 => vec!["#4ca843"],
        4 => vec!["#3ca4ad"],
        5 => vec!["#5b9fe6"],
        6 => vec!["#d15c95"],
        7 => vec!["#42a4f5", "#1b64ab"],
        8 => vec!["#86d453", "#2e7d32"],
        9 => vec!["#e39c34", "#9e5814"],
        10 => vec!["#e87564", "#9c342b"],
        11 => vec!["#b784f5", "#6838b8"],
        12 => vec!["#47cfc0", "#186b73"],
        13 => vec!["#f078a0", "#8f2c5b"],
        14 => vec!["#49a5f5", "#e8515c", "#f5c249"],
        15 => vec!["#f28c4b", "#389e47", "#f5d742"],
        16 => vec!["#58c963", "#d94558", "#50b5e6"],
        17 => vec!["#3bc2d9", "#389e47", "#f5d742"],
        18 => vec!["#3cc4d4", "#f28c6b", "#9b6fe0"],
        19 => vec!["#a47bf0", "#f07c29", "#5cc96e"],
        _ => vec!["#4faef0", "#e8a825", "#e05a6d"],
    }
    .into_iter()
    .map(str::to_string)
    .collect();
    let accent = cols.first().cloned();
    (cols, accent)
}

pub fn extract_name_color(
    peer_color: Option<&tl::enums::PeerColor>,
) -> Option<ProfileBackdropInfo> {
    let pc = peer_color?;
    match pc {
        tl::enums::PeerColor::Color(c) => {
            if c.color.is_none() && c.background_emoji_id.is_none() {
                return None;
            }
            let (bg_colors, accent_color) = if let Some(cid) = c.color {
                name_color_palette_by_id(cid)
            } else {
                (Vec::new(), None)
            };
            Some(ProfileBackdropInfo {
                color_id: c.color,
                bg_colors,
                accent_color,
                background_emoji_id_str: c
                    .background_emoji_id
                    .filter(|id| *id != 0)
                    .map(|id| id.to_string()),
                gift_emoji_id_str: None,
            })
        }
        other => extract_profile_backdrop(Some(other)),
    }
}

fn cache_official_profile_colors(options: &[tl::enums::help::PeerColorOption]) {
    let Ok(mut map) = official_profile_colors_map().write() else {
        return;
    };
    for opt_enum in options {
        let tl::enums::help::PeerColorOption::Option(opt) = opt_enum;
        let color_set = opt.dark_colors.as_ref().or(opt.colors.as_ref());
        if let Some(cs) = color_set {
            match cs {
                tl::enums::help::PeerColorSet::PeerColorProfileSet(pset) => {
                    let bg: Vec<String> = pset.bg_colors.iter().map(|&c| rgb_i32_to_hex(c)).collect();
                    let pal: Vec<String> =
                        pset.palette_colors.iter().map(|&c| rgb_i32_to_hex(c)).collect();
                    let chosen_bg = if !bg.is_empty() { bg } else { pal.clone() };
                    let accent = pal.first().cloned().or_else(|| chosen_bg.first().cloned());
                    if !chosen_bg.is_empty() {
                        map.insert(opt.color_id, (chosen_bg, accent));
                    }
                }
                tl::enums::help::PeerColorSet::Set(set) => {
                    let cols: Vec<String> = set.colors.iter().map(|&c| rgb_i32_to_hex(c)).collect();
                    let accent = cols.first().cloned();
                    if !cols.is_empty() {
                        map.insert(opt.color_id, (cols, accent));
                    }
                }
            }
        }
    }
}

fn profile_color_palette_by_id(color_id: i32) -> (Vec<String>, Option<String>) {
    if let Ok(map) = official_profile_colors_map().read() {
        if let Some(found) = map.get(&color_id) {
            return found.clone();
        }
    }
    let (top, bottom, accent) = match color_id.rem_euclid(16) {
        0 => ("#6d2c36", "#3d1b24", "#e06d7a"), // Red
        1 => ("#754224", "#402417", "#e89252"), // Orange
        2 => ("#52386e", "#2d1f40", "#a685e2"), // Violet
        3 => ("#275838", "#183324", "#5bc47c"), // Green
        4 => ("#225866", "#15343d", "#55b8d4"), // Cyan
        5 => ("#284b73", "#182d47", "#63a3e8"), // Blue
        6 => ("#6e2c52", "#3d1a2f", "#e06ea8"), // Pink
        7 => ("#495360", "#293038", "#8ea0b5"), // Slate / Steel
        8 => ("#6e342d", "#3d1d1a", "#e67c6e"), // Coral
        9 => ("#6b5524", "#3b2f16", "#e0b858"), // Gold
        10 => ("#2d5952", "#1a332f", "#5ec4b2"), // Teal
        11 => ("#364973", "#1f2b45", "#7698e6"), // Cobalt
        12 => ("#613463", "#361d38", "#cb7ed1"), // Orchid
        13 => ("#544b3c", "#302b23", "#b8a88c"), // Warm Taupe
        14 => ("#3c4e5c", "#222d36", "#7da0b8"), // Steel Blue
        _ => ("#46515c", "#262d36", "#8ea2b5"), // Graphite Blue
    };
    (vec![top.to_string(), bottom.to_string()], Some(accent.to_string()))
}

pub fn extract_effective_profile_backdrop(
    emoji_status: &Option<tl::enums::EmojiStatus>,
    peer_color: Option<&tl::enums::PeerColor>,
) -> Option<ProfileBackdropInfo> {
    let now = unix_now();
    if let Some(tl::enums::EmojiStatus::Collectible(c)) = emoji_status {
        let expired = c.until.is_some_and(|t| t > 0 && (t as i64) <= now);
        if !expired {
            return Some(ProfileBackdropInfo {
                color_id: None,
                bg_colors: vec![
                    rgb_i32_to_hex(c.center_color),
                    rgb_i32_to_hex(c.edge_color),
                ],
                accent_color: Some(rgb_i32_to_hex(c.pattern_color)),
                background_emoji_id_str: (c.pattern_document_id != 0)
                    .then(|| c.pattern_document_id.to_string()),
                gift_emoji_id_str: (c.document_id != 0).then(|| c.document_id.to_string()),
            });
        }
    }
    extract_profile_backdrop(peer_color)
}

pub fn extract_profile_backdrop(
    peer_color: Option<&tl::enums::PeerColor>,
) -> Option<ProfileBackdropInfo> {
    let pc = peer_color?;
    match pc {
        tl::enums::PeerColor::Color(c) => {
            if c.color.is_none() && c.background_emoji_id.is_none() {
                return None;
            }
            let (bg_colors, accent_color) = if let Some(cid) = c.color {
                profile_color_palette_by_id(cid)
            } else {
                (Vec::new(), None)
            };
            Some(ProfileBackdropInfo {
                color_id: c.color,
                bg_colors,
                accent_color,
                background_emoji_id_str: c
                    .background_emoji_id
                    .filter(|id| *id != 0)
                    .map(|id| id.to_string()),
                gift_emoji_id_str: None,
            })
        }
        tl::enums::PeerColor::Collectible(col) => {
            let raw_colors = col
                .dark_colors
                .as_ref()
                .filter(|v| !v.is_empty())
                .unwrap_or(&col.colors);
            let bg_colors: Vec<String> = raw_colors.iter().map(|&c| rgb_i32_to_hex(c)).collect();
            let accent = col.dark_accent_color.unwrap_or(col.accent_color);
            Some(ProfileBackdropInfo {
                color_id: None,
                bg_colors,
                accent_color: Some(rgb_i32_to_hex(accent)),
                background_emoji_id_str: (col.background_emoji_id != 0)
                    .then(|| col.background_emoji_id.to_string()),
                gift_emoji_id_str: (col.gift_emoji_id != 0).then(|| col.gift_emoji_id.to_string()),
            })
        }
        tl::enums::PeerColor::InputPeerColorCollectible(_) => None,
    }
}

async fn precache_custom_emoji_docs(ctx: &MtprotoCtx, doc_ids: &[i64]) {
    let missing: Vec<i64> = doc_ids
        .iter()
        .copied()
        .filter(|id| *id != 0 && ctx.get_cached_document(*id).is_none())
        .collect();
    if missing.is_empty() {
        return;
    }
    if let Ok(docs) = ctx
        .client
        .invoke(&tl::functions::messages::GetCustomEmojiDocuments {
            document_id: missing,
        })
        .await
    {
        for d in docs {
            if let tl::enums::Document::Document(doc) = d {
                ctx.cache_document(doc);
            }
        }
    }
}

pub fn rarity_to_permille(rarity: &tl::enums::StarGiftAttributeRarity) -> Option<i32> {
    match rarity {
        tl::enums::StarGiftAttributeRarity::Rarity(r) => Some(r.permille),
        tl::enums::StarGiftAttributeRarity::Uncommon => Some(150),
        tl::enums::StarGiftAttributeRarity::Rare => Some(50),
        tl::enums::StarGiftAttributeRarity::Epic => Some(15),
        tl::enums::StarGiftAttributeRarity::Legendary => Some(5),
    }
}

pub fn format_birthday(b: &tl::types::Birthday) -> String {
    const MONTHS: [&str; 12] = [
        "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
    ];
    let month_name = MONTHS
        .get((b.month - 1).clamp(0, 11) as usize)
        .copied()
        .unwrap_or("");
    match b.year {
        Some(y) if y > 0 => format!("{} {} {}", b.day, month_name, y),
        _ => format!("{} {}", b.day, month_name),
    }
}

pub fn parse_tl_saved_star_gift(
    s: &tl::types::SavedStarGift,
    peer_names: &HashMap<i64, String>,
    doc_cb: &mut dyn FnMut(tl::types::Document),
) -> StarGiftRecord {
    let from_peer_id = if s.name_hidden {
        None
    } else {
        s.from_id.as_ref().and_then(tl_peer_to_chat_id)
    };
    let from_name = from_peer_id.and_then(|id| peer_names.get(&id).cloned());
    let from_avatar_url = from_peer_id.map(|id| format!("/api/chats/{id}/avatar"));

    let gift_msg = s.message.as_ref().and_then(|twe| {
        let tl::enums::TextWithEntities::Entities(t) = twe;
        let trimmed = t.text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    });

    let stable_gift_id = s
        .saved_id
        .or_else(|| s.msg_id.map(i64::from))
        .unwrap_or(s.date as i64);

    let mut rec = StarGiftRecord {
        id: stable_gift_id,
        title: String::new(),
        emoji: "🎁".to_string(),
        stars_cost: 0,
        is_unique: false,
        unique_number: None,
        backdrop_color: "#242429".to_string(),
        from_name,
        received_at: s.date as i64,
        saved_to_profile: !s.unsaved,
        from_peer_id,
        from_avatar_url,
        message: gift_msg,
        pinned_to_top: s.pinned_to_top,
        msg_id: s.msg_id,
        saved_id: s.saved_id,
        ..Default::default()
    };

    let extract_sticker_meta =
        |doc_enum: &tl::enums::Document, doc_cb: &mut dyn FnMut(tl::types::Document)| -> (Option<i64>, Option<String>, Option<String>) {
            if let tl::enums::Document::Document(doc) = doc_enum {
                let doc_id = doc.id;
                let mime = if doc.mime_type.is_empty() {
                    Some("application/x-tgsticker".to_string())
                } else {
                    Some(doc.mime_type.clone())
                };
                let alt = doc.attributes.iter().find_map(|a| match a {
                    tl::enums::DocumentAttribute::Sticker(st) if !st.alt.trim().is_empty() => {
                        Some(st.alt.clone())
                    }
                    _ => None,
                });
                doc_cb(doc.clone());
                (Some(doc_id), mime, alt)
            } else {
                (None, None, None)
            }
        };

    match &s.gift {
        tl::enums::StarGift::Gift(gift) => {
            rec.id = s
                .saved_id
                .or_else(|| s.msg_id.map(i64::from))
                .unwrap_or(gift.id);
            rec.title = gift
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "Подарок".to_string());
            rec.stars_cost = gift.stars;
            rec.unique_number = s.gift_num;
            rec.availability_total = gift.availability_total;
            rec.availability_issued = gift
                .availability_total
                .zip(gift.availability_remains)
                .map(|(tot, rem)| (tot - rem).max(0));
            let (doc_id, mime, alt) = extract_sticker_meta(&gift.sticker, doc_cb);
            rec.sticker_doc_id = doc_id;
            rec.sticker_doc_id_str = doc_id.map(|id| id.to_string());
            rec.sticker_url = doc_id.map(|id| format!("/api/documents/{id}"));
            rec.sticker_mime = mime;
            if let Some(a) = alt {
                rec.emoji = a;
            }
            if let Some(tl::enums::StarGiftBackground::Background(bg)) = &gift.background {
                let c = rgb_i32_to_hex(bg.center_color);
                let e = rgb_i32_to_hex(bg.edge_color);
                let t = rgb_i32_to_hex(bg.text_color);
                rec.backdrop_color = c.clone();
                rec.backdrop_center_color = Some(c);
                rec.backdrop_edge_color = Some(e);
                rec.backdrop_text_color = Some(t);
            }
        }
        tl::enums::StarGift::Unique(u) => {
            rec.id = s
                .saved_id
                .or_else(|| s.msg_id.map(i64::from))
                .unwrap_or(u.id);
            rec.is_unique = true;
            rec.title = u.title.clone();
            rec.slug = Some(u.slug.clone());
            rec.unique_number = Some(u.num);
            rec.availability_issued = Some(u.availability_issued);
            rec.availability_total = Some(u.availability_total);
            rec.owner_name = u.owner_name.clone().or_else(|| {
                u.owner_id
                    .as_ref()
                    .and_then(tl_peer_to_chat_id)
                    .and_then(|id| peer_names.get(&id).cloned())
            });
            rec.resell_stars = u.resell_amount.as_ref().and_then(|amounts| {
                amounts
                    .iter()
                    .find_map(|amt| match amt {
                        tl::enums::StarsAmount::Amount(a) => Some(a.amount),
                        _ => None,
                    })
                    .or_else(|| amounts.first().map(|a| a.amount()))
            });

            for attr in &u.attributes {
                match attr {
                    tl::enums::StarGiftAttribute::Model(m) => {
                        rec.model_name = Some(m.name.clone());
                        rec.model_rarity_permille = rarity_to_permille(&m.rarity);
                        let (doc_id, mime, alt) = extract_sticker_meta(&m.document, doc_cb);
                        rec.sticker_doc_id = doc_id;
                        rec.sticker_doc_id_str = doc_id.map(|id| id.to_string());
                        rec.sticker_url = doc_id.map(|id| format!("/api/documents/{id}"));
                        rec.sticker_mime = mime;
                        if let Some(a) = alt {
                            rec.emoji = a;
                        }
                    }
                    tl::enums::StarGiftAttribute::Pattern(p) => {
                        rec.pattern_name = Some(p.name.clone());
                        rec.pattern_rarity_permille = rarity_to_permille(&p.rarity);
                        let (pdoc_id, _, _) = extract_sticker_meta(&p.document, doc_cb);
                        rec.pattern_doc_id = pdoc_id;
                        rec.pattern_doc_id_str = pdoc_id.map(|id| id.to_string());
                        rec.pattern_url = pdoc_id.map(|id| format!("/api/documents/{id}"));
                    }
                    tl::enums::StarGiftAttribute::Backdrop(b) => {
                        let center = rgb_i32_to_hex(b.center_color);
                        let edge = rgb_i32_to_hex(b.edge_color);
                        let pattern = rgb_i32_to_hex(b.pattern_color);
                        let text = rgb_i32_to_hex(b.text_color);
                        rec.backdrop_name = Some(b.name.clone());
                        rec.backdrop_rarity_permille = rarity_to_permille(&b.rarity);
                        rec.backdrop_color = center.clone();
                        rec.backdrop_center_color = Some(center);
                        rec.backdrop_edge_color = Some(edge);
                        rec.backdrop_pattern_color = Some(pattern);
                        rec.backdrop_text_color = Some(text);
                    }
                    tl::enums::StarGiftAttribute::OriginalDetails(od) => {
                        if rec.from_name.is_none() && !s.name_hidden {
                            if let Some(sp) = &od.sender_id {
                                let sid = tl_peer_to_chat_id(sp);
                                if rec.from_peer_id.is_none() {
                                    rec.from_peer_id = sid;
                                }
                                // Keep from_avatar_url strictly tied to explicit SavedStarGift.from_id
                                rec.from_name = sid.and_then(|id| peer_names.get(&id).cloned());
                            }
                        }
                    }
                }
            }
        }
    }

    rec
}

fn build_peer_name_map(
    users: &[tl::enums::User],
    chats: &[tl::enums::Chat],
) -> HashMap<i64, String> {
    let mut names = HashMap::new();
    for u_enum in users {
        if let tl::enums::User::User(u) = u_enum {
            if let Some(cid) = PeerId::user(u.id).and_then(|id| id.bot_api_dialog_id()) {
                let full = format!(
                    "{} {}",
                    u.first_name.as_deref().unwrap_or(""),
                    u.last_name.as_deref().unwrap_or("")
                )
                .trim()
                .to_string();
                let name = if full.is_empty() {
                    u.username
                        .as_ref()
                        .map(|un| format!("@{un}"))
                        .unwrap_or_else(|| format!("User #{cid}"))
                } else {
                    full
                };
                names.insert(cid, name);
            }
        }
    }
    for c_enum in chats {
        match c_enum {
            tl::enums::Chat::Chat(ch) => {
                if let Some(cid) = PeerId::chat(ch.id).and_then(|id| id.bot_api_dialog_id()) {
                    names.insert(cid, ch.title.clone());
                }
            }
            tl::enums::Chat::Channel(ch) => {
                if let Some(cid) = PeerId::channel(ch.id).and_then(|id| id.bot_api_dialog_id()) {
                    names.insert(cid, ch.title.clone());
                }
            }
            _ => {}
        }
    }
    names
}

fn doc_to_music_track(
    doc: &tl::types::Document,
    chat_id: Option<i64>,
    message_id: Option<i64>,
    is_profile_track: bool,
) -> MusicTrack {
    let mut title: Option<String> = None;
    let mut artist: Option<String> = None;
    let mut file_name: Option<String> = None;
    let mut duration_secs: u32 = 0;

    for attr in &doc.attributes {
        match attr {
            tl::enums::DocumentAttribute::Audio(a) => {
                if a.duration > 0 {
                    duration_secs = a.duration as u32;
                }
                if let Some(t) = &a.title {
                    if !t.trim().is_empty() {
                        title = Some(t.trim().to_string());
                    }
                }
                if let Some(p) = &a.performer {
                    if !p.trim().is_empty() {
                        artist = Some(p.trim().to_string());
                    }
                }
            }
            tl::enums::DocumentAttribute::Filename(f) if !f.file_name.trim().is_empty() => {
                file_name = Some(f.file_name.trim().to_string());
            }
            _ => {}
        }
    }

    let resolved_title = title
        .or_else(|| {
            file_name.map(|n| {
                n.rsplit_once('.')
                    .map(|(stem, _)| stem.to_string())
                    .unwrap_or(n)
            })
        })
        .unwrap_or_else(|| format!("Трек #{}", doc.id.abs() % 10000));
    let resolved_artist = artist.unwrap_or_else(|| "Telegram Audio".to_string());

    let has_thumb = doc
        .thumbs
        .as_ref()
        .is_some_and(|thumbs| !thumbs.is_empty());

    MusicTrack {
        id: format!("doc_{}", doc.id),
        title: resolved_title,
        artist: resolved_artist,
        duration_secs,
        url: format!("/api/documents/{}", doc.id),
        cover_url: has_thumb.then(|| format!("/api/documents/{}/thumb", doc.id)),
        chat_id,
        message_id,
        is_profile_track,
        size_bytes: if doc.size > 0 { Some(doc.size as u64) } else { None },
    }
}

fn extract_photo_dc(photo: Option<&tl::enums::Photo>) -> Option<i32> {
    match photo {
        Some(tl::enums::Photo::Photo(p)) if p.dc_id > 0 => Some(p.dc_id),
        _ => None,
    }
}

async fn lookup_pinned_preview(
    ctx: &MtprotoCtx,
    chat_id: i64,
    pref: PeerRef,
    msg_id: i64,
) -> Option<String> {
    {
        let proc = ctx.state.lock_processor();
        if let Ok(Some(rec)) = proc.vault().get_message(chat_id, msg_id) {
            if let Some(prev) = build_chat_preview(&rec) {
                if !prev.trim().is_empty() {
                    return Some(prev);
                }
            }
            if !rec.text.trim().is_empty() {
                return Some(rec.text.chars().take(120).collect());
            }
        }
    }

    let Ok(msgs) = tokio::time::timeout(
        Duration::from_secs(3),
        ctx.client.get_messages_by_id(pref, &[msg_id as i32]),
    )
    .await
    else {
        return None;
    };
    let Ok(list) = msgs else {
        return None;
    };
    let msg = list.into_iter().next().flatten()?;
    let rec = grammers_message_to_record(&msg);
    build_chat_preview(&rec)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            let trimmed = rec.text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.chars().take(120).collect())
            }
        })
}

async fn fetch_peer_star_gifts(
    ctx: &MtprotoCtx,
    peer: tl::enums::InputPeer,
    limit: usize,
) -> Result<Vec<StarGiftRecord>> {
    let gifts_raw = match ctx
        .client
        .invoke(&tl::functions::payments::GetSavedStarGifts {
            exclude_unsaved: false,
            exclude_saved: false,
            exclude_unlimited: false,
            exclude_unique: false,
            sort_by_value: false,
            exclude_upgradable: false,
            exclude_unupgradable: false,
            peer_color_available: false,
            exclude_hosted: false,
            peer: peer.clone(),
            collection_id: None,
            offset: String::new(),
            limit: (limit as i32).clamp(1, 100),
        })
        .await
    {
        Ok(res) => res,
        Err(err) => {
            tracing::debug!("payments.getSavedStarGifts unavailable for peer: {err}");
            return Ok(Vec::new());
        }
    };

    if let Some(pid) = input_peer_to_chat_id(&peer, ctx.me_user_id) {
        ctx.remember_gift_peer(pid);
    }

    let mut gifts = Vec::new();
    let tl::enums::payments::SavedStarGifts::Gifts(g) = gifts_raw;
    cache_tl_peer_infos(ctx, &g.users, &g.chats).await;
    let peer_names = build_peer_name_map(&g.users, &g.chats);
    for s_enum in g.gifts {
        let tl::enums::SavedStarGift::Gift(s) = s_enum;
        gifts.push(parse_tl_saved_star_gift(&s, &peer_names, &mut |doc| {
            ctx.cache_document(doc);
        }));
    }
    Ok(gifts)
}

fn ext_from_name_or_mime(name: Option<&str>, mime: &str, default_ext: &'static str) -> String {
    if let Some(n) = name {
        if let Some((_, ext)) = n.rsplit_once('.') {
            let clean: String = ext
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase();
            if !clean.is_empty() && clean.len() <= 8 {
                return clean;
            }
        }
    }
    match mime {
        "image/jpeg" | "image/jpg" => "jpg".to_string(),
        "image/png" => "png".to_string(),
        "image/webp" => "webp".to_string(),
        "image/gif" => "gif".to_string(),
        "application/x-tgsticker" => "tgs".to_string(),
        "video/webm" => "webm".to_string(),
        "video/mp4" | "video/quicktime" => "mp4".to_string(),
        "audio/ogg" | "audio/opus" => "ogg".to_string(),
        "audio/wav" | "audio/x-wav" => "wav".to_string(),
        "audio/mpeg" | "audio/mp3" => "mp3".to_string(),
        "audio/mp4" | "audio/x-m4a" => "m4a".to_string(),
        "audio/aac" => "aac".to_string(),
        "audio/flac" => "flac".to_string(),
        "application/pdf" => "pdf".to_string(),
        _ => default_ext.to_string(),
    }
}

fn extract_photo_dimensions(sizes: &[tl::enums::PhotoSize]) -> (Option<i32>, Option<i32>) {
    let mut best: Option<(i32, i32)> = None;
    let mut best_area: i64 = -1;
    for sz in sizes {
        let dims = match sz {
            tl::enums::PhotoSize::Size(s) => Some((s.w, s.h)),
            tl::enums::PhotoSize::PhotoCachedSize(s) => Some((s.w, s.h)),
            tl::enums::PhotoSize::Progressive(s) => Some((s.w, s.h)),
            _ => None,
        };
        if let Some((w, h)) = dims {
            if w > 0 && h > 0 {
                let area = (w as i64) * (h as i64);
                if area > best_area {
                    best_area = area;
                    best = Some((w, h));
                }
            }
        }
    }
    match best {
        Some((w, h)) => (Some(w), Some(h)),
        None => (None, None),
    }
}

fn extract_photo_stripped_thumb(sizes: &[tl::enums::PhotoSize]) -> Option<String> {
    for sz in sizes {
        if let tl::enums::PhotoSize::PhotoStrippedSize(s) = sz {
            if let Some(uri) = tg_core::stripped_thumb_to_data_uri(&s.bytes) {
                return Some(uri);
            }
        }
    }
    None
}

fn inspect_tl_document(
    raw: &tl::types::Document,
    video_flag: bool,
    round_flag: bool,
    voice_flag: bool,
    chat_id: i64,
    message_id: i64,
) -> MediaInspect {
    let mime = raw.mime_type.to_lowercase();
    let mut original_name: Option<String> = None;
    let mut is_sticker = false;
    let mut sticker_emoji: Option<String> = None;
    let mut is_animated = false;
    let mut is_round = round_flag;
    let mut is_video = video_flag;
    let mut is_voice = voice_flag;
    let mut is_audio = false;
    let mut duration_secs: Option<i32> = None;
    let mut width: Option<i32> = None;
    let mut height: Option<i32> = None;
    let mut voice_waveform: Option<Vec<u8>> = None;

    for attr in &raw.attributes {
        match attr {
            tl::enums::DocumentAttribute::Filename(f) => {
                if !f.file_name.trim().is_empty() {
                    original_name = Some(f.file_name.clone());
                }
            }
            tl::enums::DocumentAttribute::Sticker(s) => {
                is_sticker = true;
                if !s.alt.trim().is_empty() {
                    sticker_emoji = Some(s.alt.clone());
                }
            }
            tl::enums::DocumentAttribute::Animated => {
                is_animated = true;
            }
            tl::enums::DocumentAttribute::ImageSize(img) => {
                if img.w > 0 && img.h > 0 && width.is_none() {
                    width = Some(img.w);
                    height = Some(img.h);
                }
            }
            tl::enums::DocumentAttribute::Video(v) => {
                is_video = true;
                if v.round_message {
                    is_round = true;
                }
                if v.w > 0 && v.h > 0 {
                    width = Some(v.w);
                    height = Some(v.h);
                }
                if v.duration.is_finite() && v.duration >= 0.0 {
                    duration_secs = Some(v.duration.round() as i32);
                }
            }
            tl::enums::DocumentAttribute::Audio(a) => {
                is_audio = true;
                if a.voice {
                    is_voice = true;
                }
                if a.duration >= 0 {
                    duration_secs = Some(a.duration);
                }
                if let Some(ref wf) = a.waveform {
                    let decoded = tg_core::decode_waveform_5bit(wf);
                    if !decoded.is_empty() {
                        voice_waveform = Some(decoded);
                    }
                }
            }
            _ => {}
        }
    }

    let is_empty_or_bin_mime = mime.is_empty() || mime == "application/octet-stream";

    let (kind, default_ext, effective_mime) = if is_sticker
        || mime == "application/x-tgsticker"
        || (mime == "image/webp" && !is_animated)
    {
        if mime == "application/x-tgsticker" {
            (MediaKind::Sticker, "tgs", mime.clone())
        } else if mime == "video/webm" {
            (MediaKind::Sticker, "webm", mime.clone())
        } else {
            (
                MediaKind::Sticker,
                "webp",
                if is_empty_or_bin_mime {
                    "image/webp".to_string()
                } else {
                    mime.clone()
                },
            )
        }
    } else if is_round || mime.contains("round") {
        (
            MediaKind::RoundVideo,
            "mp4",
            if is_empty_or_bin_mime {
                "video/mp4".to_string()
            } else {
                mime.clone()
            },
        )
    } else if is_voice || mime.contains("voice") || (mime == "audio/ogg" && !is_audio) {
        let ext = if mime.contains("wav") { "wav" } else { "ogg" };
        (
            MediaKind::Voice,
            ext,
            if is_empty_or_bin_mime {
                "audio/ogg".to_string()
            } else {
                mime.clone()
            },
        )
    } else if is_animated || mime == "image/gif" {
        let ext = if mime == "image/gif" { "gif" } else { "mp4" };
        (
            MediaKind::Gif,
            ext,
            if is_empty_or_bin_mime {
                "video/mp4".to_string()
            } else {
                mime.clone()
            },
        )
    } else if is_video || mime.starts_with("video/") {
        let ext = if mime == "video/webm" { "webm" } else { "mp4" };
        (
            MediaKind::Video,
            ext,
            if is_empty_or_bin_mime {
                "video/mp4".to_string()
            } else {
                mime.clone()
            },
        )
    } else if is_audio || mime.starts_with("audio/") {
        (
            MediaKind::Audio,
            "mp3",
            if is_empty_or_bin_mime {
                "audio/mpeg".to_string()
            } else {
                mime.clone()
            },
        )
    } else {
        (
            MediaKind::Document,
            "bin",
            if mime.is_empty() {
                "application/octet-stream".to_string()
            } else {
                mime.clone()
            },
        )
    };

    let ext = ext_from_name_or_mime(original_name.as_deref(), &effective_mime, default_ext);
    let file_name = if let Some(orig) = original_name {
        if kind == MediaKind::Sticker && !orig.ends_with(&format!(".{ext}")) {
            format!("sticker_{}_{}.{}", chat_id, message_id, ext)
        } else {
            orig
        }
    } else {
        let prefix = match kind {
            MediaKind::Sticker => "sticker",
            MediaKind::RoundVideo => "round",
            MediaKind::Voice => "voice",
            MediaKind::Gif => "gif",
            MediaKind::Video => "video",
            MediaKind::Audio => "audio",
            _ => "doc",
        };
        format!("{}_{}_{}.{}", prefix, chat_id, message_id, ext)
    };

    MediaInspect {
        kind,
        file_name,
        mime_type: effective_mime,
        is_ttl: false,
        size_bytes: usize::try_from(raw.size).ok(),
        duration_secs,
        sticker_emoji,
        width,
        height,
        voice_waveform,
    }
}

fn inspect_media(media: &Media, chat_id: i64, message_id: i64) -> MediaInspect {
    match media {
        Media::Photo(p) => {
            let (width, height) = match &p.raw.photo {
                Some(tl::enums::Photo::Photo(raw_p)) => extract_photo_dimensions(&raw_p.sizes),
                _ => (None, None),
            };
            MediaInspect {
                kind: MediaKind::Photo,
                file_name: format!("photo_{}_{}.jpg", chat_id, message_id),
                mime_type: "image/jpeg".to_string(),
                is_ttl: p.raw.ttl_seconds.is_some(),
                size_bytes: media.size(),
                duration_secs: None,
                sticker_emoji: None,
                width,
                height,
                voice_waveform: None,
            }
        }
        Media::Sticker(s) => {
            let mut info = match s.document.raw.document.as_ref() {
                Some(tl::enums::Document::Document(doc)) => {
                    inspect_tl_document(doc, false, false, false, chat_id, message_id)
                }
                _ => MediaInspect {
                    kind: MediaKind::Sticker,
                    file_name: format!("sticker_{}_{}.webp", chat_id, message_id),
                    mime_type: "image/webp".to_string(),
                    is_ttl: false,
                    size_bytes: None,
                    duration_secs: None,
                    sticker_emoji: None,
                    width: None,
                    height: None,
                    voice_waveform: None,
                },
            };
            info.kind = MediaKind::Sticker;
            info.is_ttl = s.document.raw.ttl_seconds.is_some();
            if info.sticker_emoji.is_none() && !s.raw_attrs.alt.is_empty() {
                info.sticker_emoji = Some(s.raw_attrs.alt.clone());
            }
            info
        }
        Media::Document(doc) => {
            let mut info = match doc.raw.document.as_ref() {
                Some(tl::enums::Document::Document(d)) => inspect_tl_document(
                    d,
                    doc.raw.video,
                    doc.raw.round,
                    doc.raw.voice,
                    chat_id,
                    message_id,
                ),
                _ => MediaInspect {
                    kind: MediaKind::Document,
                    file_name: format!("doc_{}_{}.bin", chat_id, message_id),
                    mime_type: "application/octet-stream".to_string(),
                    is_ttl: false,
                    size_bytes: None,
                    duration_secs: None,
                    sticker_emoji: None,
                    width: None,
                    height: None,
                    voice_waveform: None,
                },
            };
            info.is_ttl = doc.raw.ttl_seconds.is_some();
            info
        }
        Media::WebPage(wp) => match &wp.raw.webpage {
            tl::enums::WebPage::Page(p) => {
                if let Some(tl::enums::Document::Document(d)) = &p.document {
                    inspect_tl_document(d, false, false, false, chat_id, message_id)
                } else if let Some(tl::enums::Photo::Photo(raw_p)) = &p.photo {
                    let (width, height) = extract_photo_dimensions(&raw_p.sizes);
                    let photo_media = grammers_client::media::Photo::from_raw(
                        tl::enums::Photo::Photo(raw_p.clone()),
                    );
                    MediaInspect {
                        kind: MediaKind::Photo,
                        file_name: format!("webpage_{}_{}.jpg", chat_id, message_id),
                        mime_type: "image/jpeg".to_string(),
                        is_ttl: false,
                        size_bytes: photo_media.size(),
                        duration_secs: None,
                        sticker_emoji: None,
                        width,
                        height,
                        voice_waveform: None,
                    }
                } else {
                    MediaInspect {
                        kind: MediaKind::Other,
                        file_name: format!("webpage_{}_{}.bin", chat_id, message_id),
                        mime_type: "application/octet-stream".to_string(),
                        is_ttl: false,
                        size_bytes: None,
                        duration_secs: None,
                        sticker_emoji: None,
                        width: None,
                        height: None,
                        voice_waveform: None,
                    }
                }
            }
            _ => MediaInspect {
                kind: MediaKind::Other,
                file_name: format!("media_{}_{}.bin", chat_id, message_id),
                mime_type: "application/octet-stream".to_string(),
                is_ttl: false,
                size_bytes: None,
                duration_secs: None,
                sticker_emoji: None,
                width: None,
                height: None,
                voice_waveform: None,
            },
        },
        _ => MediaInspect {
            kind: MediaKind::Other,
            file_name: format!("media_{}_{}.bin", chat_id, message_id),
            mime_type: "application/octet-stream".to_string(),
            is_ttl: false,
            size_bytes: media.size(),
            duration_secs: None,
            sticker_emoji: None,
            width: None,
            height: None,
            voice_waveform: None,
        },
    }
}

fn describe_extra_media(media: &Media) -> Option<String> {
    match media {
        Media::Contact(c) => {
            let name = format!("{} {}", c.raw.first_name, c.raw.last_name)
                .trim()
                .to_string();
            Some(format!("Контакт: {} ({})", name, c.raw.phone_number))
        }
        Media::Geo(g) => Some(format!("Геолокация: {:.5}, {:.5}", g.raw.lat, g.raw.long)),
        Media::Venue(v) => Some(format!("Место: {}", v.raw_venue.title)),
        Media::Poll(p) => {
            let q = match &p.raw.question {
                tl::enums::TextWithEntities::Entities(t) => t.text.clone(),
            };
            Some(format!("Опрос: {q}"))
        }
        Media::Dice(d) => Some(format!("{} ({})", d.raw.emoticon, d.raw.value)),
        Media::WebPage(w) => match &w.raw.webpage {
            tl::enums::WebPage::Page(p) => p
                .title
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    if p.display_url.trim().is_empty() {
                        Some(p.url.clone())
                    } else {
                        Some(p.display_url.clone())
                    }
                }),
            tl::enums::WebPage::Pending(_) => Some("Предпросмотр ссылки загружается...".to_string()),
            _ => Some("Веб-ссылка".to_string()),
        },
        _ => None,
    }
}

pub fn describe_service_action(action: &tl::enums::MessageAction) -> String {
    use tl::enums::MessageAction as A;
    match action {
        A::PhoneCall(pc) => {
            let base = if pc.video { "Видеозвонок" } else { "Звонок" };
            if matches!(pc.reason, Some(tl::enums::PhoneCallDiscardReason::Missed)) {
                format!("Пропущенный {}", base.to_lowercase())
            } else if let Some(dur) = pc.duration {
                let m = dur / 60;
                let s = dur % 60;
                format!("{base} · {m}:{s:02}")
            } else {
                base.to_string()
            }
        }
        A::PinMessage => "Закреплено сообщение".to_string(),
        A::ChatCreate(c) => format!("Создана группа «{}»", c.title),
        A::ChatEditTitle(c) => format!("Название изменено на «{}»", c.title),
        A::ChatEditPhoto(_) => "Фотография чата обновлена".to_string(),
        A::ChatDeletePhoto => "Фотография чата удалена".to_string(),
        A::ChatAddUser(_) => "Добавлен участник".to_string(),
        A::ChatDeleteUser(_) => "Участник покинул чат".to_string(),
        A::ChatJoinedByLink(_) => "Присоединился(ась) по приглашению".to_string(),
        A::ChatJoinedByRequest => "Заявка на вступление одобрена".to_string(),
        A::ChannelCreate(c) => format!("Создан канал «{}»", c.title),
        A::ScreenshotTaken => "Сделан скриншот экрана".to_string(),
        A::SetMessagesTtl(t) => {
            if t.period > 0 {
                format!("Автоудаление: {} сек", t.period)
            } else {
                "Автоудаление отключено".to_string()
            }
        }
        A::StarGift(g) => match &g.gift {
            tl::enums::StarGift::Gift(sg) => {
                let t = sg.title.as_deref().unwrap_or("Telegram Star Gift");
                format!("Подарок: {t} ({} ★)", sg.stars)
            }
            tl::enums::StarGift::Unique(u) => format!("Коллекционный подарок: {} #{}", u.title, u.num),
        },
        A::StarGiftUnique(g) => match &g.gift {
            tl::enums::StarGift::Unique(u) => format!("Коллекционный подарок: {} #{}", u.title, u.num),
            _ => "Коллекционный подарок".to_string(),
        },
        A::GiftPremium(g) => format!("Подарок Telegram Premium ({} дн.)", g.days),
        A::GiftStars(g) => format!("Подарок {} ★", g.stars),
        A::GiftTon(_) => "Подарок TON".to_string(),
        A::SuggestBirthday(_) => "Предложена дата рождения".to_string(),
        A::SuggestProfilePhoto(_) => "Предложено фото профиля".to_string(),
        A::SetChatTheme(_) => "Тема чата изменена".to_string(),
        A::SetChatWallPaper(_) => "Обои чата обновлены".to_string(),
        A::GroupCall(gc) => match gc.duration {
            Some(dur) => format!("Видеочат завершён ({} сек)", dur),
            None => "Начат видеочат".to_string(),
        },
        A::InviteToGroupCall(_) => "Приглашение в видеочат".to_string(),
        A::HistoryClear => "История сообщений очищена".to_string(),
        A::CustomAction(c) => c.message.clone(),
        _ => "Системное событие".to_string(),
    }
}

fn describe_raw_unwrapped_media(media: &tl::enums::MessageMedia) -> Option<String> {
    use tl::enums::MessageMedia as M;
    match media {
        M::Photo(p) if p.photo.is_none() || matches!(p.photo, Some(tl::enums::Photo::Empty(_))) => {
            Some(if p.ttl_seconds.is_some() {
                "Исчезающее фото (истекло)".to_string()
            } else {
                "Фотография недоступна".to_string()
            })
        }
        M::Document(d)
            if d.document.is_none()
                || matches!(d.document, Some(tl::enums::Document::Empty(_))) =>
        {
            Some(if d.ttl_seconds.is_some() {
                "Исчезающее медиа (истекло)".to_string()
            } else {
                "Файл недоступен".to_string()
            })
        }
        M::Game(g) => {
            let tl::enums::Game::Game(game) = &g.game;
            Some(format!("Игра: {}", game.title))
        }
        M::Invoice(inv) => Some(format!("Счёт: {}", inv.title)),
        M::Story(_) => Some("История Telegram".to_string()),
        M::Giveaway(ga) => Some(format!("Розыгрыш призов (×{})", ga.quantity)),
        M::GiveawayResults(gr) => Some(format!("Итоги розыгрыша (победителей: {})", gr.winners_count)),
        M::PaidMedia(pm) => Some(format!("Платный контент ({} ★)", pm.stars_amount)),
        M::ToDo(_) => Some("Список задач".to_string()),
        M::VideoStream(_) => Some("Прямая трансляция".to_string()),
        M::Unsupported => Some("Неподдерживаемое вложение".to_string()),
        _ => None,
    }
}

pub fn ensure_non_empty_message_record(mut rec: MessageRecord, has_fwd: bool, has_reactions: bool) -> MessageRecord {
    if !rec.has_media && rec.text.trim().is_empty() {
        rec.text = if has_fwd {
            "Пересланное сообщение".to_string()
        } else if has_reactions {
            "Сообщение с реакцией".to_string()
        } else {
            "Системное сообщение".to_string()
        };
    }
    rec
}

pub fn parse_tl_reactions(
    reactions: Option<&tl::enums::MessageReactions>,
) -> Vec<MessageReactionRecord> {
    let Some(tl::enums::MessageReactions::Reactions(r)) = reactions else {
        return Vec::new();
    };
    r.results
        .iter()
        .filter_map(|rc| {
            let tl::enums::ReactionCount::Count(c) = rc;
            if c.count <= 0 {
                return None;
            }
            let (emoji, custom_emoji_id) = match &c.reaction {
                tl::enums::Reaction::Empty => return None,
                tl::enums::Reaction::Emoji(e) => (e.emoticon.clone(), None),
                tl::enums::Reaction::CustomEmoji(ce) => ("✨".to_string(), Some(ce.document_id)),
                tl::enums::Reaction::Paid => ("⭐".to_string(), None),
            };
            Some(MessageReactionRecord {
                emoji,
                custom_emoji_id,
                custom_emoji_id_str: custom_emoji_id.map(|id| id.to_string()),
                custom_emoji_url: custom_emoji_id.map(|id| format!("/api/documents/{id}")),
                count: c.count,
                chosen: c.chosen_order.is_some(),
            })
        })
        .collect()
}

pub fn parse_tl_entities(
    entities: Option<&Vec<tl::enums::MessageEntity>>,
) -> Vec<MessageEntityRecord> {
    let Some(list) = entities else {
        return Vec::new();
    };
    use tl::enums::MessageEntity as E;
    list.iter()
        .filter_map(|ent| match ent {
            E::Url(e) => Some(MessageEntityRecord {
                kind: "url".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::TextUrl(e) => Some(MessageEntityRecord {
                kind: "text_url".to_string(),
                offset: e.offset,
                length: e.length,
                url: Some(e.url.clone()),
                custom_emoji_id_str: None,
            }),
            E::Mention(e) => Some(MessageEntityRecord {
                kind: "mention".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::MentionName(e) => Some(MessageEntityRecord {
                kind: "mention".to_string(),
                offset: e.offset,
                length: e.length,
                url: Some(format!("tg://user?id={}", e.user_id)),
                custom_emoji_id_str: None,
            }),
            E::Hashtag(e) => Some(MessageEntityRecord {
                kind: "hashtag".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Bold(e) => Some(MessageEntityRecord {
                kind: "bold".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Italic(e) => Some(MessageEntityRecord {
                kind: "italic".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Underline(e) => Some(MessageEntityRecord {
                kind: "underline".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Strike(e) => Some(MessageEntityRecord {
                kind: "strike".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Code(e) => Some(MessageEntityRecord {
                kind: "code".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Pre(e) => Some(MessageEntityRecord {
                kind: "pre".to_string(),
                offset: e.offset,
                length: e.length,
                url: if e.language.is_empty() {
                    None
                } else {
                    Some(e.language.clone())
                },
                custom_emoji_id_str: None,
            }),
            E::Spoiler(e) => Some(MessageEntityRecord {
                kind: "spoiler".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::Blockquote(e) => Some(MessageEntityRecord {
                kind: "blockquote".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: None,
            }),
            E::CustomEmoji(e) => Some(MessageEntityRecord {
                kind: "custom_emoji".to_string(),
                offset: e.offset,
                length: e.length,
                url: None,
                custom_emoji_id_str: Some(e.document_id.to_string()),
            }),
            _ => None,
        })
        .collect()
}

pub fn parse_service_action_record(
    action: &tl::enums::MessageAction,
    sent_at: i64,
) -> ServiceActionRecord {
    use tl::enums::MessageAction as A;
    match action {
        A::PhoneCall(pc) => {
            let is_missed = matches!(pc.reason, Some(tl::enums::PhoneCallDiscardReason::Missed));
            let is_busy = matches!(pc.reason, Some(tl::enums::PhoneCallDiscardReason::Busy));
            ServiceActionRecord {
                kind: "phone_call".to_string(),
                call_id: Some(pc.call_id),
                is_video: pc.video,
                is_missed,
                is_busy,
                duration_secs: pc.duration,
                ..Default::default()
            }
        }
        A::GroupCall(gc) => ServiceActionRecord {
            kind: "group_call".to_string(),
            duration_secs: gc.duration,
            ..Default::default()
        },
        A::PinMessage => ServiceActionRecord {
            kind: "pin_message".to_string(),
            ..Default::default()
        },
        A::StarGift(sg_act) => {
            let dummy_saved = tl::types::SavedStarGift {
                name_hidden: sg_act.name_hidden,
                unsaved: !sg_act.saved,
                refunded: sg_act.refunded,
                can_upgrade: sg_act.can_upgrade,
                pinned_to_top: false,
                upgrade_separate: sg_act.upgrade_separate,
                from_id: None,
                date: sent_at as i32,
                gift: sg_act.gift.clone(),
                message: sg_act.message.clone(),
                msg_id: None,
                saved_id: sg_act.saved_id,
                convert_stars: sg_act.convert_stars,
                upgrade_stars: sg_act.upgrade_stars,
                can_export_at: None,
                transfer_stars: None,
                can_transfer_at: None,
                can_resell_at: None,
                collection_id: None,
                prepaid_upgrade_hash: sg_act.prepaid_upgrade_hash.clone(),
                drop_original_details_stars: None,
                gift_num: sg_act.gift_num,
                can_craft_at: None,
            };
            let gift = parse_tl_saved_star_gift(&dummy_saved, &HashMap::new(), &mut |_| {});
            ServiceActionRecord {
                kind: "star_gift".to_string(),
                stars: Some(gift.stars_cost),
                gift: Some(gift),
                ..Default::default()
            }
        }
        A::StarGiftUnique(ug_act) => {
            let dummy_saved = tl::types::SavedStarGift {
                name_hidden: false,
                unsaved: !ug_act.saved,
                refunded: ug_act.refunded,
                can_upgrade: false,
                pinned_to_top: false,
                upgrade_separate: false,
                from_id: ug_act.from_id.clone(),
                date: sent_at as i32,
                gift: ug_act.gift.clone(),
                message: None,
                msg_id: None,
                saved_id: ug_act.saved_id,
                convert_stars: None,
                upgrade_stars: None,
                can_export_at: ug_act.can_export_at,
                transfer_stars: ug_act.transfer_stars,
                can_transfer_at: ug_act.can_transfer_at,
                can_resell_at: ug_act.can_resell_at,
                collection_id: None,
                prepaid_upgrade_hash: None,
                drop_original_details_stars: ug_act.drop_original_details_stars,
                gift_num: None,
                can_craft_at: ug_act.can_craft_at,
            };
            let gift = parse_tl_saved_star_gift(&dummy_saved, &HashMap::new(), &mut |_| {});
            ServiceActionRecord {
                kind: "star_gift".to_string(),
                stars: gift.resell_stars,
                gift: Some(gift),
                ..Default::default()
            }
        }
        A::GiftPremium(gp) => ServiceActionRecord {
            kind: "gift_premium".to_string(),
            months_or_days: Some(gp.days),
            ..Default::default()
        },
        A::GiftStars(gs) => ServiceActionRecord {
            kind: "gift_stars".to_string(),
            stars: Some(gs.stars),
            ..Default::default()
        },
        _ => ServiceActionRecord {
            kind: "service".to_string(),
            ..Default::default()
        },
    }
}

pub fn grammers_message_to_record(message: &grammers_client::message::Message) -> MessageRecord {
    let chat_id = message.peer_id().bot_api_dialog_id().unwrap_or(0);
    let message_id = message.id() as i64;
    let sender_id = message.sender_id().and_then(|id| id.bot_api_dialog_id());
    let sender_name = message.sender().and_then(|p| p.name()).map(|s| s.to_string());
    let mut text = message.text().to_string();
    let reply_to_msg_id = message.reply_to_message_id().map(|id| id as i64);

    let sent_at = message.date().as_second();
    let edited_at = message.edit_date().map(|d| d.as_second());
    let is_outgoing = message.outgoing();
    let media = message.media();

    let mut has_media = false;
    let mut media_kind = None;
    let mut media_file_name = None;
    let mut media_duration_secs = None;
    let mut media_size_bytes = None;
    let mut media_width = None;
    let mut media_height = None;
    let mut has_media_spoiler = false;
    let mut voice_waveform: Option<Vec<u8>> = None;
    let mut web_page: Option<WebPagePreviewRecord> = None;
    let mut document_id_str: Option<String> = None;

    if let Some(ref m) = media {
        let info = inspect_media(m, chat_id, message_id);
        document_id_str = match m {
            Media::Sticker(s) => match s.document.raw.document.as_ref() {
                Some(tl::enums::Document::Document(doc)) => Some(doc.id.to_string()),
                _ => None,
            },
            Media::Document(d) => match d.raw.document.as_ref() {
                Some(tl::enums::Document::Document(doc)) => Some(doc.id.to_string()),
                _ => None,
            },
            _ => None,
        };
        has_media_spoiler = match m {
            Media::Photo(p) => p.raw.spoiler,
            Media::Document(d) => d.raw.spoiler,
            Media::Sticker(s) => s.document.raw.spoiler,
            _ => false,
        };
        if let Media::WebPage(wp) = m {
            if let tl::enums::WebPage::Page(p) = &wp.raw.webpage {
                let page_type = p.r#type.as_deref().unwrap_or("");
                let site_name = p.site_name.as_deref().unwrap_or("");
                let has_document = matches!(p.document, Some(tl::enums::Document::Document(_)));
                let has_photo = matches!(p.photo, Some(tl::enums::Photo::Photo(_)));
                let has_any_text = !site_name.is_empty()
                    || !p.title.as_deref().unwrap_or("").trim().is_empty()
                    || !p.description.as_deref().unwrap_or("").trim().is_empty()
                    || !p.author.as_deref().unwrap_or("").trim().is_empty();
                let default_small = !has_document
                    && has_photo
                    && !matches!(page_type, "photo" | "document" | "story" | "video")
                    && has_any_text
                    && (page_type == "profile"
                        || (!site_name.eq_ignore_ascii_case("Twitter")
                            && !site_name.eq_ignore_ascii_case("Facebook")
                            && page_type != "article_iv"));
                let is_small_media = if wp.raw.force_small_media {
                    true
                } else if wp.raw.force_large_media || p.has_large_media {
                    false
                } else {
                    default_small
                };
                let (photo_width, photo_height, stripped_thumb) = match &p.photo {
                    Some(tl::enums::Photo::Photo(raw_p)) => {
                        let (w, h) = extract_photo_dimensions(&raw_p.sizes);
                        (w, h, extract_photo_stripped_thumb(&raw_p.sizes))
                    }
                    _ => (None, None, None),
                };
                web_page = Some(WebPagePreviewRecord {
                    url: p.url.clone(),
                    site_name: p.site_name.clone().filter(|s| !s.trim().is_empty()),
                    title: p.title.clone().filter(|s| !s.trim().is_empty()),
                    description: p.description.clone().filter(|s| !s.trim().is_empty()),
                    page_type: p.r#type.clone().filter(|s| !s.trim().is_empty()),
                    is_small_media,
                    has_photo,
                    has_document,
                    photo_width,
                    photo_height,
                    media_url: if has_photo || has_document {
                        Some(format!("/api/chats/{chat_id}/messages/{message_id}/media"))
                    } else {
                        None
                    },
                    stripped_thumb,
                });
            }
        }
        let is_valid_underlying = match m {
            Media::Photo(p) => !matches!(p.raw.photo, None | Some(tl::enums::Photo::Empty(_))),
            Media::Document(d) => {
                !matches!(d.raw.document, None | Some(tl::enums::Document::Empty(_)))
            }
            Media::Sticker(s) => {
                !matches!(s.document.raw.document, None | Some(tl::enums::Document::Empty(_)))
            }
            Media::WebPage(wp) => match &wp.raw.webpage {
                tl::enums::WebPage::Page(p) => {
                    matches!(p.photo, Some(tl::enums::Photo::Photo(_)))
                        || matches!(p.document, Some(tl::enums::Document::Document(_)))
                }
                _ => false,
            },
            _ => false,
        };
        if is_valid_underlying {
            has_media = true;
            media_kind = Some(info.kind);
            media_file_name = Some(info.file_name);
            media_duration_secs = info.duration_secs;
            media_size_bytes = info.size_bytes.map(|s| s as i64);
            media_width = info.width;
            media_height = info.height;
            voice_waveform = info.voice_waveform;
            if text.trim().is_empty() {
                if let Some(emoji) = info.sticker_emoji {
                    text = emoji;
                }
            }
        } else if text.trim().is_empty() {
            if let Some(desc) = describe_extra_media(m) {
                text = desc;
            }
        }
    }

    struct RawMsgExtras {
        has_fwd: bool,
        fwd_from_name: Option<String>,
        fwd_from_chat_id: Option<i64>,
        fwd_from_msg_id: Option<i64>,
        reactions: Vec<MessageReactionRecord>,
        grouped_id: Option<i64>,
        grouped_id_str: Option<String>,
        views: Option<i32>,
        forwards: Option<i32>,
        post_author: Option<String>,
        entities: Vec<MessageEntityRecord>,
        service_action: Option<ServiceActionRecord>,
        media_unread: bool,
    }

    let extras = match &message.raw {
        tl::enums::Message::Service(ms) => {
            if text.trim().is_empty() {
                text = describe_service_action(&ms.action);
            }
            let sa = parse_service_action_record(&ms.action, sent_at);
            RawMsgExtras {
                has_fwd: false,
                fwd_from_name: None,
                fwd_from_chat_id: None,
                fwd_from_msg_id: None,
                reactions: Vec::new(),
                grouped_id: None,
                grouped_id_str: None,
                views: None,
                forwards: None,
                post_author: None,
                entities: Vec::new(),
                service_action: Some(sa),
                media_unread: false,
            }
        }
        tl::enums::Message::Message(raw_m) => {
            if !has_media && text.trim().is_empty() {
                if let Some(ref raw_media) = raw_m.media {
                    if let Some(desc) = describe_raw_unwrapped_media(raw_media) {
                        text = desc;
                    }
                }
            }
            let (fwd_name, fwd_cid, fwd_mid) = match &raw_m.fwd_from {
                Some(tl::enums::MessageFwdHeader::Header(h)) => (
                    h.from_name.clone(),
                    h.from_id.as_ref().and_then(tl_peer_to_chat_id),
                    h.channel_post.or(h.saved_from_msg_id).map(|id| id as i64),
                ),
                None => (None, None, None),
            };
            RawMsgExtras {
                has_fwd: raw_m.fwd_from.is_some(),
                fwd_from_name: fwd_name,
                fwd_from_chat_id: fwd_cid,
                fwd_from_msg_id: fwd_mid,
                reactions: parse_tl_reactions(raw_m.reactions.as_ref()),
                grouped_id: raw_m.grouped_id,
                grouped_id_str: raw_m.grouped_id.map(|id| id.to_string()),
                views: raw_m.views,
                forwards: raw_m.forwards,
                post_author: raw_m
                    .post_author
                    .clone()
                    .filter(|s| !s.trim().is_empty()),
                entities: parse_tl_entities(raw_m.entities.as_ref()),
                service_action: None,
                media_unread: raw_m.media_unread,
            }
        }
        tl::enums::Message::Empty(_) => RawMsgExtras {
            has_fwd: false,
            fwd_from_name: None,
            fwd_from_chat_id: None,
            fwd_from_msg_id: None,
            reactions: Vec::new(),
            grouped_id: None,
            grouped_id_str: None,
            views: None,
            forwards: None,
            post_author: None,
            entities: Vec::new(),
            service_action: None,
            media_unread: false,
        },
    };
    let has_reactions = !extras.reactions.is_empty();

    let rec = MessageRecord {
        chat_id,
        message_id,
        sender_id,
        sender_name,
        text,
        reply_to_msg_id,
        sent_at,
        edited_at,
        is_outgoing,
        is_deleted: false,
        deleted_at: None,
        has_media,
        media_kind,
        media_file_name,
        media_duration_secs,
        media_size_bytes,
        reactions: extras.reactions,
        fwd_from_name: extras.fwd_from_name,
        fwd_from_chat_id: extras.fwd_from_chat_id,
        fwd_from_msg_id: extras.fwd_from_msg_id,
        grouped_id: extras.grouped_id,
        grouped_id_str: extras.grouped_id_str,
        views: extras.views,
        forwards: extras.forwards,
        post_author: extras.post_author,
        media_width,
        media_height,
        entities: extras.entities,
        has_media_spoiler,
        voice_waveform,
        web_page,
        document_id_str,
        service_action: extras.service_action,
        media_unread: extras.media_unread,
    };

    ensure_non_empty_message_record(rec, extras.has_fwd, has_reactions)
}

fn build_chat_preview(rec: &MessageRecord) -> Option<String> {
    let trimmed = rec.text.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }
    if rec.has_media || rec.media_kind.is_some() {
        Some(
            match rec.media_kind {
                Some(MediaKind::Photo) => "Фотография",
                Some(MediaKind::Video) => "Видео",
                Some(MediaKind::RoundVideo) => "Видеосообщение",
                Some(MediaKind::Voice) => "Голосовое сообщение",
                Some(MediaKind::Audio) => "Аудио",
                Some(MediaKind::Sticker) => "Стикер",
                Some(MediaKind::Gif) => "GIF",
                Some(MediaKind::Document) => "Файл",
                _ => "Медиа",
            }
            .to_string(),
        )
    } else {
        None
    }
}

pub fn insert_peer_cache(
    cache: &mut HashMap<i64, PeerRef>,
    chat_id: i64,
    peer_ref: PeerRef,
) {
    if cache.len() >= MAX_PEERS_CACHE_ENTRIES && !cache.contains_key(&chat_id) {
        if let Some(key) = cache.keys().next().copied() {
            cache.remove(&key);
        }
    }
    cache.insert(chat_id, peer_ref);
}

fn peer_chat_type(peer: &Peer) -> ChatType {
    match peer {
        Peer::User(_) => ChatType::Private,
        Peer::Group(g) => {
            if g.is_megagroup() {
                ChatType::Supergroup
            } else {
                ChatType::Group
            }
        }
        Peer::Channel(_) => ChatType::Channel,
        Peer::Community(_) => ChatType::Channel,
    }
}

fn input_peer_to_chat_id(peer: &tl::enums::InputPeer, me_user_id: i64) -> Option<i64> {
    match peer {
        tl::enums::InputPeer::PeerSelf => Some(me_user_id),
        tl::enums::InputPeer::User(u) => {
            PeerId::user(u.user_id).and_then(|id| id.bot_api_dialog_id())
        }
        tl::enums::InputPeer::UserFromMessage(u) => {
            PeerId::user(u.user_id).and_then(|id| id.bot_api_dialog_id())
        }
        tl::enums::InputPeer::Chat(c) => {
            PeerId::chat(c.chat_id).and_then(|id| id.bot_api_dialog_id())
        }
        tl::enums::InputPeer::Channel(ch) => {
            PeerId::channel(ch.channel_id).and_then(|id| id.bot_api_dialog_id())
        }
        tl::enums::InputPeer::ChannelFromMessage(ch) => {
            PeerId::channel(ch.channel_id).and_then(|id| id.bot_api_dialog_id())
        }
        tl::enums::InputPeer::Empty => None,
    }
}

fn tl_peer_to_chat_id(peer: &tl::enums::Peer) -> Option<i64> {
    match peer {
        tl::enums::Peer::User(u) => PeerId::user(u.user_id).and_then(|id| id.bot_api_dialog_id()),
        tl::enums::Peer::Chat(c) => PeerId::chat(c.chat_id).and_then(|id| id.bot_api_dialog_id()),
        tl::enums::Peer::Channel(c) => {
            PeerId::channel(c.channel_id).and_then(|id| id.bot_api_dialog_id())
        }
    }
}

fn extract_folder_record(f: &tl::types::DialogFilter, me_user_id: i64, sort_order: i32) -> ChatFolderRecord {
    let title = match &f.title {
        tl::enums::TextWithEntities::Entities(twe) => twe.text.clone(),
    };
    let mut included = Vec::new();
    for p in f.pinned_peers.iter().chain(f.include_peers.iter()) {
        if let Some(cid) = input_peer_to_chat_id(p, me_user_id) {
            if !included.contains(&cid) {
                included.push(cid);
            }
        }
    }
    let mut excluded = Vec::new();
    for p in &f.exclude_peers {
        if let Some(cid) = input_peer_to_chat_id(p, me_user_id) {
            if !excluded.contains(&cid) {
                excluded.push(cid);
            }
        }
    }

    ChatFolderRecord {
        id: f.id,
        title,
        icon: f.emoticon.clone().unwrap_or_else(|| "folder".to_string()),
        include_private: f.contacts || f.non_contacts,
        include_groups: f.groups,
        include_channels: f.broadcasts,
        include_bots: f.bots,
        include_contacts: f.contacts,
        include_non_contacts: f.non_contacts,
        exclude_muted: f.exclude_muted,
        exclude_read: f.exclude_read,
        exclude_archived: f.exclude_archived,
        included_chat_ids: included,
        excluded_chat_ids: excluded,
        sort_order,
    }
}

fn extract_chatlist_folder_record(
    f: &tl::types::DialogFilterChatlist,
    me_user_id: i64,
    sort_order: i32,
) -> ChatFolderRecord {
    let title = match &f.title {
        tl::enums::TextWithEntities::Entities(twe) => twe.text.clone(),
    };
    let mut included = Vec::new();
    for p in f.pinned_peers.iter().chain(f.include_peers.iter()) {
        if let Some(cid) = input_peer_to_chat_id(p, me_user_id) {
            if !included.contains(&cid) {
                included.push(cid);
            }
        }
    }

    ChatFolderRecord {
        id: f.id,
        title,
        icon: f.emoticon.clone().unwrap_or_else(|| "folder".to_string()),
        include_private: false,
        include_groups: false,
        include_channels: false,
        include_bots: false,
        include_contacts: false,
        include_non_contacts: false,
        exclude_muted: false,
        exclude_read: false,
        exclude_archived: false,
        included_chat_ids: included,
        excluded_chat_ids: Vec::new(),
        sort_order,
    }
}

fn extract_tl_dialog_folders(
    filters: Vec<tl::enums::DialogFilter>,
    me_user_id: i64,
) -> Vec<ChatFolderRecord> {
    let mut folders = Vec::new();
    let mut order = 0_i32;
    for f_enum in filters {
        match f_enum {
            tl::enums::DialogFilter::Filter(f) => {
                order += 1;
                folders.push(extract_folder_record(&f, me_user_id, order));
            }
            tl::enums::DialogFilter::Chatlist(cl) => {
                order += 1;
                folders.push(extract_chatlist_folder_record(&cl, me_user_id, order));
            }
            tl::enums::DialogFilter::Default => {}
        }
    }
    folders
}

fn is_service_peer_id(user_id: i64) -> bool {
    matches!(user_id, 777000 | 42777 | 333000)
}

fn extract_user_status_timestamps(
    status: &Option<tl::enums::UserStatus>,
) -> (Option<i64>, Option<i64>) {
    match status {
        Some(tl::enums::UserStatus::Online(on)) => (None, Some(on.expires as i64)),
        Some(tl::enums::UserStatus::Offline(off)) => (Some(off.was_online as i64), None),
        _ => (None, None),
    }
}

async fn fetch_peer_saved_music(
    ctx: &MtprotoCtx,
    chat_id: i64,
    limit: usize,
) -> Result<Vec<MusicTrack>> {
    let input_user = if chat_id == ctx.me_user_id {
        tl::enums::InputUser::UserSelf
    } else {
        let Some(pref) = resolve_peer_ref(ctx, chat_id).await else {
            return Ok(Vec::new());
        };
        match tl::enums::InputPeer::from(pref) {
            tl::enums::InputPeer::User(u) => tl::enums::InputUser::User(tl::types::InputUser {
                user_id: u.user_id,
                access_hash: u.access_hash,
            }),
            tl::enums::InputPeer::PeerSelf => tl::enums::InputUser::UserSelf,
            _ => return Ok(Vec::new()),
        }
    };
    let resp = ctx
        .client
        .invoke(&tl::functions::users::GetSavedMusic {
            id: input_user,
            offset: 0,
            limit: limit.clamp(1, 100) as i32,
            hash: 0,
        })
        .await?;
    let mut tracks = Vec::new();
    if let tl::enums::users::SavedMusic::Music(sm) = resp {
        for doc_enum in sm.documents {
            if let tl::enums::Document::Document(doc) = doc_enum {
                let doc_id = doc.id;
                ctx.cache_document(doc.clone());
                tracks.push(doc_to_music_track(&doc, Some(chat_id), None, true));
                let c_thumb = ctx.clone();
                tokio::spawn(async move {
                    let _ = download_document_thumb_concurrent(c_thumb, doc_id).await;
                });
            }
        }
    }
    Ok(tracks)
}

fn format_user_status(status: &Option<tl::enums::UserStatus>, now: i64) -> (String, bool) {
    match status {
        Some(tl::enums::UserStatus::Online(on)) => {
            let online = (on.expires as i64) >= now;
            if online {
                ("в сети".to_string(), true)
            } else {
                ("был(а) только что".to_string(), false)
            }
        }
        Some(tl::enums::UserStatus::Offline(off)) => {
            let diff = (now - off.was_online as i64).max(0);
            let txt = if diff < 60 {
                "был(а) только что".to_string()
            } else if diff < 3600 {
                format!("был(а) {} мин назад", diff / 60)
            } else if diff < 86400 {
                format!("был(а) {} ч назад", diff / 3600)
            } else {
                format!("был(а) {} дн назад", diff / 86400)
            };
            (txt, false)
        }
        Some(tl::enums::UserStatus::Recently(_)) => ("был(а) недавно".to_string(), false),
        Some(tl::enums::UserStatus::LastWeek(_)) => ("на этой неделе".to_string(), false),
        Some(tl::enums::UserStatus::LastMonth(_)) => ("в этом месяце".to_string(), false),
        _ => ("давно".to_string(), false),
    }
}

fn extract_emoji_status_doc_id(es: &Option<tl::enums::EmojiStatus>) -> Option<String> {
    let now = unix_now();
    match es {
        Some(tl::enums::EmojiStatus::Status(s))
            if s.document_id != 0 && s.until.is_none_or(|t| t == 0 || (t as i64) > now) =>
        {
            Some(s.document_id.to_string())
        }
        Some(tl::enums::EmojiStatus::Collectible(c))
            if c.document_id != 0 && c.until.is_none_or(|t| t == 0 || (t as i64) > now) =>
        {
            Some(c.document_id.to_string())
        }
        _ => None,
    }
}

fn describe_send_action(action: &tl::enums::SendMessageAction) -> Option<&'static str> {
    use tl::enums::SendMessageAction as A;
    match action {
        A::SendMessageTypingAction => Some("печатает"),
        A::SendMessageCancelAction | A::SendMessageStopDraftAction(_) => None,
        A::SendMessageRecordAudioAction | A::SendMessageUploadAudioAction(_) => {
            Some("записывает голосовое")
        }
        A::SendMessageRecordRoundAction | A::SendMessageUploadRoundAction(_) => {
            Some("записывает видеосообщение")
        }
        A::SendMessageRecordVideoAction | A::SendMessageUploadVideoAction(_) => {
            Some("отправляет видео")
        }
        A::SendMessageUploadPhotoAction(_) => Some("отправляет фото"),
        A::SendMessageUploadDocumentAction(_) => Some("отправляет файл"),
        A::SendMessageChooseStickerAction => Some("выбирает стикер"),
        A::SendMessageGamePlayAction => Some("играет"),
        _ => None,
    }
}

fn format_exact_seen_time(ts_secs: i64, now_secs: i64) -> String {
    let diff = (now_secs - ts_secs).max(0);
    if diff < 60 {
        return "был(а) только что".to_string();
    }
    if diff < 3600 {
        return format!("был(а) {} мин. назад", (diff / 60).max(1));
    }
    let tz = TimeZone::system();
    let Ok(seen_ts) = Timestamp::from_second(ts_secs) else {
        return "был(а) недавно".to_string();
    };
    let Ok(now_ts) = Timestamp::from_second(now_secs) else {
        return "был(а) недавно".to_string();
    };
    let seen_z = seen_ts.to_zoned(tz.clone());
    let now_z = now_ts.to_zoned(tz);
    let seen_date = seen_z.date();
    let now_date = now_z.date();

    if seen_date == now_date {
        format!(
            "был(а) сегодня в {:02}:{:02}",
            seen_z.hour(),
            seen_z.minute()
        )
    } else if seen_date.tomorrow().ok() == Some(now_date) {
        format!(
            "был(а) вчера в {:02}:{:02}",
            seen_z.hour(),
            seen_z.minute()
        )
    } else if seen_date.year() == now_date.year() {
        const MONTHS: [&str; 12] = [
            "янв.", "фев.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сен.", "окт.", "нояб.", "дек.",
        ];
        let m_lbl = MONTHS
            .get((seen_date.month() as isize - 1).clamp(0, 11) as usize)
            .copied()
            .unwrap_or("");
        format!(
            "был(а) {} {} в {:02}:{:02}",
            seen_date.day(),
            m_lbl,
            seen_z.hour(),
            seen_z.minute()
        )
    } else {
        format!(
            "был(а) {:02}.{:02}.{:04}",
            seen_date.day(),
            seen_date.month(),
            seen_date.year()
        )
    }
}

fn format_last_seen_detailed(status: &Option<tl::enums::UserStatus>, now: i64) -> String {
    match status {
        Some(tl::enums::UserStatus::Online(on)) => {
            if (on.expires as i64) >= now {
                "в сети".to_string()
            } else {
                format_exact_seen_time(on.expires as i64, now)
            }
        }
        Some(tl::enums::UserStatus::Offline(off)) => {
            format_exact_seen_time(off.was_online as i64, now)
        }
        Some(tl::enums::UserStatus::Recently(_)) => "был(а) недавно".to_string(),
        Some(tl::enums::UserStatus::LastWeek(_)) => "был(а) на этой неделе".to_string(),
        Some(tl::enums::UserStatus::LastMonth(_)) => "был(а) в этом месяце".to_string(),
        _ => "был(а) давно".to_string(),
    }
}

type InflightMap<K> = Arc<std::sync::Mutex<HashMap<K, tokio::sync::watch::Receiver<bool>>>>;

struct InflightLeaderGuard<K: Eq + std::hash::Hash> {
    map: InflightMap<K>,
    key: Option<K>,
    tx: tokio::sync::watch::Sender<bool>,
}

impl<K: Eq + std::hash::Hash> Drop for InflightLeaderGuard<K> {
    fn drop(&mut self) {
        if let Some(k) = self.key.take() {
            let mut guard = self.map.lock().unwrap_or_else(|p| p.into_inner());
            guard.remove(&k);
        }
        let _ = self.tx.send(true);
    }
}

fn acquire_inflight_slot<K: Eq + std::hash::Hash + Clone>(
    map: &InflightMap<K>,
    key: K,
) -> std::result::Result<InflightLeaderGuard<K>, tokio::sync::watch::Receiver<bool>> {
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Err(existing.clone());
    }
    let (tx, rx) = tokio::sync::watch::channel(false);
    guard.insert(key.clone(), rx);
    Ok(InflightLeaderGuard {
        map: Arc::clone(map),
        key: Some(key),
        tx,
    })
}

async fn wait_inflight_slot(mut rx: tokio::sync::watch::Receiver<bool>) {
    if !*rx.borrow_and_update() {
        let _ = rx.changed().await;
    }
}

#[derive(Clone)]
pub enum CachedStoryMedia {
    Photo(tl::types::Photo),
    Document(tl::types::Document),
}

#[derive(Clone)]
struct MtprotoCtx {
    client: Client,
    session: Arc<SqliteSession>,
    state: Arc<SharedDaemonState>,
    me_user_id: i64,
    peers_cache: Arc<std::sync::Mutex<HashMap<i64, PeerRef>>>,
    no_avatar_cache: Arc<std::sync::Mutex<HashMap<i64, i64>>>,
    doc_cache: Arc<std::sync::Mutex<HashMap<i64, tl::types::Document>>>,
    recent_gift_peers: Arc<std::sync::Mutex<Vec<i64>>>,
    avatar_sem: Arc<Semaphore>,
    media_sem: Arc<Semaphore>,
    doc_sem: Arc<Semaphore>,
    thumb_sem: Arc<Semaphore>,
    dc_sems: Arc<std::sync::Mutex<HashMap<i32, Arc<Semaphore>>>>,
    inflight_avatars: InflightMap<(i64, i64, bool)>,
    inflight_media: InflightMap<(i64, i64)>,
    inflight_thumbs: InflightMap<(i64, i64)>,
    inflight_docs: InflightMap<i64>,
    inflight_doc_thumbs: InflightMap<i64>,
    active_calls: Arc<std::sync::Mutex<crate::calls::ActiveCallRegistry>>,
    call_signaling_tx_lock: Arc<tokio::sync::Mutex<()>>,
    peer_photo_cache: Arc<std::sync::Mutex<HashMap<i64, tl::types::Photo>>>,
    story_media_cache: Arc<std::sync::Mutex<HashMap<i32, CachedStoryMedia>>>,
    bg_emojis_cache: Arc<tokio::sync::Mutex<Option<(i64, BackgroundEmojisResponse)>>>,
    refreshed_sticker_sets: Arc<std::sync::Mutex<HashMap<String, i64>>>,
    account_gen: u64,
    cache_root: PathBuf,
}

impl MtprotoCtx {
    fn is_current_epoch(&self) -> bool {
        self.state.current_account_generation() == self.account_gen
    }

    fn cache_peer(&self, chat_id: i64, pref: PeerRef) {
        let mut guard = self.peers_cache.lock().unwrap_or_else(|p| p.into_inner());
        insert_peer_cache(&mut guard, chat_id, pref);
    }

    fn get_cached_peer(&self, chat_id: i64) -> Option<PeerRef> {
        let guard = self.peers_cache.lock().unwrap_or_else(|p| p.into_inner());
        guard.get(&chat_id).cloned()
    }

    fn cache_document(&self, doc: tl::types::Document) {
        if !self.is_current_epoch() {
            return;
        }
        let doc_id = doc.id;
        // Immediately persist inline PhotoCachedSize thumbnail (0 network RPCs on picker open)
        if let Some(thumbs) = doc.thumbs.as_ref() {
            for t in thumbs {
                if let tl::enums::PhotoSize::PhotoCachedSize(c) = t {
                    if !c.bytes.is_empty() {
                        let (_, ext) =
                            detect_mime_and_ext_from_bytes(&c.bytes).unwrap_or(("image/webp", "webp"));
                        let thumbs_dir = self.cache_root.join("doc_thumbs");
                        let final_path = thumbs_dir.join(format!("{doc_id}.{ext}"));
                        if !final_path.exists() {
                            let _ = std::fs::create_dir_all(&thumbs_dir);
                            let tmp_p = thumbs_dir.join(format!(
                                ".tmp_ic_{}_{}.webp",
                                doc_id,
                                uuid::Uuid::new_v4().simple()
                            ));
                            if std::fs::write(&tmp_p, &c.bytes).is_ok()
                                && std::fs::rename(&tmp_p, &final_path).is_err()
                            {
                                let _ = std::fs::remove_file(&tmp_p);
                            }
                        }
                        break;
                    }
                }
            }
        }
        let bytes = tl::enums::Document::Document(doc.clone()).to_bytes();
        {
            let proc = self.state.lock_processor();
            if self.is_current_epoch() {
                let _ = proc.vault().upsert_doc_meta(doc_id, &bytes, unix_now());
            }
        }
        let mut guard = self.doc_cache.lock().unwrap_or_else(|p| p.into_inner());
        if guard.len() >= MAX_DOC_CACHE_ENTRIES && !guard.contains_key(&doc_id) {
            if let Some(k) = guard.keys().next().copied() {
                guard.remove(&k);
            }
        }
        guard.insert(doc_id, doc);
    }

    fn get_cached_document(&self, document_id: i64) -> Option<tl::types::Document> {
        {
            let guard = self.doc_cache.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(d) = guard.get(&document_id) {
                return Some(d.clone());
            }
        }
        let raw_opt = {
            let proc = self.state.lock_processor();
            proc.vault().get_doc_meta(document_id).ok().flatten()
        };
        if let Some(raw) = raw_opt {
            if let Ok(tl::enums::Document::Document(doc)) = tl::enums::Document::from_bytes(&raw) {
                let mut guard = self.doc_cache.lock().unwrap_or_else(|p| p.into_inner());
                if guard.len() >= MAX_DOC_CACHE_ENTRIES && !guard.contains_key(&document_id) {
                    if let Some(k) = guard.keys().next().copied() {
                        guard.remove(&k);
                    }
                }
                guard.insert(document_id, doc.clone());
                return Some(doc);
            }
        }
        None
    }

    fn is_no_avatar_fresh(&self, chat_id: i64, now: i64) -> bool {
        let mem_hit = {
            let guard = self.no_avatar_cache.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .get(&chat_id)
                .map(|&ts| now - ts < NO_AVATAR_TTL_SECS)
                .unwrap_or(false)
        };
        if mem_hit {
            return true;
        }
        let db_hit = {
            let proc = self.state.lock_processor();
            proc.vault()
                .has_recent_no_avatar(chat_id, NO_AVATAR_TTL_SECS, now)
        };
        if db_hit {
            let mut guard = self.no_avatar_cache.lock().unwrap_or_else(|p| p.into_inner());
            if guard.len() >= 4096 && !guard.contains_key(&chat_id) {
                if let Some(k) = guard.keys().next().copied() {
                    guard.remove(&k);
                }
            }
            guard.insert(chat_id, now);
            return true;
        }
        false
    }

    fn mark_no_avatar(&self, chat_id: i64, now: i64) {
        {
            let mut guard = self.no_avatar_cache.lock().unwrap_or_else(|p| p.into_inner());
            if guard.len() >= 4096 && !guard.contains_key(&chat_id) {
                if let Some(k) = guard.keys().next().copied() {
                    guard.remove(&k);
                }
            }
            guard.insert(chat_id, now);
        }
        let proc = self.state.lock_processor();
        let _ = proc.vault().set_avatar_cache_state(chat_id, false, now);
    }

    fn mark_has_avatar(&self, chat_id: i64, now: i64) {
        {
            let mut guard = self.no_avatar_cache.lock().unwrap_or_else(|p| p.into_inner());
            guard.remove(&chat_id);
        }
        let proc = self.state.lock_processor();
        let _ = proc.vault().set_avatar_cache_state(chat_id, true, now);
    }

    fn dc_semaphore(&self, dc_id: i32) -> Arc<Semaphore> {
        let key = if (1..=16).contains(&dc_id) { dc_id } else { 2 };
        let mut guard = self.dc_sems.lock().unwrap_or_else(|p| p.into_inner());
        if guard.len() >= 16 && !guard.contains_key(&key) {
            if let Some(old_k) = guard.keys().next().copied() {
                guard.remove(&old_k);
            }
        }
        guard
            .entry(key)
            .or_insert_with(|| Arc::new(Semaphore::new(PER_DC_CONCURRENCY)))
            .clone()
    }

    fn cache_story_media(&self, story_id: i32, media: CachedStoryMedia) {
        let mut guard = self
            .story_media_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if guard.len() >= 512 && !guard.contains_key(&story_id) {
            if let Some(k) = guard.keys().next().copied() {
                guard.remove(&k);
            }
        }
        guard.insert(story_id, media);
    }

    fn get_story_media(&self, story_id: i32) -> Option<CachedStoryMedia> {
        let guard = self
            .story_media_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.get(&story_id).cloned()
    }

    fn remember_gift_peer(&self, peer_id: i64) {
        let mut guard = self
            .recent_gift_peers
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(pos) = guard.iter().position(|&id| id == peer_id) {
            guard.remove(pos);
        }
        guard.insert(0, peer_id);
        if guard.len() > 24 {
            guard.truncate(24);
        }
    }

    fn recent_gift_peers_snapshot(&self) -> Vec<i64> {
        self.recent_gift_peers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

async fn resolve_peer_ref(ctx: &MtprotoCtx, chat_id: i64) -> Option<PeerRef> {
    if let Some(pref) = ctx.get_cached_peer(chat_id) {
        return Some(pref);
    }

    if chat_id == ctx.me_user_id {
        if let Ok(me) = ctx.client.get_me().await {
            if let Ok(Some(self_ref)) = me.to_ref().await {
                ctx.cache_peer(chat_id, self_ref);
                return Some(self_ref);
            }
        }
    }

    // Try direct SqliteSession lookup using Bot API dialog ID (works for private contacts & group senders without @username!)
    if let Some(peer_id) = PeerId::from_bot_api_dialog_id(chat_id) {
        if let Ok(Some(pref)) = ctx.session.peer_ref(peer_id).await {
            ctx.cache_peer(chat_id, pref);
            return Some(pref);
        }
    }

    // Fallback: check peer_directory (for external search peers with access_hash)
    let dir_entry_opt = {
        let proc = ctx.state.lock_processor();
        proc.vault().get_peer_directory_entry(chat_id).ok().flatten()
    };
    if let Some(ref entry) = dir_entry_opt {
        if let Some(hash) = entry.access_hash {
            if let Some(pid) = PeerId::from_bot_api_dialog_id(chat_id) {
                let pref = PeerRef {
                    id: pid,
                    auth: PeerAuth::from_hash(hash),
                };
                ctx.cache_peer(chat_id, pref);
                return Some(pref);
            }
        }
    }

    // Fallback: resolve by stored username (chats or peer_directory) if present
    let username_opt = {
        let proc = ctx.state.lock_processor();
        proc.vault()
            .get_chat(chat_id)
            .ok()
            .flatten()
            .and_then(|c| c.username)
    }
    .or_else(|| dir_entry_opt.and_then(|e| e.username));
    if let Some(username) = username_opt {
        if let Ok(Some(resolved)) = ctx.client.resolve_username(&username).await {
            if let Ok(Some(pref)) = resolved.to_ref().await {
                ctx.cache_peer(chat_id, pref);
                return Some(pref);
            }
        }
    }

    None
}

fn extract_user_photo_meta(user: &tl::types::User) -> (Option<i64>, Option<Vec<u8>>, i32) {
    match &user.photo {
        Some(tl::enums::UserProfilePhoto::Photo(pp)) => (
            Some(pp.photo_id),
            pp.stripped_thumb.clone(),
            pp.dc_id,
        ),
        _ => (None, None, 2),
    }
}

fn extract_chat_photo_meta(ch: &tl::types::Chat) -> (Option<i64>, Option<Vec<u8>>, i32) {
    match &ch.photo {
        tl::enums::ChatPhoto::Photo(cp) => (
            Some(cp.photo_id),
            cp.stripped_thumb.clone(),
            cp.dc_id,
        ),
        _ => (None, None, 2),
    }
}

fn extract_channel_photo_meta(ch: &tl::types::Channel) -> (Option<i64>, Option<Vec<u8>>, i32) {
    match &ch.photo {
        tl::enums::ChatPhoto::Photo(cp) => (
            Some(cp.photo_id),
            cp.stripped_thumb.clone(),
            cp.dc_id,
        ),
        _ => (None, None, 2),
    }
}

fn extract_peer_photo_meta(peer: &Peer) -> (Option<i64>, Option<Vec<u8>>, i32) {
    match peer {
        Peer::User(u) => match &u.raw {
            tl::enums::User::User(raw_u) => extract_user_photo_meta(raw_u),
            _ => (None, None, 2),
        },
        Peer::Channel(ch) => extract_channel_photo_meta(&ch.raw),
        Peer::Group(g) => match &g.raw {
            tl::enums::Chat::Chat(c) => extract_chat_photo_meta(c),
            tl::enums::Chat::Channel(ch) => extract_channel_photo_meta(ch),
            _ => (None, None, 2),
        },
        Peer::Community(c) => c
            .photo()
            .map(|cp| (Some(cp.photo_id), cp.stripped_thumb.clone(), cp.dc_id))
            .unwrap_or((None, None, 2)),
    }
}

fn sync_peer_photo_meta(
    ctx: &MtprotoCtx,
    peer_id: i64,
    photo_id: Option<i64>,
    stripped_thumb: Option<&[u8]>,
) {
    let now = unix_now();
    let changed_from = {
        let proc = ctx.state.lock_processor();
        let prev = proc
            .vault()
            .upsert_peer_photo(peer_id, photo_id, stripped_thumb, now)
            .ok()
            .flatten();
        if prev != photo_id && prev.is_some() {
            let _ = proc.vault().cleanup_old_peer_avatars(peer_id, photo_id);
        }
        prev
    };
    if photo_id.is_some() {
        ctx.mark_has_avatar(peer_id, now);
    }
    if changed_from != photo_id && (changed_from.is_some() || photo_id.is_some()) {
        let _ = ctx.state.events_tx.send(DaemonPushEvent::PeerPhotoUpdated {
            peer_id,
            photo_id,
            photo_id_str: photo_id.map(|id| id.to_string()),
            stripped_thumb: stripped_thumb.and_then(tg_core::stripped_thumb_to_data_uri),
        });
    }
}

async fn cache_tl_peer_infos(ctx: &MtprotoCtx, users: &[tl::enums::User], chats: &[tl::enums::Chat]) {
    let now = unix_now();
    let mut dir_entries: Vec<PeerDirectoryEntry> = Vec::new();
    for u in users {
        if let tl::enums::User::User(user) = u {
            let _ = ctx.session.cache_peer(PeerInfo::from(&User::from_raw(&ctx.client, u.clone()))).await;
            if let Some(pid) = PeerId::user(user.id) {
                if let Some(bot_id) = pid.bot_api_dialog_id() {
                    if let Some(hash) = user.access_hash {
                        ctx.cache_peer(
                            bot_id,
                            PeerRef {
                                id: pid,
                                auth: PeerAuth::from_hash(hash),
                            },
                        );
                    }
                    let (photo_id, stripped_thumb, _) = extract_user_photo_meta(user);
                    sync_peer_photo_meta(ctx, bot_id, photo_id, stripped_thumb.as_deref());
                    if !user.min {
                        let name = format!(
                            "{} {}",
                            user.first_name.as_deref().unwrap_or(""),
                            user.last_name.as_deref().unwrap_or("")
                        )
                        .trim()
                        .to_string();
                        let title = if name.is_empty() {
                            user.username
                                .clone()
                                .unwrap_or_else(|| format!("User #{bot_id}"))
                        } else {
                            name
                        };
                        dir_entries.push(PeerDirectoryEntry {
                            chat_id: bot_id,
                            chat_type: ChatType::Private,
                            title,
                            username: user.username.clone(),
                            access_hash: user.access_hash,
                            participants_count: None,
                            is_verified: user.verified,
                            is_premium: user.premium,
                            is_bot: user.bot,
                            can_send_messages: true,
                            photo_id,
                            stripped_thumb,
                            updated_at: now,
                        });
                    }
                }
            }
        }
    }
    for c in chats {
        match c {
            tl::enums::Chat::Chat(ch) => {
                let _ = ctx.session.cache_peer(PeerInfo::from(&Group::from_raw(&ctx.client, c.clone()))).await;
                if let Some(pid) = PeerId::chat(ch.id) {
                    if let Some(bot_id) = pid.bot_api_dialog_id() {
                        ctx.cache_peer(
                            bot_id,
                            PeerRef {
                                id: pid,
                                auth: PeerAuth::default(),
                            },
                        );
                        let (photo_id, stripped_thumb, _) = extract_chat_photo_meta(ch);
                        sync_peer_photo_meta(ctx, bot_id, photo_id, stripped_thumb.as_deref());
                        dir_entries.push(PeerDirectoryEntry {
                            chat_id: bot_id,
                            chat_type: ChatType::Group,
                            title: ch.title.clone(),
                            username: None,
                            access_hash: None,
                            participants_count: Some(ch.participants_count),
                            is_verified: false,
                            is_premium: false,
                            is_bot: false,
                            can_send_messages: raw_chat_can_send(ch),
                            photo_id,
                            stripped_thumb,
                            updated_at: now,
                        });
                    }
                }
            }
            tl::enums::Chat::Channel(ch) => {
                let _ = ctx.session.cache_peer(PeerInfo::from(ch)).await;
                if let Some(pid) = PeerId::channel(ch.id) {
                    if let Some(bot_id) = pid.bot_api_dialog_id() {
                        if let Some(hash) = ch.access_hash {
                            ctx.cache_peer(
                                bot_id,
                                PeerRef {
                                    id: pid,
                                    auth: PeerAuth::from_hash(hash),
                                },
                            );
                        }
                        let (photo_id, stripped_thumb, _) = extract_channel_photo_meta(ch);
                        sync_peer_photo_meta(ctx, bot_id, photo_id, stripped_thumb.as_deref());
                        if !ch.min {
                            let ct = if ch.broadcast {
                                ChatType::Channel
                            } else {
                                ChatType::Supergroup
                            };
                            dir_entries.push(PeerDirectoryEntry {
                                chat_id: bot_id,
                                chat_type: ct,
                                title: ch.title.clone(),
                                username: ch.username.clone(),
                                access_hash: ch.access_hash,
                                participants_count: ch.participants_count,
                                is_verified: ch.verified,
                                is_premium: false,
                                is_bot: false,
                                can_send_messages: raw_channel_can_send(ch),
                                photo_id,
                                stripped_thumb,
                                updated_at: now,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !dir_entries.is_empty() {
        let proc = ctx.state.lock_processor();
        for entry in &dir_entries {
            let _ = proc.vault().upsert_peer_directory_entry(entry);
        }
    }
}

fn extract_media_dc(media: &Media) -> i32 {
    match media {
        Media::Photo(p) => p.dc_id().unwrap_or(2),
        Media::Document(d) => d.dc_id().unwrap_or(2),
        Media::Sticker(s) => s.document.dc_id().unwrap_or(2),
        _ => 2,
    }
}

async fn download_avatar_concurrent(
    ctx: MtprotoCtx,
    chat_id: i64,
    requested_photo_id: Option<i64>,
    big: bool,
) -> Result<Option<PathBuf>> {
    let size_str = if big { "big" } else { "small" };
    let (avatars_dir, known_photo_id, cached_existing) = {
        let proc = ctx.state.lock_processor();
        let v = proc.vault();
        let db_photo_id = requested_photo_id.or_else(|| {
            v.get_peer_photo(chat_id)
                .ok()
                .flatten()
                .and_then(|(pid, _)| pid)
        });
        let hit = if let Some(pid) = db_photo_id {
            v.find_cached_avatar_by_photo(chat_id, pid, size_str)
        } else if !big {
            v.find_cached_avatar(chat_id)
        } else {
            None
        };
        (v.cache_root().join("avatars"), db_photo_id, hit)
    };
    if let Some(hit) = cached_existing {
        return Ok(Some(hit));
    }
    let _ = tokio::fs::create_dir_all(&avatars_dir).await;

    let now = unix_now();
    if requested_photo_id.is_none() && ctx.is_no_avatar_fresh(chat_id, now) {
        return Ok(None);
    }

    let inflight_key = (chat_id, known_photo_id.unwrap_or(0), big);
    let _inflight_guard = match acquire_inflight_slot(&ctx.inflight_avatars, inflight_key) {
        Ok(g) => g,
        Err(rx) => {
            wait_inflight_slot(rx).await;
            let cached_after = {
                let proc = ctx.state.lock_processor();
                let v = proc.vault();
                if let Some(pid) = known_photo_id {
                    v.find_cached_avatar_by_photo(chat_id, pid, size_str)
                } else if !big {
                    v.find_cached_avatar(chat_id)
                } else {
                    None
                }
            };
            return Ok(cached_after);
        }
    };

    let result = async {
        let _permit = ctx.avatar_sem.acquire().await?;
        let Some(pref) = resolve_peer_ref(&ctx, chat_id).await else {
            return Ok(None);
        };

        let peer = match ctx.client.resolve_peer(pref).await {
            Ok(p) => p,
            Err(e) => {
                tracing::debug!("resolve_peer failed for avatar {}: {}", chat_id, e);
                return Ok(None);
            }
        };

        let (live_photo_id, live_stripped, dc_id) = extract_peer_photo_meta(&peer);
        sync_peer_photo_meta(&ctx, chat_id, live_photo_id, live_stripped.as_deref());
        let effective_photo_id = live_photo_id.or(known_photo_id);
        let dest_path = {
            let proc = ctx.state.lock_processor();
            let v = proc.vault();
            if let Some(pid) = effective_photo_id {
                if let Some(existing) = v.find_cached_avatar_by_photo(chat_id, pid, size_str) {
                    return Ok(Some(existing));
                }
                v.cache_avatar_path_by_photo(chat_id, pid, size_str)
            } else {
                v.cache_avatar_path(chat_id)
            }
        };
        if let Some(parent) = dest_path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }

        let dc_sem = ctx.dc_semaphore(dc_id);
        let _dc_permit = dc_sem.acquire().await?;

        match peer.photo(big).await {
            Ok(Some(photo)) => {
                let tmp_path = avatars_dir.join(format!(
                    ".tmp_avatar_{}_{}.jpg",
                    chat_id,
                    uuid::Uuid::new_v4().simple()
                ));
                match tokio::time::timeout(
                    Duration::from_secs(10),
                    ctx.client.download_media(&photo, &tmp_path),
                )
                .await
                {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        let err_str = e.to_string();
                        maybe_recover_revoked_guest_dc(&ctx, None, &err_str);
                        tracing::debug!("download avatar {} failed (will retry later): {}", chat_id, err_str);
                        return Ok(None);
                    }
                    Err(_) => {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        tracing::debug!("download avatar {} timed out cleanly", chat_id);
                        return Ok(None);
                    }
                }
                let size = tokio::fs::metadata(&tmp_path)
                    .await
                    .map(|m| m.len())
                    .unwrap_or(0);
                if size == 0 {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    return Ok(None);
                }
                let _ = tokio::fs::rename(&tmp_path, &dest_path).await;
                ctx.mark_has_avatar(chat_id, unix_now());
                Ok(Some(dest_path))
            }
            Ok(None) => {
                ctx.mark_no_avatar(chat_id, unix_now());
                Ok(None)
            }
            Err(e) => {
                tracing::debug!("peer.photo({}) transient error: {}", chat_id, e);
                Ok(None)
            }
        }
    }
    .await;

    result
}

async fn download_message_media_concurrent(
    ctx: MtprotoCtx,
    chat_id: i64,
    message_id: i64,
) -> Result<Option<(PathBuf, String)>> {
    // 1. Check disk cache & vault first (0 ms)
    let (cached_file, existing) = {
        let proc = ctx.state.lock_processor();
        let v = proc.vault();
        (
            v.find_cached_message_media_file(chat_id, message_id),
            v.list_media_for_message(chat_id, message_id).unwrap_or_default(),
        )
    };
    if let Some((p, kind_opt)) = cached_file {
        let mime = existing
            .first()
            .and_then(|r| r.mime_type.clone())
            .unwrap_or_else(|| match kind_opt {
                Some(MediaKind::Photo) => "image/jpeg".to_string(),
                Some(MediaKind::Video) => "video/mp4".to_string(),
                Some(MediaKind::Voice) => "audio/ogg".to_string(),
                _ => "application/octet-stream".to_string(),
            });
        return Ok(Some((p, mime)));
    }
    for rec in existing {
        let p = PathBuf::from(&rec.local_path);
        if let Ok(meta) = tokio::fs::metadata(&p).await {
            if meta.len() > 0 {
                let mime = rec
                    .mime_type
                    .unwrap_or_else(|| "application/octet-stream".to_string());
                return Ok(Some((p, mime)));
            }
        }
    }

    // 2. Deduplicate concurrent requests for the same (chat_id, message_id)
    let key = (chat_id, message_id);
    let _inflight_guard = match acquire_inflight_slot(&ctx.inflight_media, key) {
        Ok(g) => g,
        Err(rx) => {
            wait_inflight_slot(rx).await;
            let (cached_after, rec_opt) = {
                let proc = ctx.state.lock_processor();
                let v = proc.vault();
                (
                    v.find_cached_message_media_file(chat_id, message_id),
                    v.list_media_for_message(chat_id, message_id)
                        .ok()
                        .and_then(|mut list| list.pop()),
                )
            };
            if let Some((p, _)) = cached_after {
                let mime = rec_opt
                    .as_ref()
                    .and_then(|r| r.mime_type.clone())
                    .unwrap_or_else(|| "application/octet-stream".to_string());
                return Ok(Some((p, mime)));
            }
            return Ok(None);
        }
    };

    let result = async {
        let _permit = ctx.media_sem.acquire().await?;
        let Some(pref) = resolve_peer_ref(&ctx, chat_id).await else {
            return Ok(None);
        };

        let msgs = match ctx.client.get_messages_by_id(pref, &[message_id as i32]).await {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(
                    "get_messages_by_id error for chat {chat_id}, msg {message_id}: {e}"
                );
                return Ok(None);
            }
        };

        let Some(msg) = msgs.into_iter().next().flatten() else {
            return Ok(None);
        };
        let Some(media) = msg.media() else {
            return Ok(None);
        };
        cache_message_documents(&ctx, &msg);

        let effective_media: Media = match &media {
            Media::WebPage(wp) => match &wp.raw.webpage {
                tl::enums::WebPage::Page(p) => {
                    if let Some(tl::enums::Document::Document(d)) = &p.document {
                        Media::Document(grammers_client::media::Document::from_raw_media(
                            tl::types::MessageMediaDocument {
                                nopremium: false,
                                spoiler: false,
                                video: false,
                                round: false,
                                voice: false,
                                document: Some(tl::enums::Document::Document(d.clone())),
                                alt_documents: None,
                                video_cover: None,
                                video_timestamp: None,
                                ttl_seconds: None,
                            },
                        ))
                    } else if let Some(tl::enums::Photo::Photo(raw_p)) = &p.photo {
                        Media::Photo(grammers_client::media::Photo::from_raw(
                            tl::enums::Photo::Photo(raw_p.clone()),
                        ))
                    } else {
                        return Ok(None);
                    }
                }
                _ => return Ok(None),
            },
            _ => media.clone(),
        };

        let dc_sem = ctx.dc_semaphore(extract_media_dc(&effective_media));
        let _dc_permit = dc_sem.acquire().await?;

        let info = inspect_media(&effective_media, chat_id, message_id);
        let target_path = {
            let proc = ctx.state.lock_processor();
            proc.vault().cache_message_media_path(
                chat_id,
                message_id,
                info.kind,
                Some(&info.file_name),
                Some(&info.mime_type),
            )
        };
        if let Some(parent) = target_path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }

        if !tokio::fs::metadata(&target_path)
            .await
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            let tmp_path = target_path.with_extension(format!(
                "tmp_{}",
                uuid::Uuid::new_v4().simple()
            ));
            match tokio::time::timeout(
                Duration::from_secs(35),
                ctx.client.download_media(&effective_media, &tmp_path),
            )
            .await
            {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    let err_str = e.to_string();
                    maybe_recover_revoked_guest_dc(&ctx, None, &err_str);
                    tracing::warn!("download_media failed for ({chat_id}, {message_id}): {err_str}");
                    return Ok(None);
                }
                Err(_) => {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    tracing::warn!("download_media timed out (35s) for ({chat_id}, {message_id})");
                    return Ok(None);
                }
            }
            if tokio::fs::rename(&tmp_path, &target_path).await.is_err() {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return Ok(None);
            }
        }

        let size_bytes = tokio::fs::metadata(&target_path)
            .await
            .map(|m| m.len() as i64)
            .unwrap_or(0);
        if size_bytes == 0 {
            return Ok(None);
        }

        let now = unix_now();
        let saved_rec = {
            let proc = ctx.state.lock_processor();
            proc.vault().register_existing_media(
                chat_id,
                message_id,
                info.kind,
                &target_path,
                Some(&info.file_name),
                Some(&info.mime_type),
                info.is_ttl,
                now,
                size_bytes,
            )?
        };
        let _ = ctx.state.events_tx.send(DaemonPushEvent::MediaSaved(saved_rec));

        Ok(Some((target_path, info.mime_type)))
    }
    .await;
    result
}

struct ThumbDownloadable {
    loc: Option<tl::enums::InputFileLocation>,
    data: Option<Vec<u8>>,
    size: Option<usize>,
    dc_id: Option<i32>,
}

impl Downloadable for ThumbDownloadable {
    fn to_raw_input_location(&self) -> Option<tl::enums::InputFileLocation> {
        self.loc.clone()
    }

    fn to_data(&self) -> Option<Vec<u8>> {
        self.data.clone()
    }

    fn size(&self) -> Option<usize> {
        self.size
    }

    fn dc_id(&self) -> Option<i32> {
        self.dc_id
    }
}

fn pick_best_thumb(
    thumbs: Vec<PhotoSize>,
    dc_id: Option<i32>,
) -> (Option<ThumbDownloadable>, Option<Vec<u8>>, Option<Vec<u8>>) {
    let mut cached_inline: Option<Vec<u8>> = None;
    let mut stripped_inline: Option<Vec<u8>> = None;
    let mut best_medium: Option<(i32, ThumbDownloadable)> = None;

    for ps in thumbs {
        let ptype = ps.photo_type();
        match &ps {
            PhotoSize::Cached(_) => {
                if let Some(bytes) = ps.to_data() {
                    if !bytes.is_empty() {
                        cached_inline = Some(bytes);
                    }
                }
                continue;
            }
            PhotoSize::Stripped(_) => {
                if let Some(bytes) = ps.to_data() {
                    if !bytes.is_empty() {
                        stripped_inline = Some(bytes);
                    }
                }
                continue;
            }
            _ => {}
        }
        if let Some(loc) = ps.to_raw_input_location() {
            let score = match ptype.as_str() {
                "m" => 100,
                "i" => 90,
                "s" => 80,
                "x" => 70,
                "y" => 50,
                "w" => 40,
                _ => 60,
            };
            let td = ThumbDownloadable {
                loc: Some(loc),
                data: None,
                size: Some(ps.size()),
                dc_id,
            };
            if best_medium.as_ref().is_none_or(|(best_s, _)| score > *best_s) {
                best_medium = Some((score, td));
            }
        }
    }

    (best_medium.map(|(_, td)| td), cached_inline, stripped_inline)
}

async fn download_message_thumb_concurrent(
    ctx: MtprotoCtx,
    chat_id: i64,
    message_id: i64,
) -> Result<Option<PathBuf>> {
    let (thumbs_dir, thumb_path, cached_thumb, cached_media, existing) = {
        let proc = ctx.state.lock_processor();
        let v = proc.vault();
        (
            v.cache_root().join("thumbs"),
            v.cache_thumb_path(chat_id, message_id),
            v.find_cached_message_thumb(chat_id, message_id),
            v.find_cached_message_media_file(chat_id, message_id),
            v.list_media_for_message(chat_id, message_id).unwrap_or_default(),
        )
    };
    if let Some(hit) = cached_thumb {
        return Ok(Some(hit));
    }
    let _ = tokio::fs::create_dir_all(&thumbs_dir).await;

    // If full photo is already downloaded locally, return it directly
    if let Some((p, Some(MediaKind::Photo))) = cached_media {
        return Ok(Some(p));
    }
    for rec in existing {
        if rec.kind == MediaKind::Photo {
            let p = PathBuf::from(&rec.local_path);
            if tokio::fs::metadata(&p)
                .await
                .map(|m| m.len() > 0)
                .unwrap_or(false)
            {
                return Ok(Some(p));
            }
        }
    }

    let key = (chat_id, message_id);
    let _inflight_guard = match acquire_inflight_slot(&ctx.inflight_thumbs, key) {
        Ok(g) => g,
        Err(rx) => {
            wait_inflight_slot(rx).await;
            if tokio::fs::metadata(&thumb_path)
                .await
                .map(|m| m.len() > 0)
                .unwrap_or(false)
            {
                return Ok(Some(thumb_path));
            }
            return Ok(None);
        }
    };

    let result = async {
        let _permit = ctx.thumb_sem.acquire().await?;
        let Some(pref) = resolve_peer_ref(&ctx, chat_id).await else {
            return Ok(None);
        };
        let msgs = match ctx.client.get_messages_by_id(pref, &[message_id as i32]).await {
            Ok(m) => m,
            Err(e) => {
                tracing::debug!("thumb get_messages_by_id ({chat_id}, {message_id}): {e}");
                return Ok(None);
            }
        };
        let Some(msg) = msgs.into_iter().next().flatten() else {
            return Ok(None);
        };
        let Some(media) = msg.media() else {
            return Ok(None);
        };
        cache_message_documents(&ctx, &msg);

        let (remote_td, cached_inline, stripped_inline) = match media {
            Media::Photo(p) => pick_best_thumb(p.thumbs(), p.dc_id()),
            Media::Document(doc) => {
                if let Some(tl::enums::Photo::Photo(ref cover)) = doc.raw.video_cover {
                    let cover_photo = grammers_client::media::Photo::from_raw(
                        tl::enums::Photo::Photo(cover.clone()),
                    );
                    pick_best_thumb(cover_photo.thumbs(), Some(cover.dc_id))
                } else {
                    pick_best_thumb(doc.thumbs(), doc.dc_id())
                }
            }
            Media::Sticker(st) => pick_best_thumb(st.document.thumbs(), st.document.dc_id()),
            Media::WebPage(wp) => match &wp.raw.webpage {
                tl::enums::WebPage::Page(p) => {
                    if let Some(tl::enums::Photo::Photo(ref ph)) = p.photo {
                        let photo = grammers_client::media::Photo::from_raw(
                            tl::enums::Photo::Photo(ph.clone()),
                        );
                        pick_best_thumb(photo.thumbs(), Some(ph.dc_id))
                    } else if let Some(tl::enums::Document::Document(ref d)) = p.document {
                        let doc = grammers_client::media::Document::from_raw_media(
                            tl::types::MessageMediaDocument {
                                nopremium: false,
                                spoiler: false,
                                video: false,
                                round: false,
                                voice: false,
                                document: Some(tl::enums::Document::Document(d.clone())),
                                alt_documents: None,
                                video_cover: None,
                                video_timestamp: None,
                                ttl_seconds: None,
                            },
                        );
                        pick_best_thumb(doc.thumbs(), Some(d.dc_id))
                    } else {
                        (None, None, None)
                    }
                }
                _ => (None, None, None),
            },
            _ => (None, None, None),
        };
        let inline_bytes = cached_inline.or(stripped_inline);

        if let Some(td) = remote_td {
            let dc_sem = ctx.dc_semaphore(td.dc_id().unwrap_or(2));
            let _dc_permit = dc_sem.acquire().await?;
            let tmp_path = thumbs_dir.join(format!(
                ".tmp_thumb_{}_{}_{}.jpg",
                chat_id,
                message_id,
                uuid::Uuid::new_v4().simple()
            ));
            match tokio::time::timeout(
                Duration::from_secs(15),
                ctx.client.download_media(&td, &tmp_path),
            )
            .await
            {
                Ok(Ok(()))
                    if tokio::fs::metadata(&tmp_path)
                        .await
                        .map(|m| m.len() > 0)
                        .unwrap_or(false) =>
                {
                    if tokio::fs::rename(&tmp_path, &thumb_path).await.is_ok() {
                        return Ok(Some(thumb_path));
                    }
                }
                Ok(Err(e)) => {
                    maybe_recover_revoked_guest_dc(&ctx, td.dc_id(), &e.to_string());
                }
                _ => {}
            }
            let _ = tokio::fs::remove_file(&tmp_path).await;
        }

        if let Some(bytes) = inline_bytes {
            if !bytes.is_empty() {
                let tmp_path = thumbs_dir.join(format!(
                    ".tmp_thumb_{}_{}_{}.jpg",
                    chat_id,
                    message_id,
                    uuid::Uuid::new_v4().simple()
                ));
                if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
                    let _ = tokio::fs::rename(&tmp_path, &thumb_path).await;
                    return Ok(Some(thumb_path));
                }
                let _ = tokio::fs::remove_file(&tmp_path).await;
            }
        }

        Ok(None)
    }
    .await;
    result
}

fn wrap_tl_doc_for_download(doc: tl::types::Document, kind: MediaKind) -> grammers_client::media::Document {
    grammers_client::media::Document::from_raw_media(tl::types::MessageMediaDocument {
        nopremium: false,
        spoiler: false,
        video: kind == MediaKind::Video,
        round: kind == MediaKind::RoundVideo,
        voice: kind == MediaKind::Voice,
        document: Some(tl::enums::Document::Document(doc)),
        alt_documents: None,
        video_cover: None,
        video_timestamp: None,
        ttl_seconds: None,
    })
}

fn stickerset_cooldown_key(set: &tl::enums::InputStickerSet) -> Option<String> {
    match set {
        tl::enums::InputStickerSet::Id(s) => Some(format!("id:{}", s.id)),
        tl::enums::InputStickerSet::ShortName(s) if !s.short_name.trim().is_empty() => {
            Some(format!("sn:{}", s.short_name.trim().to_ascii_lowercase()))
        }
        tl::enums::InputStickerSet::Dice(s) => Some(format!("dice:{}", s.emoticon)),
        _ => None,
    }
}

fn lookup_stickerset_from_catalog_cache(
    ctx: &MtprotoCtx,
    document_id: i64,
) -> Option<tl::enums::InputStickerSet> {
    let raw_json = {
        let proc = ctx.state.lock_processor();
        proc.vault().get_sticker_catalog_cache().ok().flatten().map(|(j, _)| j)
    }?;
    let catalog: StickerCatalogResponse = serde_json::from_str(&raw_json).ok()?;
    let short_name = catalog
        .stickers
        .iter()
        .chain(catalog.custom_emojis.iter())
        .find(|item| item.document_id == document_id)
        .and_then(|item| item.pack_short_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some(tl::enums::InputStickerSet::ShortName(
        tl::types::InputStickerSetShortName {
            short_name: short_name.to_string(),
        },
    ))
}

async fn refresh_expired_document_meta(
    ctx: &MtprotoCtx,
    document_id: i64,
    old_ref: Option<&[u8]>,
) -> bool {
    if let Some(old) = old_ref {
        if let Some(cached) = ctx.get_cached_document(document_id) {
            if cached.file_reference.as_slice() != old {
                return true;
            }
        }
    }

    let stickerset_opt = ctx
        .get_cached_document(document_id)
        .and_then(|d| extract_input_stickerset(&d))
        .or_else(|| lookup_stickerset_from_catalog_cache(ctx, document_id));

    if let Some(stickerset) = stickerset_opt {
        let key = stickerset_cooldown_key(&stickerset);
        let now = unix_now();
        let should_fetch = if let Some(ref k) = key {
            let guard = ctx
                .refreshed_sticker_sets
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            guard.get(k).is_none_or(|&ts| now.saturating_sub(ts) >= 60)
        } else {
            true
        };

        if should_fetch {
            if let Some(k) = key.clone() {
                let mut guard = ctx
                    .refreshed_sticker_sets
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if guard.len() >= 512 {
                    guard.retain(|_, ts| now.saturating_sub(*ts) < 120);
                    if guard.len() >= 512 {
                        guard.clear();
                    }
                }
                guard.insert(k, now);
            }
            if let Ok(Ok(tl::enums::messages::StickerSet::Set(full_set))) = tokio::time::timeout(
                Duration::from_secs(12),
                ctx.client.invoke(&tl::functions::messages::GetStickerSet {
                    stickerset,
                    hash: 0,
                }),
            )
            .await
            {
                let mut found = false;
                for d in full_set.documents {
                    if let tl::enums::Document::Document(doc) = d {
                        let id = doc.id;
                        let changed = old_ref.is_none_or(|old| doc.file_reference.as_slice() != old);
                        ctx.cache_document(doc);
                        if id == document_id && changed {
                            found = true;
                        }
                    }
                }
                if found {
                    return true;
                }
            } else if let Some(ref k) = key {
                // Roll back cooldown on network/timeout failure so next retry isn't blocked for 60s
                let mut guard = ctx
                    .refreshed_sticker_sets
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                guard.remove(k);
            }
        } else if let Some(old) = old_ref {
            // Wait briefly in case a sibling task from the same sticker set is currently refreshing doc_meta
            for _ in 0..12 {
                if let Some(cached) = ctx.get_cached_document(document_id) {
                    if cached.file_reference.as_slice() != old {
                        return true;
                    }
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }

    if let Ok(docs) = ctx
        .client
        .invoke(&tl::functions::messages::GetCustomEmojiDocuments {
            document_id: vec![document_id],
        })
        .await
    {
        let mut found = false;
        for d in docs {
            if let tl::enums::Document::Document(doc) = d {
                let id = doc.id;
                let changed = Some(doc.file_reference.as_slice()) != old_ref;
                ctx.cache_document(doc);
                if id == document_id && changed {
                    found = true;
                }
            }
        }
        if found {
            return true;
        }
    }

    // Refresh recent & faved stickers (whose pack_short_name is None in catalog cache)
    let recent_key = "__recent_stickers__".to_string();
    let now = unix_now();
    let should_refresh_recent = {
        let guard = ctx
            .refreshed_sticker_sets
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.get(&recent_key).is_none_or(|&ts| now.saturating_sub(ts) >= 60)
    };
    if should_refresh_recent {
        {
            let mut guard = ctx
                .refreshed_sticker_sets
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            guard.insert(recent_key.clone(), now);
        }
        let (rec_res, fav_res) = tokio::join!(
            tokio::time::timeout(
                Duration::from_secs(8),
                ctx.client.invoke(&tl::functions::messages::GetRecentStickers {
                    attached: false,
                    hash: 0,
                }),
            ),
            tokio::time::timeout(
                Duration::from_secs(8),
                ctx.client.invoke(&tl::functions::messages::GetFavedStickers { hash: 0 }),
            ),
        );
        let mut found = false;
        if let Ok(Ok(tl::enums::messages::RecentStickers::Stickers(rec))) = rec_res {
            for d in rec.stickers {
                if let tl::enums::Document::Document(doc) = d {
                    let id = doc.id;
                    let changed = old_ref.is_none_or(|old| doc.file_reference.as_slice() != old);
                    ctx.cache_document(doc);
                    if id == document_id && changed {
                        found = true;
                    }
                }
            }
        }
        if let Ok(Ok(tl::enums::messages::FavedStickers::Stickers(fav))) = fav_res {
            for d in fav.stickers {
                if let tl::enums::Document::Document(doc) = d {
                    let id = doc.id;
                    let changed = old_ref.is_none_or(|old| doc.file_reference.as_slice() != old);
                    ctx.cache_document(doc);
                    if id == document_id && changed {
                        found = true;
                    }
                }
            }
        }
        if found {
            return true;
        }
    }

    // Probe peer star gifts both on expired file_reference and when recent gift peers exist
    let recent_gift_peers = ctx.recent_gift_peers_snapshot();
    if old_ref.is_none() && recent_gift_peers.is_empty() {
        return false;
    }

    let mut peers: Vec<tl::enums::InputPeer> = vec![tl::enums::InputPeer::PeerSelf];
    for pid in recent_gift_peers.into_iter().take(6) {
        if pid != ctx.me_user_id {
            if let Some(pref) = resolve_peer_ref(ctx, pid).await {
                peers.push(pref.into());
            }
        }
    }

    for peer in peers {
        if Box::pin(fetch_peer_star_gifts(ctx, peer, 100)).await.is_ok() {
            if let Some(fresh) = ctx.get_cached_document(document_id) {
                if old_ref.is_none() || fresh.file_reference.as_slice() != old_ref.unwrap_or(&[]) {
                    return true;
                }
            }
        }
    }
    false
}

async fn download_document_concurrent(
    ctx: MtprotoCtx,
    document_id: i64,
) -> Result<Option<(PathBuf, String)>> {
    if let Some((hit, mime)) = {
        let proc = ctx.state.lock_processor();
        proc.vault().find_cached_document(document_id)
    } {
        return Ok(Some((hit, mime.to_string())));
    }

    let mut doc_opt = ctx.get_cached_document(document_id);
    if doc_opt.is_none() {
        tracing::warn!(
            "download_document_concurrent: document {} missing in doc_meta, probing Telegram",
            document_id
        );
        if refresh_expired_document_meta(&ctx, document_id, None).await {
            doc_opt = ctx.get_cached_document(document_id);
        }
    }
    let Some(doc) = doc_opt else {
        tracing::warn!(
            "download_document_concurrent: document {} unavailable after probe",
            document_id
        );
        return Ok(None);
    };

    let info = inspect_tl_document(&doc, false, false, false, 0, document_id);
    let docs_dir = {
        let proc = ctx.state.lock_processor();
        proc.vault().cache_root().join("docs")
    };
    let _ = tokio::fs::create_dir_all(&docs_dir).await;
    let ext = ext_from_name_or_mime(Some(&info.file_name), &info.mime_type, "bin");
    let target_path = docs_dir.join(format!("{document_id}.{ext}"));

    if let Ok(meta) = tokio::fs::metadata(&target_path).await {
        if meta.len() > 0 {
            return Ok(Some((target_path, info.mime_type)));
        }
    }

    let _inflight_guard = match acquire_inflight_slot(&ctx.inflight_docs, document_id) {
        Ok(g) => g,
        Err(rx) => {
            wait_inflight_slot(rx).await;
            if let Some((hit, mime)) = {
                let proc = ctx.state.lock_processor();
                proc.vault().find_cached_document(document_id)
            } {
                return Ok(Some((hit, mime.to_string())));
            }
            return Ok(None);
        }
    };

    let result = async {
        let _permit = ctx.doc_sem.acquire().await?;
        let dc_sem = ctx.dc_semaphore(doc.dc_id);
        let _dc_permit = dc_sem.acquire().await?;
        if let Some((hit, mime)) = {
            let proc = ctx.state.lock_processor();
            proc.vault().find_cached_document(document_id)
        } {
            return Ok(Some((hit, mime.to_string())));
        }

        let old_ref = doc.file_reference.clone();
        let doc_size = doc.size;
        let doc_dc_id = doc.dc_id;
        let wrapped = wrap_tl_doc_for_download(doc, info.kind);

        let tmp_path = docs_dir.join(format!(
            ".tmp_doc_{}_{}",
            document_id,
            uuid::Uuid::new_v4().simple()
        ));
        let dl_res = tokio::time::timeout(
            Duration::from_secs(25),
            ctx.client.download_media(&wrapped, &tmp_path),
        )
        .await;
        if let Err(e) = match dl_res {
            Ok(inner) => inner,
            Err(_) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                tracing::warn!("download_media document {} timed out (25s)", document_id);
                return Ok(None);
            }
        } {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            let err_str = e.to_string();
            tracing::warn!(
                "download_media document {} failed (mime={}, size={}): {}",
                document_id,
                info.mime_type,
                doc_size,
                err_str
            );
            if maybe_recover_revoked_guest_dc(&ctx, Some(doc_dc_id), &err_str) {
                return Ok(None);
            }
            if err_str.to_uppercase().contains("FILE_REFERENCE")
                && refresh_expired_document_meta(&ctx, document_id, Some(&old_ref)).await
            {
                if let Some(fresh_doc) = ctx.get_cached_document(document_id) {
                    let fresh_wrapped = wrap_tl_doc_for_download(fresh_doc, info.kind);
                    match tokio::time::timeout(
                        Duration::from_secs(25),
                        ctx.client.download_media(&fresh_wrapped, &tmp_path),
                    )
                    .await
                    {
                        Ok(Ok(())) => {}
                        Ok(Err(e2)) => {
                            let _ = tokio::fs::remove_file(&tmp_path).await;
                            let e2_str = e2.to_string();
                            maybe_recover_revoked_guest_dc(&ctx, Some(doc_dc_id), &e2_str);
                            tracing::warn!(
                                "download_media retry for refreshed document {} failed: {}",
                                document_id,
                                e2_str
                            );
                            return Ok(None);
                        }
                        Err(_) => {
                            let _ = tokio::fs::remove_file(&tmp_path).await;
                            return Ok(None);
                        }
                    }
                } else {
                    return Ok(None);
                }
            } else {
                return Ok(None);
            }
        }

        let size = tokio::fs::metadata(&tmp_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if size == 0 {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Ok(None);
        }

        let mut final_mime = info.mime_type.clone();
        let mut final_path = target_path.clone();
        if let Ok(head) = tokio::fs::read(&tmp_path).await {
            let sniff_len = head.len().min(32);
            if let Some((sniffed_mime, sniffed_ext)) =
                detect_mime_and_ext_from_bytes(&head[..sniff_len])
            {
                final_mime = sniffed_mime.to_string();
                final_path = docs_dir.join(format!("{document_id}.{sniffed_ext}"));
            }
        }

        let _ = tokio::fs::rename(&tmp_path, &final_path).await;
        Ok(Some((final_path, final_mime)))
    }
    .await;
    result
}

fn should_fallback_thumb_to_full_doc(info: &MediaInspect) -> bool {
    info.mime_type.to_ascii_lowercase().starts_with("image/")
}

fn chunk_missing_doc_ids(ids: Vec<i64>, is_cached: impl Fn(i64) -> bool) -> Vec<Vec<i64>> {
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for id in ids {
        if id != 0 && seen.insert(id) && !is_cached(id) {
            missing.push(id);
            if missing.len() >= 400 {
                break;
            }
        }
    }
    missing.chunks(100).map(|c| c.to_vec()).collect()
}

async fn warm_document_meta_batch(ctx: MtprotoCtx, document_ids: Vec<i64>) {
    let chunks = chunk_missing_doc_ids(document_ids, |id| ctx.get_cached_document(id).is_some());
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        if let Ok(Ok(docs)) = tokio::time::timeout(
            Duration::from_secs(10),
            ctx.client
                .invoke(&tl::functions::messages::GetCustomEmojiDocuments {
                    document_id: chunk,
                }),
        )
        .await
        {
            for d in docs {
                if let tl::enums::Document::Document(doc) = d {
                    ctx.cache_document(doc);
                }
            }
        }
    }
}

async fn download_document_thumb_concurrent(
    ctx: MtprotoCtx,
    document_id: i64,
) -> Result<Option<(PathBuf, String)>> {
    if let Some((hit, mime)) = {
        let proc = ctx.state.lock_processor();
        proc.vault().find_cached_document_thumb(document_id)
    } {
        return Ok(Some((hit, mime.to_string())));
    }

    let thumbs_dir = {
        let proc = ctx.state.lock_processor();
        proc.vault().cache_root().join("doc_thumbs")
    };
    let _ = tokio::fs::create_dir_all(&thumbs_dir).await;

    let mut doc_opt = ctx.get_cached_document(document_id);
    if doc_opt.is_none() && refresh_expired_document_meta(&ctx, document_id, None).await {
        doc_opt = ctx.get_cached_document(document_id);
    }
    let Some(doc) = doc_opt else {
        return Ok(None);
    };

    let _inflight_guard = match acquire_inflight_slot(&ctx.inflight_doc_thumbs, document_id) {
        Ok(g) => g,
        Err(rx) => {
            wait_inflight_slot(rx).await;
            if let Some((hit, mime)) = {
                let proc = ctx.state.lock_processor();
                proc.vault().find_cached_document_thumb(document_id)
            } {
                return Ok(Some((hit, mime.to_string())));
            }
            let thumb_info = inspect_tl_document(&doc, false, false, false, 0, document_id);
            if should_fallback_thumb_to_full_doc(&thumb_info) {
                return download_document_concurrent(ctx, document_id).await;
            }
            return Ok(None);
        }
    };

    let dc_id = Some(doc.dc_id);
    let old_ref = doc.file_reference.clone();
    let wrapped = wrap_tl_doc_for_download(doc.clone(), MediaKind::Document);
    let (remote_td, cached_inline, stripped_inline) = pick_best_thumb(wrapped.thumbs(), dc_id);

    let result: Result<Option<(PathBuf, String)>> = async {
        // Priority 1: Use high-quality inline PhotoCachedSize (0 network RPCs, 0ms RTT)
        let mut raw_bytes: Option<Vec<u8>> = cached_inline.filter(|b| !b.is_empty());

        if raw_bytes.is_none() {
            if let Some(td) = remote_td {
                let _permit = ctx.thumb_sem.acquire().await?;
                let dc_sem = ctx.dc_semaphore(doc.dc_id);
                let _dc_permit = dc_sem.acquire().await?;
                let tmp_path = thumbs_dir.join(format!(
                    ".tmp_docthumb_{}_{}",
                    document_id,
                    uuid::Uuid::new_v4().simple()
                ));
                match tokio::time::timeout(
                    Duration::from_secs(15),
                    ctx.client.download_media(&td, &tmp_path),
                )
                .await
                {
                    Ok(Ok(())) => {
                        if let Ok(bytes) = tokio::fs::read(&tmp_path).await {
                            if !bytes.is_empty() {
                                raw_bytes = Some(bytes);
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        let err_str = err.to_string();
                        if maybe_recover_revoked_guest_dc(&ctx, Some(doc.dc_id), &err_str) {
                            return Ok(None);
                        }
                        if err_str.to_uppercase().contains("FILE_REFERENCE")
                            && refresh_expired_document_meta(&ctx, document_id, Some(&old_ref)).await
                        {
                            if let Some(fresh_doc) = ctx.get_cached_document(document_id) {
                                let fresh_wrapped =
                                    wrap_tl_doc_for_download(fresh_doc.clone(), MediaKind::Document);
                                let (fresh_td, fresh_cached, fresh_stripped) =
                                    pick_best_thumb(fresh_wrapped.thumbs(), Some(fresh_doc.dc_id));
                                if let Some(cb) = fresh_cached.filter(|b| !b.is_empty()) {
                                    raw_bytes = Some(cb);
                                } else if let Some(ftd) = fresh_td {
                                    if tokio::time::timeout(
                                        Duration::from_secs(15),
                                        ctx.client.download_media(&ftd, &tmp_path),
                                    )
                                    .await
                                    .is_ok_and(|r| r.is_ok())
                                    {
                                        if let Ok(bytes) = tokio::fs::read(&tmp_path).await {
                                            if !bytes.is_empty() {
                                                raw_bytes = Some(bytes);
                                            }
                                        }
                                    }
                                } else if let Some(ib) = fresh_stripped.filter(|b| !b.is_empty()) {
                                    raw_bytes = Some(ib);
                                }
                            }
                        }
                    }
                    Err(_) => {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                    }
                }
                let _ = tokio::fs::remove_file(&tmp_path).await;
            }
        }

        if raw_bytes.is_none() {
            // Do not cache opaque JPEG stripped thumbs for transparent stickers/gifts (TGS/WebM/WebP)
            let is_transparent_sticker_doc = doc.mime_type.contains("tgsticker")
                || doc.mime_type.contains("webm")
                || doc.mime_type.contains("webp");
            if !is_transparent_sticker_doc {
                if let Some(bytes) = stripped_inline {
                    if !bytes.is_empty() {
                        raw_bytes = Some(bytes);
                    }
                }
            }
        }

        if let Some(bytes) = raw_bytes {
            let (mime, ext) = detect_mime_and_ext_from_bytes(&bytes).unwrap_or(("image/webp", "webp"));
            let final_path = thumbs_dir.join(format!("{document_id}.{ext}"));
            let tmp_path = thumbs_dir.join(format!(
                ".tmp_docthumb_w_{}_{}",
                document_id,
                uuid::Uuid::new_v4().simple()
            ));
            if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
                let _ = tokio::fs::rename(&tmp_path, &final_path).await;
                return Ok(Some((final_path, mime.to_string())));
            }
            let _ = tokio::fs::remove_file(&tmp_path).await;
        }

        Ok(None)
    }
    .await;

    {
        drop(_inflight_guard);
    }

    let thumb_info = inspect_tl_document(&doc, false, false, false, 0, document_id);
    let allow_full_fallback = should_fallback_thumb_to_full_doc(&thumb_info);

    match result {
        Ok(Some(hit)) => Ok(Some(hit)),
        _ if allow_full_fallback => download_document_concurrent(ctx, document_id).await,
        _ => Ok(None),
    }
}

fn raw_channel_can_send(ch: &tl::types::Channel) -> bool {
    if ch.left {
        return false;
    }
    if ch.broadcast {
        return ch.creator
            || matches!(
                &ch.admin_rights,
                Some(tl::enums::ChatAdminRights::Rights(r)) if r.post_messages
            );
    }
    if ch.creator || ch.admin_rights.is_some() {
        return true;
    }
    if let Some(tl::enums::ChatBannedRights::Rights(br)) = &ch.banned_rights {
        if br.send_messages || br.send_plain {
            return false;
        }
    }
    if let Some(tl::enums::ChatBannedRights::Rights(dbr)) = &ch.default_banned_rights {
        if dbr.send_messages || dbr.send_plain {
            return false;
        }
    }
    true
}

fn raw_chat_can_send(ch: &tl::types::Chat) -> bool {
    if ch.left || ch.deactivated {
        return false;
    }
    if ch.creator || ch.admin_rights.is_some() {
        return true;
    }
    if let Some(tl::enums::ChatBannedRights::Rights(dbr)) = &ch.default_banned_rights {
        if dbr.send_messages || dbr.send_plain {
            return false;
        }
    }
    true
}

fn extract_peer_participants_and_can_send(peer: &Peer) -> (Option<i32>, bool) {
    match peer {
        Peer::User(_) => (None, true),
        Peer::Group(g) => match &g.raw {
            tl::enums::Chat::Chat(ch) => (Some(ch.participants_count), raw_chat_can_send(ch)),
            tl::enums::Chat::Channel(ch) => (ch.participants_count, raw_channel_can_send(ch)),
            _ => (None, true),
        },
        Peer::Channel(ch) => (ch.raw.participants_count, raw_channel_can_send(&ch.raw)),
        Peer::Community(_) => (None, false),
    }
}

fn dialog_notify_is_muted(ns: &tl::enums::PeerNotifySettings, now: i64) -> bool {
    let tl::enums::PeerNotifySettings::Settings(s) = ns;
    s.mute_until.is_some_and(|m| m as i64 > now) || s.silent.unwrap_or(false)
}

async fn upsert_synced_dialog(
    ctx: &MtprotoCtx,
    dialog: &grammers_client::peer::Dialog,
    forced_archived: bool,
) -> ChatRecord {
    let peer = dialog.peer();
    let chat_id = peer.id().bot_api_dialog_id().unwrap_or(ctx.me_user_id);
    ctx.cache_peer(chat_id, dialog.peer_ref());

    let title = if chat_id == ctx.me_user_id {
        "Избранное".to_string()
    } else if let Peer::User(u) = peer {
        match &u.raw {
            tl::enums::User::User(raw_u) => {
                if raw_u.deleted {
                    "Удалённый аккаунт".to_string()
                } else {
                    let first = raw_u.first_name.as_deref().unwrap_or("").trim();
                    let last = raw_u.last_name.as_deref().unwrap_or("").trim();
                    let full = format!("{first} {last}").trim().to_string();
                    if !full.is_empty() {
                        full
                    } else {
                        peer.name().unwrap_or("Unknown").to_string()
                    }
                }
            }
            _ => peer.name().unwrap_or("Unknown").to_string(),
        }
    } else {
        peer.name().unwrap_or("Unknown").to_string()
    };
    let chat_username = peer.username().map(|s| s.to_string());
    let chat_type = peer_chat_type(peer);
    let (participants_count, can_send_messages) = extract_peer_participants_and_can_send(peer);
    let now = unix_now();
    let (
        is_bot,
        is_contact,
        is_online,
        last_seen_text,
        is_verified,
        is_premium,
        emoji_status_doc_id_str,
        profile_backdrop,
        status_was_online_at,
        status_online_expires_at,
    ) = match peer {
        Peer::User(u) => match &u.raw {
            tl::enums::User::User(raw_u) => {
                let is_service = is_service_peer_id(chat_id) || raw_u.support;
                let (_, online) = format_user_status(&raw_u.status, now);
                let (was_online_at, online_expires_at) = if raw_u.bot || is_service || chat_id == ctx.me_user_id {
                    (None, None)
                } else {
                    extract_user_status_timestamps(&raw_u.status)
                };
                let seen = if is_service {
                    Some("служебные уведомления".to_string())
                } else if raw_u.bot {
                    Some("бот".to_string())
                } else if chat_id == ctx.me_user_id {
                    None
                } else {
                    Some(format_last_seen_detailed(&raw_u.status, now))
                };
                (
                    raw_u.bot,
                    raw_u.contact || raw_u.mutual_contact,
                    online && !raw_u.bot && !is_service && chat_id != ctx.me_user_id,
                    seen,
                    raw_u.verified,
                    raw_u.premium,
                    if raw_u.premium {
                        extract_emoji_status_doc_id(&raw_u.emoji_status)
                    } else {
                        None
                    },
                    extract_effective_profile_backdrop(
                        &raw_u.emoji_status,
                        raw_u.profile_color.as_ref(),
                    ),
                    was_online_at,
                    online_expires_at,
                )
            }
            tl::enums::User::Empty(_) => (false, false, false, None, false, false, None, None, None, None),
        },
        Peer::Channel(ch) => (
            false,
            false,
            false,
            None,
            ch.raw.verified,
            false,
            extract_emoji_status_doc_id(&ch.raw.emoji_status),
            extract_profile_backdrop(ch.raw.profile_color.as_ref()),
            None,
            None,
        ),
        Peer::Group(g) => match &g.raw {
            tl::enums::Chat::Channel(ch) => (
                false,
                false,
                false,
                None,
                ch.verified,
                false,
                extract_emoji_status_doc_id(&ch.emoji_status),
                extract_profile_backdrop(ch.profile_color.as_ref()),
                None,
                None,
            ),
            _ => (false, false, false, None, false, false, None, None, None, None),
        },
        _ => (false, false, false, None, false, false, None, None, None, None),
    };

    let (unread_count, is_pinned, is_archived, is_muted, read_outbox_max_id, read_inbox_max_id) =
        match &dialog.raw {
            tl::enums::Dialog::Dialog(d) => (
                d.unread_count,
                d.pinned,
                forced_archived || d.folder_id == Some(1),
                dialog_notify_is_muted(&d.notify_settings, now),
                if d.read_outbox_max_id > 0 {
                    Some(d.read_outbox_max_id as i64)
                } else {
                    None
                },
                if d.read_inbox_max_id > 0 {
                    Some(d.read_inbox_max_id as i64)
                } else {
                    None
                },
            ),
            _ => (0, false, forced_archived, false, None, None),
        };

    let mut last_message_id = None;
    let mut updated_at = now;
    let mut last_message_preview = None;
    let mut last_message_date = None;
    let mut last_message_outgoing = false;
    let mut last_message_sender = None;

    if let Some(ref last_msg) = dialog.last_message {
        if let Some(sender) = last_msg.sender() {
            if let Ok(Some(sref)) = sender.to_ref().await {
                if let Some(sid) = sender.id().bot_api_dialog_id() {
                    ctx.cache_peer(sid, sref);
                }
            }
        }
        let mut last_rec = grammers_message_to_record(last_msg);
        if last_rec.chat_id == 0 {
            last_rec.chat_id = chat_id;
        }
        normalize_self_message_outgoing(&mut last_rec, ctx.me_user_id);
        last_message_id = Some(last_rec.message_id);
        updated_at = last_rec.sent_at;
        last_message_date = Some(last_rec.sent_at);
        last_message_outgoing = last_rec.is_outgoing;
        if !last_rec.is_outgoing {
            last_message_sender = last_rec.sender_name.clone();
        }
        last_message_preview = build_chat_preview(&last_rec);

        let mut proc = ctx.state.lock_processor();
        let _ = proc.handle_event(IncomingEvent::NewMessage(last_rec));
    }

    let (photo_id, stripped_thumb, _) = extract_peer_photo_meta(peer);
    sync_peer_photo_meta(ctx, chat_id, photo_id, stripped_thumb.as_deref());
    let avatar_stripped_thumb = stripped_thumb
        .as_deref()
        .and_then(tg_core::stripped_thumb_to_data_uri);

    let chat = ChatRecord {
        chat_id,
        chat_type,
        title,
        username: chat_username,
        unread_count,
        last_message_id,
        updated_at,
        last_message_preview,
        last_message_date,
        last_message_outgoing,
        is_pinned,
        is_archived,
        is_muted,
        last_message_sender,
        folder_tags: Vec::new(),
        is_bot,
        is_contact,
        participants_count,
        can_send_messages,
        photo_id,
        photo_id_str: photo_id.map(|id| id.to_string()),
        avatar_stripped_thumb,
        is_online,
        last_seen_text,
        is_verified,
        is_premium,
        emoji_status_doc_id_str,
        profile_backdrop,
        read_outbox_max_id,
        read_inbox_max_id,
        is_member: Some(true),
        status_was_online_at,
        status_online_expires_at,
        ..Default::default()
    };

    if !ctx.is_current_epoch() {
        return chat;
    }
    let hydrated = {
        let mut proc = ctx.state.lock_processor();
        if !ctx.is_current_epoch() {
            return chat;
        }
        let _ = proc.handle_event(IncomingEvent::ChatUpsert(chat.clone()));
        proc.vault().get_chat(chat_id).ok().flatten().unwrap_or(chat)
    };
    if ctx.is_current_epoch() {
        let _ = ctx
            .state
            .events_tx
            .send(DaemonPushEvent::ChatUpdated(hydrated.clone()));
    }
    hydrated
}

fn should_treat_as_archived_dialog(folder_id: Option<i32>, in_main: bool) -> bool {
    folder_id == Some(1) && !in_main
}

fn should_advance_arch_cursor(pinned: bool, last_date: Option<i64>) -> bool {
    !pinned && last_date.is_some()
}

async fn sync_all_dialogs_background(
    ctx: MtprotoCtx,
    initial_ready_tx: Option<tokio::sync::oneshot::Sender<usize>>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ready_tx = initial_ready_tx;
    let mut synced: usize = 0;
    let mut top_avatar_candidates: Vec<i64> = Vec::with_capacity(24);
    let mut seen_main_ids: HashSet<i64> = HashSet::new();
    let mut dialogs = ctx.client.iter_dialogs();

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        let dialog_opt = match dialogs.next().await {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!("Error iterating dialogs after {}: {}", synced, e);
                break;
            }
        };
        let Some(dialog) = dialog_opt else {
            break;
        };

        // Skip folder summary placeholder so Archive folder isn't mixed as a fake chat
        if matches!(dialog.raw, tl::enums::Dialog::Folder(_)) {
            continue;
        }

        let chat = upsert_synced_dialog(&ctx, &dialog, false).await;
        if !chat.is_archived {
            seen_main_ids.insert(chat.chat_id);
        }

        if top_avatar_candidates.len() < 24 && !chat.is_archived {
            top_avatar_candidates.push(chat.chat_id);
        }

        synced += 1;
        if synced == 40 {
            if let Some(tx) = ready_tx.take() {
                let _ = tx.send(synced);
            }
        }
        if synced.is_multiple_of(100) {
            tokio::task::yield_now().await;
        }
    }

    if let Some(tx) = ready_tx.take() {
        let _ = tx.send(synced);
    }

    // Also fetch ALL archived dialogs (folder_id = Some(1)) with pagination so chats in custom folders are complete
    if !*shutdown_rx.borrow() {
        let mut arch_offset_date: i32 = 0;
        let mut arch_offset_id: i32 = 0;
        let mut arch_offset_peer = tl::enums::InputPeer::Empty;
        let mut seen_arch_ids: HashSet<i64> = HashSet::new();

        for page in 0..10 {
            if *shutdown_rx.borrow() {
                break;
            }
            let Ok(arch_raw) = ctx
                .client
                .invoke(&tl::functions::messages::GetDialogs {
                    exclude_pinned: page > 0,
                    folder_id: Some(1),
                    offset_date: arch_offset_date,
                    offset_id: arch_offset_id,
                    offset_peer: arch_offset_peer.clone(),
                    limit: 100,
                    hash: 0,
                })
                .await
            else {
                break;
            };
            let (arch_dialogs, mut arch_msgs, arch_users, arch_chats) = match arch_raw {
                tl::enums::messages::Dialogs::Dialogs(d) => (d.dialogs, d.messages, d.users, d.chats),
                tl::enums::messages::Dialogs::Slice(d) => (d.dialogs, d.messages, d.users, d.chats),
                tl::enums::messages::Dialogs::NotModified(_) => {
                    (Vec::new(), Vec::new(), Vec::new(), Vec::new())
                }
            };
            if arch_dialogs.is_empty() {
                break;
            }
            let page_len = arch_dialogs.len();
            cache_tl_peer_infos(&ctx, &arch_users, &arch_chats).await;
            let mut msg_by_id: HashMap<(i64, i32), tl::enums::Message> = HashMap::new();
            for m in arch_msgs.drain(..) {
                let mid = m.id();
                let pid = match &m {
                    tl::enums::Message::Empty(_) => None,
                    tl::enums::Message::Message(mm) => tl_peer_to_chat_id(&mm.peer_id),
                    tl::enums::Message::Service(ms) => tl_peer_to_chat_id(&ms.peer_id),
                };
                if let Some(cid) = pid {
                    msg_by_id.insert((cid, mid), m);
                }
            }
            let mut last_page_date = arch_offset_date;
            let mut last_page_id = arch_offset_id;
            let mut last_page_peer = arch_offset_peer.clone();
            let mut page_added = 0usize;

            for d_enum in arch_dialogs {
                if let tl::enums::Dialog::Dialog(d) = d_enum {
                    if let Some(cid) = tl_peer_to_chat_id(&d.peer) {
                        if !should_treat_as_archived_dialog(d.folder_id, seen_main_ids.contains(&cid)) {
                            continue;
                        }
                        let now = unix_now();
                        let meta_opt = arch_chats
                            .iter()
                            .find_map(|ch| match ch {
                                tl::enums::Chat::Chat(c)
                                    if PeerId::chat(c.id).and_then(|p| p.bot_api_dialog_id()) == Some(cid) =>
                                {
                                    let (pid, sthumb, _) = extract_chat_photo_meta(c);
                                    Some((
                                        c.title.clone(),
                                        None,
                                        ChatType::Group,
                                        false,
                                        false,
                                        Some(c.participants_count),
                                        raw_chat_can_send(c),
                                        tl::enums::InputPeer::Chat(tl::types::InputPeerChat { chat_id: c.id }),
                                        false,
                                        false,
                                        None::<String>,
                                        pid,
                                        sthumb,
                                    ))
                                }
                                tl::enums::Chat::Channel(c)
                                    if PeerId::channel(c.id).and_then(|p| p.bot_api_dialog_id()) == Some(cid) =>
                                {
                                    let (pid, sthumb, _) = extract_channel_photo_meta(c);
                                    Some((
                                        c.title.clone(),
                                        c.username.clone(),
                                        if c.broadcast {
                                            ChatType::Channel
                                        } else {
                                            ChatType::Supergroup
                                        },
                                        false,
                                        false,
                                        c.participants_count,
                                        raw_channel_can_send(c),
                                        tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
                                            channel_id: c.id,
                                            access_hash: c.access_hash.unwrap_or(0),
                                        }),
                                        c.verified,
                                        false,
                                        None::<String>,
                                        pid,
                                        sthumb,
                                    ))
                                }
                                _ => None,
                            })
                            .or_else(|| {
                                arch_users.iter().find_map(|u_enum| match u_enum {
                                    tl::enums::User::User(u)
                                        if PeerId::user(u.id).and_then(|p| p.bot_api_dialog_id()) == Some(cid) =>
                                    {
                                        let n = format!(
                                            "{} {}",
                                            u.first_name.as_deref().unwrap_or(""),
                                            u.last_name.as_deref().unwrap_or("")
                                        )
                                        .trim()
                                        .to_string();
                                        let emoji_status_doc_id_str = if u.premium {
                                            extract_emoji_status_doc_id(&u.emoji_status)
                                        } else {
                                            None
                                        };
                                        let (pid, sthumb, _) = extract_user_photo_meta(u);
                                        Some((
                                            if n.is_empty() {
                                                u.username.clone().unwrap_or_else(|| format!("User #{cid}"))
                                            } else {
                                                n
                                            },
                                            u.username.clone(),
                                            ChatType::Private,
                                            u.bot,
                                            u.contact || u.mutual_contact,
                                            None,
                                            true,
                                            tl::enums::InputPeer::User(tl::types::InputPeerUser {
                                                user_id: u.id,
                                                access_hash: u.access_hash.unwrap_or(0),
                                            }),
                                            u.verified,
                                            u.premium,
                                            emoji_status_doc_id_str,
                                            pid,
                                            sthumb,
                                        ))
                                    }
                                    _ => None,
                                })
                            });
                        if let Some((
                            title,
                            username,
                            chat_type,
                            arch_is_bot,
                            arch_is_contact,
                            arch_participants,
                            arch_can_send,
                            input_peer,
                            arch_verified,
                            arch_premium,
                            arch_emoji_status,
                            arch_photo_id,
                            arch_stripped_thumb,
                        )) = meta_opt
                        {
                            let (preview, last_date, last_out, updated_at) = msg_by_id
                                .get(&(cid, d.top_message))
                                .map(|raw_m| match raw_m {
                                    tl::enums::Message::Message(mm) => (
                                        if mm.message.trim().is_empty() {
                                            Some("Медиа".to_string())
                                        } else {
                                            Some(mm.message.clone())
                                        },
                                        Some(mm.date as i64),
                                        mm.out,
                                        mm.date as i64,
                                    ),
                                    tl::enums::Message::Service(ms) => (
                                        Some(describe_service_action(&ms.action)),
                                        Some(ms.date as i64),
                                        ms.out,
                                        ms.date as i64,
                                    ),
                                    _ => (None, None, false, now),
                                })
                                .unwrap_or((None, None, false, now));

                            if should_advance_arch_cursor(d.pinned, last_date) {
                                last_page_date = updated_at as i32;
                                last_page_id = d.top_message;
                                last_page_peer = input_peer;
                            }

                            if !seen_arch_ids.insert(cid) {
                                continue;
                            }
                            page_added += 1;

                            sync_peer_photo_meta(&ctx, cid, arch_photo_id, arch_stripped_thumb.as_deref());
                            let avatar_stripped_thumb = arch_stripped_thumb
                                .as_deref()
                                .and_then(tg_core::stripped_thumb_to_data_uri);

                            let chat = ChatRecord {
                                chat_id: cid,
                                chat_type,
                                title,
                                username,
                                unread_count: d.unread_count,
                                last_message_id: Some(d.top_message as i64),
                                updated_at,
                                last_message_preview: preview,
                                last_message_date: last_date,
                                last_message_outgoing: last_out,
                                is_pinned: d.pinned,
                                is_archived: d.folder_id == Some(1),
                                is_muted: dialog_notify_is_muted(&d.notify_settings, now),
                                last_message_sender: None,
                                folder_tags: Vec::new(),
                                is_bot: arch_is_bot,
                                is_contact: arch_is_contact,
                                participants_count: arch_participants,
                                can_send_messages: arch_can_send,
                                photo_id: arch_photo_id,
                                photo_id_str: arch_photo_id.map(|id| id.to_string()),
                                avatar_stripped_thumb,
                                is_verified: arch_verified,
                                is_premium: arch_premium,
                                emoji_status_doc_id_str: arch_emoji_status,
                                read_outbox_max_id: if d.read_outbox_max_id > 0 {
                                    Some(d.read_outbox_max_id as i64)
                                } else {
                                    None
                                },
                                read_inbox_max_id: if d.read_inbox_max_id > 0 {
                                    Some(d.read_inbox_max_id as i64)
                                } else {
                                    None
                                },
                                ..Default::default()
                            };
                            let mut proc = ctx.state.lock_processor();
                            let _ = proc.handle_event(IncomingEvent::ChatUpsert(chat.clone()));
                            drop(proc);
                            let _ = ctx.state.events_tx.send(DaemonPushEvent::ChatUpdated(chat));
                            synced += 1;
                        }
                    }
                }
            }
            if page_len < 100 || page_added == 0 {
                break;
            }
            arch_offset_date = last_page_date;
            arch_offset_id = last_page_id;
            arch_offset_peer = last_page_peer;
        }
    }

    tracing::info!("Full dialog sync completed: {} dialogs synced to vault", synced);
    {
        let mut proc = ctx.state.lock_processor();
        let _ = proc.vault_mut().recompute_all_folder_tags();
    }

    // Pre-warm avatars + recent chat histories + recent photos + top peer profiles concurrently in background
    // so opening ANY top chat, profile, or restarting Mirage loads history, backdrop & photos in < 100ms!
    let top_history_candidates: Vec<i64> = top_avatar_candidates.iter().take(16).copied().collect();
    for cid in top_avatar_candidates {
        if *shutdown_rx.borrow() {
            break;
        }
        let c = ctx.clone();
        tokio::spawn(async move {
            let _ = download_avatar_concurrent(c, cid, None, false).await;
        });
    }

    let prewarm_ctx = ctx.clone();
    let prewarm_shutdown = shutdown_rx.clone();
    tokio::spawn(async move {
        let sem = Arc::new(Semaphore::new(4));
        for cid in top_history_candidates {
            if *prewarm_shutdown.borrow() {
                break;
            }
            let (local_cnt, has_gap) = {
                let proc = prewarm_ctx.state.lock_processor();
                let list = proc.vault().list_messages(cid, 30, 0).unwrap_or_default();
                let gap = list.len() >= 2 && (list[0].sent_at - list[1].sent_at) > 3600 * 8;
                (list.len(), gap)
            };
            if local_cnt >= 25 && !has_gap {
                // Already contiguous & fresh in SQLite! Still ensure top 4 recent photos are on disk
                let recent_photo_ids: Vec<i64> = {
                    let proc = prewarm_ctx.state.lock_processor();
                    proc.vault()
                        .list_messages(cid, 16, 0)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|m| m.has_media && matches!(m.media_kind, Some(MediaKind::Photo)))
                        .take(4)
                        .map(|m| m.message_id)
                        .collect()
                };
                for mid in recent_photo_ids {
                    let already_cached = {
                        let proc = prewarm_ctx.state.lock_processor();
                        proc.vault().find_cached_message_media_file(cid, mid).is_some()
                    };
                    if !already_cached {
                        let c2 = prewarm_ctx.clone();
                        tokio::spawn(async move {
                            let _ = download_message_media_concurrent(c2, cid, mid).await;
                        });
                    }
                }
                continue;
            }
            let Ok(permit) = sem.clone().acquire_owned().await else {
                break;
            };
            let c2 = prewarm_ctx.clone();
            tokio::spawn(async move {
                let _p = permit;
                let _ = fetch_and_batch_save_history(&c2, cid, 50, None, true).await;
            });
        }
    });
}

/// Fetches chat history from MTProto, saves ALL messages in ONE single SQLite transaction,
/// batch-resolves custom emoji metadata in 1 RPC, and optionally prefetches newest photo thumbs/media.
async fn fetch_and_batch_save_history(
    c: &MtprotoCtx,
    chat_id: i64,
    limit: usize,
    offset_id: Option<i32>,
    prefetch_photos: bool,
) -> Result<usize> {
    let Some(mut peer) = resolve_peer_ref(c, chat_id).await else {
        return Err(anyhow!("Peer for chat_id {} not found", chat_id));
    };
    let mut batch: Vec<MessageRecord> = Vec::with_capacity(limit.min(80));
    let mut missing_emoji_ids: Vec<i64> = Vec::new();
    let mut seen_emojis: HashSet<i64> = HashSet::new();
    let mut photo_msg_ids: Vec<i64> = Vec::new();

    for attempt in 0..2 {
        let mut iter = c.client.iter_messages(peer).limit(limit);
        if let Some(off) = offset_id {
            if off > 0 {
                iter = iter.offset_id(off);
            }
        }
        let mut first_err: Option<String> = None;
        loop {
            match iter.next().await {
                Ok(Some(msg)) => {
                    cache_message_documents(c, &msg);
                    if let Some(sender) = msg.sender() {
                        if let Some(sid) = sender.id().bot_api_dialog_id() {
                            if c.get_cached_peer(sid).is_none() {
                                if let Ok(Some(sref)) = sender.to_ref().await {
                                    c.cache_peer(sid, sref);
                                }
                            }
                        }
                    }
                    let mut rec = grammers_message_to_record(&msg);
                    if rec.chat_id == 0 {
                        rec.chat_id = chat_id;
                    }
                    normalize_self_message_outgoing(&mut rec, c.me_user_id);
                    for ent in &rec.entities {
                        if ent.kind == "custom_emoji" {
                            if let Some(id_str) = &ent.custom_emoji_id_str {
                                if let Ok(did) = id_str.parse::<i64>() {
                                    if seen_emojis.insert(did) && c.get_cached_document(did).is_none() {
                                        missing_emoji_ids.push(did);
                                    }
                                }
                            }
                        }
                    }
                    if prefetch_photos
                        && photo_msg_ids.len() < 4
                        && rec.has_media
                        && matches!(rec.media_kind, Some(MediaKind::Photo))
                    {
                        photo_msg_ids.push(rec.message_id);
                    }
                    batch.push(rec);
                }
                Ok(None) => break,
                Err(e) => {
                    first_err = Some(e.to_string());
                    break;
                }
            }
        }
        if let Some(err_str) = first_err {
            if attempt == 0
                && batch.is_empty()
                && (err_str.contains("CHANNEL_INVALID") || err_str.contains("PEER_ID_INVALID"))
            {
                let uname_opt = {
                    let proc = c.state.lock_processor();
                    proc.vault()
                        .get_chat(chat_id)
                        .ok()
                        .flatten()
                        .and_then(|ch| ch.username)
                        .or_else(|| {
                            proc.vault()
                                .get_peer_directory_entry(chat_id)
                                .ok()
                                .flatten()
                                .and_then(|e| e.username)
                        })
                };
                if let Some(uname) = uname_opt {
                    if let Ok(Some(resolved)) = c.client.resolve_username(&uname).await {
                        if let Ok(Some(new_ref)) = resolved.to_ref().await {
                            c.cache_peer(chat_id, new_ref);
                            peer = new_ref;
                            continue;
                        }
                    }
                }
            }
            if batch.is_empty() {
                return Err(anyhow!("iter_messages failed for {chat_id}: {err_str}"));
            }
        }
        break;
    }

    let st_save = Arc::clone(&c.state);
    let saved = tokio::task::spawn_blocking(move || {
        let mut proc = st_save.lock_processor();
        proc.vault_mut().save_messages_batch(&batch).unwrap_or(0)
    })
    .await
    .unwrap_or(0);

    // Batch-resolve all custom emoji documents in 1 single MTProto RPC instead of N sequential probes!
    if !missing_emoji_ids.is_empty() {
        let c_em = c.clone();
        missing_emoji_ids.truncate(80);
        tokio::spawn(async move {
            if let Ok(docs) = c_em
                .client
                .invoke(&tl::functions::messages::GetCustomEmojiDocuments {
                    document_id: missing_emoji_ids,
                })
                .await
            {
                for d_enum in docs {
                    if let tl::enums::Document::Document(doc) = d_enum {
                        c_em.cache_document(doc);
                    }
                }
            }
        });
    }

    // Background prefetch of newest photos so opening chat shows sharp images immediately
    if prefetch_photos {
        for mid in photo_msg_ids {
            let already = {
                let proc = c.state.lock_processor();
                proc.vault().find_cached_message_media_file(chat_id, mid).is_some()
            };
            if !already {
                let c_ph = c.clone();
                tokio::spawn(async move {
                    let _ = download_message_media_concurrent(c_ph, chat_id, mid).await;
                });
            }
        }
    }

    Ok(saved)
}

pub async fn run_auth(config: &DaemonConfig) -> Result<()> {
    tokio::fs::create_dir_all(&config.data_dir).await?;
    tokio::fs::create_dir_all(&config.media_root).await?;

    let session = Arc::new(SqliteSession::open(&config.session_path).await?);
    let mut params = ConnectionParams::default();
    if let Some(proxy_url) = &config.proxy_url {
        params.proxy_url = Some(proxy_url.clone());
    }

    let SenderPool {
        runner,
        updates: _,
        handle,
    } = SenderPool::with_configuration(Arc::clone(&session), config.api_id, params);
    let client = Client::new(handle);
    struct RunAuthPoolAbort(tokio::task::JoinHandle<()>);
    impl Drop for RunAuthPoolAbort {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _pool_task = RunAuthPoolAbort(tokio::spawn(runner.run()));

    if client.is_authorized().await? {
        let me = client.get_me().await?;
        println!(
            "Already authorized as: {} (@{})",
            me.full_name(),
            me.username().unwrap_or("none")
        );
        return Ok(());
    }

    println!("Starting interactive Telegram authorization...");
    let phone = prompt("Enter phone number (+1234567890): ")?;
    let token = client.request_login_code(&phone, &config.api_hash).await?;
    let code = prompt("Enter the login code you received: ")?;
    let sign_in_res = client.sign_in(&token, &code).await;

    match sign_in_res {
        Ok(user) => {
            println!(
                "Successfully authorized as: {} (@{})",
                user.full_name(),
                user.username().unwrap_or("none")
            );
        }
        Err(SignInError::PasswordRequired(password_token)) => {
            let hint = password_token.hint().unwrap_or("none");
            let prompt_msg = format!("2FA Password required (hint: {}): ", hint);
            let password = prompt(&prompt_msg)?;
            let user = client.check_password(password_token, password.trim()).await?;
            println!(
                "Successfully authorized as: {} (@{})",
                user.full_name(),
                user.username().unwrap_or("none")
            );
        }
        Err(e) => {
            return Err(anyhow!("Telegram authorization failed: {e}"));
        }
    }

    println!("Session saved to: {}", config.session_path.display());
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AuthFlowPollResult {
    pub state: String,
    pub qr_url: Option<String>,
    pub expires: Option<i32>,
    pub expires_in_sec: Option<u32>,
    pub hint: Option<String>,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub wait_seconds: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct AuthRpcError {
    pub code: Option<String>,
    pub wait_seconds: Option<u32>,
    pub message: String,
}

impl std::fmt::Display for AuthRpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AuthRpcError {}

pub fn classify_auth_rpc_error(err_text: &str) -> (Option<&'static str>, Option<u32>, String) {
    let upper = err_text.to_ascii_uppercase();
    if let Some(pos) = upper.find("FLOOD_WAIT_") {
        let rest = &upper[pos + "FLOOD_WAIT_".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let secs = digits.parse::<u32>().unwrap_or(30).max(1);
        return (
            Some("FLOOD_WAIT"),
            Some(secs),
            format!("Слишком много попыток. Повторите через {secs} сек."),
        );
    }
    if upper.contains("PHONE_NUMBER_INVALID") {
        return (
            Some("PHONE_NUMBER_INVALID"),
            None,
            "Неверный формат номера телефона".to_string(),
        );
    }
    if upper.contains("PHONE_CODE_EXPIRED") {
        return (
            Some("PHONE_CODE_EXPIRED"),
            None,
            "Срок действия кода истёк. Запросите новый код".to_string(),
        );
    }
    if upper.contains("PHONE_CODE_INVALID") {
        return (
            Some("PHONE_CODE_INVALID"),
            None,
            "Неверный код подтверждения".to_string(),
        );
    }
    if upper.contains("SRP_ID_INVALID") {
        return (
            Some("SRP_ID_INVALID"),
            None,
            "Токен проверки 2FA устарел, повторите ввод пароля".to_string(),
        );
    }
    if upper.contains("PASSWORD_HASH_INVALID") {
        return (
            Some("PASSWORD_HASH_INVALID"),
            None,
            "Неверный облачный пароль 2FA".to_string(),
        );
    }
    if upper.contains("SESSION_PASSWORD_NEEDED") {
        return (
            Some("SESSION_PASSWORD_NEEDED"),
            None,
            "Требуется облачный пароль 2FA".to_string(),
        );
    }
    if upper.contains("PHONE_NUMBER_BANNED") {
        return (
            Some("PHONE_NUMBER_BANNED"),
            None,
            "Этот номер телефона заблокирован в Telegram".to_string(),
        );
    }
    (None, None, err_text.to_string())
}

fn is_srp_id_invalid_error(err_text: &str) -> bool {
    err_text.to_ascii_uppercase().contains("SRP_ID_INVALID")
}

fn make_auth_err(err_text: &str) -> anyhow::Error {
    let (code, wait_seconds, message) = classify_auth_rpc_error(err_text);
    anyhow::Error::new(AuthRpcError {
        code: code.map(str::to_string),
        wait_seconds,
        message,
    })
}

fn compute_expires_in_sec(expires: i32) -> u32 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    (expires as i64 - now).clamp(5, 300) as u32
}

pub struct InteractiveAuthSession {
    pub session_path: PathBuf,
    pub api_id: i32,
    pub api_hash: String,
    pub proxy_url: Option<String>,
    session: Arc<SqliteSession>,
    client: Client,
    pool_task: Option<tokio::task::JoinHandle<()>>,
    pending_login_token: Option<grammers_client::client::LoginToken>,
    pending_password_token: Option<grammers_client::client::PasswordToken>,
}

impl Drop for InteractiveAuthSession {
    fn drop(&mut self) {
        self.client.disconnect();
        if let Some(h) = self.pool_task.take() {
            h.abort();
        }
    }
}

impl InteractiveAuthSession {
    pub async fn open(config: &DaemonConfig) -> Result<Self> {
        tokio::fs::create_dir_all(&config.data_dir).await?;
        let session = Arc::new(SqliteSession::open(&config.session_path).await?);
        let mut params = ConnectionParams::default();
        if let Some(proxy_url) = &config.proxy_url {
            params.proxy_url = Some(proxy_url.clone());
        }
        let SenderPool {
            runner,
            updates: _,
            handle,
        } = SenderPool::with_configuration(Arc::clone(&session), config.api_id, params);
        let client = Client::new(handle);
        let pool_task = tokio::spawn(runner.run());
        Ok(Self {
            session_path: config.session_path.clone(),
            api_id: config.api_id,
            api_hash: config.api_hash.clone(),
            proxy_url: config.proxy_url.clone(),
            session,
            client,
            pool_task: Some(pool_task),
            pending_login_token: None,
            pending_password_token: None,
        })
    }

    async fn finalize_qr_authorization(
        &self,
        auth: Option<tl::enums::auth::Authorization>,
    ) {
        use grammers_session::Session as _;

        let mut cached_self = false;
        if let Some(tl::enums::auth::Authorization::Authorization(a)) = auth {
            if let tl::enums::User::User(u) = a.user {
                let _ = self
                    .session
                    .cache_peer(grammers_session::types::PeerInfo::User {
                        id: u.id,
                        auth: u.access_hash.map(grammers_session::types::PeerAuth::from_hash),
                        bot: Some(u.bot),
                        is_self: Some(true),
                    })
                    .await;
                cached_self = true;
            }
        }
        if !cached_self {
            if let Ok(me) = self.client.get_me().await {
                let peer_auth = me
                    .to_ref()
                    .await
                    .ok()
                    .flatten()
                    .map(|r| r.auth);
                let _ = self
                    .session
                    .cache_peer(grammers_session::types::PeerInfo::User {
                        id: me.id().bare_id_unchecked(),
                        auth: peer_auth,
                        bot: Some(me.is_bot()),
                        is_self: Some(true),
                    })
                    .await;
            }
        }
        if let Ok(tl::enums::updates::State::State(st)) = self
            .client
            .invoke(&tl::functions::updates::GetState {})
            .await
        {
            let _ = self
                .session
                .set_update_state(grammers_session::types::UpdateState::All(
                    grammers_session::types::UpdatesState {
                        pts: st.pts,
                        qts: st.qts,
                        date: st.date,
                        seq: st.seq,
                        channels: Vec::new(),
                    },
                ))
                .await;
        }
    }

    async fn load_password_token(&self) -> Result<grammers_client::client::PasswordToken> {
        let pwd: tl::types::account::Password = tokio::time::timeout(
            Duration::from_secs(10),
            self.client.invoke(&tl::functions::account::GetPassword {}),
        )
        .await
        .map_err(|_| anyhow!("GetPassword timed out (10s)"))??
        .into();
        Ok(grammers_client::client::PasswordToken::new(pwd))
    }

    pub async fn start_or_poll_qr(&mut self) -> Result<AuthFlowPollResult> {
        use base64::Engine as _;

        if tokio::time::timeout(Duration::from_secs(10), self.client.is_authorized())
            .await
            .map_err(|_| anyhow!("QR auth is_authorized timed out (10s)"))?
            .unwrap_or(false)
        {
            self.finalize_qr_authorization(None).await;
            return Ok(AuthFlowPollResult {
                state: "authorized".to_string(),
                qr_url: None,
                expires: None,
                expires_in_sec: None,
                hint: None,
                error: None,
                error_code: None,
                wait_seconds: None,
            });
        }

        let res = match tokio::time::timeout(
            Duration::from_secs(10),
            self.client.invoke(&tl::functions::auth::ExportLoginToken {
                api_id: self.api_id,
                api_hash: self.api_hash.clone(),
                except_ids: Vec::new(),
            }),
        )
        .await
        .map_err(|_| anyhow!("QR ExportLoginToken timed out (10s)"))?
        {
            Ok(r) => r,
            Err(e) => {
                if e.is("SESSION_PASSWORD_NEEDED") {
                    let pt = self.load_password_token().await?;
                    let hint = pt.hint().map(str::to_string);
                    self.pending_password_token = Some(pt);
                    return Ok(AuthFlowPollResult {
                        state: "password_required".to_string(),
                        qr_url: None,
                        expires: None,
                        expires_in_sec: None,
                        hint,
                        error: None,
                        error_code: None,
                        wait_seconds: None,
                    });
                }
                return Err(make_auth_err(&e.to_string()));
            }
        };

        match res {
            tl::enums::auth::LoginToken::Token(tok) => {
                let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&tok.token);
                Ok(AuthFlowPollResult {
                    state: "qr_ready".to_string(),
                    qr_url: Some(format!("tg://login?token={encoded}")),
                    expires: Some(tok.expires),
                    expires_in_sec: Some(compute_expires_in_sec(tok.expires)),
                    hint: None,
                    error: None,
                    error_code: None,
                    wait_seconds: None,
                })
            }
            tl::enums::auth::LoginToken::MigrateTo(mig) => {
                {
                    use grammers_session::Session as _;
                    let _ = self.session.set_home_dc_id(mig.dc_id).await;
                }
                match tokio::time::timeout(
                    Duration::from_secs(10),
                    self.client.invoke_in_dc(
                        mig.dc_id,
                        &tl::functions::auth::ImportLoginToken { token: mig.token },
                    ),
                )
                .await
                .map_err(|_| anyhow!("ImportLoginToken timed out (10s)"))?
                {
                    Ok(tl::enums::auth::LoginToken::Success(s)) => {
                        self.finalize_qr_authorization(Some(s.authorization)).await;
                        Ok(AuthFlowPollResult {
                            state: "authorized".to_string(),
                            qr_url: None,
                            expires: None,
                            expires_in_sec: None,
                            hint: None,
                            error: None,
                            error_code: None,
                            wait_seconds: None,
                        })
                    }
                    Ok(tl::enums::auth::LoginToken::Token(tok)) => {
                        let encoded =
                            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&tok.token);
                        Ok(AuthFlowPollResult {
                            state: "qr_ready".to_string(),
                            qr_url: Some(format!("tg://login?token={encoded}")),
                            expires: Some(tok.expires),
                            expires_in_sec: Some(compute_expires_in_sec(tok.expires)),
                            hint: None,
                            error: None,
                            error_code: None,
                            wait_seconds: None,
                        })
                    }
                    Ok(tl::enums::auth::LoginToken::MigrateTo(_)) => Ok(AuthFlowPollResult {
                        state: "qr_ready".to_string(),
                        qr_url: None,
                        expires: None,
                        expires_in_sec: None,
                        hint: None,
                        error: Some("Ожидание завершения миграции DC...".to_string()),
                        error_code: None,
                        wait_seconds: None,
                    }),
                    Err(e) if e.is("SESSION_PASSWORD_NEEDED") => {
                        let pt = self.load_password_token().await?;
                        let hint = pt.hint().map(str::to_string);
                        self.pending_password_token = Some(pt);
                        Ok(AuthFlowPollResult {
                            state: "password_required".to_string(),
                            qr_url: None,
                            expires: None,
                            expires_in_sec: None,
                            hint,
                            error: None,
                            error_code: None,
                            wait_seconds: None,
                        })
                    }
                    Err(e) => Err(make_auth_err(&e.to_string())),
                }
            }
            tl::enums::auth::LoginToken::Success(s) => {
                self.finalize_qr_authorization(Some(s.authorization)).await;
                Ok(AuthFlowPollResult {
                    state: "authorized".to_string(),
                    qr_url: None,
                    expires: None,
                    expires_in_sec: None,
                    hint: None,
                    error: None,
                    error_code: None,
                    wait_seconds: None,
                })
            }
        }
    }

    pub async fn request_phone_code(&mut self, phone: &str) -> Result<AuthFlowPollResult> {
        let token = self
            .client
            .request_login_code(phone.trim(), &self.api_hash)
            .await
            .map_err(|e| make_auth_err(&e.to_string()))?;
        self.pending_login_token = Some(token);
        Ok(AuthFlowPollResult {
            state: "code_sent".to_string(),
            qr_url: None,
            expires: None,
            expires_in_sec: None,
            hint: None,
            error: None,
            error_code: None,
            wait_seconds: None,
        })
    }

    pub async fn verify_phone_code(&mut self, code: &str) -> Result<AuthFlowPollResult> {
        let Some(token) = self.pending_login_token.as_ref() else {
            return Err(anyhow::Error::new(AuthRpcError {
                code: Some("NO_PENDING_CODE".to_string()),
                wait_seconds: None,
                message: "Сначала запросите код подтверждения".to_string(),
            }));
        };
        match self.client.sign_in(token, code.trim()).await {
            Ok(_) => {
                self.pending_login_token = None;
                Ok(AuthFlowPollResult {
                    state: "authorized".to_string(),
                    qr_url: None,
                    expires: None,
                    expires_in_sec: None,
                    hint: None,
                    error: None,
                    error_code: None,
                    wait_seconds: None,
                })
            }
            Err(SignInError::PasswordRequired(pw_tok)) => {
                let hint = pw_tok.hint().map(str::to_string);
                self.pending_password_token = Some(pw_tok);
                Ok(AuthFlowPollResult {
                    state: "password_required".to_string(),
                    qr_url: None,
                    expires: None,
                    expires_in_sec: None,
                    hint,
                    error: None,
                    error_code: None,
                    wait_seconds: None,
                })
            }
            Err(SignInError::InvalidCode) => Err(anyhow::Error::new(AuthRpcError {
                code: Some("PHONE_CODE_INVALID".to_string()),
                wait_seconds: None,
                message: "Неверный код подтверждения".to_string(),
            })),
            Err(SignInError::SignUpRequired) => Err(anyhow::Error::new(AuthRpcError {
                code: Some("SIGN_UP_REQUIRED".to_string()),
                wait_seconds: None,
                message: "Аккаунт не зарегистрирован в Telegram".to_string(),
            })),
            Err(e) => {
                let err_str = e.to_string();
                let (code, wait_secs, message) = classify_auth_rpc_error(&err_str);
                if code == Some("PHONE_CODE_EXPIRED") {
                    self.pending_login_token = None;
                }
                Err(anyhow::Error::new(AuthRpcError {
                    code: code.map(str::to_string),
                    wait_seconds: wait_secs,
                    message,
                }))
            }
        }
    }

    pub async fn verify_password(&mut self, password: &str) -> Result<AuthFlowPollResult> {
        // Always discard any cached/consumed srp_id and fetch a fresh account.getPassword token
        // so pauses on the 2FA screen or prior invalid attempts never trigger SRP_ID_INVALID.
        self.pending_password_token = None;
        for attempt in 0..2 {
            let fresh = self
                .load_password_token()
                .await
                .map_err(|e| make_auth_err(&e.to_string()))?;
            match self.client.check_password(fresh, password).await {
                Ok(_) => {
                    self.finalize_qr_authorization(None).await;
                    return Ok(AuthFlowPollResult {
                        state: "authorized".to_string(),
                        qr_url: None,
                        expires: None,
                        expires_in_sec: None,
                        hint: None,
                        error: None,
                        error_code: None,
                        wait_seconds: None,
                    });
                }
                Err(SignInError::InvalidPassword(_)) => {
                    self.pending_password_token = None;
                    return Err(anyhow::Error::new(AuthRpcError {
                        code: Some("PASSWORD_HASH_INVALID".to_string()),
                        wait_seconds: None,
                        message: "Неверный облачный пароль 2FA".to_string(),
                    }));
                }
                Err(e) => {
                    let err_str = e.to_string();
                    if attempt == 0 && is_srp_id_invalid_error(&err_str) {
                        tracing::warn!("auth.checkPassword returned SRP_ID_INVALID, retrying with fresh account.getPassword");
                        continue;
                    }
                    return Err(make_auth_err(&err_str));
                }
            }
        }
        unreachable!("verify_password loop always returns")
    }
}

pub async fn run_collector(config: &DaemonConfig) -> Result<()> {
    tokio::fs::create_dir_all(&config.data_dir).await?;
    tokio::fs::create_dir_all(&config.media_root).await?;

    let vault = Vault::open(&config.db_path, &config.media_root)?;
    let processor = EventProcessor::new(vault, config.max_auto_media_bytes)?;
    let (events_tx, _) = tokio::sync::broadcast::channel(1024);
    let accounts = crate::accounts::AccountManager::load_or_init(&config.data_dir)?;
    let is_locked = processor.settings().privacy.passcode_enabled;
    let state = Arc::new(SharedDaemonState::new(
        processor,
        events_tx,
        crate::ipc::generate_ipc_token(),
        accounts,
        is_locked,
    ));

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        let _ = shutdown_tx.send(true);
    });

    run_collector_shared(config, state, shutdown_rx).await
}

pub async fn run_collector_shared(
    config: &DaemonConfig,
    state: Arc<SharedDaemonState>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<()> {
    let account_gen = state.current_account_generation();
    let active_account_id = {
        let acc = state.lock_accounts();
        acc.active_account().id
    };
    let (session_shutdown_tx, mut session_shutdown_rx) = tokio::sync::watch::channel(false);
    {
        let mut c = state
            .collector_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(prev) = c.replace(session_shutdown_tx.clone()) {
            let _ = prev.send(true);
        }
    }
    struct SessionShutdownGuard {
        tx: tokio::sync::watch::Sender<bool>,
        bridge: Option<tokio::task::JoinHandle<()>>,
    }
    impl Drop for SessionShutdownGuard {
        fn drop(&mut self) {
            let _ = self.tx.send(true);
            if let Some(h) = self.bridge.take() {
                h.abort();
            }
        }
    }
    let mut global_rx_bridge = shutdown_rx.clone();
    let bridge_tx = session_shutdown_tx.clone();
    let bridge_handle = tokio::spawn(async move {
        if *global_rx_bridge.borrow() || global_rx_bridge.changed().await.is_ok() {
            let _ = bridge_tx.send(true);
        }
    });
    let _session_guard = SessionShutdownGuard {
        tx: session_shutdown_tx,
        bridge: Some(bridge_handle),
    };
    let shutdown_rx = &mut session_shutdown_rx;

    tokio::fs::create_dir_all(&config.data_dir).await?;
    tokio::fs::create_dir_all(&config.media_root).await?;

    let session = Arc::new(SqliteSession::open(&config.session_path).await?);
    let mut params = ConnectionParams::default();
    if let Some(proxy_url) = &config.proxy_url {
        params.proxy_url = Some(proxy_url.clone());
    }

    let SenderPool {
        runner,
        updates,
        handle,
    } = SenderPool::with_configuration(Arc::clone(&session), config.api_id, params);
    let client = Client::new(handle);
    let pool_task = tokio::spawn(runner.run());

    struct PoolAbortGuard(Option<tokio::task::JoinHandle<()>>);
    impl Drop for PoolAbortGuard {
        fn drop(&mut self) {
            if let Some(h) = self.0.take() {
                h.abort();
            }
        }
    }
    let mut pool_guard = PoolAbortGuard(Some(pool_task));

    let is_auth = tokio::time::timeout(Duration::from_secs(5), client.is_authorized())
        .await
        .map_err(|_| anyhow!("MTProto is_authorized() timed out (5s)"))??;
    if !is_auth {
        state.session_unauthorized.store(true, Ordering::SeqCst);
        anyhow::bail!("Session is not authorized. Run: cargo run -p tg-daemon -- auth");
    }

    if state.current_account_generation() != account_gen || *shutdown_rx.borrow() {
        return Ok(());
    }
    state.session_unauthorized.store(false, Ordering::SeqCst);
    state.auth_flow_active.store(false, Ordering::SeqCst);

    let (outbound_tx, mut outbound_rx) =
        tokio::sync::mpsc::channel::<crate::outbound::OutboundCommand>(256);

    struct ConnGuard(Arc<SharedDaemonState>);
    impl Drop for ConnGuard {
        fn drop(&mut self) {
            self.0.telegram_connected.store(false, Ordering::SeqCst);
            *self.0.lock_outbound() = None;
            let _ = self
                .0
                .events_tx
                .send(DaemonPushEvent::ConnectionStatusChanged {
                    telegram_connected: false,
                });
        }
    }
    let _guard = ConnGuard(state.clone());

    let me = tokio::time::timeout(Duration::from_secs(6), client.get_me())
        .await
        .map_err(|_| anyhow!("MTProto get_me() timed out (6s)"))??;
    if state.current_account_generation() != account_gen || *shutdown_rx.borrow() {
        return Ok(());
    }
    let me_user_id = match me.id().bot_api_dialog_id() {
        Some(id) => id,
        None => me.raw.id(),
    };
    let full_name = me.full_name();
    let username = me.username().map(|s| s.to_string());
    let phone_masked = me.phone().map(|p| {
        let digits: String = p.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 6 {
            format!("+{} *** {}", &digits[..digits.len().min(2)], &digits[digits.len() - 4..])
        } else {
            format_phone_human(p)
        }
    });
    let is_premium = match &me.raw {
        tl::enums::User::User(u) => u.premium,
        _ => false,
    };
    tracing::info!(
        "Mirage Daemon connected (account_id={}, uid={}, premium={})",
        active_account_id,
        me_user_id,
        is_premium
    );

    // 1. Update profile strictly for this session's account_id (never clobber a newly switched slot)
    let active_slot = {
        let mut accounts_guard = state.lock_accounts();
        if state.current_account_generation() != account_gen {
            return Ok(());
        }
        match accounts_guard.update_account_profile_by_id(
            &active_account_id,
            full_name,
            username,
            phone_masked,
            me_user_id,
            is_premium,
        ) {
            Ok(slot) => Some(slot),
            Err(e) => {
                tracing::warn!("Failed to update account profile in AccountManager: {e}");
                None
            }
        }
    };
    let session_cache_root = {
        let proc = state.lock_processor();
        if state.current_account_generation() != account_gen {
            return Ok(());
        }
        let _ = proc.vault().normalize_saved_messages_outgoing(me_user_id);
        proc.vault().cache_root().to_path_buf()
    };

    let ctx = MtprotoCtx {
        client: client.clone(),
        session: session.clone(),
        state: state.clone(),
        me_user_id,
        peers_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
        no_avatar_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
        doc_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
        recent_gift_peers: Arc::new(std::sync::Mutex::new(Vec::new())),
        avatar_sem: Arc::new(Semaphore::new(AVATAR_CONCURRENCY)),
        media_sem: Arc::new(Semaphore::new(MEDIA_CONCURRENCY)),
        doc_sem: Arc::new(Semaphore::new(DOC_CONCURRENCY)),
        thumb_sem: Arc::new(Semaphore::new(DOC_CONCURRENCY)),
        dc_sems: Arc::new(std::sync::Mutex::new(HashMap::new())),
        inflight_avatars: Arc::new(std::sync::Mutex::new(HashMap::new())),
        inflight_media: Arc::new(std::sync::Mutex::new(HashMap::new())),
        inflight_thumbs: Arc::new(std::sync::Mutex::new(HashMap::new())),
        inflight_docs: Arc::new(std::sync::Mutex::new(HashMap::new())),
        inflight_doc_thumbs: Arc::new(std::sync::Mutex::new(HashMap::new())),
        active_calls: state.active_calls.clone(),
        call_signaling_tx_lock: Arc::new(tokio::sync::Mutex::new(())),
        peer_photo_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
        story_media_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
        bg_emojis_cache: Arc::new(tokio::sync::Mutex::new(None)),
        refreshed_sticker_sets: Arc::new(std::sync::Mutex::new(HashMap::new())),
        account_gen,
        cache_root: session_cache_root,
    };

    if let Ok(Some(self_ref)) = me.to_ref().await {
        ctx.cache_peer(me_user_id, self_ref);
    }

    // 1b. Fetch official Telegram peer profile & name color palettes
    let colors_client = client.clone();
    let mut colors_shutdown = shutdown_rx.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = colors_shutdown.changed() => {}
            _ = async {
                if let Ok(tl::enums::help::PeerColors::Colors(pc)) = colors_client
                    .invoke(&tl::functions::help::GetPeerProfileColors { hash: 0 })
                    .await
                {
                    cache_official_profile_colors(&pc.colors);
                    tracing::info!(
                        "Loaded {} official Telegram peer profile color palettes",
                        pc.colors.len()
                    );
                }
                if let Ok(tl::enums::help::PeerColors::Colors(nc)) = colors_client
                    .invoke(&tl::functions::help::GetPeerColors { hash: 0 })
                    .await
                {
                    cache_official_name_colors(&nc.colors);
                    tracing::info!(
                        "Loaded {} official Telegram peer name color palettes",
                        nc.colors.len()
                    );
                }
            } => {}
        }
    });

    // 1c. Pre-warm real Telegram Stickers, Featured Premium Emojis & Saved/Trending GIFs into SQLite
    let sticker_warm_ctx = ctx.clone();
    let mut sticker_shutdown = shutdown_rx.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = sticker_shutdown.changed() => {}
            _ = async {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                let fresh = {
                    let proc = sticker_warm_ctx.state.lock_processor();
                    proc.vault()
                        .get_sticker_catalog_cache()
                        .ok()
                        .flatten()
                        .is_some_and(|(json, ts)| json.len() > 80 && unix_now().saturating_sub(ts) < 900)
                };
                if !fresh {
                    let _ = fetch_and_cache_sticker_catalog(&sticker_warm_ctx).await;
                }
            } => {}
        }
    });

    // 2. Sync dialog folders FIRST (bounded timeout + session cancel so VPN flap never hangs)
    let mut fetched_folders = Vec::new();
    let folders_rpc = tokio::select! {
        _ = shutdown_rx.changed() => return Ok(()),
        res = tokio::time::timeout(
            Duration::from_secs(6),
            client.invoke(&tl::functions::messages::GetDialogFilters {}),
        ) => res,
    };
    match folders_rpc {
        Ok(Ok(tl::enums::messages::DialogFilters::Filters(df))) => {
            fetched_folders = extract_tl_dialog_folders(df.filters, me_user_id);
            if ctx.is_current_epoch() {
                let mut proc = state.lock_processor();
                if ctx.is_current_epoch() {
                    if let Err(e) = proc.vault_mut().replace_folders(&fetched_folders) {
                        tracing::warn!("Failed to replace dialog folders on startup: {e}");
                    }
                }
            }
            tracing::info!(
                "Initial sync: {} dialog folders registered & tags recomputed",
                fetched_folders.len()
            );
        }
        Ok(Err(e)) => {
            tracing::warn!("Could not fetch dialog filters on start: {e}");
        }
        Err(_) => {
            tracing::warn!("GetDialogFilters timed out (6s) on startup; continuing");
        }
    }

    // 3. Sync first batch of dialogs quickly then stream ALL remaining dialogs in background
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let sync_ctx = ctx.clone();
    let sync_shutdown = shutdown_rx.clone();
    tokio::spawn(async move {
        sync_all_dialogs_background(sync_ctx, Some(ready_tx), sync_shutdown).await;
    });
    let _ = tokio::time::timeout(Duration::from_secs(4), ready_rx).await;

    // 3b. Prewarm official AvailableReactions (.tgs center + around animations) in background
    let rx_ctx = ctx.clone();
    let mut rx_shutdown = shutdown_rx.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = rx_shutdown.changed() => {}
            _ = async {
                let should_fetch = {
                    let proc = rx_ctx.state.lock_processor();
                    match proc.vault().get_available_reactions() {
                        Ok(Some((_h, list, ts))) if !list.is_empty() && unix_now().saturating_sub(ts) < 21_600 => None,
                        Ok(Some((h, _, _))) => Some(h),
                        _ => Some(0),
                    }
                };
                if let Some(hash) = should_fetch {
                    let _ = fetch_and_cache_available_reactions(&rx_ctx, hash).await;
                }
            } => {}
        }
    });

    // 4. Broadcast initial state update events to immediately refresh UI
    if ctx.is_current_epoch() {
        if let Some(slot) = active_slot {
            let _ = state.events_tx.send(DaemonPushEvent::AccountSwitched(slot));
        }
        if !fetched_folders.is_empty() {
            let _ = state
                .events_tx
                .send(DaemonPushEvent::FoldersUpdated(fetched_folders));
        }
    }

    // 5. Stream real-time updates: per-account catch_up (cold boot false, reconnect for same account true)
    let should_catch_up = {
        let mut set = state
            .connected_accounts
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        !set.insert(active_account_id.clone())
    };
    let mut updates_stream = tokio::time::timeout(
        Duration::from_secs(8),
        client.stream_updates(updates, UpdatesConfiguration { catch_up: should_catch_up }),
    )
    .await
    .map_err(|_| anyhow!("MTProto stream_updates() timed out (8s)"))?
    .map_err(|e| anyhow!("{e}"))?;
    let _ = tokio::time::timeout(Duration::from_secs(5), updates_stream.sync_update_state()).await;

    if !ctx.is_current_epoch() || *shutdown_rx.borrow() {
        return Ok(());
    }
    // Publish outbound_tx and telegram_connected ONLY once updates_stream is ready
    // so IPC handlers never block on a full channel during startup RPCs.
    *state.lock_outbound() = Some(outbound_tx);
    state.telegram_connected.store(true, Ordering::SeqCst);
    state.outbound_ready_notify.notify_waiters();
    let _ = state
        .events_tx
        .send(DaemonPushEvent::ConnectionStatusChanged {
            telegram_connected: true,
        });

    let mut pts_sync_interval = tokio::time::interval(Duration::from_secs(30));
    pts_sync_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    pts_sync_interval.tick().await;
    let mut heartbeat_interval = tokio::time::interval(Duration::from_secs(15));
    heartbeat_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    heartbeat_interval.tick().await;
    let mut ping_seq: i64 = 1;
    let mut dirty_updates_state = false;
    let mut consecutive_update_errors: u32 = 0;

    tracing::info!("Mirage Daemon listening for updates (catch_up={should_catch_up}).");

    loop {
        tokio::select! {
            changed = shutdown_rx.changed() => {
                if changed.is_ok() && *shutdown_rx.borrow() {
                    tracing::info!("Shutdown signal received, stopping collector gracefully...");
                    let _ = tokio::time::timeout(Duration::from_secs(3), updates_stream.sync_update_state()).await;
                    break;
                }
            }
            pool_res = async {
                match pool_guard.0.as_mut() {
                    Some(h) => h.await,
                    None => std::future::pending().await,
                }
            } => {
                pool_guard.0 = None;
                tracing::warn!("MTProto SenderPool exited ({:?}), breaking for clean reconnect", pool_res);
                let _ = tokio::time::timeout(Duration::from_secs(2), updates_stream.sync_update_state()).await;
                return Err(anyhow!("MTProto SenderPool exited"));
            }
            _ = heartbeat_interval.tick() => {
                ping_seq = ping_seq.wrapping_add(1);
                let ping_res = tokio::time::timeout(
                    Duration::from_secs(5),
                    client.invoke(&tl::functions::Ping { ping_id: ping_seq }),
                )
                .await;
                match ping_res {
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) => {
                        tracing::warn!("MTProto heartbeat ping failed ({e}); triggering reconnect");
                        return Err(anyhow!("MTProto heartbeat ping failed: {e}"));
                    }
                    Err(_) => {
                        tracing::warn!("MTProto heartbeat ping timed out (10s, VPN/network drop); triggering reconnect");
                        return Err(anyhow!("MTProto heartbeat ping timed out"));
                    }
                }
            }
            _ = pts_sync_interval.tick() => {
                if dirty_updates_state {
                    let _ = tokio::time::timeout(Duration::from_secs(3), updates_stream.sync_update_state()).await;
                    dirty_updates_state = false;
                }
                let mut reg = ctx.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                reg.prune_stale(unix_now(), 90);
                ctx.state.set_has_active_calls(!reg.is_empty());
            }
            update_res = updates_stream.next() => {
                let update = match update_res {
                    Ok(u) => {
                        consecutive_update_errors = 0;
                        dirty_updates_state = true;
                        u
                    }
                    Err(grammers_client::InvocationError::Dropped(reason)) => {
                        tracing::warn!("MTProto updates stream dropped ({reason}); reconnecting");
                        return Err(anyhow!("MTProto updates stream dropped: {reason}"));
                    }
                    Err(e) => {
                        let err_str = e.to_string();
                        if err_str.contains("AUTH_KEY_UNREGISTERED")
                            || err_str.contains("SESSION_REVOKED")
                            || err_str.contains("USER_DEACTIVATED")
                        {
                            tracing::error!(error = %err_str, "Session revoked/deactivated; switching to auth required");
                            state.session_unauthorized.store(true, Ordering::SeqCst);
                            state.refresh_auth_flags();
                            let _ = state.events_tx.send(DaemonPushEvent::AuthStateChanged {
                                needs_auth: true,
                                has_api_credentials: state
                                    .has_api_credentials_cached
                                    .load(Ordering::Relaxed),
                            });
                            break;
                        }
                        if let Some(wait_s) = extract_flood_wait_secs(&err_str) {
                            tracing::warn!("Updates stream FLOOD_WAIT_{wait_s}s; sleeping");
                            tokio::time::sleep(Duration::from_secs(wait_s.clamp(1, 30))).await;
                            continue;
                        }
                        consecutive_update_errors += 1;
                        tracing::warn!("Error receiving update from Telegram (#{consecutive_update_errors}): {e}");
                        if consecutive_update_errors >= 3 {
                            tracing::warn!("Too many consecutive update errors; breaking for reconnect");
                            return Err(anyhow!("Too many consecutive update errors: {err_str}"));
                        }
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        continue;
                    }
                };

                match update {
                    Update::NewMessage(message) => {
                        handle_new_message(&ctx, &message).await;
                    }
                    Update::MessageEdited(message) => {
                        handle_message_edited(&state, &message);
                    }
                    Update::MessageDeleted(del) => {
                        handle_message_deleted(&state, &del);
                    }
                    Update::Raw(raw) => {
                        handle_raw_update(&ctx, &raw.raw);
                    }
                    _ => {}
                }
            }
            cmd_opt = outbound_rx.recv() => {
                match cmd_opt {
                    Some(cmd) => {
                        if matches!(cmd, crate::outbound::OutboundCommand::Reconnect) {
                            tracing::info!("Collector reconnect requested.");
                            let _ = tokio::time::timeout(Duration::from_secs(2), updates_stream.sync_update_state()).await;
                            break;
                        }
                        if let crate::outbound::OutboundCommand::LogOut { reply } = cmd {
                            tracing::info!("Collector logout requested.");
                            let res = tokio::time::timeout(
                                Duration::from_secs(8),
                                client.invoke(&tl::functions::auth::LogOut {}),
                            )
                            .await
                            .map_err(|_| anyhow!("auth::LogOut timed out"))
                            .and_then(|r| r.map(|_| true).map_err(|e| anyhow!("auth::LogOut failed: {e}")));
                            let _ = reply.send(res);
                            client.disconnect();
                            break;
                        }
                        handle_outbound_command(&ctx, cmd).await;
                    }
                    None => {
                        // All outbound_tx senders were dropped (e.g. logout timeout); exit cleanly instead of busy-spinning!
                        tracing::info!("Outbound command channel closed; stopping collector loop.");
                        break;
                    }
                }
            }
        }
    }

    Ok(())
}

fn cache_message_documents(ctx: &MtprotoCtx, message: &grammers_client::message::Message) {
    let Some(media) = message.media() else {
        return;
    };
    match media {
        Media::Document(doc) => {
            if let Some(tl::enums::Document::Document(d)) = doc.raw.document {
                ctx.cache_document(d);
            }
        }
        Media::Sticker(st) => {
            if let Some(tl::enums::Document::Document(d)) = st.document.raw.document {
                ctx.cache_document(d);
            }
        }
        Media::WebPage(wp) => {
            if let tl::enums::WebPage::Page(p) = wp.raw.webpage {
                if let Some(tl::enums::Document::Document(d)) = p.document {
                    ctx.cache_document(d);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn normalize_self_message_outgoing(rec: &mut MessageRecord, me_user_id: i64) {
    if me_user_id != 0 && (rec.chat_id == me_user_id || rec.sender_id == Some(me_user_id)) {
        rec.is_outgoing = true;
    }
}

pub(crate) fn is_stale_historical_update(
    existing_last_msg_id: Option<i64>,
    incoming_msg_id: i64,
) -> bool {
    matches!(existing_last_msg_id, Some(last_id) if last_id > 0 && incoming_msg_id <= last_id)
}

async fn handle_new_message(ctx: &MtprotoCtx, message: &Message) {
    cache_message_documents(ctx, message);
    if let Some(sender) = message.sender() {
        if let Ok(Some(sref)) = sender.to_ref().await {
            if let Some(sid) = sender.id().bot_api_dialog_id() {
                ctx.cache_peer(sid, sref);
            }
        }
    }

    let mut msg_record = grammers_message_to_record(message);
    normalize_self_message_outgoing(&mut msg_record, ctx.me_user_id);
    let chat_id = msg_record.chat_id;
    let message_id = msg_record.message_id;

    if chat_id != 0 && ctx.get_cached_peer(chat_id).is_none() {
        if let Some(peer) = message.peer() {
            if let Ok(Some(pref)) = peer.to_ref().await {
                ctx.cache_peer(chat_id, pref);
            }
        }
    }

    let (prev_last_msg_id, existing_chat) = {
        let mut proc = ctx.state.lock_processor();
        let before = proc.vault().get_chat(chat_id).ok().flatten();
        let prev_last = before.as_ref().and_then(|c| c.last_message_id);
        if let Err(e) = proc.handle_event(IncomingEvent::NewMessage(msg_record.clone())) {
            tracing::error!("Failed to record new message {message_id}: {e}");
        }
        let after = proc.vault().get_chat(chat_id).ok().flatten();
        (prev_last, after)
    };

    // Guard against replayed/out-of-order historical updates: persist silently in SQLite,
    // NEVER bump unread_count, emit live NewMessage SSE, or auto-download media for old IDs!
    if is_stale_historical_update(prev_last_msg_id, message_id) {
        return;
    }

    if existing_chat.is_none() && chat_id != 0 {
        let peer_opt = message.peer();
        let chat_type = peer_opt.map(peer_chat_type).unwrap_or(ChatType::Private);
        let is_saved = chat_id == ctx.me_user_id;
        let auto_muted = {
            let proc = ctx.state.lock_processor();
            is_saved || proc.settings().advanced.should_mute_new_chat(chat_type)
        };
        let new_chat = ChatRecord {
            chat_id,
            chat_type,
            title: if is_saved {
                "Избранное".to_string()
            } else {
                peer_opt
                    .and_then(|p| p.name())
                    .or(msg_record.sender_name.as_deref())
                    .unwrap_or("Unknown")
                    .to_string()
            },
            username: peer_opt.and_then(|p| p.username()).map(|s| s.to_string()),
            unread_count: if msg_record.is_outgoing || is_saved { 0 } else { 1 },
            last_message_id: Some(message_id),
            updated_at: msg_record.sent_at,
            last_message_preview: build_chat_preview(&msg_record),
            last_message_date: Some(msg_record.sent_at),
            last_message_outgoing: msg_record.is_outgoing,
            last_message_sender: if matches!(chat_type, ChatType::Group | ChatType::Supergroup) {
                msg_record.sender_name.clone()
            } else {
                None
            },
            is_muted: auto_muted,
            can_send_messages: !matches!(chat_type, ChatType::Channel),
            ..Default::default()
        };
        {
            let mut proc = ctx.state.lock_processor();
            let _ = proc.handle_event(IncomingEvent::ChatUpsert(new_chat.clone()));
        }
        let _ = ctx
            .state
            .events_tx
            .send(DaemonPushEvent::ChatUpdated(new_chat));
    } else if let Some(mut chat) = existing_chat {
        if !msg_record.is_outgoing && chat_id != ctx.me_user_id {
            let next_unread = {
                let proc = ctx.state.lock_processor();
                proc.vault()
                    .increment_unread_count(chat_id)
                    .unwrap_or(chat.unread_count + 1)
            };
            chat.unread_count = next_unread;
        }
        let _ = ctx
            .state
            .events_tx
            .send(DaemonPushEvent::ChatUpdated(chat.clone()));
    }

    let _ = ctx
        .state
        .events_tx
        .send(DaemonPushEvent::NewMessage(msg_record));

    if let Some(media) = message.media() {
        if matches!(media, Media::Photo(_) | Media::Sticker(_) | Media::Document(_)) {
            let info = inspect_media(&media, chat_id, message_id);
            let allowed = {
                let proc = ctx.state.lock_processor();
                let s = proc.settings();
                let est_size = info.size_bytes.unwrap_or(0) as u64;
                let chat_type = proc
                    .vault()
                    .get_chat(chat_id)
                    .ok()
                    .flatten()
                    .map(|c| c.chat_type)
                    .unwrap_or(ChatType::Private);
                let auto_dl_ok = info.is_ttl
                    || match chat_type {
                        ChatType::Private => s.advanced.auto_download_private,
                        ChatType::Group | ChatType::Supergroup => s.advanced.auto_download_groups,
                        ChatType::Channel => s.advanced.auto_download_channels,
                    };
                let already_cached = proc
                    .vault()
                    .find_cached_message_media_file(chat_id, message_id)
                    .is_some();
                auto_dl_ok
                    && !already_cached
                    && GhostPolicy::should_auto_save_media(
                        s,
                        est_size,
                        info.is_ttl,
                        proc.max_auto_media_bytes(),
                    )
            };
            if allowed {
                let bg_ctx = ctx.clone();
                tokio::spawn(async move {
                    let _permit = match bg_ctx.media_sem.acquire().await {
                        Ok(p) => p,
                        Err(_) => return,
                    };
                    let target_path = {
                        let proc = bg_ctx.state.lock_processor();
                        proc.vault().cache_message_media_path(
                            chat_id,
                            message_id,
                            info.kind,
                            Some(&info.file_name),
                            Some(&info.mime_type),
                        )
                    };
                    if let Some(parent) = target_path.parent() {
                        let _ = tokio::fs::create_dir_all(parent).await;
                    }
                    let tmp_path = target_path
                        .with_extension(format!("tmp_{}", uuid::Uuid::new_v4().simple()));
                    if bg_ctx
                        .client
                        .download_media(&media, &tmp_path)
                        .await
                        .is_err()
                    {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return;
                    }
                    if tokio::fs::rename(&tmp_path, &target_path).await.is_err() {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return;
                    }
                    let size_bytes = tokio::fs::metadata(&target_path)
                        .await
                        .map(|m| m.len() as i64)
                        .unwrap_or(0);
                    if size_bytes == 0 {
                        return;
                    }
                    let saved = {
                        let proc = bg_ctx.state.lock_processor();
                        proc.vault()
                            .register_existing_media(
                                chat_id,
                                message_id,
                                info.kind,
                                &target_path,
                                Some(&info.file_name),
                                Some(&info.mime_type),
                                info.is_ttl,
                                unix_now(),
                                size_bytes,
                            )
                            .ok()
                    };
                    if let Some(rec) = saved {
                        let _ = bg_ctx.state.events_tx.send(DaemonPushEvent::MediaSaved(rec));
                    }
                });
            }
        }
    }
}

fn handle_message_edited(state: &Arc<SharedDaemonState>, message: &Message) {
    let chat_id = message.peer_id().bot_api_dialog_id().unwrap_or(0);
    let message_id = message.id() as i64;
    let new_text = message.text().to_string();
    let edited_at = message
        .edit_date()
        .map(|d| d.as_second())
        .unwrap_or_else(|| message.date().as_second());

    let edit_event = {
        let mut proc = state.lock_processor();
        match proc.handle_event(IncomingEvent::MessageEdited {
            chat_id,
            message_id,
            new_text: new_text.clone(),
            edited_at,
        }) {
            Ok(ProcessOutcome::EditRecorded { changed, .. }) => {
                if changed {
                    tracing::info!("[EDIT-HISTORY] Recorded edit for message {}", message_id);
                    Some(DaemonPushEvent::MessageEdited {
                        chat_id,
                        message_id,
                        new_text,
                        edited_at,
                    })
                } else {
                    None
                }
            }
            Ok(ProcessOutcome::SkippedByPolicy(reason)) => {
                tracing::debug!("Edit recording skipped by policy: {reason}");
                None
            }
            Err(e) => {
                tracing::error!("Failed to record message edit: {e}");
                None
            }
            _ => None,
        }
    };
    if let Some(ev) = edit_event {
        let _ = state.events_tx.send(ev);
    }
}

fn map_deleted_channel_dialog_id(raw_channel_id: Option<i64>) -> Option<i64> {
    raw_channel_id.and_then(|cid| PeerId::channel(cid).and_then(|id| id.bot_api_dialog_id()))
}

fn handle_message_deleted(state: &Arc<SharedDaemonState>, del: &MessageDeletion) {
    let channel_id = map_deleted_channel_dialog_id(del.channel_id());
    let message_ids: Vec<i64> = del.messages().iter().map(|&id| id as i64).collect();
    let deleted_at = unix_now();

    let del_event = {
        let mut proc = state.lock_processor();
        match proc.handle_event(IncomingEvent::MessagesDeleted {
            chat_id: channel_id,
            message_ids: message_ids.clone(),
            deleted_at,
        }) {
            Ok(ProcessOutcome::DeletionMarked { count }) => {
                if count > 0 {
                    tracing::info!("[ANTI-DELETE] Saved {} deleted message(s)", count);
                    Some(DaemonPushEvent::MessagesDeleted {
                        chat_id: channel_id,
                        message_ids,
                        deleted_at,
                        hard_delete: false,
                    })
                } else {
                    None
                }
            }
            Ok(ProcessOutcome::HardDeleted { count }) => {
                if count > 0 {
                    Some(DaemonPushEvent::MessagesDeleted {
                        chat_id: channel_id,
                        message_ids,
                        deleted_at,
                        hard_delete: true,
                    })
                } else {
                    None
                }
            }
            Ok(ProcessOutcome::SkippedByPolicy(reason)) => {
                tracing::debug!("Deletion handling skipped by policy: {reason}");
                None
            }
            Err(e) => {
                tracing::error!("Failed to process message deletion: {e}");
                None
            }
            _ => None,
        }
    };
    if let Some(ev) = del_event {
        let _ = state.events_tx.send(ev);
    }
}

fn handle_raw_update(ctx: &MtprotoCtx, raw: &tl::enums::Update) {
    let state = &ctx.state;
    match raw {
        tl::enums::Update::FolderPeers(u) => {
            for fp_enum in &u.folder_peers {
                let tl::enums::FolderPeer::Peer(fp) = fp_enum;
                if let Some(chat_id) = tl_peer_to_chat_id(&fp.peer) {
                    let archived = fp.folder_id == 1;
                    let updated = {
                        let proc = state.lock_processor();
                        let _ = proc.vault().update_chat_archived(chat_id, archived);
                        proc.vault().get_chat(chat_id).ok().flatten()
                    };
                    if let Some(ch) = updated {
                        let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                    }
                }
            }
        }
        tl::enums::Update::DialogPinned(u) => {
            if let tl::enums::DialogPeer::Peer(dp) = &u.peer {
                if let Some(chat_id) = tl_peer_to_chat_id(&dp.peer) {
                    let updated = {
                        let proc = state.lock_processor();
                        let _ = proc.vault().update_chat_pinned(chat_id, u.pinned);
                        proc.vault().get_chat(chat_id).ok().flatten()
                    };
                    if let Some(ch) = updated {
                        let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                    }
                }
            }
        }
        tl::enums::Update::MessageReactions(u) => {
            if let Some(chat_id) = tl_peer_to_chat_id(&u.peer) {
                let message_id = u.msg_id as i64;
                let reactions = parse_tl_reactions(Some(&u.reactions));
                {
                    let proc = state.lock_processor();
                    let _ = proc
                        .vault()
                        .update_message_reactions(chat_id, message_id, &reactions);
                }
                let _ = state.events_tx.send(DaemonPushEvent::MessageReactionsUpdated {
                    chat_id,
                    message_id,
                    reactions,
                });
            }
        }
        tl::enums::Update::PinnedMessages(u) => {
            if let Some(chat_id) = tl_peer_to_chat_id(&u.peer) {
                if let Some(&mid) = u.messages.first() {
                    let _ = state.events_tx.send(DaemonPushEvent::MessagePinned {
                        chat_id,
                        message_id: mid as i64,
                        unpinned: !u.pinned,
                    });
                }
            }
        }
        tl::enums::Update::PinnedChannelMessages(u) => {
            if let Some(chat_id) =
                PeerId::channel(u.channel_id).and_then(|id| id.bot_api_dialog_id())
            {
                if let Some(&mid) = u.messages.first() {
                    let _ = state.events_tx.send(DaemonPushEvent::MessagePinned {
                        chat_id,
                        message_id: mid as i64,
                        unpinned: !u.pinned,
                    });
                }
            }
        }
        tl::enums::Update::UserStatus(u) => {
            if let Some(chat_id) = PeerId::user(u.user_id).and_then(|id| id.bot_api_dialog_id()) {
                if chat_id != ctx.me_user_id && !is_service_peer_id(chat_id) {
                    let now = unix_now();
                    let status_opt = Some(u.status.clone());
                    let (_, is_online) = format_user_status(&status_opt, now);
                    let status_text = format_last_seen_detailed(&status_opt, now);
                    let (was_online_at, online_expires_at) = extract_user_status_timestamps(&status_opt);
                    {
                        let proc = state.lock_processor();
                        let _ = proc.vault().update_user_status_meta_with_ts(
                            chat_id,
                            is_online,
                            Some(&status_text),
                            was_online_at,
                            online_expires_at,
                        );
                    }
                    let _ = state.events_tx.send(DaemonPushEvent::UserStatusUpdated {
                        user_id: chat_id,
                        is_online,
                        status_text,
                        was_online_at,
                        online_expires_at,
                    });
                }
            }
        }
        tl::enums::Update::UserTyping(u) => {
            if let Some(chat_id) = PeerId::user(u.user_id).and_then(|id| id.bot_api_dialog_id()) {
                let action_label = describe_send_action(&u.action).map(|s| s.to_string());
                let _ = state.events_tx.send(DaemonPushEvent::PeerTyping {
                    chat_id,
                    sender_name: None,
                    action_label,
                });
            }
        }
        tl::enums::Update::ChatUserTyping(u) => {
            if let Some(chat_id) = PeerId::chat(u.chat_id).and_then(|id| id.bot_api_dialog_id()) {
                let sender_name = tl_peer_to_chat_id(&u.from_id).and_then(|sid| {
                    let proc = state.lock_processor();
                    proc.vault().get_chat(sid).ok().flatten().map(|c| c.title)
                });
                let action_label = describe_send_action(&u.action).map(|s| s.to_string());
                let _ = state.events_tx.send(DaemonPushEvent::PeerTyping {
                    chat_id,
                    sender_name,
                    action_label,
                });
            }
        }
        tl::enums::Update::ChannelUserTyping(u) => {
            if let Some(chat_id) =
                PeerId::channel(u.channel_id).and_then(|id| id.bot_api_dialog_id())
            {
                let sender_name = tl_peer_to_chat_id(&u.from_id).and_then(|sid| {
                    let proc = state.lock_processor();
                    proc.vault().get_chat(sid).ok().flatten().map(|c| c.title)
                });
                let action_label = describe_send_action(&u.action).map(|s| s.to_string());
                let _ = state.events_tx.send(DaemonPushEvent::PeerTyping {
                    chat_id,
                    sender_name,
                    action_label,
                });
            }
        }
        tl::enums::Update::User(u) => {
            if let Some(chat_id) = PeerId::user(u.user_id).and_then(|id| id.bot_api_dialog_id()) {
                static PHOTO_SYNC_SEM: std::sync::OnceLock<Arc<tokio::sync::Semaphore>> =
                    std::sync::OnceLock::new();
                let sem = PHOTO_SYNC_SEM
                    .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(4)));
                if let Ok(permit) = Arc::clone(sem).try_acquire_owned() {
                    let c = ctx.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _ = tokio::time::timeout(Duration::from_secs(6), async {
                            if let Some(pref) = resolve_peer_ref(&c, chat_id).await {
                                if let Ok(peer) = c.client.resolve_peer(pref).await {
                                    let (photo_id, stripped, _) = extract_peer_photo_meta(&peer);
                                    sync_peer_photo_meta(&c, chat_id, photo_id, stripped.as_deref());
                                }
                            }
                        })
                        .await;
                    });
                }
            }
        }
        tl::enums::Update::Channel(ch) => {
            if let Some(chat_id) = PeerId::channel(ch.channel_id).and_then(|id| id.bot_api_dialog_id()) {
                static CH_PHOTO_SYNC_SEM: std::sync::OnceLock<Arc<tokio::sync::Semaphore>> =
                    std::sync::OnceLock::new();
                let sem = CH_PHOTO_SYNC_SEM
                    .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(4)));
                if let Ok(permit) = Arc::clone(sem).try_acquire_owned() {
                    let c = ctx.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _ = tokio::time::timeout(Duration::from_secs(6), async {
                            if let Some(pref) = resolve_peer_ref(&c, chat_id).await {
                                if let Ok(peer) = c.client.resolve_peer(pref).await {
                                    let (photo_id, stripped, _) = extract_peer_photo_meta(&peer);
                                    sync_peer_photo_meta(&c, chat_id, photo_id, stripped.as_deref());
                                }
                            }
                        })
                        .await;
                    });
                }
            }
        }
        tl::enums::Update::Chat(c) => {
            if let Some(chat_id) = PeerId::chat(c.chat_id).and_then(|id| id.bot_api_dialog_id()) {
                static CHAT_PHOTO_SYNC_SEM: std::sync::OnceLock<Arc<tokio::sync::Semaphore>> =
                    std::sync::OnceLock::new();
                let sem = CHAT_PHOTO_SYNC_SEM
                    .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(4)));
                if let Ok(permit) = Arc::clone(sem).try_acquire_owned() {
                    let cx = ctx.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _ = tokio::time::timeout(Duration::from_secs(6), async {
                            if let Some(pref) = resolve_peer_ref(&cx, chat_id).await {
                                if let Ok(peer) = cx.client.resolve_peer(pref).await {
                                    let (photo_id, stripped, _) = extract_peer_photo_meta(&peer);
                                    sync_peer_photo_meta(&cx, chat_id, photo_id, stripped.as_deref());
                                }
                            }
                        })
                        .await;
                    });
                }
            }
        }
        tl::enums::Update::ReadHistoryInbox(u) => {
            if let Some(chat_id) = tl_peer_to_chat_id(&u.peer) {
                let updated = {
                    let proc = state.lock_processor();
                    proc.vault()
                        .update_chat_read_inbox(chat_id, u.max_id as i64, Some(u.still_unread_count))
                        .ok()
                        .flatten()
                };
                if let Some(ch) = updated {
                    let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                }
            }
        }
        tl::enums::Update::ReadChannelInbox(u) => {
            if let Some(chat_id) =
                PeerId::channel(u.channel_id).and_then(|id| id.bot_api_dialog_id())
            {
                let updated = {
                    let proc = state.lock_processor();
                    proc.vault()
                        .update_chat_read_inbox(chat_id, u.max_id as i64, Some(u.still_unread_count))
                        .ok()
                        .flatten()
                };
                if let Some(ch) = updated {
                    let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                }
            }
        }
        tl::enums::Update::ReadMessagesContents(u) => {
            let ids: Vec<i64> = u.messages.iter().map(|&id| id as i64).collect();
            if !ids.is_empty() {
                let affected = {
                    let proc = state.lock_processor();
                    proc.vault()
                        .mark_messages_contents_read(None, &ids)
                        .unwrap_or_default()
                };
                if affected.is_empty() {
                    let _ = state.events_tx.send(DaemonPushEvent::MessagesContentsRead {
                        chat_id: None,
                        chat_id_str: None,
                        message_ids: ids,
                    });
                } else {
                    let mut by_chat: HashMap<i64, Vec<i64>> = HashMap::new();
                    for (cid, mid) in affected {
                        by_chat.entry(cid).or_default().push(mid);
                    }
                    for (cid, mids) in by_chat {
                        let _ = state.events_tx.send(DaemonPushEvent::MessagesContentsRead {
                            chat_id: Some(cid),
                            chat_id_str: Some(cid.to_string()),
                            message_ids: mids,
                        });
                    }
                }
            }
        }
        tl::enums::Update::ChannelReadMessagesContents(u) => {
            let ids: Vec<i64> = u.messages.iter().map(|&id| id as i64).collect();
            if !ids.is_empty() {
                let chat_id = PeerId::channel(u.channel_id).and_then(|id| id.bot_api_dialog_id());
                if let Some(cid) = chat_id {
                    let proc = state.lock_processor();
                    let _ = proc.vault().mark_messages_contents_read(Some(cid), &ids);
                }
                let _ = state.events_tx.send(DaemonPushEvent::MessagesContentsRead {
                    chat_id,
                    chat_id_str: chat_id.map(|c| c.to_string()),
                    message_ids: ids,
                });
            }
        }
        tl::enums::Update::ReadHistoryOutbox(u) => {
            if let Some(chat_id) = tl_peer_to_chat_id(&u.peer) {
                let updated = {
                    let proc = state.lock_processor();
                    proc.vault()
                        .update_chat_read_outbox(chat_id, u.max_id as i64)
                        .ok()
                        .flatten()
                };
                if let Some(ch) = updated {
                    let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                }
            }
        }
        tl::enums::Update::ReadChannelOutbox(u) => {
            if let Some(chat_id) =
                PeerId::channel(u.channel_id).and_then(|id| id.bot_api_dialog_id())
            {
                let updated = {
                    let proc = state.lock_processor();
                    proc.vault()
                        .update_chat_read_outbox(chat_id, u.max_id as i64)
                        .ok()
                        .flatten()
                };
                if let Some(ch) = updated {
                    let _ = state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                }
            }
        }
        tl::enums::Update::PhoneCall(u) => {
            handle_phone_call_update(ctx, &u.phone_call);
        }
        tl::enums::Update::PhoneCallSignalingData(u) => {
            use base64::Engine;
            let (decoded_batch, ack_job) = {
                let mut reg = ctx.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(st) = reg.get_mut(u.phone_call_id) {
                    if let Some(key) = st.shared_key {
                        match crate::calls::decrypt_signaling_messages(&key, st.is_outgoing, &u.data)
                        {
                            Ok(batch) => {
                                let msgs = batch.messages;
                                let acks = batch.acks_needed;
                                let mut out = Vec::new();
                                for (seq, plain) in msgs {
                                    let preview: String = String::from_utf8_lossy(&plain)
                                        .chars()
                                        .take(420)
                                        .collect();
                                    crate::calls::append_call_diag(&format!(
                                        "RX signaling call={} is_outgoing={} raw_len={} seq={} plain_len={} json={}",
                                        u.phone_call_id,
                                        st.is_outgoing,
                                        u.data.len(),
                                        seq,
                                        plain.len(),
                                        preview
                                    ));
                                    if st.register_rx_seq(seq) {
                                        out.push(plain);
                                    }
                                }
                                let ack_pkt = if !acks.is_empty() {
                                    let ack_counter = st.seq_out;
                                    st.seq_out = st.seq_out.wrapping_add(1).max(1);
                                    let wire = crate::calls::encrypt_signaling_ack(
                                        &key,
                                        st.is_outgoing,
                                        ack_counter,
                                        &acks,
                                    );
                                    Some((st.access_hash, wire))
                                } else {
                                    None
                                };
                                (out, ack_pkt)
                            }
                            Err(e) => {
                                crate::calls::append_call_diag(&format!(
                                    "RX signaling DECRYPT_ERR call={} is_outgoing={} raw_len={} err={}",
                                    u.phone_call_id,
                                    st.is_outgoing,
                                    u.data.len(),
                                    e
                                ));
                                tracing::warn!(
                                    call_id = u.phone_call_id,
                                    error = %e,
                                    "Failed to decrypt incoming call signaling packet"
                                );
                                (Vec::new(), None)
                            }
                        }
                    } else {
                        crate::calls::append_call_diag(&format!(
                            "RX signaling QUEUED (no shared_key yet) call={} raw_len={}",
                            u.phone_call_id,
                            u.data.len()
                        ));
                        if st.pending_rx_signaling.len() < 64 {
                            st.pending_rx_signaling.push(u.data.clone());
                        }
                        (Vec::new(), None)
                    }
                } else {
                    crate::calls::append_call_diag(&format!(
                        "RX signaling DROPPED (unknown call_id={}) raw_len={}",
                        u.phone_call_id,
                        u.data.len()
                    ));
                    (Vec::new(), None)
                }
            };
            if let Some((access_hash, ack_wire)) = ack_job {
                let c = ctx.clone();
                let cid = u.phone_call_id;
                tokio::spawn(async move {
                    let _tx_guard = c.call_signaling_tx_lock.lock().await;
                    let _ = c
                        .client
                        .invoke(&tl::functions::phone::SendSignalingData {
                            peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                                id: cid,
                                access_hash,
                            }),
                            data: ack_wire,
                        })
                        .await;
                });
            }
            for plain in decoded_batch {
                let data_base64 = base64::engine::general_purpose::STANDARD.encode(&plain);
                let _ = state.events_tx.send(DaemonPushEvent::PhoneCallSignaling {
                    call_id_str: u.phone_call_id.to_string(),
                    data_base64,
                });
            }
        }
        tl::enums::Update::TranscribedAudio(u) => {
            let mapped = {
                let map = state
                    .transcription_map
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                map.get(&u.transcription_id).copied()
            };
            if let Some((chat_id, message_id)) = mapped.or_else(|| {
                tl_peer_to_chat_id(&u.peer).map(|cid| (cid, u.msg_id as i64))
            }) {
                let should_emit = {
                    let mut cache = state
                        .transcription_cache
                        .lock()
                        .unwrap_or_else(|p| p.into_inner());
                    if let Some(existing) = cache.get(&(chat_id, message_id)) {
                        if !existing.pending && !existing.text.is_empty() && u.pending && u.text.is_empty() {
                            false
                        } else {
                            cache.insert(
                                (chat_id, message_id),
                                tg_core::ipc::TranscribeAudioResponse {
                                    transcription_id: u.transcription_id,
                                    text: u.text.clone(),
                                    pending: u.pending,
                                    trial_remains_num: None,
                                    trial_remains_until_date: None,
                                },
                            );
                            true
                        }
                    } else {
                        if cache.len() >= 256 {
                            if let Some(oldest) = cache.keys().next().copied() {
                                cache.remove(&oldest);
                            }
                        }
                        cache.insert(
                            (chat_id, message_id),
                            tg_core::ipc::TranscribeAudioResponse {
                                transcription_id: u.transcription_id,
                                text: u.text.clone(),
                                pending: u.pending,
                                trial_remains_num: None,
                                trial_remains_until_date: None,
                            },
                        );
                        true
                    }
                };
                if should_emit {
                    let _ = state.events_tx.send(DaemonPushEvent::VoiceTranscriptionUpdated {
                        chat_id,
                        message_id,
                        transcription_id: u.transcription_id,
                        text: u.text.clone(),
                        pending: u.pending,
                    });
                }
            }
        }
        _ => {}
    }
}

fn flush_pending_call_signaling(ctx: &MtprotoCtx, call_id: i64) {
    use base64::Engine;
    let (decoded_batch, ack_job) = {
        let mut reg = ctx.active_calls.lock().unwrap_or_else(|p| p.into_inner());
        let Some(st) = reg.get_mut(call_id) else {
            return;
        };
        let Some(key) = st.shared_key else {
            return;
        };
        let is_outgoing = st.is_outgoing;
        let queued = std::mem::take(&mut st.pending_rx_signaling);
        let mut out = Vec::new();
        let mut all_acks = Vec::new();
        for pkt in queued {
            match crate::calls::decrypt_signaling_messages(&key, is_outgoing, &pkt) {
                Ok(batch) => {
                    for (seq, plain) in batch.messages {
                        if st.register_rx_seq(seq) {
                            out.push(plain);
                        }
                    }
                    all_acks.extend(batch.acks_needed);
                }
                Err(e) => {
                    tracing::warn!(
                        call_id,
                        error = %e,
                        "Failed to decrypt queued call signaling packet"
                    );
                }
            }
        }
        let ack_pkt = if !all_acks.is_empty() {
            let ack_counter = st.seq_out;
            st.seq_out = st.seq_out.wrapping_add(1).max(1);
            let wire = crate::calls::encrypt_signaling_ack(&key, is_outgoing, ack_counter, &all_acks);
            Some((st.access_hash, wire))
        } else {
            None
        };
        (out, ack_pkt)
    };
    if let Some((access_hash, ack_wire)) = ack_job {
        let c = ctx.clone();
        tokio::spawn(async move {
            let _tx_guard = c.call_signaling_tx_lock.lock().await;
            let _ = c
                .client
                .invoke(&tl::functions::phone::SendSignalingData {
                    peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                        id: call_id,
                        access_hash,
                    }),
                    data: ack_wire,
                })
                .await;
        });
    }
    for plain in decoded_batch {
        let data_base64 = base64::engine::general_purpose::STANDARD.encode(&plain);
        let _ = ctx
            .state
            .events_tx
            .send(DaemonPushEvent::PhoneCallSignaling {
                call_id_str: call_id.to_string(),
                data_base64,
            });
    }
}

fn build_call_protocol() -> tl::enums::PhoneCallProtocol {
    tl::enums::PhoneCallProtocol::Protocol(tl::types::PhoneCallProtocol {
        udp_p2p: true,
        udp_reflector: true,
        min_layer: 65,
        max_layer: 92,
        library_versions: vec![
            "9.0.0".to_string(),
            "8.0.0".to_string(),
            "7.0.0".to_string(),
        ],
    })
}

fn extract_call_connections(
    conns: &[tl::enums::PhoneConnection],
) -> Vec<tg_core::ipc::CallConnectionInfo> {
    let mut out = Vec::new();
    for c in conns {
        match c {
            tl::enums::PhoneConnection::Webrtc(w) => {
                out.push(tg_core::ipc::CallConnectionInfo {
                    id_str: w.id.to_string(),
                    ip: w.ip.clone(),
                    ipv6: w.ipv6.clone(),
                    port: w.port,
                    username: w.username.clone(),
                    password: w.password.clone(),
                    stun: w.stun,
                    turn: w.turn,
                    is_webrtc: true,
                });
            }
            tl::enums::PhoneConnection::Connection(r) => {
                out.push(tg_core::ipc::CallConnectionInfo {
                    id_str: r.id.to_string(),
                    ip: r.ip.clone(),
                    ipv6: r.ipv6.clone(),
                    port: r.port,
                    username: String::new(),
                    password: String::new(),
                    stun: false,
                    turn: false,
                    is_webrtc: false,
                });
            }
        }
    }
    out
}

fn lookup_peer_title(ctx: &MtprotoCtx, peer_id: i64) -> String {
    let proc = ctx.state.lock_processor();
    proc.vault()
        .get_chat(peer_id)
        .ok()
        .flatten()
        .map(|c| c.title)
        .unwrap_or_else(|| format!("Пользователь {peer_id}"))
}

fn format_discard_reason(reason: Option<&tl::enums::PhoneCallDiscardReason>) -> Option<String> {
    reason.map(|r| match r {
        tl::enums::PhoneCallDiscardReason::Missed => "missed".to_string(),
        tl::enums::PhoneCallDiscardReason::Disconnect => "disconnect".to_string(),
        tl::enums::PhoneCallDiscardReason::Hangup => "hangup".to_string(),
        tl::enums::PhoneCallDiscardReason::Busy => "busy".to_string(),
        tl::enums::PhoneCallDiscardReason::MigrateConferenceCall(_) => "migrated".to_string(),
    })
}

fn parse_discard_reason(reason: Option<&str>) -> tl::enums::PhoneCallDiscardReason {
    match reason.unwrap_or("hangup") {
        "busy" => tl::enums::PhoneCallDiscardReason::Busy,
        "missed" => tl::enums::PhoneCallDiscardReason::Missed,
        "disconnect" => tl::enums::PhoneCallDiscardReason::Disconnect,
        _ => tl::enums::PhoneCallDiscardReason::Hangup,
    }
}

fn handle_phone_call_update(ctx: &MtprotoCtx, call: &tl::enums::PhoneCall) {
    match call {
        tl::enums::PhoneCall::Requested(req) => {
            // Ignore stale incoming calls replayed from getDifference on reconnect
            if unix_now().saturating_sub(req.date as i64) > 45 {
                return;
            }
            let peer_id = PeerId::user(req.admin_id)
                .and_then(|id| id.bot_api_dialog_id())
                .unwrap_or(req.admin_id);
            let peer_title = lookup_peer_title(ctx, peer_id);
            {
                let mut reg = ctx.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                reg.insert(crate::calls::ActiveCallCryptoState {
                    call_id: req.id,
                    access_hash: req.access_hash,
                    peer_id,
                    peer_title: peer_title.clone(),
                    is_outgoing: false,
                    is_video: req.video,
                    dh_g: 0,
                    dh_p: Vec::new(),
                    private_exp: Vec::new(),
                    g_a: Vec::new(),
                    g_a_hash: req.g_a_hash.clone(),
                    shared_key: None,
                    key_fingerprint: None,
                    key_emojis: None,
                    seq_out: 1,
                    pending_rx_signaling: Vec::new(),
                    rx_seen_seqs: std::collections::VecDeque::new(),
                    rx_max_seq: 0,
                    rx_window_mask: 0,
                    created_at_unix: unix_now(),
                });
                ctx.state.set_has_active_calls(true);
            }
            // Acknowledge receipt immediately so caller transitions to "ringing"
            let c = ctx.clone();
            let call_id = req.id;
            let access_hash = req.access_hash;
            tokio::spawn(async move {
                let _ = c
                    .client
                    .invoke(&tl::functions::phone::ReceivedCall {
                        peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                            id: call_id,
                            access_hash,
                        }),
                    })
                    .await;
            });
            let _ = ctx
                .state
                .events_tx
                .send(DaemonPushEvent::PhoneCallUpdated(tg_core::ipc::CallSessionInfo {
                    call_id_str: req.id.to_string(),
                    access_hash_str: req.access_hash.to_string(),
                    peer_id,
                    peer_title,
                    is_outgoing: false,
                    is_video: req.video,
                    state: "ringing".to_string(),
                    key_emojis: None,
                    connections: Vec::new(),
                    p2p_allowed: true,
                    protocol_version: None,
                    discard_reason: None,
                }));
        }
        tl::enums::PhoneCall::Waiting(w) => {
            let peer_id = PeerId::user(w.participant_id)
                .and_then(|id| id.bot_api_dialog_id())
                .unwrap_or(w.participant_id);
            let peer_title = lookup_peer_title(ctx, peer_id);
            let state_str = if w.receive_date.is_some() {
                "ringing"
            } else {
                "waiting"
            };
            let _ = ctx
                .state
                .events_tx
                .send(DaemonPushEvent::PhoneCallUpdated(tg_core::ipc::CallSessionInfo {
                    call_id_str: w.id.to_string(),
                    access_hash_str: w.access_hash.to_string(),
                    peer_id,
                    peer_title,
                    is_outgoing: true,
                    is_video: w.video,
                    state: state_str.to_string(),
                    key_emojis: None,
                    connections: Vec::new(),
                    p2p_allowed: true,
                    protocol_version: None,
                    discard_reason: None,
                }));
        }
        tl::enums::PhoneCall::Accepted(acc) => {
            let c = ctx.clone();
            let acc_clone = acc.clone();
            tokio::spawn(async move {
                let dh_inputs = {
                    let reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                    reg.get(acc_clone.id).map(|st| {
                        (
                            st.dh_p.clone(),
                            st.private_exp.clone(),
                            st.g_a.clone(),
                            st.peer_id,
                            st.peer_title.clone(),
                            st.is_video || acc_clone.video,
                        )
                    })
                };
                let prepared = if let Some((dh_p, private_exp, g_a, peer_id, peer_title, is_video)) =
                    dh_inputs
                {
                    let g_b = acc_clone.g_b.clone();
                    let g_a_clone = g_a.clone();
                    let computed = tokio::task::spawn_blocking(move || {
                        crate::calls::validate_dh_value(&g_b, &dh_p).ok()?;
                        let key_vec =
                            crate::calls::dh_pow_mod(&g_b, &private_exp, &dh_p).ok()?;
                        let mut key = [0u8; 256];
                        key.copy_from_slice(&key_vec);
                        let fp = crate::calls::compute_key_fingerprint(&key);
                        let emojis = crate::calls::compute_call_emojis(&key, &g_a_clone);
                        Some((key, fp, emojis))
                    })
                    .await
                    .ok()
                    .flatten();

                    if let Some((key, fp, emojis)) = computed {
                        let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(st) = reg.get_mut(acc_clone.id) {
                            st.shared_key = Some(key);
                            st.key_fingerprint = Some(fp);
                            st.key_emojis = Some(emojis.clone());
                            st.access_hash = acc_clone.access_hash;
                            Some((g_a, fp, emojis, peer_id, peer_title, is_video))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some((g_a, fp, emojis, peer_id, peer_title, is_video)) = prepared {
                    let _ = c
                        .state
                        .events_tx
                        .send(DaemonPushEvent::PhoneCallUpdated(
                            tg_core::ipc::CallSessionInfo {
                                call_id_str: acc_clone.id.to_string(),
                                access_hash_str: acc_clone.access_hash.to_string(),
                                peer_id,
                                peer_title: peer_title.clone(),
                                is_outgoing: true,
                                is_video,
                                state: "accepted".to_string(),
                                key_emojis: Some(emojis.clone()),
                                connections: Vec::new(),
                                p2p_allowed: true,
                                protocol_version: None,
                                discard_reason: None,
                            },
                        ));
                    match c
                        .client
                        .invoke(&tl::functions::phone::ConfirmCall {
                            peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                                id: acc_clone.id,
                                access_hash: acc_clone.access_hash,
                            }),
                            g_a,
                            key_fingerprint: fp,
                            protocol: build_call_protocol(),
                        })
                        .await
                    {
                        Ok(tl::enums::phone::PhoneCall::Call(confirmed)) => {
                            if let tl::enums::PhoneCall::Call(active) = confirmed.phone_call {
                                let proto_ver = match &active.protocol {
                                    tl::enums::PhoneCallProtocol::Protocol(p) => {
                                        p.library_versions.first().cloned()
                                    }
                                };
                                let conns = extract_call_connections(&active.connections);
                                let conn_summary: Vec<String> = conns
                                    .iter()
                                    .map(|cn| {
                                        format!(
                                            "{}:{}(webrtc={},stun={},turn={})",
                                            cn.ip, cn.port, cn.is_webrtc, cn.stun, cn.turn
                                        )
                                    })
                                    .collect();
                                crate::calls::append_call_diag(&format!(
                                    "ACTIVE(caller) call={} proto={:?} p2p={} conns=[{}]",
                                    active.id,
                                    proto_ver,
                                    active.p2p_allowed,
                                    conn_summary.join(", ")
                                ));
                                let _ = c.state.events_tx.send(DaemonPushEvent::PhoneCallUpdated(
                                    tg_core::ipc::CallSessionInfo {
                                        call_id_str: active.id.to_string(),
                                        access_hash_str: active.access_hash.to_string(),
                                        peer_id,
                                        peer_title,
                                        is_outgoing: true,
                                        is_video: active.video || is_video,
                                        state: "active".to_string(),
                                        key_emojis: Some(emojis),
                                        connections: conns,
                                        p2p_allowed: active.p2p_allowed,
                                        protocol_version: proto_ver,
                                        discard_reason: None,
                                    },
                                ));
                                flush_pending_call_signaling(&c, active.id);
                            }
                        }
                        Err(e) => {
                            crate::calls::append_call_diag(&format!(
                                "ERR phone::ConfirmCall call={} err={e}",
                                acc_clone.id
                            ));
                            {
                                let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                                reg.remove(acc_clone.id);
                                c.state.set_has_active_calls(!reg.is_empty());
                            }
                            let _ = c.state.events_tx.send(DaemonPushEvent::PhoneCallUpdated(
                                tg_core::ipc::CallSessionInfo {
                                    call_id_str: acc_clone.id.to_string(),
                                    access_hash_str: acc_clone.access_hash.to_string(),
                                    peer_id,
                                    peer_title,
                                    is_outgoing: true,
                                    is_video,
                                    state: "discarded".to_string(),
                                    key_emojis: None,
                                    connections: Vec::new(),
                                    p2p_allowed: false,
                                    protocol_version: None,
                                    discard_reason: Some(format!("ConfirmCall failed: {e}")),
                                },
                            ));
                        }
                    }
                }
            });
        }
        tl::enums::PhoneCall::Call(active) => {
            let c = ctx.clone();
            let active = active.clone();
            tokio::spawn(async move {
                let dh_inputs = {
                    let reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                    reg.get(active.id).and_then(|st| {
                        if !st.is_outgoing && st.shared_key.is_none() && !st.dh_p.is_empty() {
                            Some((
                                st.dh_p.clone(),
                                st.private_exp.clone(),
                                st.g_a_hash.clone(),
                            ))
                        } else {
                            None
                        }
                    })
                };

                let computed_opt = if let Some((dh_p, private_exp, g_a_hash)) = dh_inputs {
                    let g_a_or_b = active.g_a_or_b.clone();
                    let expected_fp = active.key_fingerprint;
                    let res = tokio::task::spawn_blocking(move || {
                        let g_a_hash_check = crate::calls::sha256_bytes(&g_a_or_b);
                        if g_a_hash_check.as_slice() != g_a_hash.as_slice() {
                            return Err(());
                        }
                        if crate::calls::validate_dh_value(&g_a_or_b, &dh_p).is_err() {
                            return Err(());
                        }
                        let key_vec =
                            crate::calls::dh_pow_mod(&g_a_or_b, &private_exp, &dh_p).map_err(|_| ())?;
                        let mut key = [0u8; 256];
                        key.copy_from_slice(&key_vec);
                        let fp = crate::calls::compute_key_fingerprint(&key);
                        if fp != expected_fp {
                            return Err(());
                        }
                        let em = crate::calls::compute_call_emojis(&key, &g_a_or_b);
                        Ok((key, fp, em))
                    })
                    .await
                    .unwrap_or(Err(()));
                    Some(res)
                } else {
                    None
                };

                let mut dh_failed = false;
                let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                let (peer_id, peer_title, is_outgoing, emojis) =
                    if let Some(st) = reg.get_mut(active.id) {
                        if let Some(res) = computed_opt {
                            match res {
                                Ok((key, fp, em)) => {
                                    st.g_a = active.g_a_or_b.clone();
                                    st.shared_key = Some(key);
                                    st.key_fingerprint = Some(fp);
                                    st.key_emojis = Some(em);
                                }
                                Err(()) => {
                                    dh_failed = true;
                                }
                            }
                        }
                        (
                            st.peer_id,
                            st.peer_title.clone(),
                            st.is_outgoing,
                            st.key_emojis.clone(),
                        )
                    } else {
                        let pid = if active.admin_id == c.me_user_id {
                            active.participant_id
                        } else {
                            active.admin_id
                        };
                        let peer_id = PeerId::user(pid)
                            .and_then(|id| id.bot_api_dialog_id())
                            .unwrap_or(pid);
                        (
                            peer_id,
                            lookup_peer_title(&c, peer_id),
                            active.admin_id == c.me_user_id,
                            None,
                        )
                    };
                if dh_failed {
                    reg.remove(active.id);
                    c.state.set_has_active_calls(!reg.is_empty());
                    drop(reg);
                    crate::calls::append_call_diag(&format!(
                        "ABORT call={} DH/fingerprint verification failed",
                        active.id
                    ));
                    let c_disc = c.clone();
                    let cid = active.id;
                    let access_hash = active.access_hash;
                    let vid = active.video;
                    tokio::spawn(async move {
                        let _ = c_disc
                            .client
                            .invoke(&tl::functions::phone::DiscardCall {
                                video: vid,
                                peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                                    id: cid,
                                    access_hash,
                                }),
                                duration: 0,
                                reason: tl::enums::PhoneCallDiscardReason::Disconnect,
                                connection_id: 0,
                            })
                            .await;
                    });
                    let _ = c.state.events_tx.send(DaemonPushEvent::PhoneCallUpdated(
                        tg_core::ipc::CallSessionInfo {
                            call_id_str: active.id.to_string(),
                            access_hash_str: active.access_hash.to_string(),
                            peer_id,
                            peer_title,
                            is_outgoing,
                            is_video: active.video,
                            state: "discarded".to_string(),
                            key_emojis: None,
                            connections: Vec::new(),
                            p2p_allowed: false,
                            protocol_version: None,
                            discard_reason: Some("E2EE DH verification failed".to_string()),
                        },
                    ));
                    return;
                }
                drop(reg);
                let proto_ver = match &active.protocol {
                    tl::enums::PhoneCallProtocol::Protocol(p) => p.library_versions.first().cloned(),
                };
                let conns = extract_call_connections(&active.connections);
                let conn_summary: Vec<String> = conns
                    .iter()
                    .map(|cn| {
                        format!(
                            "{}:{}(webrtc={},stun={},turn={})",
                            cn.ip, cn.port, cn.is_webrtc, cn.stun, cn.turn
                        )
                    })
                    .collect();
                crate::calls::append_call_diag(&format!(
                    "ACTIVE(update) call={} is_outgoing={} proto={:?} p2p={} conns=[{}]",
                    active.id,
                    is_outgoing,
                    proto_ver,
                    active.p2p_allowed,
                    conn_summary.join(", ")
                ));
                let _ = c
                    .state
                    .events_tx
                    .send(DaemonPushEvent::PhoneCallUpdated(tg_core::ipc::CallSessionInfo {
                        call_id_str: active.id.to_string(),
                        access_hash_str: active.access_hash.to_string(),
                        peer_id,
                        peer_title,
                        is_outgoing,
                        is_video: active.video,
                        state: "active".to_string(),
                        key_emojis: emojis,
                        connections: conns,
                        p2p_allowed: active.p2p_allowed,
                        protocol_version: proto_ver,
                        discard_reason: None,
                    }));
                flush_pending_call_signaling(&c, active.id);
            });
        }
        tl::enums::PhoneCall::Discarded(disc) => {
            let removed = {
                let mut reg = ctx.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                let r = reg.remove(disc.id);
                ctx.state.set_has_active_calls(!reg.is_empty());
                r
            };
            // STRICT: Only emit PhoneCallUpdated(discarded) if this call was actually tracked in THIS session!
            // Prevents "Звонок завершён" toast spam from historical updates replayed by Telegram getDifference on startup.
            let Some(st) = removed else {
                return;
            };
            let _ = ctx
                .state
                .events_tx
                .send(DaemonPushEvent::PhoneCallUpdated(tg_core::ipc::CallSessionInfo {
                    call_id_str: disc.id.to_string(),
                    access_hash_str: st.access_hash.to_string(),
                    peer_id: st.peer_id,
                    peer_title: st.peer_title.clone(),
                    is_outgoing: st.is_outgoing,
                    is_video: disc.video,
                    state: "discarded".to_string(),
                    key_emojis: None,
                    connections: Vec::new(),
                    p2p_allowed: false,
                    protocol_version: None,
                    discard_reason: format_discard_reason(disc.reason.as_ref()),
                }));
        }
        tl::enums::PhoneCall::Empty(_) => {}
    }
}

fn build_reaction_lottie_url(doc_id: Option<i64>) -> Option<String> {
    doc_id.map(|id| format!("/api/lottie/{id}"))
}

async fn fetch_and_cache_available_reactions(
    ctx: &MtprotoCtx,
    requested_hash: i32,
) -> Result<AvailableReactionsResponse> {
    let cached_db = {
        let proc = ctx.state.lock_processor();
        proc.vault().get_available_reactions().ok().flatten()
    };
    let effective_hash = if requested_hash != 0 {
        requested_hash
    } else {
        cached_db.as_ref().map(|(h, _, _)| *h).unwrap_or(0)
    };

    let raw = ctx
        .client
        .invoke(&tl::functions::messages::GetAvailableReactions {
            hash: effective_hash,
        })
        .await?;

    let (hash, mut records) = match raw {
        tl::enums::messages::AvailableReactions::NotModified => {
            if let Some((db_hash, list, _)) = cached_db {
                (db_hash, list)
            } else {
                (effective_hash, Vec::new())
            }
        }
        tl::enums::messages::AvailableReactions::Reactions(r) => {
            let mut out = Vec::with_capacity(r.reactions.len());
            let mut doc_ids_to_warm: Vec<i64> = Vec::new();

            let extract_doc = |d_enum: &tl::enums::Document| -> Option<i64> {
                if let tl::enums::Document::Document(doc) = d_enum {
                    let id = doc.id;
                    ctx.cache_document(doc.clone());
                    Some(id)
                } else {
                    None
                }
            };

            for item in r.reactions {
                let tl::enums::AvailableReaction::Reaction(rx) = item;
                let static_icon_doc_id = extract_doc(&rx.static_icon);
                let appear_doc_id = extract_doc(&rx.appear_animation);
                let select_doc_id = extract_doc(&rx.select_animation);
                let activate_doc_id = extract_doc(&rx.activate_animation);
                let effect_doc_id = extract_doc(&rx.effect_animation);
                let center_icon_doc_id = rx.center_icon.as_ref().and_then(extract_doc);
                let around_doc_id = rx.around_animation.as_ref().and_then(extract_doc);

                if !rx.inactive {
                    for id in [
                        center_icon_doc_id,
                        around_doc_id,
                        appear_doc_id,
                        select_doc_id,
                        activate_doc_id,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        doc_ids_to_warm.push(id);
                    }
                }

                out.push(AvailableReactionRecord {
                    emoji: rx.reaction,
                    title: rx.title,
                    inactive: rx.inactive,
                    premium: rx.premium,
                    static_icon_doc_id,
                    static_icon_doc_id_str: static_icon_doc_id.map(|id| id.to_string()),
                    appear_doc_id,
                    appear_doc_id_str: appear_doc_id.map(|id| id.to_string()),
                    select_doc_id,
                    select_doc_id_str: select_doc_id.map(|id| id.to_string()),
                    activate_doc_id,
                    activate_doc_id_str: activate_doc_id.map(|id| id.to_string()),
                    effect_doc_id,
                    effect_doc_id_str: effect_doc_id.map(|id| id.to_string()),
                    center_icon_doc_id,
                    center_icon_doc_id_str: center_icon_doc_id.map(|id| id.to_string()),
                    around_doc_id,
                    around_doc_id_str: around_doc_id.map(|id| id.to_string()),
                    static_icon_url: build_reaction_lottie_url(static_icon_doc_id),
                    appear_url: build_reaction_lottie_url(appear_doc_id),
                    select_url: build_reaction_lottie_url(select_doc_id),
                    activate_url: build_reaction_lottie_url(activate_doc_id),
                    effect_url: build_reaction_lottie_url(effect_doc_id),
                    center_icon_url: build_reaction_lottie_url(center_icon_doc_id),
                    around_url: build_reaction_lottie_url(around_doc_id),
                });
            }

            {
                let proc = ctx.state.lock_processor();
                let _ = proc
                    .vault()
                    .save_available_reactions(r.hash, &out, unix_now());
            }

            let warm_ctx = ctx.clone();
            tokio::spawn(async move {
                let (cache_root, media_root, _) = warm_ctx.state.media_roots_snapshot();
                let mut seen = HashSet::new();
                for doc_id in doc_ids_to_warm {
                    if !seen.insert(doc_id) {
                        continue;
                    }
                    if let Ok(Some(_)) = download_document_concurrent(warm_ctx.clone(), doc_id).await {
                        let cr = cache_root.clone();
                        let mr = media_root.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            tg_storage::vault::find_or_unpack_lottie_json_in_root(&cr, &mr, doc_id)
                        })
                        .await;
                    }
                }
            });

            (r.hash, out)
        }
    };

    for r in &mut records {
        if r.static_icon_url.is_none() {
            r.static_icon_url = build_reaction_lottie_url(r.static_icon_doc_id);
        }
        if r.appear_url.is_none() {
            r.appear_url = build_reaction_lottie_url(r.appear_doc_id);
        }
        if r.select_url.is_none() {
            r.select_url = build_reaction_lottie_url(r.select_doc_id);
        }
        if r.activate_url.is_none() {
            r.activate_url = build_reaction_lottie_url(r.activate_doc_id);
        }
        if r.effect_url.is_none() {
            r.effect_url = build_reaction_lottie_url(r.effect_doc_id);
        }
        if r.center_icon_url.is_none() {
            r.center_icon_url = build_reaction_lottie_url(r.center_icon_doc_id);
        }
        if r.around_url.is_none() {
            r.around_url = build_reaction_lottie_url(r.around_doc_id);
        }
    }

    Ok(AvailableReactionsResponse { hash, reactions: records })
}

async fn fetch_chat_pinned_messages(
    ctx: &MtprotoCtx,
    chat_id: i64,
    pref: PeerRef,
) -> Vec<PinnedMessageSummary> {
    let Ok(Ok(res)) = tokio::time::timeout(
        Duration::from_secs(4),
        ctx.client.invoke(&tl::functions::messages::Search {
            peer: pref.into(),
            q: String::new(),
            from_id: None,
            saved_peer_id: None,
            saved_reaction: None,
            top_msg_id: None,
            filter: tl::enums::MessagesFilter::InputMessagesFilterPinned,
            min_date: 0,
            max_date: 0,
            offset_id: 0,
            add_offset: 0,
            limit: 25,
            max_id: 0,
            min_id: 0,
            hash: 0,
        }),
    )
    .await
    else {
        return Vec::new();
    };

    let (messages, users, chats) = match res {
        tl::enums::messages::Messages::Messages(m) => (m.messages, m.users, m.chats),
        tl::enums::messages::Messages::Slice(m) => (m.messages, m.users, m.chats),
        tl::enums::messages::Messages::ChannelMessages(m) => (m.messages, m.users, m.chats),
        tl::enums::messages::Messages::NotModified(_) => return Vec::new(),
    };
    cache_tl_peer_infos(ctx, &users, &chats).await;
    let peer_names = build_peer_name_map(&users, &chats);

    let mut out = Vec::new();
    for m in messages {
        if let tl::enums::Message::Message(mm) = m {
            let msg_id = mm.id as i64;
            let sender_name = mm
                .from_id
                .as_ref()
                .and_then(tl_peer_to_chat_id)
                .and_then(|sid| peer_names.get(&sid).cloned());
            let mut has_media = false;
            let mut media_kind: Option<MediaKind> = None;
            if let Some(ref raw_media) = mm.media {
                match raw_media {
                    tl::enums::MessageMedia::Photo(_) => {
                        has_media = true;
                        media_kind = Some(MediaKind::Photo);
                    }
                    tl::enums::MessageMedia::Document(_) => {
                        has_media = true;
                        media_kind = Some(MediaKind::Document);
                    }
                    _ => {}
                }
            }
            let preview_text = mm.message.trim();
            let preview = if !preview_text.is_empty() {
                preview_text.chars().take(120).collect()
            } else if has_media {
                match media_kind {
                    Some(MediaKind::Photo) => "Фотография".to_string(),
                    _ => "Медиа".to_string(),
                }
            } else {
                format!("Сообщение #{msg_id}")
            };
            out.push(PinnedMessageSummary {
                message_id: msg_id,
                sender_name,
                preview,
                has_media,
                media_kind,
                sent_at: mm.date as i64,
            });
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.message_id));
    let _ = chat_id;
    out
}

fn record_and_broadcast_sent(ctx: &MtprotoCtx, msg_record: &MessageRecord) {
    if !ctx.is_current_epoch() {
        return;
    }
    let updated_chat = {
        let mut proc = ctx.state.lock_processor();
        if !ctx.is_current_epoch() {
            return;
        }
        let _ = proc.handle_event(IncomingEvent::NewMessage(msg_record.clone()));
        proc.vault().get_chat(msg_record.chat_id).ok().flatten()
    };
    if !ctx.is_current_epoch() {
        return;
    }
    let _ = ctx
        .state
        .events_tx
        .send(DaemonPushEvent::NewMessage(msg_record.clone()));
    if let Some(c) = updated_chat {
        let _ = ctx.state.events_tx.send(DaemonPushEvent::ChatUpdated(c));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ReadHistoryRoute {
    Channel {
        channel_id: i64,
        access_hash: i64,
        max_id: i32,
    },
    Standard {
        peer: tl::enums::InputPeer,
        max_id: i32,
    },
}

pub(crate) fn route_read_history(peer: tl::enums::InputPeer, max_id: i32) -> ReadHistoryRoute {
    match peer {
        tl::enums::InputPeer::Channel(ch) => ReadHistoryRoute::Channel {
            channel_id: ch.channel_id,
            access_hash: ch.access_hash,
            max_id,
        },
        other => ReadHistoryRoute::Standard {
            peer: other,
            max_id,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadContentsRoute {
    Channel {
        channel_id: i64,
        access_hash: i64,
        ids: Vec<i32>,
    },
    Standard {
        ids: Vec<i32>,
    },
}

pub(crate) fn route_read_contents(peer: tl::enums::InputPeer, ids: Vec<i32>) -> ReadContentsRoute {
    match peer {
        tl::enums::InputPeer::Channel(ch) => ReadContentsRoute::Channel {
            channel_id: ch.channel_id,
            access_hash: ch.access_hash,
            ids,
        },
        _ => ReadContentsRoute::Standard { ids },
    }
}

pub(crate) fn should_run_remote_global_search(query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.starts_with('@') {
        trimmed.chars().count() >= 2
    } else {
        trimmed.chars().count() >= 3
    }
}

pub(crate) fn extract_flood_wait_secs(err: &str) -> Option<u64> {
    let idx = err.find("FLOOD_WAIT_")?;
    let rest = &err[idx + "FLOOD_WAIT_".len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok().filter(|&s| s > 0)
}

fn chat_record_from_tl_user(user: &tl::types::User, cid: i64, now: i64, is_member: Option<bool>) -> ChatRecord {
    let name = format!(
        "{} {}",
        user.first_name.as_deref().unwrap_or(""),
        user.last_name.as_deref().unwrap_or("")
    )
    .trim()
    .to_string();
    let title = if name.is_empty() {
        user.username
            .clone()
            .unwrap_or_else(|| format!("User #{cid}"))
    } else {
        name
    };
    let (photo_id, stripped_thumb, _) = extract_user_photo_meta(user);
    ChatRecord {
        chat_id: cid,
        chat_type: ChatType::Private,
        title,
        username: user.username.clone(),
        unread_count: 0,
        last_message_id: None,
        updated_at: now,
        last_message_preview: user.username.as_ref().map(|un| format!("@{un}")),
        last_message_date: None,
        last_message_outgoing: false,
        is_bot: user.bot,
        is_contact: user.contact || user.mutual_contact,
        is_verified: user.verified,
        is_premium: user.premium,
        can_send_messages: true,
        photo_id,
        photo_id_str: photo_id.map(|id| id.to_string()),
        avatar_stripped_thumb: stripped_thumb
            .as_deref()
            .and_then(tg_core::stripped_thumb_to_data_uri),
        is_member,
        ..Default::default()
    }
}

fn chat_record_from_tl_chat_enum(ch: &tl::enums::Chat, cid: i64, now: i64, force_member: Option<bool>) -> Option<ChatRecord> {
    match ch {
        tl::enums::Chat::Chat(g) => {
            let (photo_id, stripped_thumb, _) = extract_chat_photo_meta(g);
            Some(ChatRecord {
                chat_id: cid,
                chat_type: ChatType::Group,
                title: g.title.clone(),
                username: None,
                unread_count: 0,
                last_message_id: None,
                updated_at: now,
                last_message_preview: None,
                last_message_date: None,
                last_message_outgoing: false,
                participants_count: Some(g.participants_count),
                can_send_messages: raw_chat_can_send(g),
                photo_id,
                photo_id_str: photo_id.map(|id| id.to_string()),
                avatar_stripped_thumb: stripped_thumb
                    .as_deref()
                    .and_then(tg_core::stripped_thumb_to_data_uri),
                is_member: force_member.or(Some(!g.left)),
                ..Default::default()
            })
        }
        tl::enums::Chat::Channel(ch_obj) => {
            let ct = if ch_obj.broadcast {
                ChatType::Channel
            } else {
                ChatType::Supergroup
            };
            let (photo_id, stripped_thumb, _) = extract_channel_photo_meta(ch_obj);
            Some(ChatRecord {
                chat_id: cid,
                chat_type: ct,
                title: ch_obj.title.clone(),
                username: ch_obj.username.clone(),
                unread_count: 0,
                last_message_id: None,
                updated_at: now,
                last_message_preview: ch_obj.username.as_ref().map(|un| format!("@{un}")),
                last_message_date: None,
                last_message_outgoing: false,
                participants_count: ch_obj.participants_count,
                is_verified: ch_obj.verified,
                can_send_messages: raw_channel_can_send(ch_obj),
                photo_id,
                photo_id_str: photo_id.map(|id| id.to_string()),
                avatar_stripped_thumb: stripped_thumb
                    .as_deref()
                    .and_then(tg_core::stripped_thumb_to_data_uri),
                is_member: force_member.or(Some(!ch_obj.left)),
                ..Default::default()
            })
        }
        _ => None,
    }
}

pub(crate) fn parse_contacts_found(
    found: &tl::types::contacts::Found,
    now: i64,
) -> (Vec<ChatRecord>, Vec<ChatRecord>) {
    let mut user_map: HashMap<i64, &tl::types::User> = HashMap::new();
    for u in &found.users {
        if let tl::enums::User::User(user) = u {
            user_map.insert(user.id, user);
        }
    }
    let mut chat_map: HashMap<i64, &tl::enums::Chat> = HashMap::new();
    for ch in &found.chats {
        match ch {
            tl::enums::Chat::Chat(g) => {
                if let Some(cid) = PeerId::chat(g.id).and_then(|id| id.bot_api_dialog_id()) {
                    chat_map.insert(cid, ch);
                }
            }
            tl::enums::Chat::Channel(ch_obj) => {
                if let Some(cid) = PeerId::channel(ch_obj.id).and_then(|id| id.bot_api_dialog_id()) {
                    chat_map.insert(cid, ch);
                }
            }
            _ => {}
        }
    }

    let mut seen = HashSet::new();
    let mut my_out = Vec::new();
    for peer_enum in &found.my_results {
        let Some(cid) = tl_peer_to_chat_id(peer_enum) else {
            continue;
        };
        if !seen.insert(cid) {
            continue;
        }
        if let tl::enums::Peer::User(u) = peer_enum {
            if let Some(user) = user_map.get(&u.user_id) {
                my_out.push(chat_record_from_tl_user(user, cid, now, Some(true)));
            }
        } else if let Some(ch) = chat_map.get(&cid) {
            if let Some(rec) = chat_record_from_tl_chat_enum(ch, cid, now, Some(true)) {
                my_out.push(rec);
            }
        }
    }

    let mut global_out = Vec::new();
    for peer_enum in &found.results {
        let Some(cid) = tl_peer_to_chat_id(peer_enum) else {
            continue;
        };
        if !seen.insert(cid) {
            continue;
        }
        if let tl::enums::Peer::User(u) = peer_enum {
            if let Some(user) = user_map.get(&u.user_id) {
                global_out.push(chat_record_from_tl_user(user, cid, now, None));
            }
        } else if let Some(ch) = chat_map.get(&cid) {
            if let Some(rec) = chat_record_from_tl_chat_enum(ch, cid, now, None) {
                global_out.push(rec);
            }
        }
    }

    (my_out, global_out)
}

async fn perform_read_history(c: &MtprotoCtx, chat_id: i64, max_id: i32) -> Result<()> {
    let peer = resolve_peer_ref(c, chat_id)
        .await
        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
    let input_peer: tl::enums::InputPeer = peer.into();
    match route_read_history(input_peer, max_id) {
        ReadHistoryRoute::Channel {
            channel_id,
            access_hash,
            max_id,
        } => {
            c.client
                .invoke(&tl::functions::channels::ReadHistory {
                    channel: tl::enums::InputChannel::Channel(tl::types::InputChannel {
                        channel_id,
                        access_hash,
                    }),
                    max_id,
                })
                .await
                .map_err(|e| anyhow!("channels::ReadHistory failed: {e}"))?;
        }
        ReadHistoryRoute::Standard { peer, max_id } => {
            c.client
                .invoke(&tl::functions::messages::ReadHistory { peer, max_id })
                .await
                .map_err(|e| anyhow!("messages::ReadHistory failed: {e}"))?;
        }
    }
    let updated_chat = {
        let proc = c.state.lock_processor();
        proc.vault()
            .update_chat_read_inbox(chat_id, max_id as i64, None)
            .ok()
            .flatten()
    };
    if let Some(ch) = updated_chat {
        let _ = c.state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
    }
    Ok(())
}

async fn maybe_send_read_after_reply(c: &MtprotoCtx, chat_id: i64) {
    let (should_after_reply, latest_id) = {
        let proc = c.state.lock_processor();
        let settings = proc.settings();
        let enabled = GhostPolicy::should_send_read_after_reply(settings)
            && !GhostPolicy::should_send_read_receipt(settings);
        if !enabled {
            (false, 0)
        } else {
            let max_id = proc
                .vault()
                .list_messages(chat_id, 1, 0)
                .ok()
                .and_then(|v| v.first().map(|m| m.message_id as i32))
                .unwrap_or(0);
            (max_id > 0, max_id)
        }
    };
    if should_after_reply && latest_id > 0 {
        let _ = perform_read_history(c, chat_id, latest_id).await;
    }
}

async fn handle_outbound_command(
    ctx: &MtprotoCtx,
    cmd: crate::outbound::OutboundCommand,
) {
    match cmd {
        crate::outbound::OutboundCommand::Reconnect => {}
        crate::outbound::OutboundCommand::DownloadAvatar {
            chat_id,
            photo_id,
            big,
            reply,
        } => {
            // Spawn concurrently so avatar storms NEVER block other IPC or MTProto commands!
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = download_avatar_concurrent(c, chat_id, photo_id, big).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchAvailableReactions { hash, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = fetch_and_cache_available_reactions(&c, hash).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DownloadMessageMedia {
            chat_id,
            message_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = download_message_media_concurrent(c, chat_id, message_id).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DownloadMessageThumb {
            chat_id,
            message_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = download_message_thumb_concurrent(c, chat_id, message_id).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DownloadDocument { document_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = download_document_concurrent(c, document_id).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DownloadDocumentThumb { document_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = download_document_thumb_concurrent(c, document_id).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::WarmDocumentMeta { document_ids } => {
            let c = ctx.clone();
            tokio::spawn(warm_document_meta_batch(c, document_ids));
        }
        crate::outbound::OutboundCommand::SendText {
            chat_id,
            text,
            reply_to_msg_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let mut reply = reply;
                let work = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let (clean_text, md_entities) = parse_markdown_to_mtproto_entities(&text);
                    let mut input = if md_entities.is_empty() {
                        InputMessage::new().text(text.clone())
                    } else {
                        InputMessage::new()
                            .text(clean_text.clone())
                            .fmt_entities(md_entities.clone())
                    };
                    if let Some(r_id) = reply_to_msg_id {
                        input = input.reply_to(Some(r_id as i32));
                    }
                    let sent_msg = tokio::time::timeout(
                        Duration::from_secs(18),
                        c.client.send_message(peer, input),
                    )
                    .await
                    .map_err(|_| anyhow!("MTProto send_message timed out (18s)"))?
                    .map_err(|e| anyhow!("MTProto send_message failed: {e}"))?;
                    let stored_text = if md_entities.is_empty() { text } else { clean_text };
                    let msg_record = MessageRecord {
                        chat_id,
                        message_id: sent_msg.id() as i64,
                        sender_id: Some(c.me_user_id),
                        sender_name: sent_msg
                            .sender()
                            .and_then(|s| s.name())
                            .map(|n| n.to_string()),
                        text: stored_text,
                        entities: parse_tl_entities(sent_msg.fmt_entities()),
                        reply_to_msg_id,
                        sent_at: sent_msg.date().as_second(),
                        edited_at: None,
                        is_outgoing: true,
                        is_deleted: false,
                        deleted_at: None,
                        has_media: false,
                        media_kind: None,
                        media_file_name: None,
                        ..Default::default()
                    };
                    record_and_broadcast_sent(&c, &msg_record);
                    maybe_send_read_after_reply(&c, chat_id).await;
                    maybe_force_offline_in_ghost(&c).await;
                    Ok(msg_record)
                };
                tokio::select! {
                    _ = reply.closed() => {}
                    res = work => {
                        let _ = reply.send(res);
                    }
                }
            });
        }
        crate::outbound::OutboundCommand::SendVoice {
            chat_id,
            file_path,
            mime_type,
            duration_secs,
            waveform,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let uploaded = c
                        .client
                        .upload_file(&file_path)
                        .await
                        .map_err(|e| anyhow!("MTProto upload_file voice failed: {e}"))?;
                    let dur_clamped = duration_secs.max(1);
                    let media = tl::types::InputMediaUploadedDocument {
                        nosound_video: false,
                        force_file: false,
                        spoiler: false,
                        file: uploaded.raw,
                        thumb: None,
                        mime_type: mime_type.clone(),
                        attributes: vec![tl::types::DocumentAttributeAudio {
                            voice: true,
                            duration: dur_clamped,
                            title: None,
                            performer: None,
                            waveform: waveform.clone(),
                        }
                        .into()],
                        stickers: None,
                        ttl_seconds: None,
                        video_cover: None,
                        video_timestamp: None,
                    };
                    let input = InputMessage::new().media(media);
                    let sent_msg = c
                        .client
                        .send_message(peer, input)
                        .await
                        .map_err(|e| anyhow!("MTProto send_message voice failed: {e}"))?;
                    let ext = if mime_type.contains("ogg") || mime_type.contains("opus") {
                        "ogg"
                    } else {
                        "wav"
                    };
                    let decoded_waveform = waveform.as_deref().map(tg_core::decode_waveform_5bit);
                    let msg_record = MessageRecord {
                        chat_id,
                        message_id: sent_msg.id() as i64,
                        sender_id: Some(c.me_user_id),
                        sender_name: sent_msg
                            .sender()
                            .and_then(|s| s.name())
                            .map(|n| n.to_string()),
                        text: String::new(),
                        reply_to_msg_id: None,
                        sent_at: sent_msg.date().as_second(),
                        edited_at: None,
                        is_outgoing: true,
                        is_deleted: false,
                        deleted_at: None,
                        has_media: true,
                        media_kind: Some(MediaKind::Voice),
                        media_file_name: Some(format!("voice_{}.{ext}", sent_msg.id())),
                        media_duration_secs: Some(dur_clamped),
                        voice_waveform: decoded_waveform,
                        ..Default::default()
                    };
                    record_and_broadcast_sent(&c, &msg_record);
                    maybe_send_read_after_reply(&c, chat_id).await;
                    maybe_force_offline_in_ghost(&c).await;
                    Ok(msg_record)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::MarkChatRead {
            chat_id,
            max_id,
            force,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let allowed = if force {
                        true
                    } else {
                        let proc = c.state.lock_processor();
                        crate::interceptor::GhostPolicy::should_send_read_receipt(proc.settings())
                    };
                    if !allowed {
                        return Ok(false);
                    }
                    let effective_max_id = if max_id > 0 {
                        max_id
                    } else {
                        let proc = c.state.lock_processor();
                        proc.vault()
                            .list_messages(chat_id, 1, 0)
                            .ok()
                            .and_then(|v| v.first().map(|m| m.message_id as i32))
                            .unwrap_or(0)
                    };
                    if effective_max_id <= 0 {
                        return Ok(false);
                    }
                    perform_read_history(&c, chat_id, effective_max_id).await?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ReadMessageContents {
            chat_id,
            message_ids,
            force,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let allowed = if force {
                        true
                    } else {
                        let proc = c.state.lock_processor();
                        crate::interceptor::GhostPolicy::should_send_read_contents(proc.settings())
                    };
                    if !allowed || message_ids.is_empty() {
                        return Ok(false);
                    }
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let input_peer: tl::enums::InputPeer = peer.into();
                    match route_read_contents(input_peer, message_ids.clone()) {
                        ReadContentsRoute::Channel {
                            channel_id,
                            access_hash,
                            ids,
                        } => {
                            c.client
                                .invoke(&tl::functions::channels::ReadMessageContents {
                                    channel: tl::enums::InputChannel::Channel(
                                        tl::types::InputChannel {
                                            channel_id,
                                            access_hash,
                                        },
                                    ),
                                    id: ids,
                                })
                                .await
                                .map_err(|e| anyhow!("channels::ReadMessageContents failed: {e}"))?;
                        }
                        ReadContentsRoute::Standard { ids } => {
                            c.client
                                .invoke(&tl::functions::messages::ReadMessageContents { id: ids })
                                .await
                                .map_err(|e| anyhow!("messages::ReadMessageContents failed: {e}"))?;
                        }
                    }
                    let ids_i64: Vec<i64> = message_ids.iter().map(|&id| id as i64).collect();
                    {
                        let proc = c.state.lock_processor();
                        let _ = proc
                            .vault()
                            .mark_messages_contents_read(Some(chat_id), &ids_i64);
                    }
                    let _ = c.state.events_tx.send(DaemonPushEvent::MessagesContentsRead {
                        chat_id: Some(chat_id),
                        chat_id_str: Some(chat_id.to_string()),
                        message_ids: ids_i64,
                    });
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdateOnlineStatus { offline, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let allow_online = {
                        let proc = c.state.lock_processor();
                        crate::interceptor::GhostPolicy::should_send_online(proc.settings())
                    };
                    let effective_offline = offline || !allow_online;
                    c.client
                        .invoke(&tl::functions::account::UpdateStatus {
                            offline: effective_offline,
                        })
                        .await
                        .map_err(|e| anyhow!("account::UpdateStatus failed: {e}"))?;
                    Ok(!effective_offline)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendTyping {
            chat_id,
            cancel,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let allowed = {
                        let proc = c.state.lock_processor();
                        crate::interceptor::GhostPolicy::should_send_typing(proc.settings())
                    };
                    if !allowed {
                        return Ok(false);
                    }
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let input_peer: tl::enums::InputPeer = peer.into();
                    c.client
                        .invoke(&tl::functions::messages::SetTyping {
                            peer: input_peer,
                            top_msg_id: None,
                            action: if cancel {
                                tl::enums::SendMessageAction::SendMessageCancelAction
                            } else {
                                tl::enums::SendMessageAction::SendMessageTypingAction
                            },
                        })
                        .await
                        .map_err(|e| anyhow!("messages::SetTyping failed: {e}"))?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendMediaFile {
            chat_id,
            file_path,
            file_name,
            mime_type,
            caption,
            as_photo,
            reply_to_msg_id,
            upload_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                struct ProgressAsyncRead<R> {
                    inner: R,
                    uploaded_bytes: u64,
                    total_bytes: u64,
                    started_at: std::time::Instant,
                    last_emit_at: std::time::Instant,
                    upload_id: String,
                    chat_id: i64,
                    file_name: String,
                    events_tx: tokio::sync::broadcast::Sender<DaemonPushEvent>,
                }

                impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for ProgressAsyncRead<R> {
                    fn poll_read(
                        mut self: std::pin::Pin<&mut Self>,
                        cx: &mut std::task::Context<'_>,
                        buf: &mut tokio::io::ReadBuf<'_>,
                    ) -> std::task::Poll<std::io::Result<()>> {
                        let before = buf.filled().len();
                        let res = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
                        if let std::task::Poll::Ready(Ok(())) = &res {
                            let added = buf.filled().len().saturating_sub(before) as u64;
                            if added > 0 {
                                self.uploaded_bytes = self.uploaded_bytes.saturating_add(added);
                                let now = std::time::Instant::now();
                                if now.duration_since(self.last_emit_at).as_millis() >= 180
                                    || self.uploaded_bytes >= self.total_bytes
                                {
                                    self.last_emit_at = now;
                                    let elapsed =
                                        now.duration_since(self.started_at).as_secs_f64().max(0.05);
                                    let speed_bps =
                                        (self.uploaded_bytes as f64 / elapsed).round() as u64;
                                    let _ = self.events_tx.send(DaemonPushEvent::UploadProgress {
                                        upload_id: self.upload_id.clone(),
                                        chat_id: self.chat_id,
                                        file_name: self.file_name.clone(),
                                        uploaded_bytes: self.uploaded_bytes,
                                        total_bytes: self.total_bytes,
                                        speed_bps,
                                        phase: "uploading".to_string(),
                                    });
                                }
                            }
                        }
                        res
                    }
                }

                let res = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let uploaded = if let Some(ref uid) = upload_id {
                        let meta = tokio::fs::metadata(&file_path)
                            .await
                            .map_err(|e| anyhow!("Metadata failed: {e}"))?;
                        let total_bytes = meta.len();
                        let _ = c.state.events_tx.send(DaemonPushEvent::UploadProgress {
                            upload_id: uid.clone(),
                            chat_id,
                            file_name: file_name.clone(),
                            uploaded_bytes: 0,
                            total_bytes,
                            speed_bps: 0,
                            phase: "uploading".to_string(),
                        });
                        let f = tokio::fs::File::open(&file_path)
                            .await
                            .map_err(|e| anyhow!("Open file for upload failed: {e}"))?;
                        let mut reader = ProgressAsyncRead {
                            inner: tokio::io::BufReader::with_capacity(256 * 1024, f),
                            uploaded_bytes: 0,
                            total_bytes,
                            started_at: std::time::Instant::now(),
                            last_emit_at: std::time::Instant::now(),
                            upload_id: uid.clone(),
                            chat_id,
                            file_name: file_name.clone(),
                            events_tx: c.state.events_tx.clone(),
                        };
                        let up = c
                            .client
                            .upload_stream(&mut reader, total_bytes as usize, file_name.clone())
                            .await
                            .map_err(|e| anyhow!("MTProto upload_stream failed: {e}"))?;
                        let _ = c.state.events_tx.send(DaemonPushEvent::UploadProgress {
                            upload_id: uid.clone(),
                            chat_id,
                            file_name: file_name.clone(),
                            uploaded_bytes: total_bytes,
                            total_bytes,
                            speed_bps: 0,
                            phase: "sending".to_string(),
                        });
                        up
                    } else {
                        c.client
                            .upload_file(&file_path)
                            .await
                            .map_err(|e| anyhow!("MTProto upload_file failed: {e}"))?
                    };
                    let mut input = if as_photo
                        && mime_type.starts_with("image/")
                        && !mime_type.contains("gif")
                        && !mime_type.contains("webp")
                    {
                        InputMessage::new().photo(uploaded).text(caption)
                    } else {
                        InputMessage::new()
                            .document(uploaded)
                            .mime_type(&mime_type)
                            .attribute(Attribute::FileName(file_name.clone()))
                            .text(caption)
                    };
                    if let Some(r_id) = reply_to_msg_id {
                        input = input.reply_to(Some(r_id as i32));
                    }
                    let sent_msg = c
                        .client
                        .send_message(peer, input)
                        .await
                        .map_err(|e| anyhow!("MTProto send media failed: {e}"))?;
                    let mut msg_record = grammers_message_to_record(&sent_msg);
                    if msg_record.chat_id == 0 {
                        msg_record.chat_id = chat_id;
                    }
                    normalize_self_message_outgoing(&mut msg_record, c.me_user_id);
                    record_and_broadcast_sent(&c, &msg_record);
                    maybe_send_read_after_reply(&c, chat_id).await;
                    maybe_force_offline_in_ghost(&c).await;
                    if let Some(ref uid) = upload_id {
                        let total_bytes = msg_record.media_size_bytes.unwrap_or(0).max(0) as u64;
                        let _ = c.state.events_tx.send(DaemonPushEvent::UploadProgress {
                            upload_id: uid.clone(),
                            chat_id,
                            file_name: file_name.clone(),
                            uploaded_bytes: total_bytes,
                            total_bytes,
                            speed_bps: 0,
                            phase: "done".to_string(),
                        });
                    }
                    Ok(msg_record)
                }
                .await;
                if res.is_err() {
                    if let Some(ref uid) = upload_id {
                        let _ = c.state.events_tx.send(DaemonPushEvent::UploadProgress {
                            upload_id: uid.clone(),
                            chat_id,
                            file_name: file_name.clone(),
                            uploaded_bytes: 0,
                            total_bytes: 0,
                            speed_bps: 0,
                            phase: "error".to_string(),
                        });
                    }
                }
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendDocument {
            chat_id,
            document_id,
            emoji,
            reply_to_msg_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let raw_doc = c.get_cached_document(document_id).ok_or_else(|| {
                        anyhow!("Document {} not loaded in catalog cache yet", document_id)
                    })?;
                    let info = inspect_tl_document(&raw_doc, false, false, false, chat_id, 0);
                    let wrapped = grammers_client::media::Document::from_raw_media(
                        tl::types::MessageMediaDocument {
                            nopremium: false,
                            spoiler: false,
                            video: info.kind == MediaKind::Video,
                            round: false,
                            voice: false,
                            document: Some(tl::enums::Document::Document(raw_doc)),
                            alt_documents: None,
                            video_cover: None,
                            video_timestamp: None,
                            ttl_seconds: None,
                        },
                    );
                    let mut input = InputMessage::new().copy_media(&Media::Document(wrapped));
                    if let Some(r_id) = reply_to_msg_id {
                        input = input.reply_to(Some(r_id as i32));
                    }
                    let sent_msg = c
                        .client
                        .send_message(peer, input)
                        .await
                        .map_err(|e| anyhow!("MTProto send document failed: {e}"))?;
                    cache_message_documents(&c, &sent_msg);
                    let mut msg_record = grammers_message_to_record(&sent_msg);
                    if msg_record.chat_id == 0 {
                        msg_record.chat_id = chat_id;
                    }
                    normalize_self_message_outgoing(&mut msg_record, c.me_user_id);
                    msg_record.has_media = true;
                    if msg_record.media_kind.is_none() {
                        msg_record.media_kind = Some(info.kind);
                    }
                    if msg_record.document_id_str.is_none() {
                        msg_record.document_id_str = Some(document_id.to_string());
                    }
                    if msg_record.text.is_empty() {
                        if let Some(em) = emoji {
                            if info.kind == MediaKind::Sticker {
                                msg_record.text = em;
                            }
                        }
                    }
                    record_and_broadcast_sent(&c, &msg_record);
                    maybe_send_read_after_reply(&c, chat_id).await;
                    maybe_force_offline_in_ghost(&c).await;
                    Ok(msg_record)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::BatchDelete {
            chat_id,
            message_ids,
            revoke_for_all,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = match resolve_peer_ref(&c, chat_id).await {
                    Some(peer) => {
                        let mut total_chunks = 0usize;
                        let mut last_err: Option<String> = None;
                        for chunk in message_ids.chunks(100) {
                            let ids_i32: Vec<i32> = chunk.iter().map(|&id| id as i32).collect();
                            let chunk_res = match peer.id.kind() {
                                PeerKind::Channel => {
                                    if let Some(bare_ch_id) = peer.id.bare_id() {
                                        c.client
                                            .invoke(&tl::functions::channels::DeleteMessages {
                                                channel: tl::enums::InputChannel::Channel(
                                                    tl::types::InputChannel {
                                                        channel_id: bare_ch_id,
                                                        access_hash: peer.auth.hash(),
                                                    },
                                                ),
                                                id: ids_i32,
                                            })
                                            .await
                                            .map(|_| ())
                                            .map_err(|e| e.to_string())
                                    } else {
                                        Err("Missing bare channel_id".to_string())
                                    }
                                }
                                _ => c
                                    .client
                                    .invoke(&tl::functions::messages::DeleteMessages {
                                        revoke: revoke_for_all,
                                        id: ids_i32,
                                    })
                                    .await
                                    .map(|_| ())
                                    .map_err(|e| e.to_string()),
                            };
                            match chunk_res {
                                Ok(()) => total_chunks += 1,
                                Err(e) => {
                                    tracing::warn!("MTProto delete_messages chunk failed: {e}");
                                    last_err = Some(e);
                                }
                            }
                        }
                        if total_chunks > 0 {
                            maybe_force_offline_in_ghost(&c).await;
                            Ok(total_chunks)
                        } else {
                            Err(anyhow!(
                                "MTProto delete_messages failed: {}",
                                last_err.unwrap_or_else(|| "no chunks sent".to_string())
                            ))
                        }
                    }
                    None => Err(anyhow!("Peer for chat_id {} not found", chat_id)),
                };
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FaveSticker {
            document_id,
            unfave,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let doc = c
                        .get_cached_document(document_id)
                        .ok_or_else(|| anyhow!("Document {} not in cache", document_id))?;
                    c.client
                        .invoke(&tl::functions::messages::FaveSticker {
                            id: tl::enums::InputDocument::Document(tl::types::InputDocument {
                                id: doc.id,
                                access_hash: doc.access_hash,
                                file_reference: doc.file_reference,
                            }),
                            unfave,
                        })
                        .await
                        .map_err(|e| anyhow!("MTProto faveSticker failed: {e}"))?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchChatHistory {
            chat_id,
            limit,
            offset_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = fetch_and_batch_save_history(&c, chat_id, limit, offset_id, true).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchStickersAndGifs { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = fetch_and_cache_sticker_catalog(&c).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchProfileShowcase { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<ProfileShowcaseResponse> = async {
                    let (gifts_res, full_user_res, saved_music_res) = tokio::join!(
                        fetch_peer_star_gifts(&c, tl::enums::InputPeer::PeerSelf, 80),
                        c.client.invoke(&tl::functions::users::GetFullUser {
                            id: tl::enums::InputUser::UserSelf,
                        }),
                        fetch_peer_saved_music(&c, c.me_user_id, 50),
                    );
                    let gifts = gifts_res.unwrap_or_default();
                    let saved_playlist = saved_music_res.unwrap_or_default();

                    let mut profile_music: Option<MusicTrack> = None;
                    let mut profile_bio: Option<String> = None;
                    let mut profile_backdrop: Option<ProfileBackdropInfo> = None;
                    let mut name_color: Option<ProfileBackdropInfo> = None;
                    if let Ok(tl::enums::users::UserFull::Full(uf)) = full_user_res {
                        cache_tl_peer_infos(&c, &uf.users, &uf.chats).await;
                        let tl::enums::UserFull::Full(u_full) = uf.full_user;
                        profile_bio = u_full.about.clone().filter(|s| !s.trim().is_empty());
                        if let Some(tl::enums::Document::Document(doc)) = u_full.saved_music {
                            let music_doc_id = doc.id;
                            c.cache_document(doc.clone());
                            profile_music = Some(doc_to_music_track(
                                &doc,
                                Some(c.me_user_id),
                                None,
                                true,
                            ));
                            let c_thumb = c.clone();
                            tokio::spawn(async move {
                                let _ = download_document_thumb_concurrent(c_thumb, music_doc_id).await;
                            });
                        }
                        if let Some(u) = uf.users.iter().find_map(|u_enum| match u_enum {
                            tl::enums::User::User(u) if u.id == u_full.id || u.is_self => Some(u),
                            _ => None,
                        }) {
                            profile_backdrop = extract_effective_profile_backdrop(
                                &u.emoji_status,
                                u.profile_color.as_ref(),
                            );
                            name_color = if u.premium {
                                extract_name_color(u.color.as_ref())
                            } else {
                                None
                            };
                        }
                    }
                    let mut doc_ids = Vec::new();
                    for info in [profile_backdrop.as_ref(), name_color.as_ref()].into_iter().flatten() {
                        if let Some(id) = info.background_emoji_id_str.as_deref().and_then(|s| s.parse::<i64>().ok()) {
                            doc_ids.push(id);
                        }
                        if let Some(id) = info.gift_emoji_id_str.as_deref().and_then(|s| s.parse::<i64>().ok()) {
                            doc_ids.push(id);
                        }
                    }
                    if !doc_ids.is_empty() {
                        precache_custom_emoji_docs(&c, &doc_ids).await;
                    }

                    let mut tracks = saved_playlist;
                    if let Some(ref pm) = profile_music {
                        if !tracks.iter().any(|t| t.id == pm.id) {
                            tracks.insert(0, pm.clone());
                        }
                    }
                    let vault_tracks = {
                        let proc = c.state.lock_processor();
                        proc.vault().list_audio_tracks(50).unwrap_or_default()
                    };
                    for vt in vault_tracks {
                        if !tracks.iter().any(|t| t.id == vt.id) {
                            tracks.push(vt);
                        }
                    }
                    let profile_music = profile_music.or_else(|| tracks.first().cloned());

                    Ok(ProfileShowcaseResponse {
                        profile_music,
                        gifts,
                        tracks,
                        bio: profile_bio,
                        profile_backdrop,
                        name_color,
                    })
                }
                .await;

                let _ = reply.send(res.or_else(|_| {
                    Ok(ProfileShowcaseResponse {
                        profile_music: None,
                        gifts: Vec::new(),
                        tracks: Vec::new(),
                        bio: None,
                        profile_backdrop: None,
                        name_color: None,
                    })
                }));
            });
        }
        crate::outbound::OutboundCommand::SyncFoldersFromTelegram { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let filters = c
                        .client
                        .invoke(&tl::functions::messages::GetDialogFilters {})
                        .await?;
                    let tl::enums::messages::DialogFilters::Filters(df) = filters;
                    let folders = extract_tl_dialog_folders(df.filters, c.me_user_id);
                    {
                        let mut proc = c.state.lock_processor();
                        let _ = proc.vault_mut().replace_folders(&folders);
                    }
                    Ok(folders)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpsertDialogFilter { folder, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let mut include_peers = Vec::new();
                    for cid in &folder.included_chat_ids {
                        if let Some(pref) = resolve_peer_ref(&c, *cid).await {
                            include_peers.push(tl::enums::InputPeer::from(pref));
                        }
                    }
                    let mut exclude_peers = Vec::new();
                    for cid in &folder.excluded_chat_ids {
                        if let Some(pref) = resolve_peer_ref(&c, *cid).await {
                            exclude_peers.push(tl::enums::InputPeer::from(pref));
                        }
                    }
                    let contacts = folder.include_contacts || folder.include_private;
                    let non_contacts = folder.include_non_contacts || folder.include_private;
                    let filter = tl::enums::DialogFilter::Filter(tl::types::DialogFilter {
                        contacts,
                        non_contacts,
                        groups: folder.include_groups,
                        broadcasts: folder.include_channels,
                        bots: folder.include_bots,
                        exclude_muted: folder.exclude_muted,
                        exclude_read: folder.exclude_read,
                        exclude_archived: folder.exclude_archived,
                        title_noanimate: false,
                        id: folder.id,
                        title: tl::enums::TextWithEntities::Entities(tl::types::TextWithEntities {
                            text: folder.title.clone(),
                            entities: Vec::new(),
                        }),
                        emoticon: Some(folder.icon.clone()).filter(|s| !s.trim().is_empty()),
                        color: None,
                        pinned_peers: Vec::new(),
                        include_peers,
                        exclude_peers,
                    });
                    let ok = c
                        .client
                        .invoke(&tl::functions::messages::UpdateDialogFilter {
                            id: folder.id,
                            filter: Some(filter),
                        })
                        .await?;
                    Ok(ok)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DeleteDialogFilter { folder_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = c
                    .client
                    .invoke(&tl::functions::messages::UpdateDialogFilter {
                        id: folder_id,
                        filter: None,
                    })
                    .await
                    .map_err(|e| anyhow!("messages::UpdateDialogFilter delete failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchAuthorizations { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let auths_enum = c
                        .client
                        .invoke(&tl::functions::account::GetAuthorizations {})
                        .await?;
                    let mut sessions = Vec::new();
                    let tl::enums::account::Authorizations::Authorizations(auths) = auths_enum;
                    for a_enum in auths.authorizations {
                        let tl::enums::Authorization::Authorization(a) = a_enum;
                        sessions.push(ActiveSessionRecord {
                            hash: a.hash,
                            hash_str: a.hash.to_string(),
                            device_model: a.device_model,
                            platform: a.platform,
                            system_version: a.system_version,
                            app_name: a.app_name,
                            ip: a.ip,
                            country: a.country,
                            current: a.current,
                            date_active: a.date_active as i64,
                        });
                    }
                    Ok(sessions)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ResetAuthorization { hash, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = async {
                    let ret = c
                        .client
                        .invoke(&tl::functions::account::ResetAuthorization { hash })
                        .await?;
                    Ok(ret)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchChatInfo { chat_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<PeerInfoDetails> = async {
                    let stored_chat = {
                        let proc = c.state.lock_processor();
                        proc.vault().get_chat(chat_id).ok().flatten()
                    };
                    let pref = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer {chat_id} not resolved"))?;

                    let mut details = PeerInfoDetails {
                        chat_id,
                        title: stored_chat
                            .as_ref()
                            .map(|x| x.title.clone())
                            .unwrap_or_else(|| format!("Чат #{chat_id}")),
                        username: stored_chat.as_ref().and_then(|x| x.username.clone()),
                        ..Default::default()
                    };

                    match pref.id.kind() {
                        PeerKind::User => {
                            let input_user: tl::enums::InputUser = if chat_id == c.me_user_id {
                                tl::enums::InputUser::UserSelf
                            } else {
                                pref.into()
                            };
                            let full = c
                                .client
                                .invoke(&tl::functions::users::GetFullUser { id: input_user })
                                .await?;
                            let tl::enums::users::UserFull::Full(uf) = full;
                            cache_tl_peer_infos(&c, &uf.users, &uf.chats).await;
                            let tl::enums::UserFull::Full(u_full) = uf.full_user;
                            if let Some(about) = u_full.about {
                                if !about.trim().is_empty() {
                                    details.bio = Some(about);
                                }
                            }
                            details.common_chats_count = Some(u_full.common_chats_count);
                            details.birthday = u_full.birthday.as_ref().map(|b_enum| {
                                let tl::enums::Birthday::Birthday(b) = b_enum;
                                format_birthday(b)
                            });
                            details.pinned_message_id = u_full.pinned_msg_id.map(|id| id as i64);
                            details.gifts_count = u_full.stargifts_count.unwrap_or(0).max(0);

                            if let Some(tl::enums::Document::Document(doc)) = u_full.saved_music {
                                let music_doc_id = doc.id;
                                c.cache_document(doc.clone());
                                details.profile_music =
                                    Some(doc_to_music_track(&doc, Some(chat_id), None, true));
                                let c_thumb = c.clone();
                                tokio::spawn(async move {
                                    let _ = download_document_thumb_concurrent(c_thumb, music_doc_id).await;
                                });
                            }

                            let mut dc_id = extract_photo_dc(u_full.profile_photo.as_ref())
                                .or_else(|| extract_photo_dc(u_full.personal_photo.as_ref()))
                                .or_else(|| extract_photo_dc(u_full.fallback_photo.as_ref()));

                            if let Some(u) = uf.users.iter().find_map(|u_enum| match u_enum {
                                tl::enums::User::User(u) if u.id == u_full.id => Some(u),
                                _ => None,
                            }) {
                                let n = format!(
                                    "{} {}",
                                    u.first_name.as_deref().unwrap_or(""),
                                    u.last_name.as_deref().unwrap_or("")
                                )
                                .trim()
                                .to_string();
                                if chat_id == c.me_user_id && stored_chat.as_ref().is_some_and(|s| s.title == "Избранное") {
                                    details.title = "Избранное".to_string();
                                } else if !n.is_empty() {
                                    details.title = n;
                                }
                                details.username = u.username.clone();
                                details.phone = u.phone.as_deref().map(format_phone_human);
                                details.verified = u.verified;
                                details.is_bot = u.bot;
                                details.is_premium = u.premium;
                                details.emoji_status_doc_id_str = if u.premium {
                                    extract_emoji_status_doc_id(&u.emoji_status)
                                } else {
                                    None
                                };
                                details.profile_backdrop = extract_effective_profile_backdrop(
                                    &u.emoji_status,
                                    u.profile_color.as_ref(),
                                );
                                let is_service = is_service_peer_id(chat_id) || u.support;
                                if is_service {
                                    details.is_online = false;
                                    details.last_seen_text = Some("служебные уведомления".to_string());
                                    details.status_was_online_at = None;
                                    details.status_online_expires_at = None;
                                } else if !u.bot {
                                    let now = unix_now();
                                    let (_, online) = format_user_status(&u.status, now);
                                    let (was_online_at, online_expires_at) =
                                        extract_user_status_timestamps(&u.status);
                                    details.is_online = online && chat_id != c.me_user_id;
                                    details.last_seen_text =
                                        Some(format_last_seen_detailed(&u.status, now));
                                    details.status_was_online_at = if chat_id == c.me_user_id {
                                        None
                                    } else {
                                        was_online_at
                                    };
                                    details.status_online_expires_at = if chat_id == c.me_user_id {
                                        None
                                    } else {
                                        online_expires_at
                                    };
                                } else {
                                    details.is_online = false;
                                    details.last_seen_text = Some("бот".to_string());
                                    details.status_was_online_at = None;
                                    details.status_online_expires_at = None;
                                }
                                if dc_id.is_none() {
                                    if let Some(tl::enums::UserProfilePhoto::Photo(pp)) = &u.photo {
                                        if pp.dc_id > 0 {
                                            dc_id = Some(pp.dc_id);
                                        }
                                    }
                                }
                            }
                            details.dc_id = dc_id;
                            details.dc_label = dc_id.map(dc_location_label);

                            let mut backdrop_doc_ids = Vec::new();
                            if let Some(ref pb) = details.profile_backdrop {
                                if let Some(id) = pb
                                    .background_emoji_id_str
                                    .as_deref()
                                    .and_then(|s| s.parse::<i64>().ok())
                                {
                                    backdrop_doc_ids.push(id);
                                }
                                if let Some(id) = pb
                                    .gift_emoji_id_str
                                    .as_deref()
                                    .and_then(|s| s.parse::<i64>().ok())
                                {
                                    backdrop_doc_ids.push(id);
                                }
                            }

                            let mut pch_lookup_target: Option<(i64, PeerRef, i64)> = None;
                            if let Some(pch_id) = u_full.personal_channel_id {
                                if let Some(ch) = uf.chats.iter().find_map(|c_enum| match c_enum {
                                    tl::enums::Chat::Channel(ch) if ch.id == pch_id => Some(ch),
                                    _ => None,
                                }) {
                                    let pch_bot_id = PeerId::channel(pch_id)
                                        .and_then(|pid| pid.bot_api_dialog_id())
                                        .unwrap_or(pch_id);
                                    details.personal_channel_id = Some(pch_bot_id);
                                    details.personal_channel_title = Some(ch.title.clone());
                                    details.personal_channel_username = ch.username.clone();
                                    details.personal_channel_subscribers = ch.participants_count;
                                    if let tl::enums::ChatPhoto::Photo(cp) = &ch.photo {
                                        if cp.photo_id != 0 {
                                            details.personal_channel_photo_id_str =
                                                Some(cp.photo_id.to_string());
                                        }
                                    }
                                    if let (Some(pid), Some(hash)) = (PeerId::channel(pch_id), ch.access_hash) {
                                        let pch_pref = PeerRef {
                                            id: pid,
                                            auth: PeerAuth::from_hash(hash),
                                        };
                                        c.cache_peer(pch_bot_id, pch_pref);
                                        if let Some(msg_id) = u_full.personal_channel_message {
                                            if msg_id > 0 {
                                                pch_lookup_target =
                                                    Some((pch_bot_id, pch_pref, msg_id as i64));
                                            }
                                        }
                                    }
                                }
                            }

                            let pinned_id_opt = details.pinned_message_id;
                            let (_, pch_post_opt, pin_prev_opt, pinned_list) = tokio::join!(
                                precache_custom_emoji_docs(&c, &backdrop_doc_ids),
                                async {
                                    if let Some((pch_bot_id, pch_pref, mid)) = pch_lookup_target {
                                        lookup_pinned_preview(&c, pch_bot_id, pch_pref, mid).await
                                    } else {
                                        None
                                    }
                                },
                                async {
                                    if let Some(p_id) = pinned_id_opt {
                                        lookup_pinned_preview(&c, chat_id, pref, p_id).await
                                    } else {
                                        None
                                    }
                                },
                                fetch_chat_pinned_messages(&c, chat_id, pref),
                            );

                            details.personal_channel_last_post = pch_post_opt;
                            details.pinned_message_preview = pin_prev_opt;
                            details.pinned_messages = pinned_list;
                            if details.pinned_message_id.is_none() {
                                if let Some(first) = details.pinned_messages.first() {
                                    details.pinned_message_id = Some(first.message_id);
                                    details.pinned_message_preview = Some(first.preview.clone());
                                }
                            }
                            if let Ok(json_str) = serde_json::to_string(&details) {
                                let proc = c.state.lock_processor();
                                let _ = proc
                                    .vault()
                                    .upsert_peer_info_cache(chat_id, &json_str, unix_now());
                            }
                        }
                        PeerKind::Channel => {
                            let now = unix_now();
                            let cached_details = {
                                let proc = c.state.lock_processor();
                                proc.vault()
                                    .get_peer_info_cache(chat_id, 600, now)
                                    .ok()
                                    .flatten()
                                    .and_then(|s| serde_json::from_str::<PeerInfoDetails>(&s).ok())
                                    .filter(|cached| {
                                        !(cached.pinned_message_id.is_some()
                                            && cached.pinned_messages.is_empty())
                                    })
                            };
                            if let Some(cached) = cached_details {
                                return Ok(cached);
                            }

                            let full = c
                                .client
                                .invoke(&tl::functions::channels::GetFullChannel {
                                    channel: pref.into(),
                                })
                                .await?;
                            let tl::enums::messages::ChatFull::Full(cf) = full;
                            cache_tl_peer_infos(&c, &cf.users, &cf.chats).await;
                            let mut dc_id = None;
                            let mut full_muted: Option<bool> = None;
                            if let tl::enums::ChatFull::ChannelFull(chf) = cf.full_chat {
                                if !chf.about.trim().is_empty() {
                                    details.bio = Some(chf.about);
                                }
                                details.participants_count = chf.participants_count;
                                details.online_count = chf.online_count;
                                details.pinned_message_id = chf.pinned_msg_id.map(|id| id as i64);
                                details.gifts_count = chf.stargifts_count.unwrap_or(0).max(0);
                                full_muted = Some(dialog_notify_is_muted(&chf.notify_settings, now));
                                dc_id = extract_photo_dc(Some(&chf.chat_photo));
                            }
                            let mut can_send_opt: Option<bool> = None;
                            if let Some(ch) = cf.chats.iter().find_map(|c_enum| match c_enum {
                                tl::enums::Chat::Channel(ch) => Some(ch),
                                _ => None,
                            }) {
                                details.title = ch.title.clone();
                                details.username = ch.username.clone();
                                details.verified = ch.verified;
                                details.is_member = Some(!ch.left);
                                details.participants_count =
                                    details.participants_count.or(ch.participants_count);
                                can_send_opt = Some(raw_channel_can_send(ch));
                                if dc_id.is_none() {
                                    if let tl::enums::ChatPhoto::Photo(cp) = &ch.photo {
                                        if cp.dc_id > 0 {
                                            dc_id = Some(cp.dc_id);
                                        }
                                    }
                                }
                            }
                            details.dc_id = dc_id;
                            details.dc_label = dc_id.map(dc_location_label);
                            if let Some(p_id) = details.pinned_message_id {
                                details.pinned_message_preview =
                                    lookup_pinned_preview(&c, chat_id, pref, p_id).await;
                            }
                            details.pinned_messages = fetch_chat_pinned_messages(&c, chat_id, pref).await;
                            if details.pinned_message_id.is_none() {
                                if let Some(first) = details.pinned_messages.first() {
                                    details.pinned_message_id = Some(first.message_id);
                                    details.pinned_message_preview = Some(first.preview.clone());
                                }
                            }
                            if let Ok(json_str) = serde_json::to_string(&details) {
                                let proc = c.state.lock_processor();
                                let _ = proc.vault().upsert_peer_info_cache(chat_id, &json_str, now);
                                let _ = proc.vault().update_chat_peer_meta(
                                    chat_id,
                                    details.participants_count,
                                    can_send_opt,
                                );
                                if let Some(m) = full_muted {
                                    let _ = proc.vault().update_chat_mute(chat_id, m);
                                }
                                if let Ok(Some(updated_chat)) = proc.vault().get_chat(chat_id) {
                                    let _ = c
                                        .state
                                        .events_tx
                                        .send(DaemonPushEvent::ChatUpdated(updated_chat));
                                }
                            }
                        }
                        PeerKind::Chat => {
                            let now = unix_now();
                            let cached_details = {
                                let proc = c.state.lock_processor();
                                proc.vault()
                                    .get_peer_info_cache(chat_id, 600, now)
                                    .ok()
                                    .flatten()
                                    .and_then(|s| serde_json::from_str::<PeerInfoDetails>(&s).ok())
                                    .filter(|cached| {
                                        !(cached.pinned_message_id.is_some()
                                            && cached.pinned_messages.is_empty())
                                    })
                            };
                            if let Some(cached) = cached_details {
                                return Ok(cached);
                            }

                            let raw_id = pref.id.bare_id().unwrap_or(0);
                            let full = c
                                .client
                                .invoke(&tl::functions::messages::GetFullChat { chat_id: raw_id })
                                .await?;
                            let tl::enums::messages::ChatFull::Full(cf) = full;
                            cache_tl_peer_infos(&c, &cf.users, &cf.chats).await;
                            let mut dc_id = None;
                            let mut full_muted: Option<bool> = None;
                            if let tl::enums::ChatFull::Full(chf) = cf.full_chat {
                                if !chf.about.trim().is_empty() {
                                    details.bio = Some(chf.about);
                                }
                                details.pinned_message_id = chf.pinned_msg_id.map(|id| id as i64);
                                full_muted = Some(dialog_notify_is_muted(&chf.notify_settings, now));
                                dc_id = extract_photo_dc(chf.chat_photo.as_ref());
                                details.participants_count = match chf.participants {
                                    tl::enums::ChatParticipants::Participants(p) => {
                                        Some(p.participants.len() as i32)
                                    }
                                    _ => None,
                                };
                            }
                            let mut can_send_opt: Option<bool> = None;
                            if let Some(ch) = cf.chats.iter().find_map(|c_enum| match c_enum {
                                tl::enums::Chat::Chat(ch) => Some(ch),
                                _ => None,
                            }) {
                                details.title = ch.title.clone();
                                details.participants_count = details
                                    .participants_count
                                    .or(Some(ch.participants_count));
                                can_send_opt = Some(raw_chat_can_send(ch));
                                if dc_id.is_none() {
                                    if let tl::enums::ChatPhoto::Photo(cp) = &ch.photo {
                                        if cp.dc_id > 0 {
                                            dc_id = Some(cp.dc_id);
                                        }
                                    }
                                }
                            }
                            details.dc_id = dc_id;
                            details.dc_label = dc_id.map(dc_location_label);
                            if let Some(p_id) = details.pinned_message_id {
                                details.pinned_message_preview =
                                    lookup_pinned_preview(&c, chat_id, pref, p_id).await;
                            }
                            details.pinned_messages = fetch_chat_pinned_messages(&c, chat_id, pref).await;
                            if details.pinned_message_id.is_none() {
                                if let Some(first) = details.pinned_messages.first() {
                                    details.pinned_message_id = Some(first.message_id);
                                    details.pinned_message_preview = Some(first.preview.clone());
                                }
                            }
                            if let Ok(json_str) = serde_json::to_string(&details) {
                                let proc = c.state.lock_processor();
                                let _ = proc.vault().upsert_peer_info_cache(chat_id, &json_str, now);
                                let _ = proc.vault().update_chat_peer_meta(
                                    chat_id,
                                    details.participants_count,
                                    can_send_opt,
                                );
                                if let Some(m) = full_muted {
                                    let _ = proc.vault().update_chat_mute(chat_id, m);
                                }
                                if let Ok(Some(updated_chat)) = proc.vault().get_chat(chat_id) {
                                    let _ = c
                                        .state
                                        .events_tx
                                        .send(DaemonPushEvent::ChatUpdated(updated_chat));
                                }
                            }
                        }
                    }

                    Ok(details)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchPeerGifts {
            chat_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<StarGiftRecord>> = async {
                    let input_peer: tl::enums::InputPeer = if chat_id == c.me_user_id {
                        tl::enums::InputPeer::PeerSelf
                    } else {
                        match resolve_peer_ref(&c, chat_id).await {
                            Some(pref) => pref.into(),
                            None => return Ok(Vec::new()),
                        }
                    };
                    let gifts = fetch_peer_star_gifts(&c, input_peer, limit).await?;
                    if let Ok(json_str) = serde_json::to_string(&gifts) {
                        let proc = c.state.lock_processor();
                        let _ = proc
                            .vault()
                            .upsert_peer_gifts_cache(chat_id, &json_str, unix_now());
                    }
                    Ok(gifts)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchPeerSavedMusic {
            chat_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = fetch_peer_saved_music(&c, chat_id, limit).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchContacts { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<ContactRecord>> = async {
                    let raw = c
                        .client
                        .invoke(&tl::functions::contacts::GetContacts { hash: 0 })
                        .await?;
                    let mut list = Vec::new();
                    if let tl::enums::contacts::Contacts::Contacts(contacts) = raw {
                        cache_tl_peer_infos(&c, &contacts.users, &[]).await;
                        let now = unix_now();
                        for u_enum in contacts.users {
                            if let tl::enums::User::User(u) = u_enum {
                                if u.deleted || u.is_self {
                                    continue;
                                }
                                let uid = PeerId::user(u.id)
                                    .and_then(|id| id.bot_api_dialog_id())
                                    .unwrap_or(u.id);
                                let first = u.first_name.as_deref().unwrap_or("");
                                let last = u.last_name.as_deref().unwrap_or("");
                                let full_name = format!("{first} {last}").trim().to_string();
                                let full_name = if full_name.is_empty() {
                                    u.username.clone().unwrap_or_else(|| format!("User #{uid}"))
                                } else {
                                    full_name
                                };
                                let (status_text, is_online) = format_user_status(&u.status, now);
                                list.push(ContactRecord {
                                    user_id: uid,
                                    full_name,
                                    username: u.username,
                                    phone: u.phone,
                                    is_mutual: u.mutual_contact,
                                    is_bot: u.bot,
                                    is_premium: u.premium,
                                    status_text,
                                    is_online,
                                });
                            }
                        }
                    }
                    list.sort_by(|a, b| {
                        b.is_online
                            .cmp(&a.is_online)
                            .then_with(|| a.full_name.to_lowercase().cmp(&b.full_name.to_lowercase()))
                    });
                    Ok(list)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SearchGlobalPeers {
            query,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<ChatRecord>> = async {
                    let _permit = c.dc_semaphore(0).acquire_owned().await;
                    let found_raw = c
                        .client
                        .invoke(&tl::functions::contacts::Search {
                            broadcasts: true,
                            bots: true,
                            q: query,
                            limit: (limit as i32).clamp(1, 50),
                        })
                        .await?;
                    let tl::enums::contacts::Found::Found(found) = found_raw;
                    cache_tl_peer_infos(&c, &found.users, &found.chats).await;
                    let (mut my_res, global_res) = parse_contacts_found(&found, unix_now());
                    my_res.extend(global_res);
                    Ok(my_res)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SearchGlobal {
            query,
            limit,
            include_messages,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<GlobalSearchRemoteResult> = async {
                    let _permit = c.dc_semaphore(0).acquire_owned().await;
                    let found_raw = match c
                        .client
                        .invoke(&tl::functions::contacts::Search {
                            broadcasts: true,
                            bots: true,
                            q: query.clone(),
                            limit: (limit as i32).clamp(1, 50),
                        })
                        .await
                    {
                        Ok(r) => r,
                        Err(e) => {
                            let err_s = e.to_string();
                            if let Some(secs) = extract_flood_wait_secs(&err_s) {
                                return Ok(GlobalSearchRemoteResult {
                                    flood_wait_secs: Some(secs),
                                    ..Default::default()
                                });
                            }
                            return Err(anyhow!("contacts::Search failed: {err_s}"));
                        }
                    };
                    let tl::enums::contacts::Found::Found(found) = found_raw;
                    cache_tl_peer_infos(&c, &found.users, &found.chats).await;
                    let (my_results, global_results) = parse_contacts_found(&found, unix_now());

                    let mut global_messages = Vec::new();
                    let mut flood_wait_secs = None;
                    if include_messages {
                        match c
                            .client
                            .invoke(&tl::functions::messages::SearchGlobal {
                                broadcasts_only: false,
                                groups_only: false,
                                users_only: false,
                                folder_id: None,
                                community: None,
                                q: query,
                                filter: tl::enums::MessagesFilter::InputMessagesFilterEmpty,
                                min_date: 0,
                                max_date: 0,
                                offset_rate: 0,
                                offset_peer: tl::enums::InputPeer::Empty,
                                offset_id: 0,
                                limit: (limit as i32).clamp(1, 20),
                            })
                            .await
                        {
                            Ok(msgs_raw) => {
                                let (raw_msgs, users, chats) = match msgs_raw {
                                    tl::enums::messages::Messages::Messages(m) => {
                                        (m.messages, m.users, m.chats)
                                    }
                                    tl::enums::messages::Messages::Slice(m) => {
                                        (m.messages, m.users, m.chats)
                                    }
                                    tl::enums::messages::Messages::ChannelMessages(m) => {
                                        (m.messages, m.users, m.chats)
                                    }
                                    tl::enums::messages::Messages::NotModified(_) => {
                                        (Vec::new(), Vec::new(), Vec::new())
                                    }
                                };
                                cache_tl_peer_infos(&c, &users, &chats).await;
                                let mut peer_meta: HashMap<i64, (String, Option<String>, ChatType)> =
                                    HashMap::new();
                                for u in &users {
                                    if let tl::enums::User::User(user) = u {
                                        if let Some(cid) =
                                            PeerId::user(user.id).and_then(|id| id.bot_api_dialog_id())
                                        {
                                            let title = format!(
                                                "{} {}",
                                                user.first_name.as_deref().unwrap_or(""),
                                                user.last_name.as_deref().unwrap_or("")
                                            )
                                            .trim()
                                            .to_string();
                                            let title = if title.is_empty() {
                                                user.username
                                                    .clone()
                                                    .unwrap_or_else(|| format!("User #{cid}"))
                                            } else {
                                                title
                                            };
                                            peer_meta.insert(
                                                cid,
                                                (title, user.username.clone(), ChatType::Private),
                                            );
                                        }
                                    }
                                }
                                for ch in &chats {
                                    match ch {
                                        tl::enums::Chat::Chat(g) => {
                                            if let Some(cid) =
                                                PeerId::chat(g.id).and_then(|id| id.bot_api_dialog_id())
                                            {
                                                peer_meta
                                                    .insert(cid, (g.title.clone(), None, ChatType::Group));
                                            }
                                        }
                                        tl::enums::Chat::Channel(ch_obj) => {
                                            if let Some(cid) = PeerId::channel(ch_obj.id)
                                                .and_then(|id| id.bot_api_dialog_id())
                                            {
                                                let ct = if ch_obj.broadcast {
                                                    ChatType::Channel
                                                } else {
                                                    ChatType::Supergroup
                                                };
                                                peer_meta.insert(
                                                    cid,
                                                    (
                                                        ch_obj.title.clone(),
                                                        ch_obj.username.clone(),
                                                        ct,
                                                    ),
                                                );
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                for m_enum in raw_msgs {
                                    let tl::enums::Message::Message(mm) = m_enum else {
                                        continue;
                                    };
                                    let Some(cid) = tl_peer_to_chat_id(&mm.peer_id) else {
                                        continue;
                                    };
                                    let mid = mm.id as i64;
                                    let meta = peer_meta.get(&cid);
                                    let sender_name = mm
                                        .from_id
                                        .as_ref()
                                        .and_then(tl_peer_to_chat_id)
                                        .and_then(|sid| peer_meta.get(&sid).map(|m| m.0.clone()));
                                    let snippet = if !mm.message.trim().is_empty() {
                                        mm.message.clone()
                                    } else if mm.media.is_some() {
                                        "Медиа".to_string()
                                    } else {
                                        format!("Сообщение #{mid}")
                                    };
                                    global_messages.push(SearchHit {
                                        chat_id: cid,
                                        message_id: mid,
                                        snippet,
                                        is_deleted: false,
                                        is_from_edit_history: false,
                                        timestamp: mm.date as i64,
                                        chat_id_str: cid.to_string(),
                                        message_id_str: mid.to_string(),
                                        chat_title: meta.map(|m| m.0.clone()),
                                        chat_username: meta.and_then(|m| m.1.clone()),
                                        chat_type: meta.map(|m| m.2),
                                        sender_name,
                                        is_global: true,
                                    });
                                }
                            }
                            Err(e) => {
                                let err_s = e.to_string();
                                if let Some(secs) = extract_flood_wait_secs(&err_s) {
                                    flood_wait_secs = Some(secs);
                                }
                            }
                        }
                    }

                    Ok(GlobalSearchRemoteResult {
                        my_results,
                        global_results,
                        global_messages,
                        flood_wait_secs,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::JoinChannel {
            chat_id,
            username,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<ChatRecord> = async {
                    let mut peer = resolve_peer_ref(&c, chat_id).await;
                    if peer.is_none() {
                        if let Some(ref uname) = username {
                            let clean = uname.trim().trim_start_matches('@');
                            if !clean.is_empty() {
                                if let Ok(Some(resolved)) = c.client.resolve_username(clean).await {
                                    if let Ok(Some(pref)) = resolved.to_ref().await {
                                        c.cache_peer(chat_id, pref);
                                        peer = Some(pref);
                                    }
                                }
                            }
                        }
                    }
                    let peer = peer.ok_or_else(|| anyhow!("Channel peer {chat_id} not found"))?;
                    let input_peer: tl::enums::InputPeer = peer.into();
                    let input_channel = match input_peer {
                        tl::enums::InputPeer::Channel(ch) => {
                            tl::enums::InputChannel::Channel(tl::types::InputChannel {
                                channel_id: ch.channel_id,
                                access_hash: ch.access_hash,
                            })
                        }
                        _ => return Err(anyhow!("Peer {chat_id} is not a channel or supergroup")),
                    };
                    let join_res = c
                        .client
                        .invoke(&tl::functions::channels::JoinChannel {
                            channel: input_channel,
                        })
                        .await
                        .map_err(|e| anyhow!("channels::JoinChannel failed: {e}"))?;

                    let now = unix_now();
                    let mut joined_chat: Option<ChatRecord> = None;
                    match join_res {
                        tl::enums::messages::ChatInviteJoinResult::Ok(ok_res) => {
                            if let tl::enums::Updates::Updates(u) = &ok_res.updates {
                                cache_tl_peer_infos(&c, &u.users, &u.chats).await;
                                for ch in &u.chats {
                                    let rec_cid = match ch {
                                        tl::enums::Chat::Channel(ch_obj) => PeerId::channel(ch_obj.id)
                                            .and_then(|id| id.bot_api_dialog_id()),
                                        tl::enums::Chat::Chat(g) => PeerId::chat(g.id)
                                            .and_then(|id| id.bot_api_dialog_id()),
                                        _ => None,
                                    };
                                    if rec_cid == Some(chat_id) {
                                        joined_chat =
                                            chat_record_from_tl_chat_enum(ch, chat_id, now, Some(true));
                                    }
                                }
                            }
                        }
                        tl::enums::messages::ChatInviteJoinResult::WebView(_) => {
                            return Err(anyhow!("Канал требует подтверждения через бота"));
                        }
                    }

                    let dir_entry = {
                        let proc = c.state.lock_processor();
                        proc.vault()
                            .get_peer_directory_entry(chat_id)
                            .ok()
                            .flatten()
                    };
                    let mut chat_rec = joined_chat.unwrap_or_else(|| {
                        if let Some(d) = dir_entry {
                            ChatRecord {
                                chat_id,
                                chat_type: d.chat_type,
                                title: d.title,
                                username: d.username.or(username.clone()),
                                participants_count: d.participants_count,
                                is_verified: d.is_verified,
                                is_premium: d.is_premium,
                                is_bot: d.is_bot,
                                can_send_messages: d.can_send_messages,
                                photo_id: d.photo_id,
                                photo_id_str: d.photo_id.map(|id| id.to_string()),
                                is_member: Some(true),
                                updated_at: now,
                                ..Default::default()
                            }
                        } else {
                            ChatRecord {
                                chat_id,
                                chat_type: ChatType::Channel,
                                title: username
                                    .clone()
                                    .unwrap_or_else(|| format!("Channel #{chat_id}")),
                                username: username.clone(),
                                can_send_messages: false,
                                is_member: Some(true),
                                updated_at: now,
                                ..Default::default()
                            }
                        }
                    });
                    chat_rec.is_member = Some(true);
                    let final_rec = {
                        let mut proc = c.state.lock_processor();
                        let _ = proc.handle_event(IncomingEvent::ChatUpsert(chat_rec.clone()));
                        proc.vault().get_chat(chat_id).ok().flatten().unwrap_or(chat_rec)
                    };
                    let _ = c
                        .state
                        .events_tx
                        .send(DaemonPushEvent::ChatUpdated(final_rec.clone()));
                    Ok(final_rec)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchCallHistory {
            limit,
            missed_only,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<CallLogRecord>> = async {
                    let raw_opt = c
                        .client
                        .invoke(&tl::functions::messages::Search {
                            peer: tl::enums::InputPeer::Empty,
                            q: String::new(),
                            from_id: None,
                            saved_peer_id: None,
                            saved_reaction: None,
                            top_msg_id: None,
                            filter: tl::enums::MessagesFilter::InputMessagesFilterPhoneCalls(
                                tl::types::InputMessagesFilterPhoneCalls { missed: missed_only },
                            ),
                            min_date: 0,
                            max_date: 0,
                            offset_id: 0,
                            add_offset: 0,
                            limit: (limit as i32).clamp(1, 50),
                            max_id: 0,
                            min_id: 0,
                            hash: 0,
                        })
                        .await;

                    let (msgs, users, chats) = match raw_opt {
                        Ok(tl::enums::messages::Messages::Messages(m)) => {
                            (m.messages, m.users, m.chats)
                        }
                        Ok(tl::enums::messages::Messages::Slice(m)) => {
                            (m.messages, m.users, m.chats)
                        }
                        Ok(tl::enums::messages::Messages::ChannelMessages(m)) => {
                            (m.messages, m.users, m.chats)
                        }
                        Ok(tl::enums::messages::Messages::NotModified(_)) | Err(_) => {
                            (Vec::new(), Vec::new(), Vec::new())
                        }
                    };

                    cache_tl_peer_infos(&c, &users, &chats).await;
                    let mut user_names: HashMap<i64, (String, Option<String>)> = HashMap::new();
                    for u in users {
                        if let tl::enums::User::User(user) = u {
                            if let Some(cid) =
                                PeerId::user(user.id).and_then(|id| id.bot_api_dialog_id())
                            {
                                let n = format!(
                                    "{} {}",
                                    user.first_name.as_deref().unwrap_or(""),
                                    user.last_name.as_deref().unwrap_or("")
                                )
                                .trim()
                                .to_string();
                                let title = if n.is_empty() {
                                    user.username
                                        .clone()
                                        .unwrap_or_else(|| format!("User #{cid}"))
                                } else {
                                    n
                                };
                                user_names.insert(cid, (title, user.username));
                            }
                        }
                    }

                    let mut calls = Vec::new();
                    for m_enum in msgs {
                        if let tl::enums::Message::Service(ms) = m_enum {
                            if let tl::enums::MessageAction::PhoneCall(pc) = ms.action {
                                let cid = tl_peer_to_chat_id(&ms.peer_id).unwrap_or(0);
                                if cid == 0 {
                                    continue;
                                }
                                let (peer_title, peer_username) = user_names
                                    .get(&cid)
                                    .cloned()
                                    .unwrap_or_else(|| (format!("Пользователь #{cid}"), None));
                                let missed = matches!(
                                    pc.reason,
                                    Some(tl::enums::PhoneCallDiscardReason::Missed)
                                );
                                calls.push(CallLogRecord {
                                    call_id: pc.call_id,
                                    call_id_str: pc.call_id.to_string(),
                                    chat_id: cid,
                                    message_id: ms.id as i64,
                                    peer_title,
                                    peer_username,
                                    is_outgoing: ms.out,
                                    is_video: pc.video,
                                    missed,
                                    duration_secs: pc.duration,
                                    timestamp: ms.date as i64,
                                });
                            }
                        }
                    }
                    if calls.is_empty() {
                        let proc = c.state.lock_processor();
                        if let Ok(local_calls) = proc.vault().list_local_call_logs(missed_only, limit) {
                            calls = local_calls;
                        }
                    }
                    Ok(calls)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::EditMessage {
            chat_id,
            message_id,
            text,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<MessageRecord> = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let (clean_text, md_entities) = parse_markdown_to_mtproto_entities(&text);
                    let edit_input = if md_entities.is_empty() {
                        InputMessage::new().text(text.clone())
                    } else {
                        InputMessage::new()
                            .text(clean_text.clone())
                            .fmt_entities(md_entities.clone())
                    };
                    let stored_text = if md_entities.is_empty() { text } else { clean_text };
                    let stored_entities = parse_tl_entities(Some(&md_entities));
                    match c
                        .client
                        .edit_message(peer, message_id as i32, edit_input)
                        .await
                    {
                        Ok(()) => {}
                        Err(e) if e.to_string().contains("MESSAGE_NOT_MODIFIED") => {}
                        Err(e) => return Err(anyhow!("MTProto edit_message failed: {e}")),
                    }
                    maybe_force_offline_in_ghost(&c).await;

                    let now = unix_now();
                    let updated_msg = {
                        let mut proc = c.state.lock_processor();
                        let save_history = proc.settings().ghost.save_edit_history;
                        let _ = proc.vault_mut().update_message_text(
                            chat_id,
                            message_id,
                            &stored_text,
                            now,
                            save_history,
                        );
                        let _ = proc.vault_mut().update_message_entities(
                            chat_id,
                            message_id,
                            &stored_entities,
                        );
                        proc.vault()
                            .get_message(chat_id, message_id)
                            .ok()
                            .flatten()
                            .unwrap_or(MessageRecord {
                                chat_id,
                                message_id,
                                sender_id: Some(c.me_user_id),
                                text: stored_text.clone(),
                                sent_at: now,
                                edited_at: Some(now),
                                is_outgoing: true,
                                ..Default::default()
                            })
                    };
                    let _ = c.state.events_tx.send(DaemonPushEvent::MessageEdited {
                        chat_id,
                        message_id,
                        new_text: stored_text,
                        edited_at: now,
                    });
                    Ok(updated_msg)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ForwardMessages {
            from_chat_id,
            to_chat_id,
            message_ids,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<MessageRecord>> = async {
                    let from_peer = resolve_peer_ref(&c, from_chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Source peer {} not found", from_chat_id))?;
                    let to_peer = resolve_peer_ref(&c, to_chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Destination peer {} not found", to_chat_id))?;
                    let ids_i32: Vec<i32> = message_ids.iter().map(|&id| id as i32).collect();
                    let forwarded = c
                        .client
                        .forward_messages(to_peer, &ids_i32, from_peer)
                        .await
                        .map_err(|e| anyhow!("MTProto forward_messages failed: {e}"))?;

                    let mut out = Vec::new();
                    for msg in forwarded.into_iter().flatten() {
                        let mut rec = grammers_message_to_record(&msg);
                        if rec.chat_id == 0 {
                            rec.chat_id = to_chat_id;
                        }
                        record_and_broadcast_sent(&c, &rec);
                        out.push(rec);
                    }
                    maybe_force_offline_in_ghost(&c).await;
                    Ok(out)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::PinMessage {
            chat_id,
            message_id,
            silent,
            unpin,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<()> = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    c.client
                        .invoke(&tl::functions::messages::UpdatePinnedMessage {
                            silent,
                            unpin,
                            pm_oneside: false,
                            peer: peer.into(),
                            id: message_id as i32,
                        })
                        .await
                        .map_err(|e| anyhow!("MTProto update_pinned_message failed: {e}"))?;
                    let _ = c.state.events_tx.send(DaemonPushEvent::MessagePinned {
                        chat_id,
                        message_id,
                        unpinned: unpin,
                    });
                    maybe_force_offline_in_ghost(&c).await;
                    Ok(())
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendReaction {
            chat_id,
            message_id,
            emoji,
            custom_emoji_id,
            remove,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<MessageReactionRecord>> = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;

                    // Preserve existing chosen reactions for Telegram Premium multi-reactions (up to 3 per message!)
                    let existing_chosen: Vec<tl::enums::Reaction> = {
                        let proc = c.state.lock_processor();
                        proc.vault()
                            .get_message(chat_id, message_id)
                            .ok()
                            .flatten()
                            .map(|m| {
                                m.reactions
                                    .into_iter()
                                    .filter(|r| r.chosen)
                                    .filter_map(|r| {
                                        if let Some(cid) = r.custom_emoji_id.or_else(|| {
                                            r.custom_emoji_id_str
                                                .as_deref()
                                                .and_then(|s| s.parse::<i64>().ok())
                                        }) {
                                            Some(tl::enums::Reaction::CustomEmoji(
                                                tl::types::ReactionCustomEmoji { document_id: cid },
                                            ))
                                        } else if !r.emoji.trim().is_empty() {
                                            Some(tl::enums::Reaction::Emoji(
                                                tl::types::ReactionEmoji {
                                                    emoticon: r.emoji.trim().to_string(),
                                                },
                                            ))
                                        } else {
                                            None
                                        }
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    };

                    let target_tl: Option<tl::enums::Reaction> = if let Some(doc_id) = custom_emoji_id {
                        Some(tl::enums::Reaction::CustomEmoji(
                            tl::types::ReactionCustomEmoji {
                                document_id: doc_id,
                            },
                        ))
                    } else if let Some(ref em) = emoji {
                        let clean = em.trim().to_string();
                        if clean.is_empty() {
                            None
                        } else {
                            Some(tl::enums::Reaction::Emoji(tl::types::ReactionEmoji {
                                emoticon: clean,
                            }))
                        }
                    } else {
                        None
                    };

                    let max_reactions = {
                        let acc = c.state.lock_accounts();
                        if acc.active_account().is_premium {
                            3usize
                        } else {
                            1usize
                        }
                    };

                    let mut reaction_vec: Vec<tl::enums::Reaction> = if remove {
                        if let Some(ref tgt) = target_tl {
                            existing_chosen
                                .into_iter()
                                .filter(|r| r != tgt)
                                .collect()
                        } else {
                            Vec::new()
                        }
                    } else if let Some(ref tgt) = target_tl {
                        let mut next = existing_chosen;
                        if !next.contains(tgt) {
                            next.push(tgt.clone());
                        }
                        // Official Telegram limits: 3 reactions for Premium, 1 for regular users
                        while next.len() > max_reactions {
                            next.remove(0);
                        }
                        next
                    } else {
                        Vec::new()
                    };

                    let invoke_result = c
                        .client
                        .invoke(&tl::functions::messages::SendReaction {
                            big: false,
                            add_to_recent: !remove && !reaction_vec.is_empty(),
                            peer: peer.into(),
                            msg_id: message_id as i32,
                            reaction: Some(reaction_vec.clone()),
                        })
                        .await;

                    // Graceful fallback for non-Premium accounts or chats capped at 1 reaction
                    let updates_res = match invoke_result {
                        Ok(u) => u,
                        Err(err)
                            if !remove
                                && reaction_vec.len() > 1
                                && err.to_string().contains("REACTIONS_TOO_MANY") =>
                        {
                            reaction_vec = target_tl.into_iter().collect();
                            c.client
                                .invoke(&tl::functions::messages::SendReaction {
                                    big: false,
                                    add_to_recent: !reaction_vec.is_empty(),
                                    peer: peer.into(),
                                    msg_id: message_id as i32,
                                    reaction: Some(reaction_vec),
                                })
                                .await
                                .map_err(|e| anyhow!("MTProto send_reaction failed: {e}"))?
                        }
                        Err(e) => return Err(anyhow!("MTProto send_reaction failed: {e}")),
                    };

                    // Ghost Mode: immediately send offline packet after reaction if hide_online_status is active
                    let should_force_offline = {
                        let proc = c.state.lock_processor();
                        !crate::interceptor::GhostPolicy::should_send_online(proc.settings())
                    };
                    if should_force_offline {
                        let _ = c
                            .client
                            .invoke(&tl::functions::account::UpdateStatus { offline: true })
                            .await;
                    }

                    let update_list = match updates_res {
                        tl::enums::Updates::Updates(u) => u.updates,
                        tl::enums::Updates::Combined(u) => u.updates,
                        tl::enums::Updates::UpdateShort(u) => vec![u.update],
                        _ => Vec::new(),
                    };

                    let parsed_from_server = update_list.iter().find_map(|upd| {
                        if let tl::enums::Update::MessageReactions(mr) = upd {
                            if mr.msg_id == message_id as i32 {
                                return Some(parse_tl_reactions(Some(&mr.reactions)));
                            }
                        }
                        None
                    });

                    let final_reactions = {
                        let proc = c.state.lock_processor();
                        let updated = if let Some(server_r) = parsed_from_server {
                            server_r
                        } else {
                            let existing = proc
                                .vault()
                                .get_message(chat_id, message_id)
                                .ok()
                                .flatten()
                                .map(|m| m.reactions)
                                .unwrap_or_default();
                            crate::ipc::apply_reaction_toggle(
                                &existing,
                                emoji.as_deref(),
                                custom_emoji_id,
                                remove,
                                max_reactions,
                            )
                        };
                        let _ = proc.vault().update_message_reactions(
                            chat_id,
                            message_id,
                            &updated,
                        );
                        updated
                    };

                    let _ = c
                        .state
                        .events_tx
                        .send(DaemonPushEvent::MessageReactionsUpdated {
                            chat_id,
                            message_id,
                            reactions: final_reactions.clone(),
                        });
                    Ok(final_reactions)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchOlderHistory {
            chat_id,
            before_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<MessageRecord>> = async {
                    let mut peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {} not found", chat_id))?;
                    let mut fetched = Vec::new();
                    for attempt in 0..2 {
                        let mut iter = c
                            .client
                            .iter_messages(peer)
                            .offset_id(before_id as i32)
                            .limit(limit);
                        let mut first_err: Option<String> = None;
                        loop {
                            match iter.next().await {
                                Ok(Some(msg)) => {
                                    if msg.id() as i64 >= before_id {
                                        continue;
                                    }
                                    cache_message_documents(&c, &msg);
                                    if let Some(sender) = msg.sender() {
                                        if let Ok(Some(sref)) = sender.to_ref().await {
                                            if let Some(sid) = sender.id().bot_api_dialog_id() {
                                                c.cache_peer(sid, sref);
                                            }
                                        }
                                    }
                                    let mut rec = grammers_message_to_record(&msg);
                                    if rec.chat_id == 0 {
                                        rec.chat_id = chat_id;
                                    }
                                    {
                                        let mut proc = c.state.lock_processor();
                                        let _ = proc.handle_event(IncomingEvent::NewMessage(rec.clone()));
                                    }
                                    fetched.push(rec);
                                }
                                Ok(None) => break,
                                Err(e) => {
                                    first_err = Some(e.to_string());
                                    break;
                                }
                            }
                        }
                        if let Some(err_str) = first_err {
                            if attempt == 0
                                && fetched.is_empty()
                                && (err_str.contains("CHANNEL_INVALID")
                                    || err_str.contains("PEER_ID_INVALID"))
                            {
                                let uname_opt = {
                                    let proc = c.state.lock_processor();
                                    proc.vault()
                                        .get_chat(chat_id)
                                        .ok()
                                        .flatten()
                                        .and_then(|ch| ch.username)
                                        .or_else(|| {
                                            proc.vault()
                                                .get_peer_directory_entry(chat_id)
                                                .ok()
                                                .flatten()
                                                .and_then(|e| e.username)
                                        })
                                };
                                if let Some(uname) = uname_opt {
                                    if let Ok(Some(resolved)) = c.client.resolve_username(&uname).await {
                                        if let Ok(Some(new_ref)) = resolved.to_ref().await {
                                            c.cache_peer(chat_id, new_ref);
                                            peer = new_ref;
                                            continue;
                                        }
                                    }
                                }
                            }
                            if fetched.is_empty() {
                                return Err(anyhow!("FetchOlderHistory failed for {chat_id}: {err_str}"));
                            }
                        }
                        break;
                    }
                    Ok(fetched)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::MuteChat {
            chat_id,
            muted,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let peer = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {chat_id} not found"))?;
                    c.client
                        .invoke(&tl::functions::account::UpdateNotifySettings {
                            peer: tl::enums::InputNotifyPeer::Peer(tl::types::InputNotifyPeer {
                                peer: peer.into(),
                            }),
                            settings: tl::enums::InputPeerNotifySettings::Settings(
                                tl::types::InputPeerNotifySettings {
                                    show_previews: None,
                                    silent: Some(muted),
                                    mute_until: Some(if muted { i32::MAX } else { 0 }),
                                    sound: None,
                                    stories_muted: None,
                                    stories_hide_sender: None,
                                    stories_sound: None,
                                },
                            ),
                        })
                        .await
                        .map_err(|e| anyhow!("MTProto updateNotifySettings failed: {e}"))?;

                    let updated_chat = {
                        let proc = c.state.lock_processor();
                        let _ = proc.vault().update_chat_mute(chat_id, muted);
                        proc.vault().get_chat(chat_id).ok().flatten()
                    };
                    if let Some(ch) = updated_chat {
                        let _ = c.state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                    }
                    Ok(muted)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UploadProfilePhoto { file_path, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                struct TempFileCleanup(PathBuf);
                impl Drop for TempFileCleanup {
                    fn drop(&mut self) {
                        let _ = std::fs::remove_file(&self.0);
                    }
                }
                let _cleanup = TempFileCleanup(file_path.clone());
                let res: Result<Option<String>> = async {
                    let uploaded = c
                        .client
                        .upload_file(&file_path)
                        .await
                        .map_err(|e| anyhow!("MTProto upload_file profile photo failed: {e}"))?;
                    let photo_res = c
                        .client
                        .invoke(&tl::functions::photos::UploadProfilePhoto {
                            fallback: false,
                            bot: None,
                            file: Some(uploaded.raw),
                            video: None,
                            video_start_ts: None,
                            video_emoji_markup: None,
                        })
                        .await
                        .map_err(|e| anyhow!("MTProto UploadProfilePhoto failed: {e}"))?;

                    let new_photo_id = match photo_res {
                        tl::enums::photos::Photo::Photo(p) => match p.photo {
                            tl::enums::Photo::Photo(ph) => Some(ph.id),
                            tl::enums::Photo::Empty(e) => Some(e.id),
                        },
                    };

                    let now = unix_now();
                    c.mark_has_avatar(c.me_user_id, now);
                    if let Some(pid) = new_photo_id {
                        {
                            let proc = c.state.lock_processor();
                            let _ = proc
                                .vault()
                                .upsert_peer_photo(c.me_user_id, Some(pid), None, now);
                        }
                        let _ = c.state.events_tx.send(DaemonPushEvent::PeerPhotoUpdated {
                            peer_id: c.me_user_id,
                            photo_id: Some(pid),
                            photo_id_str: Some(pid.to_string()),
                            stripped_thumb: None,
                        });
                    }
                    Ok(new_photo_id.map(|id| id.to_string()))
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdateProfileColor {
            for_profile,
            color_id,
            background_emoji_id,
            collectible_id,
            reset,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let color = if reset {
                        None
                    } else if let Some(cid) = collectible_id {
                        Some(tl::enums::PeerColor::InputPeerColorCollectible(
                            tl::types::InputPeerColorCollectible { collectible_id: cid },
                        ))
                    } else {
                        Some(tl::enums::PeerColor::Color(tl::types::PeerColor {
                            color: color_id,
                            background_emoji_id,
                        }))
                    };

                    let ok = c
                        .client
                        .invoke(&tl::functions::account::UpdateColor { for_profile, color })
                        .await
                        .map_err(|e| anyhow!("MTProto account::UpdateColor failed: {e}"))?;
                    Ok(ok)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdateProfileInfo {
            first_name,
            last_name,
            about,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let clean_first = first_name.map(|s| s.trim().to_string());
                    let clean_last = last_name.map(|s| s.trim().to_string());
                    let clean_about = about.map(|s| s.trim().to_string());
                    c.client
                        .invoke(&tl::functions::account::UpdateProfile {
                            first_name: clean_first.clone(),
                            last_name: clean_last.clone(),
                            about: clean_about,
                        })
                        .await
                        .map_err(|e| anyhow!("MTProto account::UpdateProfile failed: {e}"))?;

                    if let Some(ref f) = clean_first {
                        let full = match clean_last.as_deref().filter(|l| !l.is_empty()) {
                            Some(l) => format!("{f} {l}"),
                            None => f.clone(),
                        };
                        if !full.is_empty() {
                            let mut am = c.state.lock_accounts();
                            let active = am.active_account();
                            let _ = am.update_active_profile(
                                full,
                                active.username,
                                active.phone_masked,
                                active.user_id.unwrap_or(c.me_user_id),
                                active.is_premium,
                            );
                        }
                    }
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdateEmojiStatus {
            document_id,
            collectible_id,
            clear,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let emoji_status = if clear {
                        tl::enums::EmojiStatus::Empty
                    } else if let Some(cid) = collectible_id {
                        tl::enums::EmojiStatus::InputEmojiStatusCollectible(
                            tl::types::InputEmojiStatusCollectible {
                                collectible_id: cid,
                                until: None,
                            },
                        )
                    } else if let Some(did) = document_id {
                        tl::enums::EmojiStatus::Status(tl::types::EmojiStatus {
                            document_id: did,
                            until: None,
                        })
                    } else {
                        tl::enums::EmojiStatus::Empty
                    };

                    let ok = c
                        .client
                        .invoke(&tl::functions::account::UpdateEmojiStatus { emoji_status })
                        .await
                        .map_err(|e| anyhow!("MTProto account::UpdateEmojiStatus failed: {e}"))?;
                    Ok(ok)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchStickerSetByDoc {
            document_id,
            chat_id,
            message_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<tg_core::ipc::StickerSetDetailsResponse> = async {
                    let mut cached_doc = {
                        let guard = c.doc_cache.lock().unwrap_or_else(|p| p.into_inner());
                        guard.get(&document_id).cloned()
                    };

                    if cached_doc.is_none() {
                        if let (Some(cid), Some(mid)) = (chat_id, message_id) {
                            if let Some(pref) = resolve_peer_ref(&c, cid).await {
                                if let Ok(msgs) =
                                    c.client.get_messages_by_id(pref, &[mid as i32]).await
                                {
                                    for m in msgs.into_iter().flatten() {
                                        cache_message_documents(&c, &m);
                                        if let Some(grammers_client::media::Media::Sticker(st)) =
                                            m.media()
                                        {
                                            if let Some(tl::enums::Document::Document(doc)) =
                                                &st.document.raw.document
                                            {
                                                cached_doc = Some(doc.clone());
                                            }
                                        } else if let Some(
                                            grammers_client::media::Media::Document(doc_wrap),
                                        ) = m.media()
                                        {
                                            if let Some(tl::enums::Document::Document(doc)) =
                                                &doc_wrap.raw.document
                                            {
                                                cached_doc = Some(doc.clone());
                                            }
                                        }
                                    }
                                }
                            }
                            if cached_doc.is_none() {
                                let guard = c.doc_cache.lock().unwrap_or_else(|p| p.into_inner());
                                cached_doc = guard.get(&document_id).cloned();
                            }
                        }
                    }

                    // Fallback: fetch document via messages::GetCustomEmojiDocuments if still missing
                    if cached_doc.is_none() && document_id != 0 {
                        if let Ok(docs) = c
                            .client
                            .invoke(&tl::functions::messages::GetCustomEmojiDocuments {
                                document_id: vec![document_id],
                            })
                            .await
                        {
                            for d in docs {
                                if let tl::enums::Document::Document(doc) = d {
                                    let is_match = doc.id == document_id;
                                    c.cache_document(doc.clone());
                                    if is_match {
                                        cached_doc = Some(doc);
                                    }
                                }
                            }
                        }
                    }

                    let doc = cached_doc.ok_or_else(|| {
                        anyhow!("Sticker document {document_id} is not available in cache")
                    })?;

                    let input_set = extract_input_stickerset(&doc).ok_or_else(|| {
                        anyhow!("Document {document_id} has no stickerset attribute")
                    })?;

                    let full = c
                        .client
                        .invoke(&tl::functions::messages::GetStickerSet {
                            stickerset: input_set,
                            hash: 0,
                        })
                        .await
                        .map_err(|e| anyhow!("MTProto GetStickerSet failed: {e}"))?;

                    let tl::enums::messages::StickerSet::Set(full_set) = full else {
                        return Err(anyhow!("Unexpected StickerSet::NotModified response"));
                    };
                    let tl::enums::StickerSet::Set(set_meta) = full_set.set;
                    let is_emoji = set_meta.emojis;
                    let pack_title = set_meta.title.clone();
                    let short_name = set_meta.short_name.clone();

                    let mut stickers = Vec::with_capacity(full_set.documents.len());
                    for doc_enum in full_set.documents {
                        if let tl::enums::Document::Document(d) = doc_enum {
                            let info = inspect_tl_document(&d, false, false, false, 0, d.id);
                            let custom_attr = d.attributes.iter().find_map(|a| match a {
                                tl::enums::DocumentAttribute::CustomEmoji(ce) => {
                                    Some((ce.alt.clone(), !ce.free, ce.text_color))
                                }
                                _ => None,
                            });
                            let emoji = custom_attr
                                .as_ref()
                                .map(|(alt, _, _)| alt.clone())
                                .filter(|s| !s.trim().is_empty())
                                .or(info.sticker_emoji.clone())
                                .unwrap_or_else(|| "✨".to_string());
                            let is_premium = is_emoji
                                && custom_attr.as_ref().is_none_or(|(_, prem, _)| *prem);
                            let text_color = set_meta.text_color
                                || custom_attr.as_ref().is_some_and(|(_, _, tc)| *tc);
                            let ext = ext_from_name_or_mime(
                                Some(&info.file_name),
                                &info.mime_type,
                                "webp",
                            );
                            let did = d.id;
                            c.cache_document(d);
                            stickers.push(StickerItem {
                                document_id: did,
                                document_id_str: did.to_string(),
                                emoji,
                                pack_title: pack_title.clone(),
                                pack_short_name: Some(short_name.clone()),
                                format: ext,
                                is_premium,
                                preview_url: Some(format!("/api/documents/{did}/thumb")),
                                full_url: Some(format!("/api/documents/{did}")),
                                text_color,
                            });
                        }
                    }

                    Ok(tg_core::ipc::StickerSetDetailsResponse {
                        id: set_meta.id,
                        id_str: set_meta.id.to_string(),
                        access_hash: set_meta.access_hash,
                        access_hash_str: set_meta.access_hash.to_string(),
                        short_name,
                        title: pack_title,
                        installed: set_meta.installed_date.is_some(),
                        archived: set_meta.archived,
                        is_emoji,
                        count: set_meta.count.max(stickers.len() as i32),
                        stickers,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SetStickerSetInstalled {
            set_id,
            access_hash,
            short_name,
            install,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let stickerset = if set_id != 0 {
                        tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
                            id: set_id,
                            access_hash,
                        })
                    } else if let Some(sn) = short_name.filter(|s| !s.trim().is_empty()) {
                        tl::enums::InputStickerSet::ShortName(tl::types::InputStickerSetShortName {
                            short_name: sn,
                        })
                    } else {
                        return Err(anyhow!("Missing sticker set id/short_name"));
                    };

                    if install {
                        c.client
                            .invoke(&tl::functions::messages::InstallStickerSet {
                                stickerset,
                                archived: false,
                            })
                            .await
                            .map_err(|e| anyhow!("MTProto InstallStickerSet failed: {e}"))?;
                        Ok(true)
                    } else {
                        c.client
                            .invoke(&tl::functions::messages::UninstallStickerSet { stickerset })
                            .await
                            .map_err(|e| anyhow!("MTProto UninstallStickerSet failed: {e}"))?;
                        Ok(false)
                    }
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchChatSharedTab {
            chat_id,
            tab,
            limit,
            offset_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<SharedTabResponse> = async {
                    let input_peer: tl::enums::InputPeer = if chat_id == c.me_user_id {
                        tl::enums::InputPeer::PeerSelf
                    } else {
                        let pref = resolve_peer_ref(&c, chat_id)
                            .await
                            .ok_or_else(|| anyhow!("Peer for chat_id {chat_id} not found"))?;
                        pref.into()
                    };
                    let filter_fn = || match tab.as_str() {
                        "media" => tl::enums::MessagesFilter::InputMessagesFilterPhotoVideo,
                        "files" => tl::enums::MessagesFilter::InputMessagesFilterDocument,
                        "links" => tl::enums::MessagesFilter::InputMessagesFilterUrl,
                        "music" => tl::enums::MessagesFilter::InputMessagesFilterMusic,
                        "voice" => tl::enums::MessagesFilter::InputMessagesFilterRoundVoice,
                        _ => tl::enums::MessagesFilter::InputMessagesFilterPhotoVideo,
                    };
                    let target = limit.clamp(1, 200);
                    let mut cur_offset_id = offset_id.max(0);
                    let mut out = Vec::with_capacity(target);
                    let mut seen_ids = HashSet::with_capacity(target);
                    let mut total_count: Option<i32> = None;
                    let mut exhausted = false;

                    for _page in 0..3 {
                        if out.len() >= target {
                            break;
                        }
                        let batch_limit = ((target - out.len()).min(100)) as i32;
                        let search_res = tokio::time::timeout(
                            Duration::from_secs(12),
                            c.client.invoke(&tl::functions::messages::Search {
                                peer: input_peer.clone(),
                                q: String::new(),
                                from_id: None,
                                saved_peer_id: None,
                                saved_reaction: None,
                                top_msg_id: None,
                                filter: filter_fn(),
                                min_date: 0,
                                max_date: 0,
                                offset_id: cur_offset_id,
                                add_offset: 0,
                                limit: batch_limit,
                                max_id: 0,
                                min_id: 0,
                                hash: 0,
                            }),
                        )
                        .await
                        .map_err(|_| anyhow!("messages::Search timed out"))?
                        .map_err(|e| anyhow!("messages::Search failed: {e}"))?;

                        let (raw_msgs, users, chats, page_count) = match search_res {
                            tl::enums::messages::Messages::Messages(m) => {
                                let cnt = m.messages.len() as i32;
                                (m.messages, m.users, m.chats, Some(cnt))
                            }
                            tl::enums::messages::Messages::Slice(m) => {
                                (m.messages, m.users, m.chats, Some(m.count))
                            }
                            tl::enums::messages::Messages::ChannelMessages(m) => {
                                (m.messages, m.users, m.chats, Some(m.count))
                            }
                            tl::enums::messages::Messages::NotModified(_) => {
                                (Vec::new(), Vec::new(), Vec::new(), total_count)
                            }
                        };
                        if total_count.is_none() {
                            total_count = page_count;
                        }
                        let raw_len = raw_msgs.len();
                        if raw_len == 0 {
                            exhausted = true;
                            break;
                        }

                        cache_tl_peer_infos(&c, &users, &chats).await;
                        let peer_names = build_peer_name_map(&users, &chats);

                        let mut min_raw_id = i32::MAX;
                        for m_enum in raw_msgs {
                            let tl::enums::Message::Message(mm) = m_enum else {
                                continue;
                            };
                            min_raw_id = min_raw_id.min(mm.id);
                            let msg_id = mm.id as i64;
                            if !seen_ids.insert(msg_id) {
                                continue;
                            }
                            let sender_id = mm.from_id.as_ref().and_then(tl_peer_to_chat_id);
                            let sender_name = sender_id.and_then(|sid| peer_names.get(&sid).cloned());
                            let mut has_media = false;
                            let mut media_kind: Option<MediaKind> = None;
                            let mut media_file_name: Option<String> = None;
                            let mut media_duration_secs: Option<i32> = None;
                            let mut media_size_bytes: Option<i64> = None;
                            let mut document_id_str: Option<String> = None;
                            let mut voice_waveform: Option<Vec<u8>> = None;

                            let parsed_entities = parse_tl_entities(mm.entities.as_ref());
                            let mut web_page_rec = None;
                            if let Some(ref media) = mm.media {
                                match media {
                                    tl::enums::MessageMedia::Photo(_) => {
                                        has_media = true;
                                        media_kind = Some(MediaKind::Photo);
                                        media_file_name = Some(format!("photo_{chat_id}_{msg_id}.jpg"));
                                    }
                                    tl::enums::MessageMedia::Document(md) => {
                                        if let Some(tl::enums::Document::Document(doc)) = &md.document {
                                            let info = inspect_tl_document(
                                                doc,
                                                md.round,
                                                md.video,
                                                md.voice,
                                                chat_id,
                                                msg_id,
                                            );
                                            has_media = true;
                                            media_kind = Some(info.kind);
                                            media_file_name = Some(info.file_name);
                                            media_duration_secs = info.duration_secs;
                                            media_size_bytes = Some(doc.size);
                                            document_id_str = Some(doc.id.to_string());
                                            voice_waveform = info.voice_waveform;
                                            c.cache_document(doc.clone());
                                        }
                                    }
                                    tl::enums::MessageMedia::WebPage(wp) => {
                                        if let tl::enums::WebPage::Page(page) = &wp.webpage {
                                            web_page_rec = Some(tg_core::models::WebPagePreviewRecord {
                                                url: page.url.clone(),
                                                site_name: page.site_name.clone(),
                                                title: page.title.clone(),
                                                description: page.description.clone(),
                                                page_type: page.r#type.clone(),
                                                has_photo: page.photo.is_some(),
                                                has_document: page.document.is_some(),
                                                is_small_media: false,
                                                media_url: None,
                                                stripped_thumb: None,
                                                photo_width: None,
                                                photo_height: None,
                                            });
                                        }
                                    }
                                    _ => {}
                                }
                            }

                            out.push(MessageRecord {
                                chat_id,
                                message_id: msg_id,
                                sender_id,
                                sender_name,
                                text: mm.message,
                                reply_to_msg_id: None,
                                sent_at: mm.date as i64,
                                edited_at: mm.edit_date.map(|d| d as i64),
                                is_outgoing: mm.out,
                                is_deleted: false,
                                deleted_at: None,
                                has_media,
                                media_kind,
                                media_file_name,
                                media_duration_secs,
                                media_size_bytes,
                                reactions: Vec::new(),
                                fwd_from_name: None,
                                fwd_from_chat_id: None,
                                fwd_from_msg_id: None,
                                grouped_id: mm.grouped_id,
                                grouped_id_str: mm.grouped_id.map(|g| g.to_string()),
                                views: mm.views,
                                forwards: mm.forwards,
                                post_author: mm.post_author,
                                media_width: None,
                                media_height: None,
                                entities: parsed_entities,
                                has_media_spoiler: false,
                                voice_waveform,
                                web_page: web_page_rec,
                                document_id_str,
                                service_action: None,
                                media_unread: mm.media_unread,
                            });
                        }

                        if raw_len < batch_limit as usize || min_raw_id == i32::MAX || min_raw_id <= 1 {
                            exhausted = true;
                            break;
                        }
                        if cur_offset_id > 0 && min_raw_id >= cur_offset_id {
                            exhausted = true;
                            break;
                        }
                        cur_offset_id = min_raw_id;
                    }

                    let next_offset_id = out.last().map(|m| m.message_id);
                    let has_more = !exhausted && !out.is_empty();
                    Ok(SharedTabResponse {
                        items: out,
                        total_count,
                        has_more,
                        next_offset_id,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchChatParticipants {
            chat_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<tg_core::models::GroupMemberRecord>> = async {
                    let pref = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {chat_id} not found"))?;
                    let now = unix_now();
                    let mut role_map: HashMap<i64, String> = HashMap::new();
                    let mut ordered_ids: Vec<i64> = Vec::new();
                    let mut users_list: Vec<tl::enums::User> = Vec::new();

                    match pref.id.kind() {
                        PeerKind::Chat => {
                            let bare_chat_id = pref
                                .id
                                .bare_id()
                                .ok_or_else(|| anyhow!("Missing bare chat_id for {chat_id}"))?;
                            let full = c
                                .client
                                .invoke(&tl::functions::messages::GetFullChat {
                                    chat_id: bare_chat_id,
                                })
                                .await
                                .map_err(|e| anyhow!("GetFullChat failed: {e}"))?;
                            let tl::enums::messages::ChatFull::Full(cf) = full;
                            cache_tl_peer_infos(&c, &cf.users, &cf.chats).await;
                            users_list = cf.users;
                            if let tl::enums::ChatFull::Full(inner) = cf.full_chat {
                                if let tl::enums::ChatParticipants::Participants(ps) =
                                    inner.participants
                                {
                                    for p in ps.participants {
                                        match p {
                                            tl::enums::ChatParticipant::Creator(cr) => {
                                                role_map.insert(cr.user_id, "owner".to_string());
                                                ordered_ids.push(cr.user_id);
                                            }
                                            tl::enums::ChatParticipant::Admin(ad) => {
                                                role_map.insert(ad.user_id, "admin".to_string());
                                                ordered_ids.push(ad.user_id);
                                            }
                                            tl::enums::ChatParticipant::Participant(pt) => {
                                                ordered_ids.push(pt.user_id);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        PeerKind::Channel => {
                            let bare_ch_id = pref
                                .id
                                .bare_id()
                                .ok_or_else(|| anyhow!("Missing bare channel_id for {chat_id}"))?;
                            let input_ch = tl::enums::InputChannel::Channel(
                                tl::types::InputChannel {
                                    channel_id: bare_ch_id,
                                    access_hash: pref.auth.hash(),
                                },
                            );
                            let res = c
                                .client
                                .invoke(&tl::functions::channels::GetParticipants {
                                    channel: input_ch,
                                    filter: tl::enums::ChannelParticipantsFilter::ChannelParticipantsRecent,
                                    offset: 0,
                                    limit: limit.clamp(1, 200) as i32,
                                    hash: 0,
                                })
                                .await
                                .map_err(|e| anyhow!("channels::GetParticipants failed: {e}"))?;
                            if let tl::enums::channels::ChannelParticipants::Participants(cp) = res
                            {
                                cache_tl_peer_infos(&c, &cp.users, &cp.chats).await;
                                users_list = cp.users;
                                for p in cp.participants {
                                    match p {
                                        tl::enums::ChannelParticipant::Creator(cr) => {
                                            role_map.insert(cr.user_id, "owner".to_string());
                                            ordered_ids.push(cr.user_id);
                                        }
                                        tl::enums::ChannelParticipant::Admin(ad) => {
                                            role_map.insert(ad.user_id, "admin".to_string());
                                            ordered_ids.push(ad.user_id);
                                        }
                                        tl::enums::ChannelParticipant::Participant(pt) => {
                                            ordered_ids.push(pt.user_id);
                                        }
                                        tl::enums::ChannelParticipant::ParticipantSelf(ps) => {
                                            ordered_ids.push(ps.user_id);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        _ => {}
                    }

                    let mut user_by_id: HashMap<i64, tl::types::User> = HashMap::new();
                    for u_enum in users_list {
                        if let tl::enums::User::User(u) = u_enum {
                            user_by_id.insert(u.id, u);
                        }
                    }

                    let mut members: Vec<tg_core::models::GroupMemberRecord> = Vec::new();
                    let mut seen = HashSet::new();
                    for uid in ordered_ids {
                        if !seen.insert(uid) {
                            continue;
                        }
                        let Some(u) = user_by_id.get(&uid) else {
                            continue;
                        };
                        let full_name = [
                            u.first_name.as_deref().unwrap_or(""),
                            u.last_name.as_deref().unwrap_or(""),
                        ]
                        .join(" ")
                        .trim()
                        .to_string();
                        let display_name = if full_name.is_empty() {
                            u.username
                                .clone()
                                .map(|s| format!("@{s}"))
                                .unwrap_or_else(|| format!("User {uid}"))
                        } else {
                            full_name
                        };
                        let photo_id_str = u.photo.as_ref().and_then(|p| match p {
                            tl::enums::UserProfilePhoto::Photo(ph) => Some(ph.photo_id.to_string()),
                            tl::enums::UserProfilePhoto::Empty => None,
                        });
                        let (status_text, is_online) = format_user_status(&u.status, now);
                        members.push(tg_core::models::GroupMemberRecord {
                            user_id: uid,
                            full_name: display_name,
                            username: u.username.clone(),
                            photo_id_str,
                            is_online,
                            status_text: if u.bot {
                                "бот".to_string()
                            } else {
                                status_text
                            },
                            role: role_map.get(&uid).cloned(),
                            is_bot: u.bot,
                            is_premium: u.premium,
                        });
                    }

                    // Sort: owner/admin first, then online, then alphabetical
                    members.sort_by(|a, b| {
                        let rank = |m: &tg_core::models::GroupMemberRecord| match m.role.as_deref()
                        {
                            Some("owner") => 0,
                            Some("admin") => 1,
                            _ if m.is_online => 2,
                            _ => 3,
                        };
                        rank(a)
                            .cmp(&rank(b))
                            .then_with(|| a.full_name.to_lowercase().cmp(&b.full_name.to_lowercase()))
                    });

                    Ok(members)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::LeaveChat { chat_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let pref = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {chat_id} not found"))?;
                    match pref.id.kind() {
                        PeerKind::Channel => {
                            let bare_ch_id = pref
                                .id
                                .bare_id()
                                .ok_or_else(|| anyhow!("Missing bare channel_id for {chat_id}"))?;
                            let input_ch = tl::enums::InputChannel::Channel(
                                tl::types::InputChannel {
                                    channel_id: bare_ch_id,
                                    access_hash: pref.auth.hash(),
                                },
                            );
                            c.client
                                .invoke(&tl::functions::channels::LeaveChannel {
                                    channel: input_ch,
                                })
                                .await
                                .map_err(|e| anyhow!("channels::LeaveChannel failed: {e}"))?;
                        }
                        PeerKind::Chat => {
                            let bare_chat_id = pref
                                .id
                                .bare_id()
                                .ok_or_else(|| anyhow!("Missing bare chat_id for {chat_id}"))?;
                            c.client
                                .invoke(&tl::functions::messages::DeleteChatUser {
                                    revoke_history: false,
                                    chat_id: bare_chat_id,
                                    user_id: tl::enums::InputUser::UserSelf,
                                })
                                .await
                                .map_err(|e| anyhow!("messages::DeleteChatUser failed: {e}"))?;
                        }
                        _ => {
                            return Err(anyhow!("Cannot leave non-group/channel peer {chat_id}"));
                        }
                    }

                    {
                        let proc = c.state.lock_processor();
                        let _ = proc.vault().delete_chat(chat_id);
                    }
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ArchiveChat {
            chat_id,
            archived,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let pref = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {chat_id} not found"))?;
                    c.client
                        .invoke(&tl::functions::folders::EditPeerFolders {
                            folder_peers: vec![tl::enums::InputFolderPeer::Peer(
                                tl::types::InputFolderPeer {
                                    peer: pref.into(),
                                    folder_id: if archived { 1 } else { 0 },
                                },
                            )],
                        })
                        .await
                        .map_err(|e| anyhow!("folders::EditPeerFolders failed: {e}"))?;

                    let updated_chat = {
                        let proc = c.state.lock_processor();
                        let _ = proc.vault().update_chat_archived(chat_id, archived);
                        proc.vault().get_chat(chat_id).ok().flatten()
                    };
                    if let Some(ch) = updated_chat {
                        let _ = c.state.events_tx.send(DaemonPushEvent::ChatUpdated(ch));
                    }
                    Ok(archived)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::BlockPeer {
            chat_id,
            blocked,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let pref = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| anyhow!("Peer for chat_id {chat_id} not found"))?;
                    if blocked {
                        c.client
                            .invoke(&tl::functions::contacts::Block {
                                my_stories_from: false,
                                id: pref.into(),
                            })
                            .await
                            .map_err(|e| anyhow!("contacts::Block failed: {e}"))?;
                    } else {
                        c.client
                            .invoke(&tl::functions::contacts::Unblock {
                                my_stories_from: false,
                                id: pref.into(),
                            })
                            .await
                            .map_err(|e| anyhow!("contacts::Unblock failed: {e}"))?;
                    }
                    Ok(blocked)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::StartCall {
            peer_id,
            is_video,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<tg_core::ipc::CallSessionInfo> = async {
                    let pref = resolve_peer_ref(&c, peer_id)
                        .await
                        .ok_or_else(|| anyhow!("Пользователь {peer_id} не найден для звонка"))?;
                    let dh_raw = c
                        .client
                        .invoke(&tl::functions::messages::GetDhConfig {
                            version: 0,
                            random_length: 256,
                        })
                        .await
                        .map_err(|e| anyhow!("messages::GetDhConfig failed: {e}"))?;
                    let (dh_g, dh_p, srv_rand) = match dh_raw {
                        tl::enums::messages::DhConfig::Config(cfg) => {
                            (cfg.g as u32, cfg.p, cfg.random)
                        }
                        tl::enums::messages::DhConfig::NotModified(_) => {
                            return Err(anyhow!("Unexpected DhConfig::NotModified"));
                        }
                    };
                    let (private_exp, g_a) = {
                        let dh_p_cl = dh_p.clone();
                        tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, Vec<u8>)> {
                            crate::calls::validate_dh_config(dh_g as i32, &dh_p_cl)?;
                            let private_exp = crate::calls::random_bytes_256(&srv_rand)?;
                            let g_a = crate::calls::dh_pow_mod(
                                &dh_g.to_be_bytes(),
                                &private_exp,
                                &dh_p_cl,
                            )?;
                            crate::calls::validate_dh_value(&g_a, &dh_p_cl)?;
                            Ok((private_exp, g_a))
                        })
                        .await
                        .map_err(|e| anyhow!("DH computation task failed: {e}"))??
                    };
                    let g_a_hash = crate::calls::sha256_bytes(&g_a).to_vec();

                    let req_res = c
                        .client
                        .invoke(&tl::functions::phone::RequestCall {
                            video: is_video,
                            user_id: pref.into(),
                            random_id: crate::calls::random_call_id_i32(),
                            g_a_hash: g_a_hash.clone(),
                            protocol: build_call_protocol(),
                        })
                        .await
                        .map_err(|e| anyhow!("phone::RequestCall failed: {e}"))?;
                    let tl::enums::phone::PhoneCall::Call(pc) = req_res;
                    let peer_title = lookup_peer_title(&c, peer_id);
                    let (call_id, access_hash, state_str, vid) = match pc.phone_call {
                        tl::enums::PhoneCall::Waiting(w) => (
                            w.id,
                            w.access_hash,
                            if w.receive_date.is_some() {
                                "ringing"
                            } else {
                                "waiting"
                            },
                            w.video,
                        ),
                        tl::enums::PhoneCall::Requested(r) => {
                            (r.id, r.access_hash, "ringing", r.video)
                        }
                        tl::enums::PhoneCall::Call(a) => (a.id, a.access_hash, "active", a.video),
                        tl::enums::PhoneCall::Discarded(d) => {
                            return Err(anyhow!(
                                "Звонок отклонён: {}",
                                format_discard_reason(d.reason.as_ref())
                                    .unwrap_or_else(|| "discarded".to_string())
                            ));
                        }
                        _ => return Err(anyhow!("Неожиданный ответ Telegram на RequestCall")),
                    };

                    {
                        let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                        reg.insert(crate::calls::ActiveCallCryptoState {
                            call_id,
                            access_hash,
                            peer_id,
                            peer_title: peer_title.clone(),
                            is_outgoing: true,
                            is_video: vid || is_video,
                            dh_g,
                            dh_p,
                            private_exp,
                            g_a,
                            g_a_hash,
                            shared_key: None,
                            key_fingerprint: None,
                            key_emojis: None,
                            seq_out: 1,
                            pending_rx_signaling: Vec::new(),
                            rx_seen_seqs: std::collections::VecDeque::new(),
                            rx_max_seq: 0,
                            rx_window_mask: 0,
                            created_at_unix: unix_now(),
                        });
                        c.state.set_has_active_calls(true);
                    }

                    Ok(tg_core::ipc::CallSessionInfo {
                        call_id_str: call_id.to_string(),
                        access_hash_str: access_hash.to_string(),
                        peer_id,
                        peer_title,
                        is_outgoing: true,
                        is_video: vid || is_video,
                        state: state_str.to_string(),
                        key_emojis: None,
                        connections: Vec::new(),
                        p2p_allowed: true,
                        protocol_version: None,
                        discard_reason: None,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::AcceptCall {
            call_id,
            is_video,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<tg_core::ipc::CallSessionInfo> = async {
                    let (access_hash, peer_id, peer_title, orig_video) = {
                        let reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                        let st = reg
                            .get(call_id)
                            .ok_or_else(|| anyhow!("Входящий звонок {call_id} не найден"))?;
                        (st.access_hash, st.peer_id, st.peer_title.clone(), st.is_video)
                    };
                    let dh_raw = c
                        .client
                        .invoke(&tl::functions::messages::GetDhConfig {
                            version: 0,
                            random_length: 256,
                        })
                        .await
                        .map_err(|e| anyhow!("messages::GetDhConfig failed: {e}"))?;
                    let (dh_g, dh_p, srv_rand) = match dh_raw {
                        tl::enums::messages::DhConfig::Config(cfg) => {
                            (cfg.g as u32, cfg.p, cfg.random)
                        }
                        tl::enums::messages::DhConfig::NotModified(_) => {
                            return Err(anyhow!("Unexpected DhConfig::NotModified"));
                        }
                    };
                    let (private_exp, g_b) = {
                        let dh_p_cl = dh_p.clone();
                        tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, Vec<u8>)> {
                            crate::calls::validate_dh_config(dh_g as i32, &dh_p_cl)?;
                            let private_exp = crate::calls::random_bytes_256(&srv_rand)?;
                            let g_b = crate::calls::dh_pow_mod(
                                &dh_g.to_be_bytes(),
                                &private_exp,
                                &dh_p_cl,
                            )?;
                            crate::calls::validate_dh_value(&g_b, &dh_p_cl)?;
                            Ok((private_exp, g_b))
                        })
                        .await
                        .map_err(|e| anyhow!("DH computation task failed: {e}"))??
                    };

                    {
                        let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(st) = reg.get_mut(call_id) {
                            st.dh_g = dh_g;
                            st.dh_p = dh_p;
                            st.private_exp = private_exp;
                            st.is_video = is_video || orig_video;
                        }
                    }

                    let _ = c
                        .client
                        .invoke(&tl::functions::phone::AcceptCall {
                            peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                                id: call_id,
                                access_hash,
                            }),
                            g_b,
                            protocol: build_call_protocol(),
                        })
                        .await
                        .map_err(|e| anyhow!("phone::AcceptCall failed: {e}"))?;

                    Ok(tg_core::ipc::CallSessionInfo {
                        call_id_str: call_id.to_string(),
                        access_hash_str: access_hash.to_string(),
                        peer_id,
                        peer_title,
                        is_outgoing: false,
                        is_video: is_video || orig_video,
                        state: "accepted".to_string(),
                        key_emojis: None,
                        connections: Vec::new(),
                        p2p_allowed: true,
                        protocol_version: None,
                        discard_reason: None,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DiscardCall {
            call_id,
            duration_secs,
            reason,
            is_video,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let removed = {
                        let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                        let r = reg.remove(call_id);
                        c.state.set_has_active_calls(!reg.is_empty());
                        r
                    };
                    if let Some(st) = removed {
                        c.client
                            .invoke(&tl::functions::phone::DiscardCall {
                                video: is_video || st.is_video,
                                peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                                    id: st.call_id,
                                    access_hash: st.access_hash,
                                }),
                                duration: duration_secs.max(0),
                                reason: parse_discard_reason(reason.as_deref()),
                                connection_id: 0,
                            })
                            .await
                            .map_err(|e| anyhow!("phone::DiscardCall failed: {e}"))?;
                    }
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendCallSignaling {
            call_id,
            data,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let _tx_guard = c.call_signaling_tx_lock.lock().await;
                    let (access_hash, payload, seq_logged, preview_logged) = {
                        let mut reg = c.active_calls.lock().unwrap_or_else(|p| p.into_inner());
                        let st = reg
                            .get_mut(call_id)
                            .ok_or_else(|| anyhow!("Активный звонок {call_id} не найден"))?;
                        let key = st
                            .shared_key
                            .ok_or_else(|| anyhow!("E2EE ключ звонка {call_id} ещё не готов"))?;
                        let seq = st.seq_out;
                        st.seq_out = st.seq_out.wrapping_add(1).max(1);
                        let wire =
                            crate::calls::encrypt_signaling_data(&key, st.is_outgoing, seq, &data);
                        let preview: String =
                            String::from_utf8_lossy(&data).chars().take(320).collect();
                        (st.access_hash, wire, seq, preview)
                    };
                    let wire_len = payload.len();
                    let send_res = c
                        .client
                        .invoke(&tl::functions::phone::SendSignalingData {
                            peer: tl::enums::InputPhoneCall::Call(tl::types::InputPhoneCall {
                                id: call_id,
                                access_hash,
                            }),
                            data: payload,
                        })
                        .await;
                    match send_res {
                        Ok(_) => {
                            crate::calls::append_call_diag(&format!(
                                "TX signaling OK call={} seq={} wire_len={} json={}",
                                call_id, seq_logged, wire_len, preview_logged
                            ));
                            Ok(true)
                        }
                        Err(e) => {
                            crate::calls::append_call_diag(&format!(
                                "TX signaling ERR call={} seq={} err={}",
                                call_id, seq_logged, e
                            ));
                            Err(anyhow!("phone::SendSignalingData failed: {e}"))
                        }
                    }
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchPeerPhotos {
            chat_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<tg_core::models::PeerPhotoRecord>> = async {
                    let input_user: Option<tl::enums::InputUser> = if chat_id == c.me_user_id {
                        Some(tl::enums::InputUser::UserSelf)
                    } else if chat_id > 0 {
                        resolve_peer_ref(&c, chat_id).await.map(|p| p.into())
                    } else {
                        None
                    };
                    let Some(iu) = input_user else {
                        return Ok(Vec::new());
                    };
                    let raw = c
                        .client
                        .invoke(&tl::functions::photos::GetUserPhotos {
                            user_id: iu,
                            offset: 0,
                            max_id: 0,
                            limit: limit.clamp(1, 80) as i32,
                        })
                        .await
                        .map_err(|e| anyhow!("photos::GetUserPhotos failed: {e}"))?;
                    let photos_vec = match raw {
                        tl::enums::photos::Photos::Photos(p) => p.photos,
                        tl::enums::photos::Photos::Slice(p) => p.photos,
                    };
                    let mut out = Vec::with_capacity(photos_vec.len());
                    {
                        let mut cache = c.peer_photo_cache.lock().unwrap_or_else(|p| p.into_inner());
                        for p_enum in photos_vec {
                            if let tl::enums::Photo::Photo(ph) = p_enum {
                                let pid = ph.id;
                                let date = ph.date as i64;
                                if cache.len() >= 1024 && !cache.contains_key(&pid) {
                                    if let Some(k) = cache.keys().next().copied() {
                                        cache.remove(&k);
                                    }
                                }
                                cache.insert(pid, ph);
                                out.push(tg_core::models::PeerPhotoRecord {
                                    photo_id_str: pid.to_string(),
                                    date,
                                    url: format!("/api/chats/{chat_id}/photos/{pid}?size=big"),
                                    thumb_url: format!("/api/chats/{chat_id}/photos/{pid}?size=small"),
                                });
                            }
                        }
                    }
                    Ok(out)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DownloadPeerPhoto {
            chat_id,
            photo_id,
            big,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Option<PathBuf>> = async {
                    let size_tag = if big { "hd" } else { "sm" };
                    let (avatars_dir, dest_path) = {
                        let proc = c.state.lock_processor();
                        let dir = proc.vault().cache_root().join("avatars");
                        let dest = dir.join(format!("p_{chat_id}_{photo_id}_{size_tag}.jpg"));
                        (dir, dest)
                    };
                    if tokio::fs::metadata(&dest_path)
                        .await
                        .map(|m| m.len() > 0)
                        .unwrap_or(false)
                    {
                        return Ok(Some(dest_path));
                    }
                    let photo_opt = {
                        let cache = c.peer_photo_cache.lock().unwrap_or_else(|p| p.into_inner());
                        cache.get(&photo_id).cloned()
                    };
                    let Some(photo) = photo_opt else {
                        return Ok(None);
                    };

                    // Pick highest-resolution PhotoSize for big (HD 640px-1280px!) or compact thumb for small strip
                    let mut best_type: Option<String> = None;
                    let mut best_area: i64 = if big { -1 } else { i64::MAX };
                    for sz in &photo.sizes {
                        match sz {
                            tl::enums::PhotoSize::Size(s) => {
                                let area = (s.w as i64) * (s.h as i64);
                                if (big && area > best_area) || (!big && area < best_area && area >= 64 * 64) {
                                    best_area = area;
                                    best_type = Some(s.r#type.clone());
                                }
                            }
                            tl::enums::PhotoSize::Progressive(s) => {
                                let area = (s.w as i64) * (s.h as i64);
                                if (big && area > best_area) || (!big && area < best_area && area >= 64 * 64) {
                                    best_area = area;
                                    best_type = Some(s.r#type.clone());
                                }
                            }
                            _ => {}
                        }
                    }
                    let thumb_size = best_type.unwrap_or_else(|| if big { "c".to_string() } else { "a".to_string() });

                    let _ = tokio::fs::create_dir_all(&avatars_dir).await;
                    let _permit = c.avatar_sem.acquire().await?;
                    let dc_sem = c.dc_semaphore(photo.dc_id);
                    let _dc_permit = dc_sem.acquire().await?;

                    let dl = ThumbDownloadable {
                        loc: Some(tl::enums::InputFileLocation::InputPhotoFileLocation(
                            tl::types::InputPhotoFileLocation {
                                id: photo.id,
                                access_hash: photo.access_hash,
                                file_reference: photo.file_reference.clone(),
                                thumb_size,
                            },
                        )),
                        data: None,
                        size: None,
                        dc_id: Some(photo.dc_id),
                    };
                    let tmp_path = avatars_dir.join(format!(
                        ".tmp_p_{}_{}_{}.jpg",
                        chat_id,
                        photo_id,
                        uuid::Uuid::new_v4().simple()
                    ));
                    match tokio::time::timeout(
                        Duration::from_secs(12),
                        c.client.download_media(&dl, &tmp_path),
                    )
                    .await
                    {
                        Ok(Ok(())) => {
                            if tokio::fs::metadata(&tmp_path)
                                .await
                                .map(|m| m.len() > 0)
                                .unwrap_or(false)
                            {
                                let _ = tokio::fs::rename(&tmp_path, &dest_path).await;
                                return Ok(Some(dest_path));
                            }
                            let _ = tokio::fs::remove_file(&tmp_path).await;
                            Ok(None)
                        }
                        _ => {
                            let _ = tokio::fs::remove_file(&tmp_path).await;
                            Ok(None)
                        }
                    }
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SearchGifs {
            query,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let gifs = search_inline_gifs(&c, &query, limit).await;
                let _ = reply.send(Ok(gifs));
            });
        }
        crate::outbound::OutboundCommand::ExportChatHistory {
            chat_id,
            req,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = export_chat_history_impl(&c, chat_id, req).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::TranscribeAudio {
            chat_id,
            message_id,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                {
                    let cache = c
                        .state
                        .transcription_cache
                        .lock()
                        .unwrap_or_else(|p| p.into_inner());
                    if let Some(hit) = cache.get(&(chat_id, message_id)) {
                        if !hit.pending && !hit.text.is_empty() {
                            let _ = reply.send(Ok(hit.clone()));
                            return;
                        }
                    }
                }
                let res: Result<tg_core::ipc::TranscribeAudioResponse, String> = async {
                    let pref = resolve_peer_ref(&c, chat_id)
                        .await
                        .ok_or_else(|| "Диалог не найден".to_string())?;
                    let input_peer = tl::enums::InputPeer::from(pref);
                    let req = tl::functions::messages::TranscribeAudio {
                        peer: input_peer.clone(),
                        msg_id: message_id as i32,
                    };
                    match c.client.invoke(&req).await {
                        Ok(tl::enums::messages::TranscribedAudio::Audio(t)) => {
                            {
                                let mut map = c
                                    .state
                                    .transcription_map
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner());
                                if map.len() >= 256 {
                                    if let Some(oldest) = map.keys().next().copied() {
                                        map.remove(&oldest);
                                    }
                                }
                                map.insert(t.transcription_id, (chat_id, message_id));
                            }
                            let mut resp = tg_core::ipc::TranscribeAudioResponse {
                                transcription_id: t.transcription_id,
                                text: t.text,
                                pending: t.pending,
                                trial_remains_num: t.trial_remains_num,
                                trial_remains_until_date: t.trial_remains_until_date,
                            };
                            {
                                let mut cache = c
                                    .state
                                    .transcription_cache
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner());
                                if let Some(existing) = cache.get(&(chat_id, message_id)) {
                                    if !existing.pending && !existing.text.is_empty() {
                                        resp = existing.clone();
                                    }
                                }
                                if !resp.text.is_empty() || !resp.pending {
                                    if cache.len() >= 256 {
                                        if let Some(oldest) = cache.keys().next().copied() {
                                            cache.remove(&oldest);
                                        }
                                    }
                                    cache.insert((chat_id, message_id), resp.clone());
                                }
                            }
                            if resp.pending {
                                spawn_transcription_poller(
                                    c.clone(),
                                    chat_id,
                                    message_id,
                                    input_peer,
                                    resp.transcription_id,
                                );
                            }
                            Ok(resp)
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            if msg.contains("PREMIUM_ACCOUNT_REQUIRED") {
                                Err("Для расшифровки нужен Telegram Premium (или бесплатные попытки закончились)".to_string())
                            } else if msg.contains("MSG_VOICE_TOO_LONG") {
                                Err("Голосовое слишком длинное для расшифровки".to_string())
                            } else if msg.contains("MSG_VOICE_MISSING") {
                                Err("Сообщение не содержит голосовое аудио".to_string())
                            } else if msg.contains("FLOOD_WAIT") {
                                Err("Слишком много запросов к Telegram, попробуйте позже".to_string())
                            } else {
                                Err(format!("Ошибка расшифровки Telegram: {msg}"))
                            }
                        }
                    }
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchPrivacyOverview { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<PrivacySecurityOverviewResponse> = async {
                    let mut sec = PrivacySecuritySummary::default();
                    if let Ok(pwd_enum) = c.client.invoke(&tl::functions::account::GetPassword {}).await {
                        let pwd: tl::types::account::Password = pwd_enum.into();
                        sec.has_password = pwd.has_password;
                        sec.password_hint = pwd.hint.filter(|s| !s.is_empty());
                        sec.login_email_pattern = pwd.login_email_pattern.filter(|s| !s.is_empty());
                    }
                    if let Ok(tl::enums::account::Authorizations::Authorizations(auths)) =
                        c.client.invoke(&tl::functions::account::GetAuthorizations {}).await
                    {
                        sec.active_sessions_count = auths.authorizations.len();
                    }
                    if let Ok(tl::enums::DefaultHistoryTtl::Ttl(ttl)) =
                        c.client.invoke(&tl::functions::messages::GetDefaultHistoryTtl {}).await
                    {
                        sec.default_ttl_seconds = ttl.period;
                    }
                    if let Ok(blk) = c
                        .client
                        .invoke(&tl::functions::contacts::GetBlocked {
                            my_stories_from: false,
                            offset: 0,
                            limit: 1,
                        })
                        .await
                    {
                        sec.blocked_count = match blk {
                            tl::enums::contacts::Blocked::Blocked(b) => b.blocked.len(),
                            tl::enums::contacts::Blocked::Slice(s) => s.count.max(0) as usize,
                        };
                    }
                    if let Ok(tl::enums::account::WebAuthorizations::Authorizations(wa)) =
                        c.client.invoke(&tl::functions::account::GetWebAuthorizations {}).await
                    {
                        sec.web_auth_count = wa.authorizations.len();
                    }
                    if let Ok(tl::enums::AccountDaysTtl::Ttl(ttl)) =
                        c.client.invoke(&tl::functions::account::GetAccountTtl {}).await
                    {
                        sec.account_ttl_days = ttl.days;
                    }
                    if let Ok(tl::enums::GlobalPrivacySettings::Settings(gs)) =
                        c.client.invoke(&tl::functions::account::GetGlobalPrivacySettings {}).await
                    {
                        sec.noncontact_require_premium = gs.new_noncontact_peers_require_premium;
                    }

                    let mut rules_map = HashMap::new();
                    for key_name in PRIVACY_KEY_NAMES {
                        if let Some(tl_key) = map_privacy_key(key_name) {
                            if let Ok(tl::enums::account::PrivacyRules::Rules(pr)) =
                                c.client.invoke(&tl::functions::account::GetPrivacy { key: tl_key }).await
                            {
                                cache_tl_peer_infos(&c, &pr.users, &pr.chats).await;
                                rules_map.insert(
                                    (*key_name).to_string(),
                                    summarize_privacy_rules_with_entities(&pr.rules, &pr.users, &pr.chats),
                                );
                            }
                        }
                    }

                    Ok(PrivacySecurityOverviewResponse {
                        security: sec,
                        rules: rules_map,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SetPrivacyRule {
            key,
            level,
            allow_user_ids,
            disallow_user_ids,
            allow_chat_ids,
            disallow_chat_ids,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let tl_key = map_privacy_key(&key)
                        .ok_or_else(|| anyhow!("Неизвестный ключ конфиденциальности: {key}"))?;

                    let need_existing = allow_user_ids.is_none()
                        || disallow_user_ids.is_none()
                        || allow_chat_ids.is_none()
                        || disallow_chat_ids.is_none();

                    let mut existing_allow_users: Vec<i64> = Vec::new();
                    let mut existing_disallow_users: Vec<i64> = Vec::new();
                    let mut existing_allow_chats: Vec<i64> = Vec::new();
                    let mut existing_disallow_chats: Vec<i64> = Vec::new();

                    if need_existing {
                        if let Ok(tl::enums::account::PrivacyRules::Rules(pr)) =
                            c.client.invoke(&tl::functions::account::GetPrivacy { key: tl_key.clone() }).await
                        {
                            cache_tl_peer_infos(&c, &pr.users, &pr.chats).await;
                            for r in pr.rules {
                                match r {
                                    tl::enums::PrivacyRule::PrivacyValueAllowUsers(u) => {
                                        existing_allow_users.extend(u.users);
                                    }
                                    tl::enums::PrivacyRule::PrivacyValueDisallowUsers(u) => {
                                        existing_disallow_users.extend(u.users);
                                    }
                                    tl::enums::PrivacyRule::PrivacyValueAllowChatParticipants(ch) => {
                                        existing_allow_chats.extend(ch.chats);
                                    }
                                    tl::enums::PrivacyRule::PrivacyValueDisallowChatParticipants(ch) => {
                                        existing_disallow_chats.extend(ch.chats);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }

                    let final_allow_users = allow_user_ids.unwrap_or(existing_allow_users);
                    let final_disallow_users = disallow_user_ids.unwrap_or(existing_disallow_users);
                    let final_allow_chats = allow_chat_ids.unwrap_or(existing_allow_chats);
                    let final_disallow_chats = disallow_chat_ids.unwrap_or(existing_disallow_chats);

                    let resolve_input_users = |ids: Vec<i64>| {
                        let c2 = c.clone();
                        async move {
                            let mut out = Vec::new();
                            let mut seen = HashSet::new();
                            for uid in ids {
                                if uid <= 0 || !seen.insert(uid) {
                                    continue;
                                }
                                if let Some(pref) = resolve_peer_ref(&c2, uid).await {
                                    let iu: tl::enums::InputUser = pref.into();
                                    out.push(iu);
                                }
                            }
                            out
                        }
                    };
                    let normalize_chat_ids = |ids: Vec<i64>| -> Vec<i64> {
                        let mut out = Vec::new();
                        let mut seen = HashSet::new();
                        for cid in ids {
                            let bare = if cid <= -1_000_000_000_000 {
                                -cid - 1_000_000_000_000
                            } else if cid < 0 {
                                -cid
                            } else {
                                cid
                            };
                            if bare > 0 && seen.insert(bare) {
                                out.push(bare);
                            }
                        }
                        out
                    };

                    let mut rules_vec: Vec<tl::enums::InputPrivacyRule> = Vec::new();
                    let allow_iu = resolve_input_users(final_allow_users).await;
                    if !allow_iu.is_empty() {
                        rules_vec.push(tl::enums::InputPrivacyRule::InputPrivacyValueAllowUsers(
                            tl::types::InputPrivacyValueAllowUsers { users: allow_iu },
                        ));
                    }
                    let allow_ch = normalize_chat_ids(final_allow_chats);
                    if !allow_ch.is_empty() {
                        rules_vec.push(
                            tl::enums::InputPrivacyRule::InputPrivacyValueAllowChatParticipants(
                                tl::types::InputPrivacyValueAllowChatParticipants { chats: allow_ch },
                            ),
                        );
                    }
                    let disallow_iu = resolve_input_users(final_disallow_users).await;
                    if !disallow_iu.is_empty() {
                        rules_vec.push(tl::enums::InputPrivacyRule::InputPrivacyValueDisallowUsers(
                            tl::types::InputPrivacyValueDisallowUsers { users: disallow_iu },
                        ));
                    }
                    let disallow_ch = normalize_chat_ids(final_disallow_chats);
                    if !disallow_ch.is_empty() {
                        rules_vec.push(
                            tl::enums::InputPrivacyRule::InputPrivacyValueDisallowChatParticipants(
                                tl::types::InputPrivacyValueDisallowChatParticipants { chats: disallow_ch },
                            ),
                        );
                    }

                    let base_rule = match level.as_str() {
                        "everybody" => tl::enums::InputPrivacyRule::InputPrivacyValueAllowAll,
                        "contacts" => tl::enums::InputPrivacyRule::InputPrivacyValueAllowContacts,
                        _ => tl::enums::InputPrivacyRule::InputPrivacyValueDisallowAll,
                    };
                    rules_vec.push(base_rule);

                    c.client
                        .invoke(&tl::functions::account::SetPrivacy {
                            key: tl_key,
                            rules: rules_vec,
                        })
                        .await
                        .map_err(|e| anyhow!("SetPrivacy failed: {e}"))?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SetDefaultHistoryTtl { period, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = c
                    .client
                    .invoke(&tl::functions::messages::SetDefaultHistoryTtl {
                        period: period.max(0),
                    })
                    .await
                    .map(|_| true)
                    .map_err(|e| anyhow!("SetDefaultHistoryTtl failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SetGlobalPrivacyNoncontactPremium {
            require_premium,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let tl::enums::GlobalPrivacySettings::Settings(mut gs) = c
                        .client
                        .invoke(&tl::functions::account::GetGlobalPrivacySettings {})
                        .await?;
                    gs.new_noncontact_peers_require_premium = require_premium;
                    c.client
                        .invoke(&tl::functions::account::SetGlobalPrivacySettings {
                            settings: tl::enums::GlobalPrivacySettings::Settings(gs),
                        })
                        .await?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchBlockedPeers { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<BlockedPeerRecord>> = async {
                    let blk = c
                        .client
                        .invoke(&tl::functions::contacts::GetBlocked {
                            my_stories_from: false,
                            offset: 0,
                            limit: 100,
                        })
                        .await?;
                    let (items, users) = match blk {
                        tl::enums::contacts::Blocked::Blocked(b) => (b.blocked, b.users),
                        tl::enums::contacts::Blocked::Slice(s) => (s.blocked, s.users),
                    };
                    let mut user_map: HashMap<i64, (String, Option<String>)> = HashMap::new();
                    for u_enum in &users {
                        if let tl::enums::User::User(u) = u_enum {
                            let full = [u.first_name.as_deref().unwrap_or(""), u.last_name.as_deref().unwrap_or("")]
                                .iter()
                                .copied()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ");
                            user_map.insert(
                                u.id,
                                (
                                    if full.is_empty() { format!("User {}", u.id) } else { full },
                                    u.username.clone(),
                                ),
                            );
                        }
                    }
                    let mut out = Vec::new();
                    for pb in items {
                        let tl::enums::PeerBlocked::Blocked(b) = pb;
                        if let tl::enums::Peer::User(pu) = b.peer_id {
                            let (full_name, username) = user_map
                                .remove(&pu.user_id)
                                .unwrap_or_else(|| (format!("Пользователь #{}", pu.user_id), None));
                            out.push(BlockedPeerRecord {
                                user_id: pu.user_id,
                                full_name,
                                username,
                            });
                        }
                    }
                    Ok(out)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UnblockUser { user_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let pref = resolve_peer_ref(&c, user_id)
                        .await
                        .ok_or_else(|| anyhow!("Пользователь не найден"))?;
                    c.client
                        .invoke(&tl::functions::contacts::Unblock {
                            my_stories_from: false,
                            id: pref.into(),
                        })
                        .await?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchWebAuthorizations { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Vec<WebAuthorizationRecord>> = async {
                    let tl::enums::account::WebAuthorizations::Authorizations(wa) = c
                        .client
                        .invoke(&tl::functions::account::GetWebAuthorizations {})
                        .await?;
                    Ok(wa
                        .authorizations
                        .into_iter()
                        .map(|a_enum| {
                            let tl::enums::WebAuthorization::Authorization(a) = a_enum;
                            WebAuthorizationRecord {
                                hash_str: a.hash.to_string(),
                                domain: a.domain,
                                browser: a.browser,
                                platform: a.platform,
                                ip: a.ip,
                                region: a.region,
                                date_active: a.date_active,
                            }
                        })
                        .collect())
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ResetWebAuthorization { hash, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = c
                    .client
                    .invoke(&tl::functions::account::ResetWebAuthorization { hash })
                    .await
                    .map_err(|e| anyhow!("ResetWebAuthorization failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchProfileExtended { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<ProfileExtendedInfoResponse> = async {
                    let mut resp = ProfileExtendedInfoResponse::default();
                    if let Ok(tl::enums::users::UserFull::Full(uf)) = c
                        .client
                        .invoke(&tl::functions::users::GetFullUser {
                            id: tl::enums::InputUser::UserSelf,
                        })
                        .await
                    {
                        cache_tl_peer_infos(&c, &uf.users, &uf.chats).await;
                        let tl::enums::UserFull::Full(u_full) = uf.full_user;
                        if let Some(tl::enums::Birthday::Birthday(b)) = u_full.birthday {
                            resp.birthday = Some(BirthdayInfo {
                                day: b.day,
                                month: b.month,
                                year: b.year,
                            });
                        }
                        if let Some(ch_id) = u_full.personal_channel_id {
                            let dialog_id = map_deleted_channel_dialog_id(Some(ch_id)).unwrap_or(ch_id);
                            resp.personal_channel_id = Some(dialog_id);
                            for ch_enum in &uf.chats {
                                if let tl::enums::Chat::Channel(ch) = ch_enum {
                                    if ch.id == ch_id {
                                        resp.personal_channel_title = Some(ch.title.clone());
                                    }
                                }
                            }
                        }
                    }
                    if let Ok(chats_enum) = c
                        .client
                        .invoke(&tl::functions::channels::GetAdminedPublicChannels {
                            by_location: false,
                            check_limit: false,
                            for_personal: true,
                            for_community_peer: false,
                        })
                        .await
                    {
                        let chats_vec = match chats_enum {
                            tl::enums::messages::Chats::Chats(mc) => mc.chats,
                            tl::enums::messages::Chats::Slice(mc) => mc.chats,
                        };
                        cache_tl_peer_infos(&c, &[], &chats_vec).await;
                        for ch_enum in chats_vec {
                            if let tl::enums::Chat::Channel(ch) = ch_enum {
                                if ch.broadcast {
                                    let dialog_id = map_deleted_channel_dialog_id(Some(ch.id)).unwrap_or(ch.id);
                                    resp.admined_channels.push(ChannelSummaryItem {
                                        chat_id: dialog_id,
                                        title: ch.title,
                                        username: ch.username,
                                    });
                                }
                            }
                        }
                    }
                    Ok(resp)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdateBirthday {
            day,
            month,
            year,
            clear,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let birthday = if clear {
                    None
                } else if let (Some(d), Some(m)) = (day, month) {
                    Some(tl::enums::Birthday::Birthday(tl::types::Birthday {
                        day: d.clamp(1, 31),
                        month: m.clamp(1, 12),
                        year: year.filter(|y| *y >= 1900 && *y <= 2026),
                    }))
                } else {
                    None
                };
                let res = c
                    .client
                    .invoke(&tl::functions::account::UpdateBirthday { birthday })
                    .await
                    .map_err(|e| anyhow!("UpdateBirthday failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdatePersonalChannel { channel_id, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let input_channel = if let Some(cid) = channel_id.filter(|v| *v != 0) {
                        let pref = resolve_peer_ref(&c, cid)
                            .await
                            .ok_or_else(|| anyhow!("Канал не найден"))?;
                        match tl::enums::InputPeer::from(pref) {
                            tl::enums::InputPeer::Channel(ch) => {
                                tl::enums::InputChannel::Channel(tl::types::InputChannel {
                                    channel_id: ch.channel_id,
                                    access_hash: ch.access_hash,
                                })
                            }
                            _ => return Err(anyhow!("Выбранный чат не является каналом")),
                        }
                    } else {
                        tl::enums::InputChannel::Empty
                    };
                    c.client
                        .invoke(&tl::functions::account::UpdatePersonalChannel {
                            channel: input_channel,
                        })
                        .await
                        .map_err(|e| anyhow!("UpdatePersonalChannel failed: {e}"))
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::TranslateMessageText {
            chat_id,
            message_id,
            text,
            to_lang,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<String> = async {
                    let lang = if to_lang.trim().is_empty() {
                        "ru".to_string()
                    } else {
                        to_lang.trim().to_string()
                    };
                    let peer_opt = if chat_id != 0 {
                        resolve_peer_ref(&c, chat_id).await.map(tl::enums::InputPeer::from)
                    } else {
                        None
                    };
                    let req = if let Some(peer) = peer_opt.filter(|_| message_id > 0) {
                        tl::functions::messages::TranslateText {
                            peer: Some(peer),
                            id: Some(vec![message_id as i32]),
                            text: None,
                            to_lang: lang.clone(),
                            tone: None,
                        }
                    } else {
                        tl::functions::messages::TranslateText {
                            peer: None,
                            id: None,
                            text: Some(vec![tl::enums::TextWithEntities::Entities(
                                tl::types::TextWithEntities {
                                    text: text.clone(),
                                    entities: Vec::new(),
                                },
                            )]),
                            to_lang: lang,
                            tone: None,
                        }
                    };
                    let tl::enums::messages::TranslatedText::TranslateResult(tr) = c
                        .client
                        .invoke(&req)
                        .await
                        .map_err(|e| anyhow!("TranslateText failed: {e}"))?;
                    let joined = tr
                        .result
                        .into_iter()
                        .map(|t| {
                            let tl::enums::TextWithEntities::Entities(e) = t;
                            e.text
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    Ok(joined)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchGiftCatalog { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<GiftCatalogResponse> = async {
                    let stars_balance = match c
                        .client
                        .invoke(&tl::functions::payments::GetStarsStatus {
                            ton: false,
                            peer: tl::enums::InputPeer::PeerSelf,
                        })
                        .await
                    {
                        Ok(tl::enums::payments::StarsStatus::Status(st)) => match st.balance {
                            tl::enums::StarsAmount::Amount(a) => a.amount,
                            tl::enums::StarsAmount::StarsTonAmount(_) => 0,
                        },
                        Err(_) => 0,
                    };

                    let mut items = Vec::new();
                    if let Ok(tl::enums::payments::StarGifts::Gifts(sg)) = c
                        .client
                        .invoke(&tl::functions::payments::GetStarGifts { hash: 0 })
                        .await
                    {
                        for gift_enum in sg.gifts {
                            if let tl::enums::StarGift::Gift(g) = gift_enum {
                                let mut doc_id_str = None;
                                let mut emoji = None;
                                if let tl::enums::Document::Document(doc) = g.sticker {
                                    let did = doc.id;
                                    for attr in &doc.attributes {
                                        if let tl::enums::DocumentAttribute::Sticker(sa) = attr {
                                            if !sa.alt.is_empty() {
                                                emoji = Some(sa.alt.clone());
                                            }
                                        }
                                    }
                                    c.cache_document(doc);
                                    doc_id_str = Some(did.to_string());
                                }
                                let title = g
                                    .title
                                    .clone()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| "Подарок".to_string());
                                items.push(GiftCatalogItem {
                                    id_str: g.id.to_string(),
                                    title,
                                    stars: g.stars,
                                    convert_stars: g.convert_stars,
                                    limited: g.limited,
                                    sold_out: g.sold_out,
                                    require_premium: g.require_premium,
                                    availability_remains: g.availability_remains,
                                    availability_total: g.availability_total,
                                    sticker_url: doc_id_str.as_ref().map(|d| format!("/api/documents/{d}")),
                                    sticker_thumb_url: doc_id_str
                                        .as_ref()
                                        .map(|d| format!("/api/documents/{d}/thumb")),
                                    sticker_doc_id_str: doc_id_str,
                                    emoji,
                                });
                            }
                        }
                    }
                    Ok(GiftCatalogResponse {
                        stars_balance,
                        gifts: items,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendGift {
            peer_id,
            gift_id,
            premium_months,
            message,
            hide_name,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let pref = resolve_peer_ref(&c, peer_id)
                        .await
                        .ok_or_else(|| anyhow!("Получатель не найден"))?;
                    let input_peer: tl::enums::InputPeer = pref.into();
                    let msg_tw = message
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .map(|t| {
                            tl::enums::TextWithEntities::Entities(tl::types::TextWithEntities {
                                text: t,
                                entities: Vec::new(),
                            })
                        });

                    let invoice = if let Some(months) = premium_months {
                        let input_user = match input_peer {
                            tl::enums::InputPeer::User(u) => {
                                tl::enums::InputUser::User(tl::types::InputUser {
                                    user_id: u.user_id,
                                    access_hash: u.access_hash,
                                })
                            }
                            tl::enums::InputPeer::PeerSelf => tl::enums::InputUser::UserSelf,
                            _ => return Err(anyhow!("Подарить Premium можно только пользователю")),
                        };
                        tl::enums::InputInvoice::PremiumGiftStars(
                            tl::types::InputInvoicePremiumGiftStars {
                                user_id: input_user,
                                months,
                                message: msg_tw,
                            },
                        )
                    } else if let Some(gid) = gift_id {
                        tl::enums::InputInvoice::StarGift(tl::types::InputInvoiceStarGift {
                            hide_name,
                            include_upgrade: false,
                            peer: input_peer,
                            gift_id: gid,
                            message: msg_tw,
                        })
                    } else {
                        return Err(anyhow!("Не указан подарок или срок Premium"));
                    };

                    let form = c
                        .client
                        .invoke(&tl::functions::payments::GetPaymentForm {
                            invoice: invoice.clone(),
                            theme_params: None,
                        })
                        .await
                        .map_err(|e| anyhow!("Не удалось подготовить платёж: {e}"))?;
                    let form_id = match form {
                        tl::enums::payments::PaymentForm::Form(f) => f.form_id,
                        tl::enums::payments::PaymentForm::Stars(f) => f.form_id,
                        tl::enums::payments::PaymentForm::StarGift(f) => f.form_id,
                    };
                    c.client
                        .invoke(&tl::functions::payments::SendStarsForm { form_id, invoice })
                        .await
                        .map_err(|e| {
                            let s = e.to_string();
                            if s.contains("BALANCE_TOO_LOW") {
                                anyhow!("Недостаточно звёзд Telegram на балансе")
                            } else {
                                anyhow!("Не удалось отправить подарок: {s}")
                            }
                        })?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::GetPremiumPromo { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<tg_core::ipc::PremiumPromoResponse> = async {
                    let tl::enums::help::PremiumPromo::Promo(promo) = c
                        .client
                        .invoke(&tl::functions::help::GetPremiumPromo {})
                        .await
                        .map_err(|e| anyhow!("Не удалось загрузить тарифы Telegram Premium: {e}"))?;
                    let period_options = promo
                        .period_options
                        .into_iter()
                        .map(|opt| {
                            let tl::enums::PremiumSubscriptionOption::Option(o) = opt;
                            tg_core::ipc::PremiumSubscriptionOptionDto {
                                months: o.months,
                                currency: o.currency,
                                amount: o.amount,
                                bot_url: o.bot_url,
                                current: o.current,
                                can_purchase_upgrade: o.can_purchase_upgrade,
                            }
                        })
                        .collect();
                    Ok(tg_core::ipc::PremiumPromoResponse {
                        status_text: promo.status_text,
                        period_options,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::OpenPremiumBot { start_param, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<tg_core::ipc::OpenPremiumBotResponse> = async {
                    let bot_peer = c
                        .client
                        .resolve_username("PremiumBot")
                        .await
                        .map_err(|e| anyhow!("Не удалось найти @PremiumBot: {e}"))?
                        .ok_or_else(|| anyhow!("@PremiumBot не найден"))?;
                    let bot_ref = bot_peer
                        .to_ref()
                        .await
                        .map_err(|e| anyhow!("Не удалось получить ссылку на @PremiumBot: {e}"))?
                        .ok_or_else(|| anyhow!("Не удалось получить PeerRef @PremiumBot"))?;
                    let chat_id = bot_peer
                        .id()
                        .bot_api_dialog_id()
                        .unwrap_or_else(|| bot_peer.id().bare_id_unchecked());
                    c.cache_peer(chat_id, bot_ref);

                    {
                        let proc = c.state.lock_processor();
                        let existing_updated_at = proc
                            .vault()
                            .get_chat(chat_id)
                            .ok()
                            .flatten()
                            .map(|ch| ch.updated_at)
                            .filter(|&t| t > 0);
                        let _ = proc.vault().upsert_chat(&ChatRecord {
                            chat_id,
                            chat_type: ChatType::Private,
                            title: "Premium Bot".to_string(),
                            username: Some("PremiumBot".to_string()),
                            is_bot: true,
                            is_verified: true,
                            updated_at: existing_updated_at.unwrap_or_else(unix_now),
                            ..Default::default()
                        });
                    }

                    let input_bot: tl::enums::InputUser = bot_ref.into();
                    let input_peer: tl::enums::InputPeer = bot_ref.into();
                    let mut rand_bytes = [0u8; 8];
                    getrandom::getrandom(&mut rand_bytes)
                        .map_err(|e| anyhow!("CSPRNG failed: {e}"))?;
                    let random_id = i64::from_le_bytes(rand_bytes);
                    let param = start_param.unwrap_or_default().trim().to_string();
                    if !param.is_empty() {
                        c.client
                            .invoke(&tl::functions::messages::StartBot {
                                bot: input_bot,
                                peer: input_peer,
                                random_id,
                                start_param: param,
                            })
                            .await
                            .map_err(|e| anyhow!("Не удалось запустить @PremiumBot: {e}"))?;
                    } else {
                        c.client
                            .send_message(bot_ref, "/start")
                            .await
                            .map_err(|e| anyhow!("Не удалось отправить /start в @PremiumBot: {e}"))?;
                    }

                    Ok(tg_core::ipc::OpenPremiumBotResponse {
                        chat_id,
                        username: "PremiumBot".to_string(),
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SaveStarGift {
            msg_id,
            saved_id,
            slug,
            peer_id,
            unsave,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let chat_peer = match peer_id {
                        Some(pid) if pid != c.me_user_id => {
                            resolve_peer_ref(&c, pid).await.map(Into::into)
                        }
                        _ => None,
                    };
                    let stargift = build_input_saved_star_gift(
                        msg_id,
                        saved_id,
                        slug.as_deref(),
                        chat_peer,
                    )
                    .ok_or_else(|| anyhow!("Missing saved star gift identifier"))?;
                    let ok = c
                        .client
                        .invoke(&tl::functions::payments::SaveStarGift { unsave, stargift })
                        .await
                        .map_err(|e| anyhow!("payments::SaveStarGift failed: {e}"))?;
                    if ok {
                        let cache_peer = peer_id.unwrap_or(c.me_user_id);
                        let now = unix_now();
                        let proc = c.state.lock_processor();
                        if let Ok(Some((json_str, _))) =
                            proc.vault().get_peer_gifts_cache_entry(cache_peer)
                        {
                            if let Ok(mut list) =
                                serde_json::from_str::<Vec<StarGiftRecord>>(&json_str)
                            {
                                let next_saved = !unsave;
                                for g in &mut list {
                                    let matched = (msg_id.is_some() && g.msg_id == msg_id)
                                        || (saved_id.is_some() && g.saved_id == saved_id)
                                        || (slug.is_some() && g.slug == slug);
                                    if matched {
                                        g.saved_to_profile = next_saved;
                                    }
                                }
                                if let Ok(updated_json) = serde_json::to_string(&list) {
                                    let _ = proc.vault().upsert_peer_gifts_cache(
                                        cache_peer,
                                        &updated_json,
                                        now,
                                    );
                                }
                            }
                        }
                    }
                    Ok(!unsave)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchBackgroundEmojis { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = fetch_background_emojis_impl(&c).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::CheckUsername { username, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<CheckUsernameResponse> = async {
                    let clean = username.trim().trim_start_matches('@').to_string();
                    if clean.is_empty() {
                        return Ok(CheckUsernameResponse {
                            available: true,
                            error: None,
                        });
                    }
                    if let Err(msg) = validate_telegram_username(&clean) {
                        return Ok(CheckUsernameResponse {
                            available: false,
                            error: Some(msg),
                        });
                    }
                    match c
                        .client
                        .invoke(&tl::functions::account::CheckUsername { username: clean })
                        .await
                    {
                        Ok(avail) => Ok(CheckUsernameResponse {
                            available: avail,
                            error: if avail {
                                None
                            } else {
                                Some("Это имя пользователя уже занято.".to_string())
                            },
                        }),
                        Err(e) => {
                            let s = e.to_string();
                            let msg = if s.contains("USERNAME_OCCUPIED") {
                                "Это имя пользователя уже занято."
                            } else if s.contains("USERNAME_INVALID") {
                                "Недопустимое имя пользователя."
                            } else if s.contains("USERNAME_PURCHASE_AVAILABLE") {
                                "Это имя доступно только на Fragment."
                            } else {
                                "Не удалось проверить имя пользователя."
                            };
                            Ok(CheckUsernameResponse {
                                available: false,
                                error: Some(msg.to_string()),
                            })
                        }
                    }
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::UpdateUsername { username, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<Option<String>> = async {
                    let clean = username.trim().trim_start_matches('@').to_string();
                    if !clean.is_empty() {
                        if let Err(msg) = validate_telegram_username(&clean) {
                            anyhow::bail!("{msg}");
                        }
                    }
                    let tl_user = c
                        .client
                        .invoke(&tl::functions::account::UpdateUsername {
                            username: clean.clone(),
                        })
                        .await
                        .map_err(|e| {
                            let s = e.to_string();
                            if s.contains("USERNAME_NOT_MODIFIED") {
                                anyhow!("USERNAME_NOT_MODIFIED")
                            } else if s.contains("USERNAME_OCCUPIED") {
                                anyhow!("Это имя пользователя уже занято")
                            } else if s.contains("USERNAME_INVALID") {
                                anyhow!("Недопустимое имя пользователя")
                            } else {
                                anyhow!("Не удалось обновить имя пользователя: {s}")
                            }
                        });
                    let final_username = match tl_user {
                        Ok(tl::enums::User::User(u)) => {
                            u.username.filter(|s| !s.trim().is_empty())
                        }
                        Ok(tl::enums::User::Empty(_)) => {
                            if clean.is_empty() {
                                None
                            } else {
                                Some(clean.clone())
                            }
                        }
                        Err(e) if e.to_string().contains("USERNAME_NOT_MODIFIED") => {
                            if clean.is_empty() {
                                None
                            } else {
                                Some(clean.clone())
                            }
                        }
                        Err(e) => return Err(e),
                    };
                    {
                        let mut am = c.state.lock_accounts();
                        let active = am.active_account();
                        let _ = am.update_active_profile(
                            active.display_name,
                            final_username.clone(),
                            active.phone_masked,
                            c.me_user_id,
                            active.is_premium,
                        );
                    }
                    Ok(final_username)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchStoriesArchive {
            offset_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<StoriesListResponse> = async {
                    let raw = c
                        .client
                        .invoke(&tl::functions::stories::GetStoriesArchive {
                            peer: tl::enums::InputPeer::PeerSelf,
                            offset_id: offset_id.max(0),
                            limit: limit.clamp(1, 100),
                        })
                        .await
                        .map_err(|e| anyhow!("stories::GetStoriesArchive failed: {e}"))?;
                    let tl::enums::stories::Stories::Stories(st) = raw;
                    cache_tl_peer_infos(&c, &st.users, &st.chats).await;
                    let mut out = Vec::with_capacity(st.stories.len());
                    for item in &st.stories {
                        if let Some(rec) = parse_tl_story_item(item, &mut |sid, media| {
                            if let CachedStoryMedia::Document(ref doc) = media {
                                c.cache_document(doc.clone());
                            }
                            c.cache_story_media(sid, media);
                        }) {
                            out.push(rec);
                        }
                    }
                    Ok(StoriesListResponse {
                        count: st.count,
                        stories: out,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::FetchPinnedStories {
            peer_id,
            offset_id,
            limit,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<StoriesListResponse> = async {
                    let input_peer: tl::enums::InputPeer =
                        if peer_id == 0 || peer_id == c.me_user_id {
                            tl::enums::InputPeer::PeerSelf
                        } else {
                            match resolve_peer_ref(&c, peer_id).await {
                                Some(pref) => pref.into(),
                                None => return Ok(StoriesListResponse::default()),
                            }
                        };
                    let raw = c
                        .client
                        .invoke(&tl::functions::stories::GetPinnedStories {
                            peer: input_peer,
                            offset_id: offset_id.max(0),
                            limit: limit.clamp(1, 100),
                        })
                        .await
                        .map_err(|e| anyhow!("stories::GetPinnedStories failed: {e}"))?;
                    let tl::enums::stories::Stories::Stories(st) = raw;
                    cache_tl_peer_infos(&c, &st.users, &st.chats).await;
                    let mut out = Vec::with_capacity(st.stories.len());
                    for item in &st.stories {
                        if let Some(rec) = parse_tl_story_item(item, &mut |sid, media| {
                            if let CachedStoryMedia::Document(ref doc) = media {
                                c.cache_document(doc.clone());
                            }
                            c.cache_story_media(sid, media);
                        }) {
                            out.push(rec);
                        }
                    }
                    Ok(StoriesListResponse {
                        count: st.count,
                        stories: out,
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ToggleStoryPinned {
            story_id,
            pinned,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let updated_ids = c
                        .client
                        .invoke(&tl::functions::stories::TogglePinned {
                            peer: tl::enums::InputPeer::PeerSelf,
                            id: vec![story_id],
                            pinned,
                        })
                        .await
                        .map_err(|e| anyhow!("stories::TogglePinned failed: {e}"))?;
                    Ok(if pinned {
                        updated_ids.contains(&story_id) || !updated_ids.is_empty()
                    } else {
                        true
                    })
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::DownloadStoryMedia {
            story_id,
            thumb,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = download_story_media_concurrent(c, story_id, thumb).await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::TerminateAllOtherSessions { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = c
                    .client
                    .invoke(&tl::functions::auth::ResetAuthorizations {})
                    .await
                    .map_err(|e| anyhow!("ResetAuthorizations failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::ResetAllWebAuthorizations { reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = c
                    .client
                    .invoke(&tl::functions::account::ResetWebAuthorizations {})
                    .await
                    .map_err(|e| anyhow!("ResetWebAuthorizations failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::Update2FaPassword {
            current_password,
            new_password,
            hint,
            email,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let pwd_enum = c
                        .client
                        .invoke(&tl::functions::account::GetPassword {})
                        .await
                        .map_err(|e| anyhow!("GetPassword failed: {e}"))?;
                    let pwd: tl::types::account::Password = pwd_enum.into();
                    let (check_srp, new_settings) = tokio::task::spawn_blocking(move || {
                        let check_srp = crate::srp::build_input_check_password_srp(
                            &pwd,
                            current_password.as_deref(),
                        )?;
                        let new_settings = crate::srp::build_new_password_settings(
                            &pwd,
                            new_password.as_deref(),
                            hint.as_deref(),
                            email.as_deref(),
                        )?;
                        anyhow::Ok((check_srp, new_settings))
                    })
                    .await
                    .map_err(|e| anyhow!("SRP task failed: {e}"))??;

                    let ok = c
                        .client
                        .invoke(&tl::functions::account::UpdatePasswordSettings {
                            password: check_srp,
                            new_settings,
                        })
                        .await
                        .map_err(|e| {
                            let s = e.to_string();
                            if s.contains("PASSWORD_HASH_INVALID") {
                                anyhow!("Неверный текущий пароль 2FA")
                            } else if s.contains("EMAIL_INVALID") {
                                anyhow!("Некорректный адрес электронной почты")
                            } else if s.contains("EMAIL_UNCONFIRMED") {
                                anyhow!("EMAIL_UNCONFIRMED: Проверьте почту и подтвердите адрес")
                            } else {
                                anyhow!("UpdatePasswordSettings failed: {s}")
                            }
                        })?;
                    Ok(ok)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SendLoginEmailCode { email, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<String> = async {
                    let tl::enums::account::SentEmailCode::Code(sent) = c
                        .client
                        .invoke(&tl::functions::account::SendVerifyEmailCode {
                            purpose: tl::enums::EmailVerifyPurpose::LoginChange,
                            email: email.trim().to_string(),
                        })
                        .await
                        .map_err(|e| anyhow!("SendVerifyEmailCode failed: {e}"))?;
                    Ok(sent.email_pattern)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::VerifyLoginEmail { code, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<bool> = async {
                    let _ = c
                        .client
                        .invoke(&tl::functions::account::VerifyEmail {
                            purpose: tl::enums::EmailVerifyPurpose::LoginChange,
                            verification: tl::enums::EmailVerification::Code(
                                tl::types::EmailVerificationCode {
                                    code: code.trim().to_string(),
                                },
                            ),
                        })
                        .await
                        .map_err(|e| anyhow!("VerifyEmail failed: {e}"))?;
                    Ok(true)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::SetAccountTtl { days, reply } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res = c
                    .client
                    .invoke(&tl::functions::account::SetAccountTtl {
                        ttl: tl::enums::AccountDaysTtl::Ttl(tl::types::AccountDaysTtl {
                            days: days.max(30),
                        }),
                    })
                    .await
                    .map_err(|e| anyhow!("SetAccountTtl failed: {e}"));
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::CreateGroup {
            title,
            user_ids,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<i64> = async {
                    let mut users = Vec::new();
                    for uid in user_ids {
                        if let Some(pref) = resolve_peer_ref(&c, uid).await {
                            let iu: tl::enums::InputUser = pref.into();
                            users.push(iu);
                        }
                    }
                    let tl::enums::messages::InvitedUsers::Users(inv) = c
                        .client
                        .invoke(&tl::functions::messages::CreateChat {
                            users,
                            title: title.trim().to_string(),
                            ttl_period: None,
                        })
                        .await
                        .map_err(|e| anyhow!("CreateChat failed: {e}"))?;
                    let chat_id = extract_created_chat_id(&c, &inv.updates).await;
                    Ok(chat_id)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::CreateChannel {
            title,
            about,
            megagroup,
            reply,
        } => {
            let c = ctx.clone();
            tokio::spawn(async move {
                let res: Result<i64> = async {
                    let updates = c
                        .client
                        .invoke(&tl::functions::channels::CreateChannel {
                            broadcast: !megagroup,
                            megagroup,
                            for_import: false,
                            forum: false,
                            title: title.trim().to_string(),
                            about: about.trim().to_string(),
                            geo_point: None,
                            address: None,
                            ttl_period: None,
                        })
                        .await
                        .map_err(|e| anyhow!("CreateChannel failed: {e}"))?;
                    let chat_id = extract_created_chat_id(&c, &updates).await;
                    Ok(chat_id)
                }
                .await;
                let _ = reply.send(res);
            });
        }
        crate::outbound::OutboundCommand::LogOut { reply } => {
            let _ = reply.send(Ok(true));
        }
    }
}

async fn extract_created_chat_id(c: &MtprotoCtx, updates: &tl::enums::Updates) -> i64 {
    let (users, chats) = match updates {
        tl::enums::Updates::Updates(u) => (&u.users[..], &u.chats[..]),
        tl::enums::Updates::Combined(u) => (&u.users[..], &u.chats[..]),
        _ => return 0,
    };
    cache_tl_peer_infos(c, users, chats).await;
    for ch in chats {
        match ch {
            tl::enums::Chat::Chat(g) => return -g.id,
            tl::enums::Chat::Channel(ch) => return -1_000_000_000_000 - ch.id,
            _ => {}
        }
    }
    0
}

pub const PRIVACY_KEY_NAMES: &[&str] = &[
    "phone_number",
    "status_timestamp",
    "profile_photo",
    "forwards",
    "phone_call",
    "voice_messages",
    "birthday",
    "star_gifts",
    "about",
    "saved_music",
    "chat_invite",
];

pub fn map_privacy_key(name: &str) -> Option<tl::enums::InputPrivacyKey> {
    match name {
        "phone_number" => Some(tl::enums::InputPrivacyKey::PhoneNumber),
        "status_timestamp" => Some(tl::enums::InputPrivacyKey::StatusTimestamp),
        "profile_photo" => Some(tl::enums::InputPrivacyKey::ProfilePhoto),
        "forwards" => Some(tl::enums::InputPrivacyKey::Forwards),
        "phone_call" => Some(tl::enums::InputPrivacyKey::PhoneCall),
        "voice_messages" => Some(tl::enums::InputPrivacyKey::VoiceMessages),
        "birthday" => Some(tl::enums::InputPrivacyKey::Birthday),
        "star_gifts" => Some(tl::enums::InputPrivacyKey::StarGiftsAutoSave),
        "about" => Some(tl::enums::InputPrivacyKey::About),
        "saved_music" => Some(tl::enums::InputPrivacyKey::SavedMusic),
        "chat_invite" => Some(tl::enums::InputPrivacyKey::ChatInvite),
        "no_paid_messages" => Some(tl::enums::InputPrivacyKey::NoPaidMessages),
        _ => None,
    }
}

pub fn summarize_privacy_rules(rules: &[tl::enums::PrivacyRule]) -> PrivacyRuleSummary {
    summarize_privacy_rules_with_entities(rules, &[], &[])
}

pub fn summarize_privacy_rules_with_entities(
    rules: &[tl::enums::PrivacyRule],
    users: &[tl::enums::User],
    chats: &[tl::enums::Chat],
) -> PrivacyRuleSummary {
    let mut user_names: HashMap<i64, String> = HashMap::new();
    for u_enum in users {
        if let tl::enums::User::User(u) = u_enum {
            let name = [u.first_name.as_deref().unwrap_or(""), u.last_name.as_deref().unwrap_or("")]
                .iter()
                .copied()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let label = if name.is_empty() {
                u.username
                    .as_deref()
                    .map(|un| format!("@{un}"))
                    .unwrap_or_else(|| format!("Пользователь #{}", u.id))
            } else {
                name
            };
            user_names.insert(u.id, label);
        }
    }

    let mut chat_info: HashMap<i64, (i64, String)> = HashMap::new();
    for ch_enum in chats {
        match ch_enum {
            tl::enums::Chat::Chat(g) => {
                chat_info.insert(g.id, (-g.id, g.title.clone()));
            }
            tl::enums::Chat::Channel(ch) => {
                chat_info.insert(ch.id, (-1_000_000_000_000 - ch.id, ch.title.clone()));
            }
            _ => {}
        }
    }

    let mut level = "nobody".to_string();
    let mut allow_count = 0usize;
    let mut disallow_count = 0usize;
    let mut allow_peers = Vec::new();
    let mut disallow_peers = Vec::new();

    for r in rules {
        match r {
            tl::enums::PrivacyRule::PrivacyValueAllowAll => level = "everybody".to_string(),
            tl::enums::PrivacyRule::PrivacyValueAllowContacts => {
                if level != "everybody" {
                    level = "contacts".to_string();
                }
            }
            tl::enums::PrivacyRule::PrivacyValueDisallowAll => {
                if level == "nobody" {
                    level = "nobody".to_string();
                }
            }
            tl::enums::PrivacyRule::PrivacyValueAllowUsers(u) => {
                allow_count += u.users.len();
                for &uid in &u.users {
                    allow_peers.push(PrivacyExceptionPeer {
                        id_str: uid.to_string(),
                        name: user_names
                            .get(&uid)
                            .cloned()
                            .unwrap_or_else(|| format!("Пользователь #{uid}")),
                        kind: "user".to_string(),
                    });
                }
            }
            tl::enums::PrivacyRule::PrivacyValueAllowChatParticipants(c) => {
                allow_count += c.chats.len();
                for &cid in &c.chats {
                    let (dialog_id, title) = chat_info
                        .get(&cid)
                        .cloned()
                        .unwrap_or_else(|| (-cid, format!("Чат #{cid}")));
                    allow_peers.push(PrivacyExceptionPeer {
                        id_str: dialog_id.to_string(),
                        name: title,
                        kind: "chat".to_string(),
                    });
                }
            }
            tl::enums::PrivacyRule::PrivacyValueDisallowUsers(u) => {
                disallow_count += u.users.len();
                for &uid in &u.users {
                    disallow_peers.push(PrivacyExceptionPeer {
                        id_str: uid.to_string(),
                        name: user_names
                            .get(&uid)
                            .cloned()
                            .unwrap_or_else(|| format!("Пользователь #{uid}")),
                        kind: "user".to_string(),
                    });
                }
            }
            tl::enums::PrivacyRule::PrivacyValueDisallowChatParticipants(c) => {
                disallow_count += c.chats.len();
                for &cid in &c.chats {
                    let (dialog_id, title) = chat_info
                        .get(&cid)
                        .cloned()
                        .unwrap_or_else(|| (-cid, format!("Чат #{cid}")));
                    disallow_peers.push(PrivacyExceptionPeer {
                        id_str: dialog_id.to_string(),
                        name: title,
                        kind: "chat".to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    PrivacyRuleSummary {
        level,
        allow_count,
        disallow_count,
        allow_peers,
        disallow_peers,
    }
}

fn spawn_transcription_poller(
    c: MtprotoCtx,
    chat_id: i64,
    message_id: i64,
    input_peer: tl::enums::InputPeer,
    initial_transcription_id: i64,
) {
    let should_spawn = {
        let mut pollers = c
            .state
            .transcription_pollers
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        pollers.insert((chat_id, message_id))
    };
    if !should_spawn {
        return;
    }

    struct PollerGuard {
        state: Arc<SharedDaemonState>,
        key: (i64, i64),
    }
    impl Drop for PollerGuard {
        fn drop(&mut self) {
            let mut pollers = self
                .state
                .transcription_pollers
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            pollers.remove(&self.key);
        }
    }

    tokio::spawn(async move {
        let _guard = PollerGuard {
            state: c.state.clone(),
            key: (chat_id, message_id),
        };
        const DELAYS_MS: [u64; 14] = [
            1200, 1500, 1800, 2000, 2200, 2500, 2500, 3000, 3000, 3000, 3000, 3000, 3000, 3000,
        ];
        let mut last_tid = initial_transcription_id;

        for delay_ms in DELAYS_MS {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;

            {
                let cache = c
                    .state
                    .transcription_cache
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if let Some(hit) = cache.get(&(chat_id, message_id)) {
                    if !hit.pending {
                        return;
                    }
                }
            }

            let req = tl::functions::messages::TranscribeAudio {
                peer: input_peer.clone(),
                msg_id: message_id as i32,
            };
            match c.client.invoke(&req).await {
                Ok(tl::enums::messages::TranscribedAudio::Audio(t)) => {
                    last_tid = t.transcription_id;
                    {
                        let mut map = c
                            .state
                            .transcription_map
                            .lock()
                            .unwrap_or_else(|p| p.into_inner());
                        if map.len() >= 256 {
                            map.clear();
                        }
                        map.insert(t.transcription_id, (chat_id, message_id));
                    }
                    let mut should_emit = true;
                    let mut resolved_text = t.text.clone();
                    let mut resolved_pending = t.pending;
                    {
                        let mut cache = c
                            .state
                            .transcription_cache
                            .lock()
                            .unwrap_or_else(|p| p.into_inner());
                        if let Some(existing) = cache.get(&(chat_id, message_id)) {
                            if !existing.pending && !existing.text.is_empty() {
                                resolved_text = existing.text.clone();
                                resolved_pending = false;
                                should_emit = false;
                            }
                        }
                        if should_emit && (!resolved_text.is_empty() || !resolved_pending) {
                            if cache.len() >= 256 {
                                cache.clear();
                            }
                            cache.insert(
                                (chat_id, message_id),
                                tg_core::ipc::TranscribeAudioResponse {
                                    transcription_id: t.transcription_id,
                                    text: resolved_text.clone(),
                                    pending: resolved_pending,
                                    trial_remains_num: t.trial_remains_num,
                                    trial_remains_until_date: t.trial_remains_until_date,
                                },
                            );
                        }
                    }
                    if should_emit {
                        let _ = c.state.events_tx.send(DaemonPushEvent::VoiceTranscriptionUpdated {
                            chat_id,
                            message_id,
                            transcription_id: t.transcription_id,
                            text: resolved_text,
                            pending: resolved_pending,
                        });
                    }
                    if !resolved_pending {
                        return;
                    }
                }
                Err(e) => {
                    tracing::warn!("Transcription poll failed for chat={chat_id} msg={message_id}: {e}");
                    break;
                }
            }
        }

        let fallback_text = {
            let mut cache = c
                .state
                .transcription_cache
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let prev_text = cache
                .get(&(chat_id, message_id))
                .map(|r| r.text.clone())
                .unwrap_or_default();
            if cache.get(&(chat_id, message_id)).is_some_and(|r| !r.pending) {
                return;
            }
            cache.insert(
                (chat_id, message_id),
                tg_core::ipc::TranscribeAudioResponse {
                    transcription_id: last_tid,
                    text: prev_text.clone(),
                    pending: false,
                    trial_remains_num: None,
                    trial_remains_until_date: None,
                },
            );
            prev_text
        };
        let _ = c.state.events_tx.send(DaemonPushEvent::VoiceTranscriptionUpdated {
            chat_id,
            message_id,
            transcription_id: last_tid,
            text: fallback_text,
            pending: false,
        });
    });
}

fn build_catalog_sticker_item(
    c: &MtprotoCtx,
    doc: tl::types::Document,
    pack_title: &str,
    pack_short_name: Option<String>,
    is_emoji_mode: bool,
    set_text_color: bool,
) -> Option<StickerItem> {
    let has_sticker_or_emoji_attr = doc.attributes.iter().any(|a| {
        matches!(
            a,
            tl::enums::DocumentAttribute::Sticker(_)
                | tl::enums::DocumentAttribute::CustomEmoji(_)
        )
    });
    let mime_low = doc.mime_type.to_ascii_lowercase();
    let info = inspect_tl_document(&doc, false, false, false, 0, doc.id);
    // Keep ALL real stickers (.webp, .tgs, .webm video stickers!) and custom emojis; only drop non-sticker MP4/GIFs
    if !is_emoji_mode
        && !has_sticker_or_emoji_attr
        && (mime_low.contains("mp4") || info.kind == MediaKind::Gif || info.kind == MediaKind::Video)
    {
        return None;
    }
    let custom_attr = doc.attributes.iter().find_map(|a| match a {
        tl::enums::DocumentAttribute::CustomEmoji(ce) => {
            Some((ce.alt.clone(), !ce.free, ce.text_color))
        }
        _ => None,
    });
    let emoji = custom_attr
        .as_ref()
        .map(|(alt, _, _)| alt.clone())
        .filter(|s| !s.trim().is_empty())
        .or(info.sticker_emoji.clone())
        .unwrap_or_else(|| "✨".to_string());
    let has_premium_effect = doc.video_thumbs.as_ref().is_some_and(|vts| {
        vts.iter().any(|vt| match vt {
            tl::enums::VideoSize::Size(vs) => vs.r#type == "f",
            _ => false,
        })
    });
    let is_premium = if is_emoji_mode {
        custom_attr.as_ref().is_none_or(|(_, prem, _)| *prem)
    } else {
        has_premium_effect
    };
    let text_color = set_text_color || custom_attr.as_ref().is_some_and(|(_, _, tc)| *tc);
    let ext = if mime_low.contains("tgsticker") {
        "tgs".to_string()
    } else if mime_low.contains("webm") {
        "webm".to_string()
    } else {
        ext_from_name_or_mime(Some(&info.file_name), &info.mime_type, "webp")
    };
    let doc_id = doc.id;
    c.cache_document(doc);
    Some(StickerItem {
        document_id: doc_id,
        document_id_str: doc_id.to_string(),
        emoji,
        pack_title: pack_title.to_string(),
        pack_short_name,
        format: ext,
        is_premium,
        preview_url: Some(format!("/api/documents/{doc_id}/thumb")),
        full_url: Some(format!("/api/documents/{doc_id}")),
        text_color,
    })
}

async fn load_sticker_sets_bounded(
    c: &MtprotoCtx,
    sets: Vec<tl::types::StickerSet>,
    is_emoji_mode: bool,
    max_sets: usize,
    max_per_set: usize,
) -> Vec<StickerItem> {
    let sem = Arc::new(Semaphore::new(6));
    let mut join_set = tokio::task::JoinSet::new();
    let filtered = sets
        .into_iter()
        .filter(|set| is_emoji_mode || (!set.masks && !set.emojis))
        .take(max_sets);
    for (idx, set) in filtered.enumerate() {
        let c_inner = c.clone();
        let sem_inner = sem.clone();
        let pack_title = set.title.clone();
        let pack_short = Some(set.short_name.clone());
        let set_id = set.id;
        let access_hash = set.access_hash;
        let set_tc = set.text_color;
        join_set.spawn(async move {
            let _permit = sem_inner.acquire_owned().await.ok();
            let req = tl::functions::messages::GetStickerSet {
                stickerset: tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
                    id: set_id,
                    access_hash,
                }),
                hash: 0,
            };
            let mut res = tokio::time::timeout(
                Duration::from_secs(12),
                c_inner.client.invoke(&req),
            )
            .await;
            let should_retry = match &res {
                Err(_) => true,
                Ok(Err(e)) => {
                    let s = e.to_string();
                    if let Some(pos) = s.find("FLOOD_WAIT_") {
                        let secs: u64 = s[pos + 11..]
                            .chars()
                            .take_while(|ch| ch.is_ascii_digit())
                            .collect::<String>()
                            .parse()
                            .unwrap_or(2);
                        tokio::time::sleep(Duration::from_secs(secs.clamp(1, 6))).await;
                    } else {
                        tokio::time::sleep(Duration::from_millis(350)).await;
                    }
                    true
                }
                Ok(Ok(_)) => false,
            };
            if should_retry {
                res = tokio::time::timeout(
                    Duration::from_secs(12),
                    c_inner.client.invoke(&req),
                )
                .await;
            }
            (idx, pack_title, pack_short, set_tc, res)
        });
    }

    let mut ordered: Vec<(usize, Vec<StickerItem>)> = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        if let Ok((
            idx,
            pack_title,
            pack_short_name,
            set_tc,
            Ok(Ok(tl::enums::messages::StickerSet::Set(full_set))),
        )) = joined
        {
            let mut pack_items = Vec::new();
            for doc_enum in full_set.documents.into_iter().take(max_per_set) {
                if let tl::enums::Document::Document(doc) = doc_enum {
                    if let Some(item) = build_catalog_sticker_item(
                        c,
                        doc,
                        &pack_title,
                        pack_short_name.clone(),
                        is_emoji_mode,
                        set_tc,
                    ) {
                        pack_items.push(item);
                    }
                }
            }
            ordered.push((idx, pack_items));
        }
    }
    ordered.sort_by_key(|(idx, _)| *idx);
    ordered.into_iter().flat_map(|(_, items)| items).collect()
}

async fn search_inline_gifs(c: &MtprotoCtx, query: &str, limit: usize) -> Vec<GifItem> {
    let Ok(Some(gif_bot)) = c.client.resolve_username("gif").await else {
        return Vec::new();
    };
    let Ok(Some(bot_ref)) = gif_bot.to_ref().await else {
        return Vec::new();
    };
    let input_bot: tl::enums::InputUser = bot_ref.into();
    let Ok(Ok(tl::enums::messages::BotResults::Results(res))) = tokio::time::timeout(
        Duration::from_secs(8),
        c.client.invoke(&tl::functions::messages::GetInlineBotResults {
            bot: input_bot,
            peer: tl::enums::InputPeer::PeerSelf,
            geo_point: None,
            query: query.trim().to_string(),
            offset: String::new(),
        }),
    )
    .await
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in res.results.into_iter().take(limit.clamp(1, 60)) {
        if let tl::enums::BotInlineResult::BotInlineMediaResult(mr) = item {
            if let Some(tl::enums::Document::Document(doc)) = mr.document {
                let doc_id = doc.id;
                if !seen.insert(doc_id) {
                    continue;
                }
                let mime = if doc.mime_type.is_empty() {
                    "video/mp4".to_string()
                } else {
                    doc.mime_type.clone()
                };
                c.cache_document(doc);
                let title = mr
                    .title
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| format!("GIF #{}", out.len() + 1));
                out.push(GifItem {
                    document_id: doc_id,
                    document_id_str: doc_id.to_string(),
                    title,
                    mime_type: mime,
                    preview_url: Some(format!("/api/documents/{doc_id}")),
                });
            }
        }
    }
    out
}

async fn fetch_and_cache_sticker_catalog(c: &MtprotoCtx) -> Result<StickerCatalogResponse> {
    let effective_premium = {
        let acc = c.state.lock_accounts();
        acc.active_account().is_premium
    };

    let (
        stickers_res,
        emoji_stickers_res,
        featured_emoji_res,
        featured_stickers_res,
        gifs_res,
        faved_res,
        recent_res,
    ) = tokio::join!(
        c.client.invoke(&tl::functions::messages::GetAllStickers { hash: 0 }),
        c.client.invoke(&tl::functions::messages::GetEmojiStickers { hash: 0 }),
        c.client.invoke(&tl::functions::messages::GetFeaturedEmojiStickers { hash: 0 }),
        c.client.invoke(&tl::functions::messages::GetFeaturedStickers { hash: 0 }),
        c.client.invoke(&tl::functions::messages::GetSavedGifs { hash: 0 }),
        c.client.invoke(&tl::functions::messages::GetFavedStickers { hash: 0 }),
        c.client.invoke(&tl::functions::messages::GetRecentStickers {
            attached: false,
            hash: 0,
        }),
    );

    let mut stickers: Vec<StickerItem> = Vec::new();
    let mut seen_faved = HashSet::new();
    if let Ok(tl::enums::messages::FavedStickers::Stickers(fav)) = faved_res {
        for doc_enum in fav.stickers.into_iter().take(28) {
            if let tl::enums::Document::Document(doc) = doc_enum {
                if seen_faved.insert(doc.id) {
                    if let Some(item) = build_catalog_sticker_item(c, doc, "Избранные", None, false, false)
                    {
                        stickers.push(item);
                    }
                }
            }
        }
    }

    let mut seen_recent = HashSet::new();
    if let Ok(tl::enums::messages::RecentStickers::Stickers(rec)) = recent_res {
        for doc_enum in rec.stickers.into_iter().take(36) {
            if let tl::enums::Document::Document(doc) = doc_enum {
                if seen_recent.insert(doc.id) {
                    if let Some(item) = build_catalog_sticker_item(c, doc, "Недавние", None, false, false)
                    {
                        stickers.push(item);
                    }
                }
            }
        }
    }

    let mut seen_sticker_ids = HashSet::new();
    let mut raw_sticker_sets: Vec<tl::types::StickerSet> = match stickers_res {
        Ok(tl::enums::messages::AllStickers::Stickers(s)) => s
            .sets
            .into_iter()
            .map(|tl::enums::StickerSet::Set(set)| set)
            .collect(),
        _ => Vec::new(),
    };
    if raw_sticker_sets.is_empty() {
        if let Ok(tl::enums::messages::FeaturedStickers::Stickers(fs)) = featured_stickers_res {
            for cov in fs.sets.into_iter().take(8) {
                let tl::enums::StickerSet::Set(s) = cov.set();
                raw_sticker_sets.push(s);
            }
        }
    }

    let pack_stickers = load_sticker_sets_bounded(c, raw_sticker_sets, false, 500, 250)
        .await
        .into_iter()
        .filter(|item| seen_sticker_ids.insert(item.document_id));
    stickers.extend(pack_stickers);

    // Real Telegram Custom Emojis: Installed packs FIRST, then Official Featured/Default Premium Emoji packs!
    let mut custom_emojis: Vec<StickerItem> = Vec::new();
    let mut seen_emoji_ids = HashSet::new();
    let raw_emoji_sets: Vec<tl::types::StickerSet> = match emoji_stickers_res {
        Ok(tl::enums::messages::AllStickers::Stickers(s)) => s
            .sets
            .into_iter()
            .map(|tl::enums::StickerSet::Set(set)| set)
            .collect(),
        _ => Vec::new(),
    };

    if !raw_emoji_sets.is_empty() {
        let installed_emojis = load_sticker_sets_bounded(c, raw_emoji_sets.clone(), true, 500, 250)
            .await
            .into_iter()
            .filter(|item| seen_emoji_ids.insert(item.document_id));
        custom_emojis.extend(installed_emojis);
    }

    let mut extra_featured_sets: Vec<tl::types::StickerSet> = Vec::new();
    if let Ok(tl::enums::messages::FeaturedStickers::Stickers(fs)) = featured_emoji_res {
        for cov in fs.sets.into_iter().take(12) {
            match cov {
                tl::enums::StickerSetCovered::StickerSetFullCovered(fc) => {
                    let tl::enums::StickerSet::Set(s) = fc.set;
                    let pack_title = s.title.clone();
                    let pack_short = Some(s.short_name.clone());
                    let pack_tc = s.text_color;
                    for doc_enum in fc.documents.into_iter().take(48) {
                        if let tl::enums::Document::Document(doc) = doc_enum {
                            if seen_emoji_ids.insert(doc.id) {
                                if let Some(item) = build_catalog_sticker_item(
                                    c,
                                    doc,
                                    &pack_title,
                                    pack_short.clone(),
                                    true,
                                    pack_tc,
                                ) {
                                    custom_emojis.push(item);
                                }
                            }
                        }
                    }
                }
                other => {
                    let tl::enums::StickerSet::Set(s) = other.set();
                    if raw_emoji_sets.len() + extra_featured_sets.len() < 24
                        && !raw_emoji_sets.iter().any(|x| x.id == s.id)
                        && !extra_featured_sets.iter().any(|x| x.id == s.id)
                    {
                        extra_featured_sets.push(s);
                    }
                }
            }
        }
    }

    if !extra_featured_sets.is_empty() {
        let loaded_featured = load_sticker_sets_bounded(c, extra_featured_sets, true, 16, 60)
            .await
            .into_iter()
            .filter(|item| seen_emoji_ids.insert(item.document_id));
        custom_emojis.extend(loaded_featured);
    }

    let mut gifs = Vec::new();
    if let Ok(tl::enums::messages::SavedGifs::Gifs(g)) = gifs_res {
        for (idx, doc_enum) in g.gifs.into_iter().take(60).enumerate() {
            if let tl::enums::Document::Document(doc) = doc_enum {
                let doc_id = doc.id;
                let mime = if doc.mime_type.is_empty() {
                    "video/mp4".to_string()
                } else {
                    doc.mime_type.clone()
                };
                c.cache_document(doc);
                gifs.push(GifItem {
                    document_id: doc_id,
                    document_id_str: doc_id.to_string(),
                    title: format!("GIF #{}", idx + 1),
                    mime_type: mime,
                    preview_url: Some(format!("/api/documents/{doc_id}")),
                });
            }
        }
    }
    if gifs.is_empty() {
        gifs = search_inline_gifs(c, "", 24).await;
    }

    let catalog = StickerCatalogResponse {
        stickers,
        custom_emojis,
        gifs,
        effective_premium,
    };

    if !catalog.stickers.is_empty() || !catalog.custom_emojis.is_empty() || !catalog.gifs.is_empty() {
        if let Ok(json_str) = serde_json::to_string(&catalog) {
            let proc = c.state.lock_processor();
            let _ = proc
                .vault()
                .save_sticker_catalog_cache(&json_str, unix_now());
        }
    }

    Ok(catalog)
}

async fn export_chat_history_impl(
    c: &MtprotoCtx,
    chat_id: i64,
    req: tg_core::ipc::ChatExportRequest,
) -> Result<tg_core::ipc::ChatExportResponse> {
    let target_limit = req.limit_messages.unwrap_or(800).clamp(50, 5_000);
    if let Some(peer) = resolve_peer_ref(c, chat_id).await {
        let mut iter = c.client.iter_messages(peer).limit(target_limit);
        let mut batch: Vec<MessageRecord> = Vec::with_capacity(200);
        while let Ok(Some(msg)) = iter.next().await {
            cache_message_documents(c, &msg);
            let mut rec = grammers_message_to_record(&msg);
            if rec.chat_id == 0 {
                rec.chat_id = chat_id;
            }
            batch.push(rec);
            if batch.len() >= 200 {
                let st_b = Arc::clone(&c.state);
                let to_save = std::mem::take(&mut batch);
                let _ = tokio::task::spawn_blocking(move || {
                    let mut proc = st_b.lock_processor();
                    let _ = proc.vault_mut().save_messages_batch(&to_save);
                })
                .await;
            }
        }
        if !batch.is_empty() {
            let st_b = Arc::clone(&c.state);
            let _ = tokio::task::spawn_blocking(move || {
                let mut proc = st_b.lock_processor();
                let _ = proc.vault_mut().save_messages_batch(&batch);
            })
            .await;
        }
    }

    let (chat_title, messages, cache_root, media_root, data_dir, db_media_paths) = {
        let proc = c.state.lock_processor();
        let v = proc.vault();
        let title = v
            .get_chat(chat_id)
            .ok()
            .flatten()
            .map(|ch| ch.title)
            .unwrap_or_else(|| format!("Chat_{chat_id}"));
        let msgs = v
            .list_all_messages_chronological(chat_id, target_limit.max(1_000))
            .unwrap_or_default();
        let cache_root = v.cache_root().to_path_buf();
        let media_root = v.media_root().to_path_buf();
        let fallback_root = cache_root
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| cache_root.clone());

        let mut db_paths: HashMap<i64, Vec<PathBuf>> = HashMap::new();
        for m in &msgs {
            if !m.has_media || !crate::export::should_include_media_kind(&req, m.media_kind) {
                continue;
            }
            if let Ok(recs) = v.list_media_for_message(chat_id, m.message_id) {
                if !recs.is_empty() {
                    db_paths.insert(
                        m.message_id,
                        recs.into_iter().map(|r| PathBuf::from(r.local_path)).collect(),
                    );
                }
            }
        }
        (title, msgs, cache_root, media_root, fallback_root, db_paths)
    };

    let req_for_scan = req.clone();
    let msgs_for_scan = messages.clone();
    let mut local_media_sources = tokio::task::spawn_blocking(move || {
        let mut media_map: HashMap<i64, PathBuf> = HashMap::new();
        for m in &msgs_for_scan {
            if !m.has_media || !crate::export::should_include_media_kind(&req_for_scan, m.media_kind)
            {
                continue;
            }
            if let Some((cached, _)) =
                tg_storage::vault::find_cached_message_media_in_root(&cache_root, chat_id, m.message_id)
            {
                media_map.insert(m.message_id, cached);
                continue;
            }
            if let Some(doc_str) = &m.document_id_str {
                if let Ok(did) = doc_str.parse::<i64>() {
                    if let Some((doc_path, _)) =
                        tg_storage::vault::find_cached_document_in_root(&cache_root, &media_root, did)
                    {
                        media_map.insert(m.message_id, doc_path);
                        continue;
                    }
                }
            }
            if let Some(paths) = db_media_paths.get(&m.message_id) {
                if let Some(first) = paths.iter().find(|p| p.exists()) {
                    media_map.insert(m.message_id, first.clone());
                }
            }
        }
        media_map
    })
    .await
    .unwrap_or_default();

    // Opportunistically fetch up to 24 uncached recent media files matching export filters within max_size_mb
    let max_bytes = (req.max_size_mb.max(1) as i64) * 1024 * 1024;
    let missing_ids: Vec<i64> = messages
        .iter()
        .rev()
        .filter(|m| {
            m.has_media
                && crate::export::should_include_media_kind(&req, m.media_kind)
                && !local_media_sources.contains_key(&m.message_id)
                && m.media_size_bytes.unwrap_or(0) <= max_bytes
        })
        .take(24)
        .map(|m| m.message_id)
        .collect();

    for mid in missing_ids {
        if let Ok(Some((path, _))) = download_message_media_concurrent(c.clone(), chat_id, mid).await
        {
            local_media_sources.insert(mid, path);
        }
    }

    let base_exports = crate::export::resolve_base_exports_dir(&data_dir);
    let safe_folder = crate::export::sanitize_export_folder_name(&chat_title, chat_id);
    let export_dir = base_exports.join(format!("ChatExport_{}_{}", safe_folder, unix_now()));

    tokio::task::spawn_blocking(move || {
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
    .map_err(|e| anyhow!("Export worker failed: {e}"))?
}

fn extract_input_stickerset(doc: &tl::types::Document) -> Option<tl::enums::InputStickerSet> {
    for attr in &doc.attributes {
        match attr {
            tl::enums::DocumentAttribute::Sticker(st)
                if !matches!(st.stickerset, tl::enums::InputStickerSet::Empty) =>
            {
                return Some(st.stickerset.clone());
            }
            tl::enums::DocumentAttribute::CustomEmoji(ce)
                if !matches!(ce.stickerset, tl::enums::InputStickerSet::Empty) =>
            {
                return Some(ce.stickerset.clone());
            }
            _ => {}
        }
    }
    None
}

pub fn build_input_saved_star_gift(
    msg_id: Option<i32>,
    saved_id: Option<i64>,
    slug: Option<&str>,
    chat_peer: Option<tl::enums::InputPeer>,
) -> Option<tl::enums::InputSavedStarGift> {
    if let (Some(peer), Some(sid)) = (chat_peer, saved_id) {
        if !matches!(peer, tl::enums::InputPeer::PeerSelf) {
            return Some(tl::enums::InputSavedStarGift::Chat(
                tl::types::InputSavedStarGiftChat {
                    peer,
                    saved_id: sid,
                },
            ));
        }
    }
    if let Some(mid) = msg_id {
        if mid > 0 {
            return Some(tl::enums::InputSavedStarGift::User(
                tl::types::InputSavedStarGiftUser { msg_id: mid },
            ));
        }
    }
    if let Some(s) = slug {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(tl::enums::InputSavedStarGift::Slug(
                tl::types::InputSavedStarGiftSlug {
                    slug: trimmed.to_string(),
                },
            ));
        }
    }
    None
}

pub fn validate_telegram_username(clean: &str) -> std::result::Result<(), String> {
    if clean.len() < 5 || clean.len() > 32 {
        return Err("Имя пользователя должно содержать от 5 до 32 символов.".to_string());
    }
    let bytes = clean.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return Err("Имя пользователя должно начинаться с латинской буквы.".to_string());
    }
    if bytes[bytes.len() - 1] == b'_' {
        return Err("Имя пользователя не может заканчиваться на _.".to_string());
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err("Можно использовать только символы a-z, 0-9 и _.".to_string());
    }
    if clean.contains("__") {
        return Err("Нельзя использовать два подчёркивания подряд.".to_string());
    }
    Ok(())
}

pub fn parse_tl_story_item(
    item: &tl::enums::StoryItem,
    media_cb: &mut dyn FnMut(i32, CachedStoryMedia),
) -> Option<StoryItemRecord> {
    let tl::enums::StoryItem::Item(s) = item else {
        return None;
    };
    let views_count = s.views.as_ref().map(|v_enum| match v_enum {
        tl::enums::StoryViews::Views(v) => v.views_count,
    });
    let mut media_kind = "photo".to_string();
    let mut duration_secs: Option<i32> = None;
    let mut width: Option<i32> = None;
    let mut height: Option<i32> = None;

    match &s.media {
        tl::enums::MessageMedia::Photo(mp) => {
            if let Some(tl::enums::Photo::Photo(p)) = &mp.photo {
                let (w, h) = extract_photo_dimensions(&p.sizes);
                width = w;
                height = h;
                media_cb(s.id, CachedStoryMedia::Photo(p.clone()));
            }
        }
        tl::enums::MessageMedia::Document(md) => {
            if let Some(tl::enums::Document::Document(doc)) = &md.document {
                let mime_low = doc.mime_type.to_ascii_lowercase();
                if mime_low.starts_with("video/") || md.video {
                    media_kind = "video".to_string();
                }
                for attr in &doc.attributes {
                    match attr {
                        tl::enums::DocumentAttribute::Video(v) => {
                            media_kind = "video".to_string();
                            duration_secs = Some(v.duration.round().max(1.0) as i32);
                            width = Some(v.w);
                            height = Some(v.h);
                        }
                        tl::enums::DocumentAttribute::ImageSize(sz) if width.is_none() => {
                            width = Some(sz.w);
                            height = Some(sz.h);
                        }
                        _ => {}
                    }
                }
                media_cb(s.id, CachedStoryMedia::Document(doc.clone()));
            }
        }
        _ => {}
    }

    Some(StoryItemRecord {
        id: s.id,
        date: s.date as i64,
        expire_date: s.expire_date as i64,
        pinned: s.pinned,
        public: s.public,
        close_friends: s.close_friends,
        contacts: s.contacts,
        caption: s.caption.clone().filter(|c| !c.trim().is_empty()),
        media_kind,
        duration_secs,
        views_count,
        width,
        height,
        thumb_url: Some(format!("/api/stories/{}/thumb", s.id)),
        media_url: Some(format!("/api/stories/{}/media", s.id)),
    })
}

async fn fetch_background_emojis_impl(c: &MtprotoCtx) -> Result<BackgroundEmojisResponse> {
    let now = unix_now();
    {
        let guard = c.bg_emojis_cache.lock().await;
        if let Some((ts, ref cached)) = *guard {
            if now.saturating_sub(ts) < 300
                && (!cached.default_emojis.is_empty() || !cached.adaptive_packs.is_empty())
            {
                return Ok(cached.clone());
            }
        }
    }

    let (default_res, emoji_sets_res, featured_res) = tokio::join!(
        c.client
            .invoke(&tl::functions::account::GetDefaultBackgroundEmojis { hash: 0 }),
        c.client
            .invoke(&tl::functions::messages::GetEmojiStickers { hash: 0 }),
        c.client
            .invoke(&tl::functions::messages::GetFeaturedEmojiStickers { hash: 0 }),
    );

    let mut default_doc_ids: Vec<i64> = match default_res {
        Ok(tl::enums::EmojiList::List(el)) => el.document_id.into_iter().take(100).collect(),
        _ => Vec::new(),
    };

    let mut default_emojis: Vec<StickerItem> = Vec::new();
    let mut seen_default = HashSet::new();
    for chunk in default_doc_ids.chunks(50) {
        if chunk.is_empty() {
            continue;
        }
        if let Ok(docs) = c
            .client
            .invoke(&tl::functions::messages::GetCustomEmojiDocuments {
                document_id: chunk.to_vec(),
            })
            .await
        {
            for doc_enum in docs {
                if let tl::enums::Document::Document(doc) = doc_enum {
                    if seen_default.insert(doc.id) {
                        if let Some(item) = build_catalog_sticker_item(
                            c,
                            doc,
                            "По умолчанию",
                            None,
                            true,
                            true,
                        ) {
                            default_emojis.push(item);
                        }
                    }
                }
            }
        }
    }
    default_doc_ids.clear();

    // Filter ONLY installed custom emoji packs with `text_color == true` (adaptive monochrome sets)
    let mut adaptive_sets: Vec<tl::types::StickerSet> = match emoji_sets_res {
        Ok(tl::enums::messages::AllStickers::Stickers(all)) => all
            .sets
            .into_iter()
            .filter_map(|s_enum| {
                let tl::enums::StickerSet::Set(s) = s_enum;
                if s.text_color {
                    Some(s)
                } else {
                    None
                }
            })
            .collect(),
        _ => Vec::new(),
    };

    if adaptive_sets.is_empty() {
        if let Ok(tl::enums::messages::FeaturedStickers::Stickers(fs)) = featured_res {
            for cov in fs.sets {
                let tl::enums::StickerSet::Set(s) = cov.set();
                if s.text_color && !adaptive_sets.iter().any(|x| x.id == s.id) {
                    adaptive_sets.push(s);
                    if adaptive_sets.len() >= 6 {
                        break;
                    }
                }
            }
        }
    }

    let sem = Arc::new(Semaphore::new(6));
    let mut join_set = tokio::task::JoinSet::new();
    for (idx, set) in adaptive_sets.into_iter().take(24).enumerate() {
        let c_inner = c.clone();
        let sem_inner = sem.clone();
        let set_id = set.id;
        let access_hash = set.access_hash;
        let title = set.title.clone();
        let short_name = Some(set.short_name.clone()).filter(|s| !s.trim().is_empty());
        let thumb_doc_id = set.thumb_document_id;
        join_set.spawn(async move {
            let _permit = sem_inner.acquire_owned().await.ok();
            let res = tokio::time::timeout(
                Duration::from_secs(7),
                c_inner
                    .client
                    .invoke(&tl::functions::messages::GetStickerSet {
                        stickerset: tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
                            id: set_id,
                            access_hash,
                        }),
                        hash: 0,
                    }),
            )
            .await;
            (idx, set_id, title, short_name, thumb_doc_id, res)
        });
    }

    let mut ordered_packs: Vec<(usize, BackgroundEmojiPack)> = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        if let Ok((
            idx,
            set_id,
            title,
            short_name,
            thumb_doc_id,
            Ok(Ok(tl::enums::messages::StickerSet::Set(full_set))),
        )) = joined
        {
            let mut emojis = Vec::new();
            for doc_enum in full_set.documents.into_iter().take(120) {
                if let tl::enums::Document::Document(doc) = doc_enum {
                    if let Some(item) = build_catalog_sticker_item(
                        c,
                        doc,
                        &title,
                        short_name.clone(),
                        true,
                        true,
                    ) {
                        emojis.push(item);
                    }
                }
            }
            if !emojis.is_empty() {
                let icon_doc_id_str = thumb_doc_id
                    .filter(|&id| id != 0)
                    .map(|id| id.to_string())
                    .or_else(|| {
                        emojis
                            .first()
                            .map(|e| e.document_id_str.clone())
                    });
                ordered_packs.push((
                    idx,
                    BackgroundEmojiPack {
                        id: set_id.to_string(),
                        title,
                        short_name,
                        icon_doc_id_str,
                        emojis,
                    },
                ));
            }
        }
    }
    ordered_packs.sort_by_key(|(idx, _)| *idx);
    let adaptive_packs: Vec<BackgroundEmojiPack> =
        ordered_packs.into_iter().map(|(_, p)| p).collect();

    let resp = BackgroundEmojisResponse {
        default_emojis,
        adaptive_packs,
    };
    if !resp.default_emojis.is_empty() || !resp.adaptive_packs.is_empty() {
        let mut guard = c.bg_emojis_cache.lock().await;
        *guard = Some((unix_now(), resp.clone()));
    }
    Ok(resp)
}

async fn download_story_media_concurrent(
    ctx: MtprotoCtx,
    story_id: i32,
    thumb: bool,
) -> Result<Option<(PathBuf, String)>> {
    let media_opt = ctx.get_story_media(story_id);
    let Some(media) = media_opt else {
        return Ok(None);
    };
    match media {
        CachedStoryMedia::Document(doc) => {
            if thumb {
                if let Ok(Some(hit)) = download_document_thumb_concurrent(ctx.clone(), doc.id).await
                {
                    return Ok(Some(hit));
                }
            }
            download_document_concurrent(ctx, doc.id).await
        }
        CachedStoryMedia::Photo(photo) => {
            let stories_dir = {
                let proc = ctx.state.lock_processor();
                proc.vault().cache_root().join("stories")
            };
            let tag = if thumb { "thumb" } else { "full" };
            let dest_path = stories_dir.join(format!("story_{story_id}_{tag}.jpg"));
            if tokio::fs::metadata(&dest_path)
                .await
                .map(|m| m.len() > 0)
                .unwrap_or(false)
            {
                return Ok(Some((dest_path, "image/jpeg".to_string())));
            }

            let mut best_type: Option<String> = None;
            let mut best_area: i64 = if thumb { i64::MAX } else { -1 };
            for sz in &photo.sizes {
                let (w, h, rtype) = match sz {
                    tl::enums::PhotoSize::Size(s) => (s.w as i64, s.h as i64, &s.r#type),
                    tl::enums::PhotoSize::Progressive(s) => (s.w as i64, s.h as i64, &s.r#type),
                    _ => continue,
                };
                let area = w * h;
                if (!thumb && area > best_area) || (thumb && area < best_area && area >= 140 * 140)
                {
                    best_area = area;
                    best_type = Some(rtype.clone());
                }
            }
            let thumb_size =
                best_type.unwrap_or_else(|| if thumb { "m".to_string() } else { "x".to_string() });

            let _ = tokio::fs::create_dir_all(&stories_dir).await;
            let _permit = ctx.media_sem.acquire().await?;
            let dc_sem = ctx.dc_semaphore(photo.dc_id);
            let _dc_permit = dc_sem.acquire().await?;

            let dl = ThumbDownloadable {
                loc: Some(tl::enums::InputFileLocation::InputPhotoFileLocation(
                    tl::types::InputPhotoFileLocation {
                        id: photo.id,
                        access_hash: photo.access_hash,
                        file_reference: photo.file_reference.clone(),
                        thumb_size,
                    },
                )),
                data: None,
                size: None,
                dc_id: Some(photo.dc_id),
            };
            let tmp_path = stories_dir.join(format!(
                ".tmp_story_{}_{}_{}.jpg",
                story_id,
                tag,
                uuid::Uuid::new_v4().simple()
            ));
            match tokio::time::timeout(
                Duration::from_secs(16),
                ctx.client.download_media(&dl, &tmp_path),
            )
            .await
            {
                Ok(Ok(())) => {
                    if tokio::fs::metadata(&tmp_path)
                        .await
                        .map(|m| m.len() > 0)
                        .unwrap_or(false)
                    {
                        let _ = tokio::fs::rename(&tmp_path, &dest_path).await;
                        return Ok(Some((dest_path, "image/jpeg".to_string())));
                    }
                }
                _ => {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                }
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_star_gift_parsing_colors_and_rarity() {
        assert_eq!(rgb_i32_to_hex(0x164C54), "#164C54");
        assert_eq!(rgb_i32_to_hex(-1), "#FFFFFF");
        assert_eq!(
            rarity_to_permille(&tl::enums::StarGiftAttributeRarity::Rarity(
                tl::types::StarGiftAttributeRarity { permille: 5 }
            )),
            Some(5)
        );
        assert_eq!(
            rarity_to_permille(&tl::enums::StarGiftAttributeRarity::Epic),
            Some(15)
        );

        let bday_year = tl::types::Birthday {
            day: 3,
            month: 7,
            year: Some(2005),
        };
        assert_eq!(format_birthday(&bday_year), "3 июл 2005");
        let bday_no_year = tl::types::Birthday {
            day: 14,
            month: 2,
            year: None,
        };
        assert_eq!(format_birthday(&bday_no_year), "14 фев");

        let mut peer_names = HashMap::new();
        peer_names.insert(5864202579_i64, "Arthur".to_string());

        let doc = tl::types::Document {
            id: 909090,
            access_hash: 1,
            file_reference: Vec::new(),
            date: 1700000000,
            mime_type: "application/x-tgsticker".to_string(),
            size: 1024,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: vec![tl::enums::DocumentAttribute::Sticker(
                tl::types::DocumentAttributeSticker {
                    mask: false,
                    alt: "🎩".to_string(),
                    stickerset: tl::enums::InputStickerSet::Empty,
                    mask_coords: None,
                },
            )],
        };

        let saved = tl::types::SavedStarGift {
            name_hidden: false,
            unsaved: false,
            refunded: false,
            can_upgrade: false,
            pinned_to_top: false,
            upgrade_separate: false,
            from_id: Some(tl::enums::Peer::User(tl::types::PeerUser {
                user_id: 5864202579,
            })),
            date: 1730000000,
            gift: tl::enums::StarGift::Unique(tl::types::StarGiftUnique {
                require_premium: false,
                resale_ton_only: false,
                theme_available: false,
                burned: false,
                crafted: false,
                id: 112233,
                gift_id: 556677,
                title: "Swiss Watch".to_string(),
                slug: "SwissWatch-42".to_string(),
                num: 42,
                availability_issued: 36330,
                availability_total: 40000,
                gift_address: None,
                attributes: vec![
                    tl::enums::StarGiftAttribute::Model(tl::types::StarGiftAttributeModel {
                        crafted: false,
                        name: "Gold Edition".to_string(),
                        document: tl::enums::Document::Document(doc.clone()),
                        rarity: tl::enums::StarGiftAttributeRarity::Rarity(
                            tl::types::StarGiftAttributeRarity { permille: 5 },
                        ),
                    }),
                    tl::enums::StarGiftAttribute::Pattern(tl::types::StarGiftAttributePattern {
                        name: "Starburst".to_string(),
                        document: tl::enums::Document::Document(tl::types::Document {
                            id: 919191,
                            ..doc.clone()
                        }),
                        rarity: tl::enums::StarGiftAttributeRarity::Rarity(
                            tl::types::StarGiftAttributeRarity { permille: 12 },
                        ),
                    }),
                    tl::enums::StarGiftAttribute::Backdrop(tl::types::StarGiftAttributeBackdrop {
                        backdrop_id: 7,
                        name: "Deep Emerald".to_string(),
                        center_color: 0x1E6B52,
                        edge_color: 0x0B2D24,
                        pattern_color: 0x071D17,
                        text_color: 0xFFFFFF,
                        rarity: tl::enums::StarGiftAttributeRarity::Rarity(
                            tl::types::StarGiftAttributeRarity { permille: 15 },
                        ),
                    }),
                ],
                owner_id: Some(tl::enums::Peer::User(tl::types::PeerUser {
                    user_id: 5864202579,
                })),
                owner_name: None,
                owner_address: None,
                resell_amount: Some(vec![tl::enums::StarsAmount::Amount(
                    tl::types::StarsAmount {
                        amount: 1500,
                        nanos: 0,
                    },
                )]),
                released_by: None,
                value_amount: None,
                value_currency: None,
                value_usd_amount: None,
                theme_peer: None,
                peer_color: None,
                host_id: None,
                offer_min_stars: None,
                craft_chance_permille: None,
            }),
            message: None,
            msg_id: None,
            convert_stars: None,
            upgrade_stars: None,
            can_export_at: None,
            transfer_stars: None,
            saved_id: Some(987654),
            can_transfer_at: None,
            can_resell_at: None,
            collection_id: None,
            prepaid_upgrade_hash: None,
            drop_original_details_stars: None,
            gift_num: Some(42),
            can_craft_at: None,
        };

        let mut cached_docs = Vec::new();
        let parsed = parse_tl_saved_star_gift(&saved, &peer_names, &mut |d| cached_docs.push(d.id));
        assert!(parsed.is_unique);
        assert_eq!(parsed.slug.as_deref(), Some("SwissWatch-42"));
        assert_eq!(parsed.unique_number, Some(42));
        assert_eq!(parsed.sticker_doc_id, Some(909090));
        assert_eq!(parsed.sticker_doc_id_str.as_deref(), Some("909090"));
        assert_eq!(parsed.sticker_url.as_deref(), Some("/api/documents/909090"));
        assert_eq!(parsed.pattern_doc_id, Some(919191));
        assert_eq!(parsed.pattern_doc_id_str.as_deref(), Some("919191"));
        assert_eq!(parsed.pattern_url.as_deref(), Some("/api/documents/919191"));
        assert_eq!(parsed.emoji, "🎩");
        assert_eq!(parsed.model_name.as_deref(), Some("Gold Edition"));
        assert_eq!(parsed.model_rarity_permille, Some(5));
        assert_eq!(parsed.pattern_name.as_deref(), Some("Starburst"));
        assert_eq!(parsed.pattern_rarity_permille, Some(12));
        assert_eq!(parsed.backdrop_name.as_deref(), Some("Deep Emerald"));
        assert_eq!(parsed.backdrop_center_color.as_deref(), Some("#1E6B52"));
        assert_eq!(parsed.backdrop_edge_color.as_deref(), Some("#0B2D24"));
        assert_eq!(parsed.backdrop_text_color.as_deref(), Some("#FFFFFF"));
        assert_eq!(parsed.backdrop_rarity_permille, Some(15));
        assert_eq!(parsed.resell_stars, Some(1500));
        assert_eq!(parsed.from_name.as_deref(), Some("Arthur"));
        assert_eq!(parsed.from_avatar_url.as_deref(), Some("/api/chats/5864202579/avatar"));
        assert_eq!(cached_docs, vec![909090, 919191]);
    }

    #[test]
    fn test_service_and_empty_bubble_fallback() {
        let pin = describe_service_action(&tl::enums::MessageAction::PinMessage);
        assert_eq!(pin, "Закреплено сообщение");

        let empty_msg = MessageRecord {
            chat_id: 1,
            message_id: 2,
            text: String::new(),
            has_media: false,
            ..Default::default()
        };
        let guarded = ensure_non_empty_message_record(empty_msg, false, true);
        assert_eq!(guarded.text, "Сообщение с реакцией");
    }

    #[test]
    fn test_folder_matching_strict_rules_and_regular_star_gift_doc() {
        let pm_read = ChatRecord {
            chat_id: 1001,
            chat_type: ChatType::Private,
            title: "Alice".to_string(),
            unread_count: 0,
            is_pinned: true,
            is_muted: false,
            is_archived: false,
            is_bot: false,
            is_contact: true,
            ..Default::default()
        };
        let pm_unread = ChatRecord {
            chat_id: 1002,
            chat_type: ChatType::Private,
            title: "Bob".to_string(),
            unread_count: 3,
            is_bot: false,
            is_contact: true,
            ..Default::default()
        };
        let bot_chat = ChatRecord {
            chat_id: 1003,
            chat_type: ChatType::Private,
            title: "HelperBot".to_string(),
            unread_count: 2,
            is_bot: true,
            ..Default::default()
        };
        let news_channel = ChatRecord {
            chat_id: -100555,
            chat_type: ChatType::Channel,
            title: "Тренды".to_string(),
            unread_count: 15,
            ..Default::default()
        };

        // Channel-only folder (broadcasts=true) NEVER matches Private chat
        let broadcast_only = ChatFolderRecord {
            id: 2,
            title: "Каналы".to_string(),
            include_channels: true,
            ..Default::default()
        };
        assert!(!tg_storage::chat_matches_folder(&pm_read, &broadcast_only));
        assert!(!tg_storage::chat_matches_folder(&pm_unread, &broadcast_only));
        assert!(tg_storage::chat_matches_folder(&news_channel, &broadcast_only));

        // Folder with exclude_read=true & contacts=true excludes read PM even when contacts=true
        let unread_folder = ChatFolderRecord {
            id: 3,
            title: "Тренды, Инфа".to_string(),
            include_private: true,
            include_contacts: true,
            include_channels: true,
            exclude_muted: true,
            exclude_read: true,
            exclude_archived: true,
            excluded_chat_ids: vec![],
            included_chat_ids: vec![],
            ..Default::default()
        };
        assert!(!tg_storage::chat_matches_folder(&pm_read, &unread_folder));
        assert!(tg_storage::chat_matches_folder(&pm_unread, &unread_folder));
        assert!(!tg_storage::chat_matches_folder(&bot_chat, &unread_folder));

        // Regular StarGift::Gift also caches its sticker_doc_id cleanly
        let regular_doc = tl::types::Document {
            id: 778899,
            access_hash: 2,
            file_reference: Vec::new(),
            date: 1700000000,
            mime_type: "application/x-tgsticker".to_string(),
            size: 512,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: vec![],
        };
        let regular_gift = tl::types::SavedStarGift {
            name_hidden: false,
            unsaved: false,
            refunded: false,
            can_upgrade: false,
            pinned_to_top: false,
            upgrade_separate: false,
            from_id: None,
            date: 1730000000,
            gift: tl::enums::StarGift::Gift(tl::types::StarGift {
                limited: false,
                sold_out: false,
                birthday: false,
                require_premium: false,
                limited_per_user: false,
                peer_color_available: false,
                auction: false,
                id: 1001,
                sticker: tl::enums::Document::Document(regular_doc),
                stars: 15,
                availability_remains: None,
                availability_total: None,
                availability_resale: None,
                convert_stars: 13,
                first_sale_date: None,
                last_sale_date: None,
                upgrade_stars: None,
                resell_min_stars: None,
                title: Some("Instant Ramen".to_string()),
                released_by: None,
                per_user_total: None,
                per_user_remains: None,
                locked_until_date: None,
                auction_slug: None,
                gifts_per_round: None,
                auction_start_date: None,
                upgrade_variants: None,
                background: None,
            }),
            message: None,
            msg_id: None,
            convert_stars: None,
            upgrade_stars: None,
            can_export_at: None,
            transfer_stars: None,
            saved_id: Some(555),
            can_transfer_at: None,
            can_resell_at: None,
            collection_id: None,
            prepaid_upgrade_hash: None,
            drop_original_details_stars: None,
            gift_num: None,
            can_craft_at: None,
        };
        let mut reg_docs = Vec::new();
        let parsed_reg = parse_tl_saved_star_gift(&regular_gift, &HashMap::new(), &mut |d| reg_docs.push(d.id));
        assert_eq!(parsed_reg.sticker_doc_id, Some(778899));
        assert_eq!(parsed_reg.stars_cost, 15);
        assert_eq!(reg_docs, vec![778899]);

        assert_eq!(
            detect_mime_and_ext_from_bytes(&[0x1F, 0x8B, 0x08]),
            Some(("application/x-tgsticker", "tgs"))
        );
        assert_eq!(
            detect_mime_and_ext_from_bytes(&[0x1A, 0x45, 0xDF, 0xA3]),
            Some(("video/webm", "webm"))
        );
    }

    #[test]
    fn test_message_entities_and_gift_from_id_strictness() {
        let ents = vec![
            tl::enums::MessageEntity::TextUrl(tl::types::MessageEntityTextUrl {
                offset: 0,
                length: 6,
                url: "https://t.me/ecotopor".to_string(),
            }),
            tl::enums::MessageEntity::Bold(tl::types::MessageEntityBold {
                offset: 7,
                length: 4,
            }),
            tl::enums::MessageEntity::CustomEmoji(tl::types::MessageEntityCustomEmoji {
                offset: 12,
                length: 2,
                document_id: 5368324170671202286,
            }),
            tl::enums::MessageEntity::Spoiler(tl::types::MessageEntitySpoiler {
                offset: 15,
                length: 5,
            }),
            tl::enums::MessageEntity::Blockquote(tl::types::MessageEntityBlockquote {
                collapsed: false,
                offset: 21,
                length: 10,
            }),
        ];
        let parsed = parse_tl_entities(Some(&ents));
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[0].kind, "text_url");
        assert_eq!(parsed[0].url.as_deref(), Some("https://t.me/ecotopor"));
        assert_eq!(parsed[1].kind, "bold");
        assert_eq!(parsed[2].kind, "custom_emoji");
        assert_eq!(
            parsed[2].custom_emoji_id_str.as_deref(),
            Some("5368324170671202286")
        );
        assert_eq!(parsed[3].kind, "spoiler");
        assert_eq!(parsed[4].kind, "blockquote");

        // Unique gift WITHOUT top-level from_id must NOT synthesize from_avatar_url from OriginalDetails!
        let mut peer_names = HashMap::new();
        peer_names.insert(5864202579_i64, "Arthur".to_string());
        let saved_no_sender = tl::types::SavedStarGift {
            name_hidden: false,
            unsaved: false,
            refunded: false,
            can_upgrade: false,
            pinned_to_top: false,
            upgrade_separate: false,
            from_id: None,
            date: 1730000000,
            gift: tl::enums::StarGift::Unique(tl::types::StarGiftUnique {
                require_premium: false,
                resale_ton_only: false,
                theme_available: false,
                burned: false,
                crafted: false,
                id: 99,
                gift_id: 100,
                title: "Spiced Wine".to_string(),
                slug: "SpicedWine-1615".to_string(),
                num: 1615,
                availability_issued: 100,
                availability_total: 1000,
                gift_address: None,
                attributes: vec![tl::enums::StarGiftAttribute::OriginalDetails(
                    tl::types::StarGiftAttributeOriginalDetails {
                        sender_id: Some(tl::enums::Peer::User(tl::types::PeerUser {
                            user_id: 5864202579,
                        })),
                        recipient_id: tl::enums::Peer::User(tl::types::PeerUser { user_id: 123 }),
                        date: 1730000000,
                        message: None,
                    },
                )],
                owner_id: None,
                owner_name: None,
                owner_address: None,
                resell_amount: None,
                released_by: None,
                value_amount: None,
                value_currency: None,
                value_usd_amount: None,
                theme_peer: None,
                peer_color: None,
                host_id: None,
                offer_min_stars: None,
                craft_chance_permille: None,
            }),
            message: None,
            msg_id: None,
            convert_stars: None,
            upgrade_stars: None,
            can_export_at: None,
            transfer_stars: None,
            saved_id: Some(1615),
            can_transfer_at: None,
            can_resell_at: None,
            collection_id: None,
            prepaid_upgrade_hash: None,
            drop_original_details_stars: None,
            gift_num: Some(1615),
            can_craft_at: None,
        };
        let parsed_gift = parse_tl_saved_star_gift(&saved_no_sender, &peer_names, &mut |_| {});
        assert_eq!(parsed_gift.from_avatar_url, None);
    }

    #[test]
    fn test_step19_seen_time_without_seconds_and_call_action_parsing() {
        let now = 1_733_150_000;
        assert_eq!(format_exact_seen_time(now - 15, now), "был(а) только что");
        assert_eq!(format_exact_seen_time(now - 300, now), "был(а) 5 мин. назад");
        let four_hours_ago = format_exact_seen_time(now - 4 * 3600, now);
        // Never includes trailing :SS seconds (only single HH:MM colon)
        assert_eq!(four_hours_ago.matches(':').count(), 1);

        let call_act = tl::enums::MessageAction::PhoneCall(tl::types::MessageActionPhoneCall {
            video: true,
            call_id: 777123,
            reason: Some(tl::enums::PhoneCallDiscardReason::Missed),
            duration: None,
        });
        let parsed = parse_service_action_record(&call_act, now);
        assert_eq!(parsed.kind, "phone_call");
        assert_eq!(parsed.call_id, Some(777123));
        assert!(parsed.is_video);
        assert!(parsed.is_missed);

        let typing = describe_send_action(&tl::enums::SendMessageAction::SendMessageTypingAction);
        assert_eq!(typing, Some("печатает"));
        let cancel = describe_send_action(&tl::enums::SendMessageAction::SendMessageCancelAction);
        assert_eq!(cancel, None);
    }

    #[test]
    fn test_step21_phone_format_and_profile_backdrop() {
        assert_eq!(format_phone_human("79990001234"), "+7 999 000 1234");
        assert_eq!(format_phone_human("+79990001234"), "+7 999 000 1234");
        assert_eq!(format_phone_human("14155550123"), "+1 415 555 0123");

        let std_color = tl::enums::PeerColor::Color(tl::types::PeerColor {
            color: Some(7),
            background_emoji_id: Some(5472149202551183265),
        });
        let pb = extract_profile_backdrop(Some(&std_color)).expect("standard backdrop");
        assert_eq!(pb.color_id, Some(7));
        assert_eq!(pb.bg_colors.len(), 2);
        assert_eq!(
            pb.background_emoji_id_str.as_deref(),
            Some("5472149202551183265")
        );

        let col_color = tl::enums::PeerColor::Collectible(tl::types::PeerColorCollectible {
            collectible_id: 39736,
            gift_emoji_id: 900001,
            background_emoji_id: 900002,
            accent_color: 0x3390EC,
            colors: vec![0x3A5E8C, 0x1A2C44],
            dark_accent_color: Some(0x5EB5F7),
            dark_colors: Some(vec![0x4A5B6B, 0x2A3540]),
        });
        let pb2 = extract_profile_backdrop(Some(&col_color)).expect("collectible backdrop");
        assert_eq!(pb2.bg_colors, vec!["#4A5B6B", "#2A3540"]);
        assert_eq!(pb2.accent_color.as_deref(), Some("#5EB5F7"));
        assert_eq!(pb2.gift_emoji_id_str.as_deref(), Some("900001"));
        assert_eq!(pb2.background_emoji_id_str.as_deref(), Some("900002"));
    }

    #[test]
    fn test_step26_stale_historical_update_guard() {
        assert!(!is_stale_historical_update(None, 100));
        assert!(!is_stale_historical_update(Some(0), 100));
        assert!(!is_stale_historical_update(Some(633_080), 633_081));
        assert!(is_stale_historical_update(Some(633_080), 633_080));
        assert!(is_stale_historical_update(Some(633_080), 628_158));
    }

    #[test]
    fn test_step29_channel_anti_delete_dialog_id_mapping() {
        assert_eq!(map_deleted_channel_dialog_id(None), None);
        assert_eq!(
            map_deleted_channel_dialog_id(Some(12345)),
            PeerId::channel(12345).and_then(|id| id.bot_api_dialog_id())
        );
        assert_eq!(
            map_deleted_channel_dialog_id(Some(12345)),
            Some(-1000000012345)
        );
    }

    #[test]
    fn test_step33_saved_messages_always_outgoing() {
        let mut msg = MessageRecord {
            chat_id: 555_001,
            message_id: 10,
            sender_id: None,
            is_outgoing: false,
            ..Default::default()
        };
        normalize_self_message_outgoing(&mut msg, 555_001);
        assert!(msg.is_outgoing);

        let mut other = MessageRecord {
            chat_id: 999_002,
            message_id: 11,
            sender_id: Some(999_002),
            is_outgoing: false,
            ..Default::default()
        };
        normalize_self_message_outgoing(&mut other, 555_001);
        assert!(!other.is_outgoing);
    }

    #[test]
    fn test_step37_name_color_triple_palette() {
        for cid in 14..=20 {
            let std_color = tl::enums::PeerColor::Color(tl::types::PeerColor {
                color: Some(cid),
                background_emoji_id: Some(5472149202551183265),
            });
            let info = extract_name_color(Some(&std_color)).expect("triple name color");
            assert_eq!(info.color_id, Some(cid));
            assert_eq!(
                info.bg_colors.len(),
                3,
                "name color {cid} should expose 3 colors"
            );
        }
    }

    #[test]
    fn test_step37_privacy_key_mapping_and_settings_defaults() {
        for name in PRIVACY_KEY_NAMES {
            assert!(
                map_privacy_key(name).is_some(),
                "privacy key {name} must map to InputPrivacyKey"
            );
        }
        assert!(map_privacy_key("unknown_key_xyz").is_none());

        let summary = summarize_privacy_rules(&[
            tl::enums::PrivacyRule::PrivacyValueAllowContacts,
            tl::enums::PrivacyRule::PrivacyValueAllowUsers(tl::types::PrivacyValueAllowUsers {
                users: vec![1, 2],
            }),
        ]);
        assert_eq!(summary.level, "contacts");
        assert_eq!(summary.allow_count, 2);

        let def = tg_core::settings::MirageSettings::default();
        assert!(!def.ghost.save_bot_chats);
        assert_eq!(def.advanced.ui_language, "ru");
        assert!(def.advanced.show_translate_button);
    }

    #[test]
    fn test_step38_input_saved_star_gift_username_and_story_parser() {
        // 1. InputSavedStarGift variants
        assert!(matches!(
            build_input_saved_star_gift(Some(42), None, None, None),
            Some(tl::enums::InputSavedStarGift::User(u)) if u.msg_id == 42
        ));
        assert!(matches!(
            build_input_saved_star_gift(
                Some(42),
                Some(9001),
                Some("Slug-1"),
                Some(tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
                    channel_id: 100,
                    access_hash: 200,
                }))
            ),
            Some(tl::enums::InputSavedStarGift::Chat(c)) if c.saved_id == 9001
        ));
        assert!(matches!(
            build_input_saved_star_gift(None, None, Some("PlushPepe-1"), None),
            Some(tl::enums::InputSavedStarGift::Slug(s)) if s.slug == "PlushPepe-1"
        ));
        assert!(build_input_saved_star_gift(None, None, None, None).is_none());

        // 2. Username validation
        assert!(validate_telegram_username("mirage_dev1").is_ok());
        assert!(validate_telegram_username("abcd").is_err());
        assert!(validate_telegram_username("1abcde").is_err());
        assert!(validate_telegram_username("abcde_").is_err());
        assert!(validate_telegram_username("abc__de").is_err());

        // 3. StoryItem parsing (video story)
        let story = tl::enums::StoryItem::Item(Box::new(tl::types::StoryItem {
            pinned: true,
            public: true,
            close_friends: false,
            min: false,
            noforwards: false,
            edited: false,
            contacts: false,
            selected_contacts: false,
            out: true,
            id: 77,
            date: 1733000000,
            from_id: None,
            fwd_from: None,
            expire_date: 1733086400,
            caption: Some("Mirage story".to_string()),
            entities: None,
            media: tl::enums::MessageMedia::Document(tl::types::MessageMediaDocument {
                nopremium: false,
                spoiler: false,
                video: true,
                round: false,
                voice: false,
                document: Some(tl::enums::Document::Document(tl::types::Document {
                    id: 554433,
                    access_hash: 1,
                    file_reference: Vec::new(),
                    date: 1733000000,
                    mime_type: "video/mp4".to_string(),
                    size: 123456,
                    thumbs: None,
                    video_thumbs: None,
                    dc_id: 2,
                    attributes: vec![tl::enums::DocumentAttribute::Video(
                        tl::types::DocumentAttributeVideo {
                            round_message: false,
                            supports_streaming: true,
                            nosound: false,
                            duration: 14.6,
                            w: 1080,
                            h: 1920,
                            preload_prefix_size: None,
                            video_start_ts: None,
                            video_codec: None,
                        },
                    )],
                })),
                alt_documents: None,
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
            }),
            media_areas: None,
            privacy: None,
            views: Some(tl::enums::StoryViews::Views(tl::types::StoryViews {
                has_viewers: true,
                views_count: 42,
                forwards_count: None,
                reactions: None,
                reactions_count: None,
                recent_viewers: None,
            })),
            sent_reaction: None,
            albums: None,
            music: None,
        }));
        let mut cached = Vec::new();
        let parsed = parse_tl_story_item(&story, &mut |sid, _| cached.push(sid)).expect("story");
        assert_eq!(parsed.id, 77);
        assert!(parsed.pinned);
        assert_eq!(parsed.media_kind, "video");
        assert_eq!(parsed.duration_secs, Some(15));
        assert_eq!(parsed.views_count, Some(42));
        assert_eq!(parsed.thumb_url.as_deref(), Some("/api/stories/77/thumb"));
        assert_eq!(parsed.media_url.as_deref(), Some("/api/stories/77/media"));
        assert_eq!(cached, vec![77]);
    }

    #[test]
    fn test_step39_classify_tl_channel_prevents_megagroup_panic() {
        let make_ch = |broadcast: bool, megagroup: bool| tl::types::Channel {
            creator: false,
            left: false,
            broadcast,
            verified: false,
            megagroup,
            restricted: false,
            signatures: false,
            min: false,
            scam: false,
            has_link: false,
            has_geo: false,
            slowmode_enabled: false,
            call_active: false,
            call_not_empty: false,
            fake: false,
            gigagroup: false,
            noforwards: false,
            join_request: false,
            forum: false,
            stories_hidden: false,
            stories_hidden_min: false,
            stories_unavailable: true,
            signature_profiles: false,
            autotranslation: false,
            broadcast_messages_allowed: false,
            monoforum: false,
            join_to_send: false,
            id: 123456,
            access_hash: Some(789),
            title: "Test".to_string(),
            username: None,
            photo: tl::enums::ChatPhoto::Empty,
            date: 0,
            restriction_reason: None,
            admin_rights: None,
            banned_rights: None,
            default_banned_rights: None,
            participants_count: None,
            usernames: None,
            stories_max_id: None,
            color: None,
            profile_color: None,
            emoji_status: None,
            level: None,
            subscription_until_date: None,
            bot_verification_icon: None,
            send_paid_messages_stars: None,
            forum_tabs: false,
            in_news: false,
            forum_sidebar: false,
            linked_monoforum_id: None,
            linked_community_id: None,
            pinned_msg_id: None,
        };
        for (b, m) in [(false, true), (false, false), (true, false), (true, true)] {
            let info = PeerInfo::from(&make_ch(b, m));
            assert!(matches!(info, PeerInfo::Channel { id: 123456, .. }));
        }
    }

    #[test]
    fn test_step41_classify_auth_rpc_error_and_privacy_peers() {
        let (c1, w1, m1) = classify_auth_rpc_error("RpcError(FLOOD_WAIT_42)");
        assert_eq!(c1, Some("FLOOD_WAIT"));
        assert_eq!(w1, Some(42));
        assert!(m1.contains("42"));

        let (c2, w2, _) = classify_auth_rpc_error("PHONE_NUMBER_INVALID");
        assert_eq!(c2, Some("PHONE_NUMBER_INVALID"));
        assert_eq!(w2, None);

        let (c3, _, _) = classify_auth_rpc_error("PHONE_CODE_EXPIRED");
        assert_eq!(c3, Some("PHONE_CODE_EXPIRED"));

        let (c4, _, _) = classify_auth_rpc_error("PASSWORD_HASH_INVALID");
        assert_eq!(c4, Some("PASSWORD_HASH_INVALID"));

        let summary = summarize_privacy_rules_with_entities(
            &[
                tl::enums::PrivacyRule::PrivacyValueAllowUsers(tl::types::PrivacyValueAllowUsers {
                    users: vec![101],
                }),
                tl::enums::PrivacyRule::PrivacyValueDisallowUsers(
                    tl::types::PrivacyValueDisallowUsers { users: vec![202] },
                ),
                tl::enums::PrivacyRule::PrivacyValueAllowContacts,
            ],
            &[],
            &[],
        );
        assert_eq!(summary.level, "contacts");
        assert_eq!(summary.allow_peers.len(), 1);
        assert_eq!(summary.allow_peers[0].id_str, "101");
        assert_eq!(summary.disallow_peers[0].id_str, "202");
    }

    #[test]
    fn test_step42_read_routing_and_global_search_parsing() {
        // 1. ReadHistory routing: Channel -> channels::ReadHistory, User/Chat -> messages::ReadHistory
        let ch_peer = tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
            channel_id: 555,
            access_hash: 999,
        });
        assert_eq!(
            route_read_history(ch_peer.clone(), 42),
            ReadHistoryRoute::Channel {
                channel_id: 555,
                access_hash: 999,
                max_id: 42,
            }
        );
        let user_peer = tl::enums::InputPeer::User(tl::types::InputPeerUser {
            user_id: 111,
            access_hash: 222,
        });
        assert_eq!(
            route_read_history(user_peer.clone(), 42),
            ReadHistoryRoute::Standard {
                peer: user_peer.clone(),
                max_id: 42,
            }
        );

        // 2. ReadMessageContents routing: Channel -> channels::ReadMessageContents, User -> messages::ReadMessageContents
        assert_eq!(
            route_read_contents(ch_peer, vec![10, 11]),
            ReadContentsRoute::Channel {
                channel_id: 555,
                access_hash: 999,
                ids: vec![10, 11],
            }
        );
        assert_eq!(
            route_read_contents(user_peer, vec![10, 11]),
            ReadContentsRoute::Standard { ids: vec![10, 11] }
        );

        // 3. Anti-fraud search thresholds and FLOOD_WAIT parser
        assert!(!should_run_remote_global_search("ab"));
        assert!(should_run_remote_global_search("abc"));
        assert!(!should_run_remote_global_search("@"));
        assert!(should_run_remote_global_search("@a"));
        assert_eq!(extract_flood_wait_secs("RpcError(FLOOD_WAIT_37)"), Some(37));
        assert_eq!(extract_flood_wait_secs("CHANNEL_INVALID"), None);

        // 4. contacts.found parsing (my_results vs results, metadata, read-only channel, is_member)
        let found = tl::types::contacts::Found {
            my_results: vec![tl::enums::Peer::User(tl::types::PeerUser { user_id: 10 })],
            results: vec![tl::enums::Peer::Channel(tl::types::PeerChannel {
                channel_id: 2000,
            })],
            chats: vec![tl::enums::Chat::Channel(tl::types::Channel {
                creator: false,
                left: true,
                broadcast: true,
                verified: true,
                megagroup: false,
                restricted: false,
                signatures: false,
                min: false,
                scam: false,
                has_link: false,
                has_geo: false,
                slowmode_enabled: false,
                call_active: false,
                call_not_empty: false,
                fake: false,
                gigagroup: false,
                noforwards: false,
                join_to_send: false,
                join_request: false,
                forum: false,
                stories_hidden: false,
                stories_hidden_min: false,
                stories_unavailable: true,
                signature_profiles: false,
                autotranslation: false,
                broadcast_messages_allowed: false,
                monoforum: false,
                id: 2000,
                access_hash: Some(123456),
                title: "Telegram News".to_string(),
                username: Some("telegram".to_string()),
                photo: tl::enums::ChatPhoto::Empty,
                date: 0,
                restriction_reason: None,
                admin_rights: None,
                banned_rights: None,
                default_banned_rights: None,
                participants_count: Some(500000),
                usernames: None,
                stories_max_id: None,
                color: None,
                profile_color: None,
                emoji_status: None,
                level: None,
                subscription_until_date: None,
                bot_verification_icon: None,
                send_paid_messages_stars: None,
                forum_tabs: false,
                in_news: false,
                forum_sidebar: false,
                linked_monoforum_id: None,
                linked_community_id: None,
                pinned_msg_id: None,
            })],
            users: vec![tl::enums::User::User(tl::types::User {
                is_self: false,
                contact: true,
                mutual_contact: false,
                deleted: false,
                bot: false,
                bot_chat_history: false,
                bot_nochats: false,
                verified: false,
                restricted: false,
                min: false,
                bot_inline_geo: false,
                support: false,
                scam: false,
                apply_min_photo: false,
                fake: false,
                bot_attach_menu: false,
                premium: true,
                attach_menu_enabled: false,
                bot_can_edit: false,
                close_friend: false,
                stories_hidden: false,
                stories_unavailable: true,
                contact_require_premium: false,
                bot_business: false,
                bot_has_main_app: false,
                bot_forum_view: false,
                bot_forum_can_manage_topics: false,
                bot_can_manage_bots: false,
                bot_guestchat: false,
                bot_guard: false,
                bot_forum_sidebar: false,
                id: 10,
                access_hash: Some(777),
                first_name: Some("Alice".to_string()),
                last_name: None,
                username: Some("alice".to_string()),
                phone: None,
                photo: None,
                status: None,
                bot_info_version: None,
                restriction_reason: None,
                bot_inline_placeholder: None,
                lang_code: None,
                emoji_status: None,
                usernames: None,
                stories_max_id: None,
                color: None,
                profile_color: None,
                bot_active_users: None,
                bot_verification_icon: None,
                send_paid_messages_stars: None,
                linked_community_id: None,
            })],
        };
        let (my_res, global_res) = parse_contacts_found(&found, 1700000000);
        assert_eq!(my_res.len(), 1);
        assert_eq!(my_res[0].title, "Alice");
        assert!(my_res[0].is_premium);
        assert_eq!(my_res[0].is_member, Some(true));

        assert_eq!(global_res.len(), 1);
        assert_eq!(global_res[0].title, "Telegram News");
        assert_eq!(global_res[0].participants_count, Some(500000));
        assert!(global_res[0].is_verified);
        assert!(!global_res[0].can_send_messages);
        assert_eq!(global_res[0].is_member, Some(false));
    }

    #[test]
    fn test_step42_warm_doc_chunking_and_thumb_fallback() {
        let ids: Vec<i64> = vec![0, 10, 10, 20, 30]
            .into_iter()
            .chain(1000..1500)
            .collect();
        let chunks = chunk_missing_doc_ids(ids, |id| id == 20);
        assert_eq!(chunks.len(), 4);
        assert_eq!(chunks[0].len(), 100);
        assert_eq!(chunks[0][0], 10);
        assert!(!chunks[0].contains(&20));
        assert!(!chunks[0].contains(&0));
        assert_eq!(chunks.iter().map(|c| c.len()).sum::<usize>(), 400);

        let make_doc = |mime: &str| tl::types::Document {
            id: 1,
            access_hash: 2,
            file_reference: vec![],
            date: 0,
            mime_type: mime.to_string(),
            size: 100,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: vec![],
        };
        let webp_info = inspect_tl_document(&make_doc("image/webp"), false, false, false, 0, 1);
        let tgs_info =
            inspect_tl_document(&make_doc("application/x-tgsticker"), false, false, false, 0, 2);
        let webm_info = inspect_tl_document(&make_doc("video/webm"), false, false, false, 0, 3);
        assert!(should_fallback_thumb_to_full_doc(&webp_info));
        assert!(!should_fallback_thumb_to_full_doc(&tgs_info));
        assert!(!should_fallback_thumb_to_full_doc(&webm_info));
    }

    #[test]
    fn test_step43_archive_sync_guards() {
        assert!(!should_treat_as_archived_dialog(None, false));
        assert!(!should_treat_as_archived_dialog(Some(0), false));
        assert!(!should_treat_as_archived_dialog(Some(1), true));
        assert!(should_treat_as_archived_dialog(Some(1), false));

        assert!(!should_advance_arch_cursor(true, Some(1_700_000_000)));
        assert!(!should_advance_arch_cursor(false, None));
        assert!(should_advance_arch_cursor(false, Some(1_700_000_000)));
    }

    #[test]
    fn test_step43_extract_input_stickerset() {
        let make_doc_with_attrs = |attrs: Vec<tl::enums::DocumentAttribute>| tl::types::Document {
            id: 42,
            access_hash: 99,
            file_reference: vec![1, 2, 3],
            date: 0,
            mime_type: "image/webp".to_string(),
            size: 1024,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: attrs,
        };

        let doc_with_set = make_doc_with_attrs(vec![tl::enums::DocumentAttribute::Sticker(
            tl::types::DocumentAttributeSticker {
                mask: false,
                alt: "😁".to_string(),
                stickerset: tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
                    id: 777,
                    access_hash: 888,
                }),
                mask_coords: None,
            },
        )]);
        let extracted = extract_input_stickerset(&doc_with_set).expect("stickerset");
        assert!(matches!(
            extracted,
            tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId { id: 777, .. })
        ));
        assert_eq!(stickerset_cooldown_key(&extracted).as_deref(), Some("id:777"));

        let doc_empty_set = make_doc_with_attrs(vec![tl::enums::DocumentAttribute::Sticker(
            tl::types::DocumentAttributeSticker {
                mask: false,
                alt: "😁".to_string(),
                stickerset: tl::enums::InputStickerSet::Empty,
                mask_coords: None,
            },
        )]);
        assert!(extract_input_stickerset(&doc_empty_set).is_none());

        let doc_plain = make_doc_with_attrs(vec![]);
        assert!(extract_input_stickerset(&doc_plain).is_none());
    }

    #[test]
    fn test_step43_srp_id_invalid_classification() {
        let raw = "sign in error: request error: rpc error 400: SRP_ID_INVALID caused by auth.checkPassword";
        assert!(is_srp_id_invalid_error(raw));
        assert!(!is_srp_id_invalid_error("PASSWORD_HASH_INVALID"));
        let (code, wait, msg) = classify_auth_rpc_error(raw);
        assert_eq!(code, Some("SRP_ID_INVALID"));
        assert_eq!(wait, None);
        assert!(msg.contains("2FA"));
    }

    #[test]
    fn test_step45_parse_markdown_custom_emoji_utf16() {
        let (clean, ents) = parse_markdown_to_mtproto_entities("🔥 [⚡](tg://emoji?id=5368324170671202286) **ok**");
        assert_eq!(clean, "🔥 ⚡ ok");
        assert_eq!(ents.len(), 2);
        match &ents[0] {
            tl::enums::MessageEntity::CustomEmoji(ce) => {
                // "🔥 " is 2 UTF-16 code units + 1 space = 3
                assert_eq!(ce.offset, 3);
                assert_eq!(ce.length, 1);
                assert_eq!(ce.document_id, 5368324170671202286);
            }
            other => panic!("Expected CustomEmoji, got {other:?}"),
        }
        match &ents[1] {
            tl::enums::MessageEntity::Bold(b) => {
                assert_eq!(b.offset, 5);
                assert_eq!(b.length, 2);
            }
            other => panic!("Expected Bold, got {other:?}"),
        }
    }
}
