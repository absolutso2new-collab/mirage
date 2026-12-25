use serde::{Deserialize, Serialize};
use crate::models::{
    deserialize_i64_or_string, deserialize_opt_i64_or_string, AccountSlot, ChatFolderRecord,
    ChatRecord, GifItem, MediaKind, MediaRecord, MessageReactionRecord, MessageRecord,
    MusicTrack, StarGiftRecord, StickerItem,
};
use crate::settings::{MirageSettings, NoiseSuppressionLevel};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcConnectionInfo {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub app_name: String,
    pub version: String,
    pub pid: u32,
    pub working_set_bytes: u64,
    pub ghost_mode_active: bool,
    pub telegram_connected: bool,
    #[serde(default)]
    pub needs_auth: bool,
    #[serde(default)]
    pub has_api_credentials: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimRamResponse {
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub trimmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddAccountRequest {
    pub display_name: String,
    pub username: Option<String>,
    pub background_sync_24_7: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAccountRequest {
    pub display_name: Option<String>,
    pub background_sync_24_7: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPasscodeRequest {
    pub current_passcode: Option<String>,
    pub new_passcode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlockRequest {
    pub passcode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockStatusResponse {
    pub passcode_enabled: bool,
    pub locked: bool,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum DaemonPushEvent {
    ChatUpdated(ChatRecord),
    NewMessage(MessageRecord),
    MessageEdited {
        chat_id: i64,
        message_id: i64,
        new_text: String,
        edited_at: i64,
    },
    MessagesDeleted {
        chat_id: Option<i64>,
        message_ids: Vec<i64>,
        deleted_at: i64,
        #[serde(default)]
        hard_delete: bool,
    },
    MediaSaved(MediaRecord),
    SettingsUpdated(MirageSettings),
    AccountSwitched(AccountSlot),
    FoldersUpdated(Vec<ChatFolderRecord>),
    MessageReactionsUpdated {
        chat_id: i64,
        message_id: i64,
        reactions: Vec<MessageReactionRecord>,
    },
    MessagePinned {
        chat_id: i64,
        message_id: i64,
        unpinned: bool,
    },
    PeerPhotoUpdated {
        peer_id: i64,
        photo_id: Option<i64>,
        photo_id_str: Option<String>,
        stripped_thumb: Option<String>,
    },
    UserStatusUpdated {
        user_id: i64,
        is_online: bool,
        status_text: String,
        #[serde(default)]
        was_online_at: Option<i64>,
        #[serde(default)]
        online_expires_at: Option<i64>,
    },
    PeerTyping {
        chat_id: i64,
        sender_name: Option<String>,
        action_label: Option<String>,
    },
    PhoneCallUpdated(CallSessionInfo),
    PhoneCallSignaling {
        call_id_str: String,
        data_base64: String,
    },
    VoiceTranscriptionUpdated {
        chat_id: i64,
        message_id: i64,
        transcription_id: i64,
        text: String,
        pending: bool,
    },
    UploadProgress {
        upload_id: String,
        chat_id: i64,
        file_name: String,
        uploaded_bytes: u64,
        total_bytes: u64,
        speed_bps: u64,
        phase: String,
    },
    ConnectionStatusChanged {
        telegram_connected: bool,
    },
    AuthStateChanged {
        needs_auth: bool,
        has_api_credentials: bool,
    },
    MessagesContentsRead {
        #[serde(default)]
        chat_id: Option<i64>,
        #[serde(default)]
        chat_id_str: Option<String>,
        #[serde(default)]
        message_ids: Vec<i64>,
    },
    ResyncRequired {
        lagged: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallConnectionInfo {
    pub id_str: String,
    pub ip: String,
    pub ipv6: String,
    pub port: i32,
    pub username: String,
    pub password: String,
    pub stun: bool,
    pub turn: bool,
    pub is_webrtc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallSessionInfo {
    pub call_id_str: String,
    pub access_hash_str: String,
    pub peer_id: i64,
    pub peer_title: String,
    pub is_outgoing: bool,
    pub is_video: bool,
    /// One of: "requested", "waiting", "ringing", "accepted", "active", "discarded"
    pub state: String,
    #[serde(default)]
    pub key_emojis: Option<[String; 4]>,
    #[serde(default)]
    pub connections: Vec<CallConnectionInfo>,
    #[serde(default)]
    pub p2p_allowed: bool,
    #[serde(default)]
    pub protocol_version: Option<String>,
    #[serde(default)]
    pub discard_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartCallRequest {
    pub peer_id: i64,
    #[serde(default)]
    pub is_video: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptCallRequest {
    #[serde(deserialize_with = "deserialize_i64_or_string")]
    pub call_id: i64,
    #[serde(default)]
    pub is_video: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscardCallRequest {
    #[serde(deserialize_with = "deserialize_i64_or_string")]
    pub call_id: i64,
    #[serde(default)]
    pub duration_secs: i32,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub is_video: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendCallSignalingRequest {
    #[serde(deserialize_with = "deserialize_i64_or_string")]
    pub call_id: i64,
    pub data_base64: String,
}

fn deserialize_opt_vec_i64_or_string<'de, D>(deserializer: D) -> Result<Option<Vec<i64>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum I64OrStr {
        Num(i64),
        Str(String),
    }
    let opt = Option::<Vec<I64OrStr>>::deserialize(deserializer)?;
    let Some(vals) = opt else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(vals.len());
    for v in vals {
        match v {
            I64OrStr::Num(n) => out.push(n),
            I64OrStr::Str(s) => {
                let id = s
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| serde::de::Error::custom("invalid custom_emoji_id string"))?;
                out.push(id);
            }
        }
    }
    Ok(Some(out))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendMessageRequest {
    pub text: String,
    pub reply_to_msg_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_opt_vec_i64_or_string")]
    pub custom_emoji_ids: Option<Vec<i64>>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub sticker_document_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendMessageResponse {
    pub message: MessageRecord,
    pub delivered_to_telegram: bool,
    pub used_local_premium_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerCatalogResponse {
    pub stickers: Vec<StickerItem>,
    pub custom_emojis: Vec<StickerItem>,
    pub gifs: Vec<GifItem>,
    pub effective_premium: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileShowcaseResponse {
    pub profile_music: Option<MusicTrack>,
    pub gifts: Vec<StarGiftRecord>,
    pub tracks: Vec<MusicTrack>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub profile_backdrop: Option<crate::models::ProfileBackdropInfo>,
    #[serde(default)]
    pub name_color: Option<crate::models::ProfileBackdropInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateProfileColorRequest {
    #[serde(default)]
    pub for_profile: bool,
    #[serde(default)]
    pub color_id: Option<i32>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub background_emoji_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub collectible_id: Option<i64>,
    #[serde(default)]
    pub reset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateProfileInfoRequest {
    #[serde(default)]
    pub first_name: Option<String>,
    #[serde(default)]
    pub last_name: Option<String>,
    #[serde(default)]
    pub about: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateEmojiStatusRequest {
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub document_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub collectible_id: Option<i64>,
    #[serde(default)]
    pub clear: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDenoiseRequest {
    pub wav_base64: String,
    pub level: Option<NoiseSuppressionLevel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioDenoiseResponse {
    pub wav_base64: String,
    pub frames_processed: usize,
    pub input_rms: f32,
    pub output_rms: f32,
    pub avg_vad_prob: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendVoiceRequest {
    #[serde(default)]
    pub wav_base64: String,
    #[serde(default)]
    pub ogg_base64: Option<String>,
    #[serde(default)]
    pub waveform_5bit_base64: Option<String>,
    pub duration_secs: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchDeleteRequest {
    pub message_ids: Vec<i64>,
    pub revoke_for_all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaveStickerRequest {
    #[serde(deserialize_with = "deserialize_i64_or_string")]
    pub document_id: i64,
    #[serde(default)]
    pub unfave: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchDeleteResponse {
    pub requested: usize,
    pub marked_local: usize,
    pub chunks_sent: usize,
    pub delivered_to_telegram: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendDocumentRequest {
    #[serde(deserialize_with = "deserialize_i64_or_string")]
    pub document_id: i64,
    pub kind: MediaKind,
    pub emoji: Option<String>,
    pub mime_type: Option<String>,
    pub reply_to_msg_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditMessageRequest {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardMessagesRequest {
    pub to_chat_id: i64,
    pub message_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardMessagesResponse {
    pub messages: Vec<MessageRecord>,
    pub delivered_to_telegram: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PinMessageRequest {
    #[serde(default)]
    pub silent: bool,
    #[serde(default)]
    pub unpin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SendReactionRequest {
    #[serde(default)]
    pub emoji: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub custom_emoji_id: Option<i64>,
    #[serde(default)]
    pub remove: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SendMediaRequest {
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default, alias = "reply_to_msg_id")]
    pub reply_to_id: Option<i64>,
    #[serde(default)]
    pub compress: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagesPageResponse {
    pub messages: Vec<MessageRecord>,
    pub has_more: bool,
    #[serde(default)]
    pub has_more_older: bool,
    #[serde(default)]
    pub has_more_newer: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SaveScrollStateRequest {
    #[serde(default)]
    pub anchor_message_id: Option<i64>,
    #[serde(default)]
    pub anchor_offset_px: f64,
    #[serde(default)]
    pub at_bottom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MuteChatRequest {
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MuteChatResponse {
    pub chat_id: i64,
    pub is_muted: bool,
    pub delivered_to_telegram: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AvailableReactionsResponse {
    pub hash: i32,
    #[serde(default)]
    pub reactions: Vec<crate::models::AvailableReactionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StickerSetDetailsResponse {
    pub id: i64,
    #[serde(default)]
    pub id_str: String,
    pub access_hash: i64,
    #[serde(default)]
    pub access_hash_str: String,
    pub short_name: String,
    pub title: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub is_emoji: bool,
    #[serde(default)]
    pub count: i32,
    #[serde(default)]
    pub stickers: Vec<StickerItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StickerSetInstallRequest {
    #[serde(default, deserialize_with = "deserialize_i64_or_string")]
    pub id: i64,
    #[serde(default, deserialize_with = "deserialize_i64_or_string")]
    pub access_hash: i64,
    #[serde(default)]
    pub short_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerSetInstallResponse {
    pub installed: bool,
}

fn default_export_true() -> bool {
    true
}

fn default_export_size_mb() -> u32 {
    8
}

fn default_export_format() -> String {
    "html".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatExportRequest {
    #[serde(default = "default_export_true")]
    pub include_photos: bool,
    #[serde(default)]
    pub include_videos: bool,
    #[serde(default)]
    pub include_voice: bool,
    #[serde(default, alias = "include_round_video")]
    pub include_round_videos: bool,
    #[serde(default)]
    pub include_stickers: bool,
    #[serde(default)]
    pub include_gifs: bool,
    #[serde(default)]
    pub include_files: bool,
    #[serde(default = "default_export_size_mb")]
    pub max_size_mb: u32,
    #[serde(default = "default_export_format")]
    pub format: String,
    #[serde(default)]
    pub limit_messages: Option<usize>,
}

impl Default for ChatExportRequest {
    fn default() -> Self {
        Self {
            include_photos: true,
            include_videos: false,
            include_voice: false,
            include_round_videos: false,
            include_stickers: false,
            include_gifs: false,
            include_files: false,
            max_size_mb: 8,
            format: "html".to_string(),
            limit_messages: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatExportResponse {
    pub chat_id: i64,
    #[serde(default)]
    pub chat_title: String,
    pub export_dir: String,
    pub html_path: Option<String>,
    pub json_path: Option<String>,
    pub messages_exported: usize,
    pub media_exported: usize,
    #[serde(default)]
    pub media_files_exported: usize,
    #[serde(default)]
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscribeAudioResponse {
    pub transcription_id: i64,
    pub text: String,
    pub pending: bool,
    #[serde(default)]
    pub trial_remains_num: Option<i32>,
    #[serde(default)]
    pub trial_remains_until_date: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadNotificationSoundRequest {
    pub file_name: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSoundUploadResponse {
    pub ok: bool,
    pub file_name: String,
    pub display_name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyExceptionPeer {
    pub id_str: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PrivacyRuleSummary {
    pub level: String,
    pub allow_count: usize,
    pub disallow_count: usize,
    #[serde(default)]
    pub allow_peers: Vec<PrivacyExceptionPeer>,
    #[serde(default)]
    pub disallow_peers: Vec<PrivacyExceptionPeer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PrivacySecuritySummary {
    pub has_password: bool,
    pub password_hint: Option<String>,
    pub login_email_pattern: Option<String>,
    pub default_ttl_seconds: i32,
    #[serde(default)]
    pub account_ttl_days: i32,
    pub blocked_count: usize,
    pub web_auth_count: usize,
    pub active_sessions_count: usize,
    pub noncontact_require_premium: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PrivacySecurityOverviewResponse {
    pub security: PrivacySecuritySummary,
    pub rules: std::collections::HashMap<String, PrivacyRuleSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedPeerRecord {
    pub user_id: i64,
    pub full_name: String,
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebAuthorizationRecord {
    pub hash_str: String,
    pub domain: String,
    pub browser: String,
    pub platform: String,
    pub ip: String,
    pub region: String,
    pub date_active: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BirthdayInfo {
    pub day: i32,
    pub month: i32,
    pub year: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSummaryItem {
    pub chat_id: i64,
    pub title: String,
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProfileExtendedInfoResponse {
    pub birthday: Option<BirthdayInfo>,
    pub personal_channel_id: Option<i64>,
    pub personal_channel_title: Option<String>,
    pub admined_channels: Vec<ChannelSummaryItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftCatalogItem {
    pub id_str: String,
    pub title: String,
    pub stars: i64,
    pub convert_stars: i64,
    pub limited: bool,
    pub sold_out: bool,
    pub require_premium: bool,
    pub availability_remains: Option<i32>,
    pub availability_total: Option<i32>,
    pub sticker_doc_id_str: Option<String>,
    pub sticker_url: Option<String>,
    pub sticker_thumb_url: Option<String>,
    pub emoji: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GiftCatalogResponse {
    pub stars_balance: i64,
    pub gifts: Vec<GiftCatalogItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PremiumSubscriptionOptionDto {
    pub months: i32,
    pub currency: String,
    pub amount: i64,
    pub bot_url: String,
    pub current: bool,
    pub can_purchase_upgrade: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PremiumPromoResponse {
    pub status_text: String,
    pub period_options: Vec<PremiumSubscriptionOptionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OpenPremiumBotRequest {
    #[serde(default)]
    pub bot_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPremiumBotResponse {
    pub chat_id: i64,
    pub username: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ToggleStarGiftVisibilityRequest {
    #[serde(default)]
    pub msg_id: Option<i32>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub saved_id: Option<i64>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_i64_or_string")]
    pub peer_id: Option<i64>,
    #[serde(default)]
    pub unsave: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToggleStarGiftVisibilityResponse {
    pub saved_to_profile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BackgroundEmojiPack {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub short_name: Option<String>,
    #[serde(default)]
    pub icon_doc_id_str: Option<String>,
    #[serde(default)]
    pub emojis: Vec<StickerItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BackgroundEmojisResponse {
    #[serde(default)]
    pub default_emojis: Vec<StickerItem>,
    #[serde(default)]
    pub adaptive_packs: Vec<BackgroundEmojiPack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CheckUsernameResponse {
    pub available: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateUsernameRequest {
    #[serde(default)]
    pub username: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateUsernameResponse {
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StoriesListResponse {
    pub count: i32,
    #[serde(default)]
    pub stories: Vec<crate::models::StoryItemRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ToggleStoryPinnedRequest {
    pub story_id: i32,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SharedTabResponse {
    #[serde(default)]
    pub items: Vec<MessageRecord>,
    #[serde(default)]
    pub total_count: Option<i32>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub next_offset_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LogoutRequest {
    #[serde(default)]
    pub clear_cache: bool,
    #[serde(default)]
    pub archive_vault: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LogoutResponse {
    pub ok: bool,
    pub freed_bytes: u64,
    #[serde(default)]
    pub archive_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageCategoryStat {
    pub id: String,
    pub label: String,
    pub bytes: u64,
    pub files_count: u64,
    pub clearable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StorageStatsResponse {
    pub total_bytes: u64,
    pub clearable_bytes: u64,
    pub vault_protected_bytes: u64,
    pub categories: Vec<StorageCategoryStat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StorageClearRequest {
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StorageClearResponse {
    pub ok: bool,
    pub freed_bytes: u64,
    pub cleared_categories: Vec<String>,
}



