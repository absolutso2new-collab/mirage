use serde::{Deserialize, Deserializer, Serialize};

pub fn deserialize_i64_or_string<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = i64;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an i64 integer or numeric string")
        }
        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }
        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<i64, E> {
            i64::try_from(v).map_err(|_| E::custom("u64 out of i64 range"))
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<i64, E> {
            v.trim()
                .parse::<i64>()
                .map_err(|e| E::custom(format!("invalid i64 string '{v}': {e}")))
        }
    }
    deserializer.deserialize_any(Visitor)
}

pub fn deserialize_opt_i64_or_string<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptVisitor;
    impl<'de> serde::de::Visitor<'de> for OptVisitor {
        type Value = Option<i64>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("null, integer, or numeric string")
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Option<i64>, E> {
            Ok(None)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Option<i64>, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Option<i64>, D2::Error> {
            deserialize_i64_or_string(d).map(Some)
        }
        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Option<i64>, E> {
            Ok(Some(v))
        }
        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Option<i64>, E> {
            i64::try_from(v)
                .map(Some)
                .map_err(|_| E::custom("u64 out of i64 range"))
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Option<i64>, E> {
            let trimmed = v.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            trimmed
                .parse::<i64>()
                .map(Some)
                .map_err(|e| E::custom(format!("invalid i64 string '{v}': {e}")))
        }
    }
    deserializer.deserialize_any(OptVisitor)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChatScrollState {
    pub chat_id: i64,
    pub anchor_message_id: Option<i64>,
    pub anchor_offset_px: f64,
    pub at_bottom: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChatType {
    #[default]
    #[serde(alias = "Private")]
    Private,
    #[serde(alias = "Group")]
    Group,
    #[serde(alias = "Supergroup")]
    Supergroup,
    #[serde(alias = "Channel")]
    Channel,
}

impl ChatType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ChatType::Private => "private",
            ChatType::Group => "group",
            ChatType::Supergroup => "supergroup",
            ChatType::Channel => "channel",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "private" => ChatType::Private,
            "group" => ChatType::Group,
            "supergroup" => ChatType::Supergroup,
            "channel" => ChatType::Channel,
            _ => ChatType::Private,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRecord {
    pub chat_id: i64,
    pub chat_type: ChatType,
    pub title: String,
    pub username: Option<String>,
    pub unread_count: i32,
    pub last_message_id: Option<i64>,
    pub updated_at: i64,
    #[serde(default)]
    pub last_message_preview: Option<String>,
    #[serde(default)]
    pub last_message_date: Option<i64>,
    #[serde(default)]
    pub last_message_outgoing: bool,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub is_muted: bool,
    #[serde(default)]
    pub last_message_sender: Option<String>,
    #[serde(default)]
    pub folder_tags: Vec<String>,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub is_contact: bool,
    #[serde(default)]
    pub participants_count: Option<i32>,
    #[serde(default = "default_true")]
    pub can_send_messages: bool,
    #[serde(default)]
    pub scroll_anchor_id: Option<i64>,
    #[serde(default)]
    pub scroll_offset_px: i32,
    #[serde(default)]
    pub scroll_at_bottom: Option<bool>,
    #[serde(default)]
    pub photo_id: Option<i64>,
    #[serde(default)]
    pub photo_id_str: Option<String>,
    #[serde(default)]
    pub avatar_stripped_thumb: Option<String>,
    #[serde(default)]
    pub is_online: bool,
    #[serde(default)]
    pub last_seen_text: Option<String>,
    #[serde(default)]
    pub is_verified: bool,
    #[serde(default)]
    pub is_premium: bool,
    #[serde(default)]
    pub emoji_status_doc_id_str: Option<String>,
    #[serde(default)]
    pub profile_backdrop: Option<ProfileBackdropInfo>,
    #[serde(default)]
    pub read_outbox_max_id: Option<i64>,
    #[serde(default)]
    pub read_inbox_max_id: Option<i64>,
    #[serde(default)]
    pub is_member: Option<bool>,
    #[serde(default)]
    pub status_was_online_at: Option<i64>,
    #[serde(default)]
    pub status_online_expires_at: Option<i64>,
}

impl Default for ChatRecord {
    fn default() -> Self {
        Self {
            chat_id: 0,
            chat_type: ChatType::default(),
            title: String::new(),
            username: None,
            unread_count: 0,
            last_message_id: None,
            updated_at: 0,
            last_message_preview: None,
            last_message_date: None,
            last_message_outgoing: false,
            is_pinned: false,
            is_archived: false,
            is_muted: false,
            last_message_sender: None,
            folder_tags: Vec::new(),
            is_bot: false,
            is_contact: false,
            participants_count: None,
            can_send_messages: true,
            scroll_anchor_id: None,
            scroll_offset_px: 0,
            scroll_at_bottom: None,
            photo_id: None,
            photo_id_str: None,
            avatar_stripped_thumb: None,
            is_online: false,
            last_seen_text: None,
            is_verified: false,
            is_premium: false,
            emoji_status_doc_id_str: None,
            profile_backdrop: None,
            read_outbox_max_id: None,
            read_inbox_max_id: None,
            is_member: None,
            status_was_online_at: None,
            status_online_expires_at: None,
        }
    }
}

pub type ChatSummary = ChatRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UnreadChatsSummary {
    pub total_unread_chats: usize,
    pub unmuted_unread_chats: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MessageEntityRecord {
    pub kind: String,
    pub offset: i32,
    pub length: i32,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub custom_emoji_id_str: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MessageReactionRecord {
    pub emoji: String,
    #[serde(default)]
    pub custom_emoji_id: Option<i64>,
    #[serde(default)]
    pub custom_emoji_id_str: Option<String>,
    #[serde(default)]
    pub custom_emoji_url: Option<String>,
    pub count: i32,
    #[serde(default)]
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MessageRecord {
    pub chat_id: i64,
    pub message_id: i64,
    pub sender_id: Option<i64>,
    pub sender_name: Option<String>,
    pub text: String,
    pub reply_to_msg_id: Option<i64>,
    pub sent_at: i64,
    pub edited_at: Option<i64>,
    pub is_outgoing: bool,
    pub is_deleted: bool,
    pub deleted_at: Option<i64>,
    pub has_media: bool,
    #[serde(default)]
    pub media_kind: Option<MediaKind>,
    #[serde(default)]
    pub media_file_name: Option<String>,
    #[serde(default)]
    pub media_duration_secs: Option<i32>,
    #[serde(default)]
    pub media_size_bytes: Option<i64>,
    #[serde(default)]
    pub reactions: Vec<MessageReactionRecord>,
    #[serde(default)]
    pub fwd_from_name: Option<String>,
    #[serde(default)]
    pub fwd_from_chat_id: Option<i64>,
    #[serde(default)]
    pub fwd_from_msg_id: Option<i64>,
    #[serde(default)]
    pub grouped_id: Option<i64>,
    #[serde(default)]
    pub grouped_id_str: Option<String>,
    #[serde(default)]
    pub views: Option<i32>,
    #[serde(default)]
    pub forwards: Option<i32>,
    #[serde(default)]
    pub post_author: Option<String>,
    #[serde(default)]
    pub media_width: Option<i32>,
    #[serde(default)]
    pub media_height: Option<i32>,
    #[serde(default)]
    pub entities: Vec<MessageEntityRecord>,
    #[serde(default)]
    pub has_media_spoiler: bool,
    #[serde(default)]
    pub voice_waveform: Option<Vec<u8>>,
    #[serde(default)]
    pub web_page: Option<WebPagePreviewRecord>,
    #[serde(default)]
    pub document_id_str: Option<String>,
    #[serde(default)]
    pub service_action: Option<ServiceActionRecord>,
    #[serde(default)]
    pub media_unread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ServiceActionRecord {
    pub kind: String,
    #[serde(default)]
    pub call_id: Option<i64>,
    #[serde(default)]
    pub call_id_str: Option<String>,
    #[serde(default)]
    pub is_video: bool,
    #[serde(default)]
    pub is_missed: bool,
    #[serde(default)]
    pub is_busy: bool,
    #[serde(default)]
    pub duration_secs: Option<i32>,
    #[serde(default)]
    pub gift: Option<StarGiftRecord>,
    #[serde(default)]
    pub months_or_days: Option<i32>,
    #[serde(default)]
    pub stars: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WebPagePreviewRecord {
    pub url: String,
    #[serde(default)]
    pub site_name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub page_type: Option<String>,
    #[serde(default)]
    pub is_small_media: bool,
    #[serde(default)]
    pub has_photo: bool,
    #[serde(default)]
    pub has_document: bool,
    #[serde(default)]
    pub photo_width: Option<i32>,
    #[serde(default)]
    pub photo_height: Option<i32>,
    #[serde(default)]
    pub media_url: Option<String>,
    #[serde(default)]
    pub stripped_thumb: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AvailableReactionRecord {
    pub emoji: String,
    pub title: String,
    #[serde(default)]
    pub inactive: bool,
    #[serde(default)]
    pub premium: bool,
    #[serde(default)]
    pub static_icon_doc_id: Option<i64>,
    #[serde(default)]
    pub static_icon_doc_id_str: Option<String>,
    #[serde(default)]
    pub appear_doc_id: Option<i64>,
    #[serde(default)]
    pub appear_doc_id_str: Option<String>,
    #[serde(default)]
    pub select_doc_id: Option<i64>,
    #[serde(default)]
    pub select_doc_id_str: Option<String>,
    #[serde(default)]
    pub activate_doc_id: Option<i64>,
    #[serde(default)]
    pub activate_doc_id_str: Option<String>,
    #[serde(default)]
    pub effect_doc_id: Option<i64>,
    #[serde(default)]
    pub effect_doc_id_str: Option<String>,
    #[serde(default)]
    pub center_icon_doc_id: Option<i64>,
    #[serde(default)]
    pub center_icon_doc_id_str: Option<String>,
    #[serde(default)]
    pub around_doc_id: Option<i64>,
    #[serde(default)]
    pub around_doc_id_str: Option<String>,
    #[serde(default)]
    pub static_icon_url: Option<String>,
    #[serde(default)]
    pub appear_url: Option<String>,
    #[serde(default)]
    pub select_url: Option<String>,
    #[serde(default)]
    pub activate_url: Option<String>,
    #[serde(default)]
    pub effect_url: Option<String>,
    #[serde(default)]
    pub center_icon_url: Option<String>,
    #[serde(default)]
    pub around_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PinnedMessageSummary {
    pub message_id: i64,
    #[serde(default)]
    pub sender_name: Option<String>,
    pub preview: String,
    #[serde(default)]
    pub has_media: bool,
    #[serde(default)]
    pub media_kind: Option<MediaKind>,
    #[serde(default)]
    pub sent_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageEditRecord {
    pub id: i64,
    pub chat_id: i64,
    pub message_id: i64,
    pub old_text: String,
    pub edited_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    #[default]
    #[serde(alias = "Photo")]
    Photo,
    #[serde(alias = "Video")]
    Video,
    #[serde(alias = "RoundVideo", alias = "round_video")]
    RoundVideo,
    #[serde(alias = "Voice")]
    Voice,
    #[serde(alias = "Audio")]
    Audio,
    #[serde(alias = "Document")]
    Document,
    #[serde(alias = "Sticker")]
    Sticker,
    #[serde(alias = "Gif")]
    Gif,
    #[serde(alias = "Other")]
    Other,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaKind::Photo => "photo",
            MediaKind::Video => "video",
            MediaKind::RoundVideo => "round_video",
            MediaKind::Voice => "voice",
            MediaKind::Audio => "audio",
            MediaKind::Document => "document",
            MediaKind::Sticker => "sticker",
            MediaKind::Gif => "gif",
            MediaKind::Other => "other",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "photo" => MediaKind::Photo,
            "video" => MediaKind::Video,
            "round_video" | "roundvideo" => MediaKind::RoundVideo,
            "voice" => MediaKind::Voice,
            "audio" => MediaKind::Audio,
            "document" => MediaKind::Document,
            "sticker" => MediaKind::Sticker,
            "gif" => MediaKind::Gif,
            _ => MediaKind::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MediaRecord {
    pub id: i64,
    pub chat_id: i64,
    pub message_id: i64,
    pub kind: MediaKind,
    pub local_path: String,
    pub original_name: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub is_ttl: bool,
    pub saved_at: i64,
    #[serde(default)]
    pub duration_secs: Option<i32>,
    #[serde(default)]
    pub date: Option<i64>,
    #[serde(default)]
    pub stream_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SearchHit {
    pub chat_id: i64,
    pub message_id: i64,
    pub snippet: String,
    pub is_deleted: bool,
    pub is_from_edit_history: bool,
    pub timestamp: i64,
    #[serde(default)]
    pub chat_id_str: String,
    #[serde(default)]
    pub message_id_str: String,
    #[serde(default)]
    pub chat_title: Option<String>,
    #[serde(default)]
    pub chat_username: Option<String>,
    #[serde(default)]
    pub chat_type: Option<ChatType>,
    #[serde(default)]
    pub sender_name: Option<String>,
    #[serde(default)]
    pub is_global: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GlobalSearchResponse {
    pub query: String,
    #[serde(default)]
    pub local_chats: Vec<ChatRecord>,
    #[serde(default)]
    pub my_results: Vec<ChatRecord>,
    #[serde(default)]
    pub global_results: Vec<ChatRecord>,
    #[serde(default)]
    pub local_messages: Vec<SearchHit>,
    #[serde(default)]
    pub global_messages: Vec<SearchHit>,
    #[serde(default)]
    pub from_cache: bool,
    #[serde(default)]
    pub flood_wait_secs: Option<u64>,
    #[serde(default)]
    pub remote_skipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSlot {
    pub id: String,
    pub display_name: String,
    pub username: Option<String>,
    pub phone_masked: Option<String>,
    pub user_id: Option<i64>,
    pub dc_id: Option<i32>,
    pub is_premium: bool,
    pub background_sync_24_7: bool,
    pub is_active: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProfileBackdropInfo {
    #[serde(default)]
    pub color_id: Option<i32>,
    #[serde(default)]
    pub bg_colors: Vec<String>,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub background_emoji_id_str: Option<String>,
    #[serde(default)]
    pub gift_emoji_id_str: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GroupMemberRecord {
    pub user_id: i64,
    pub full_name: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub photo_id_str: Option<String>,
    #[serde(default)]
    pub is_online: bool,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub is_premium: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub account_id: String,
    pub user_id: i64,
    pub full_name: String,
    pub username: Option<String>,
    pub phone_masked: Option<String>,
    pub bio: Option<String>,
    pub dc_id: i32,
    #[serde(default)]
    pub dc_label: Option<String>,
    pub is_premium: bool,
    pub local_premium_enabled: bool,
    pub estimated_created: String,
    pub saved_messages_chat_id: i64,
    #[serde(default)]
    pub photo_id_str: Option<String>,
    #[serde(default)]
    pub avatar_stripped_thumb: Option<String>,
    #[serde(default)]
    pub emoji_status_doc_id_str: Option<String>,
    #[serde(default)]
    pub profile_backdrop: Option<ProfileBackdropInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ChatFolderRecord {
    pub id: i32,
    pub title: String,
    pub icon: String,
    pub include_private: bool,
    pub include_groups: bool,
    pub include_channels: bool,
    #[serde(default)]
    pub include_bots: bool,
    #[serde(default)]
    pub include_contacts: bool,
    #[serde(default)]
    pub include_non_contacts: bool,
    #[serde(default)]
    pub exclude_muted: bool,
    #[serde(default)]
    pub exclude_read: bool,
    #[serde(default)]
    pub exclude_archived: bool,
    pub included_chat_ids: Vec<i64>,
    pub excluded_chat_ids: Vec<i64>,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSessionRecord {
    pub hash: i64,
    #[serde(default)]
    pub hash_str: String,
    pub device_model: String,
    pub platform: String,
    pub system_version: String,
    pub app_name: String,
    pub ip: String,
    pub country: String,
    pub current: bool,
    pub date_active: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StickerItem {
    pub document_id: i64,
    #[serde(default)]
    pub document_id_str: String,
    pub emoji: String,
    pub pack_title: String,
    #[serde(default)]
    pub pack_short_name: Option<String>,
    pub format: String,
    pub is_premium: bool,
    pub preview_url: Option<String>,
    #[serde(default)]
    pub full_url: Option<String>,
    #[serde(default)]
    pub text_color: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GifItem {
    pub document_id: i64,
    #[serde(default)]
    pub document_id_str: String,
    pub title: String,
    pub mime_type: String,
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_secs: u32,
    pub url: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    pub chat_id: Option<i64>,
    pub message_id: Option<i64>,
    pub is_profile_track: bool,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallpaperItem {
    pub id: String,
    pub name: String,
    pub url: String,
    pub size_bytes: u64,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StarGiftRecord {
    pub id: i64,
    #[serde(default)]
    pub id_str: Option<String>,
    pub title: String,
    pub emoji: String,
    pub stars_cost: i64,
    pub is_unique: bool,
    pub unique_number: Option<i32>,
    pub backdrop_color: String,
    pub from_name: Option<String>,
    pub received_at: i64,
    pub saved_to_profile: bool,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub sticker_doc_id: Option<i64>,
    #[serde(default)]
    pub sticker_doc_id_str: Option<String>,
    #[serde(default)]
    pub sticker_url: Option<String>,
    #[serde(default)]
    pub sticker_mime: Option<String>,
    #[serde(default)]
    pub pattern_doc_id: Option<i64>,
    #[serde(default)]
    pub pattern_doc_id_str: Option<String>,
    #[serde(default)]
    pub pattern_url: Option<String>,
    #[serde(default)]
    pub model_name: Option<String>,
    #[serde(default)]
    pub model_rarity_permille: Option<i32>,
    #[serde(default)]
    pub pattern_name: Option<String>,
    #[serde(default)]
    pub pattern_rarity_permille: Option<i32>,
    #[serde(default)]
    pub backdrop_name: Option<String>,
    #[serde(default)]
    pub backdrop_rarity_permille: Option<i32>,
    #[serde(default)]
    pub backdrop_center_color: Option<String>,
    #[serde(default)]
    pub backdrop_edge_color: Option<String>,
    #[serde(default)]
    pub backdrop_pattern_color: Option<String>,
    #[serde(default)]
    pub backdrop_text_color: Option<String>,
    #[serde(default)]
    pub availability_issued: Option<i32>,
    #[serde(default)]
    pub availability_total: Option<i32>,
    #[serde(default)]
    pub owner_name: Option<String>,
    #[serde(default)]
    pub from_peer_id: Option<i64>,
    #[serde(default)]
    pub from_avatar_url: Option<String>,
    #[serde(default)]
    pub resell_stars: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub pinned_to_top: bool,
    #[serde(default)]
    pub msg_id: Option<i32>,
    #[serde(default)]
    pub saved_id: Option<i64>,
    #[serde(default)]
    pub saved_id_str: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultItemRecord {
    pub message: MessageRecord,
    pub chat_title: String,
    pub chat_username: Option<String>,
    pub chat_type: ChatType,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ContactRecord {
    pub user_id: i64,
    pub full_name: String,
    pub username: Option<String>,
    pub phone: Option<String>,
    pub is_mutual: bool,
    pub is_bot: bool,
    pub is_premium: bool,
    pub status_text: String,
    pub is_online: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CallLogRecord {
    pub call_id: i64,
    #[serde(default)]
    pub call_id_str: String,
    pub chat_id: i64,
    pub message_id: i64,
    pub peer_title: String,
    pub peer_username: Option<String>,
    pub is_outgoing: bool,
    pub is_video: bool,
    pub missed: bool,
    pub duration_secs: Option<i32>,
    pub timestamp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PeerInfoDetails {
    pub chat_id: i64,
    pub title: String,
    pub username: Option<String>,
    pub bio: Option<String>,
    pub phone: Option<String>,
    pub participants_count: Option<i32>,
    pub online_count: Option<i32>,
    pub verified: bool,
    pub is_bot: bool,
    pub common_chats_count: Option<i32>,
    #[serde(default)]
    pub last_seen_text: Option<String>,
    #[serde(default)]
    pub birthday: Option<String>,
    #[serde(default)]
    pub dc_id: Option<i32>,
    #[serde(default)]
    pub dc_label: Option<String>,
    #[serde(default)]
    pub personal_channel_id: Option<i64>,
    #[serde(default)]
    pub personal_channel_title: Option<String>,
    #[serde(default)]
    pub personal_channel_username: Option<String>,
    #[serde(default)]
    pub personal_channel_photo_id_str: Option<String>,
    #[serde(default)]
    pub personal_channel_subscribers: Option<i32>,
    #[serde(default)]
    pub personal_channel_last_post: Option<String>,
    #[serde(default)]
    pub profile_backdrop: Option<ProfileBackdropInfo>,
    #[serde(default)]
    pub profile_music: Option<MusicTrack>,
    #[serde(default)]
    pub pinned_message_id: Option<i64>,
    #[serde(default)]
    pub pinned_message_preview: Option<String>,
    #[serde(default)]
    pub pinned_messages: Vec<PinnedMessageSummary>,
    #[serde(default)]
    pub gifts_count: i32,
    #[serde(default)]
    pub is_online: bool,
    #[serde(default)]
    pub is_premium: bool,
    #[serde(default)]
    pub emoji_status_doc_id_str: Option<String>,
    #[serde(default)]
    pub status_was_online_at: Option<i64>,
    #[serde(default)]
    pub status_online_expires_at: Option<i64>,
    #[serde(default)]
    pub is_member: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerPhotoRecord {
    pub photo_id_str: String,
    pub date: i64,
    pub url: String,
    pub thumb_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StoryItemRecord {
    pub id: i32,
    pub date: i64,
    pub expire_date: i64,
    pub pinned: bool,
    pub public: bool,
    pub close_friends: bool,
    pub contacts: bool,
    pub caption: Option<String>,
    pub media_kind: String,
    pub duration_secs: Option<i32>,
    pub views_count: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub thumb_url: Option<String>,
    pub media_url: Option<String>,
}
