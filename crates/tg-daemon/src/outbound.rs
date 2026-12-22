//! Outbound MTProto commands channel between IPC REST handlers and the Telegram collector loop.

use std::path::PathBuf;
use tg_core::ipc::{ProfileShowcaseResponse, StickerCatalogResponse};
use tg_core::models::{
    ActiveSessionRecord, CallLogRecord, ChatFolderRecord, ChatRecord, ContactRecord,
    MessageReactionRecord, MessageRecord, PeerInfoDetails, SearchHit, StarGiftRecord,
};

#[derive(Debug, Clone, Default)]
pub struct GlobalSearchRemoteResult {
    pub my_results: Vec<ChatRecord>,
    pub global_results: Vec<ChatRecord>,
    pub global_messages: Vec<SearchHit>,
    pub flood_wait_secs: Option<u64>,
}

pub enum OutboundCommand {
    SendText {
        chat_id: i64,
        text: String,
        reply_to_msg_id: Option<i64>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<MessageRecord>>,
    },
    SendVoice {
        chat_id: i64,
        file_path: PathBuf,
        mime_type: String,
        duration_secs: i32,
        waveform: Option<Vec<u8>>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<MessageRecord>>,
    },
    MarkChatRead {
        chat_id: i64,
        max_id: i32,
        force: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    ReadMessageContents {
        chat_id: i64,
        message_ids: Vec<i32>,
        force: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    UpdateOnlineStatus {
        offline: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SendTyping {
        chat_id: i64,
        cancel: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SendMediaFile {
        chat_id: i64,
        file_path: PathBuf,
        file_name: String,
        mime_type: String,
        caption: String,
        as_photo: bool,
        reply_to_msg_id: Option<i64>,
        upload_id: Option<String>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<MessageRecord>>,
    },
    SendDocument {
        chat_id: i64,
        document_id: i64,
        emoji: Option<String>,
        reply_to_msg_id: Option<i64>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<MessageRecord>>,
    },
    BatchDelete {
        chat_id: i64,
        message_ids: Vec<i64>,
        revoke_for_all: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<usize>>,
    },
    FaveSticker {
        document_id: i64,
        unfave: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchChatHistory {
        chat_id: i64,
        limit: usize,
        offset_id: Option<i32>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<usize>>,
    },
    FetchStickersAndGifs {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<StickerCatalogResponse>>,
    },
    FetchProfileShowcase {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<ProfileShowcaseResponse>>,
    },
    SyncFoldersFromTelegram {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<ChatFolderRecord>>>,
    },
    UpsertDialogFilter {
        folder: ChatFolderRecord,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    DeleteDialogFilter {
        folder_id: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchAuthorizations {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<ActiveSessionRecord>>>,
    },
    ResetAuthorization {
        hash: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    DownloadAvatar {
        chat_id: i64,
        photo_id: Option<i64>,
        big: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<PathBuf>>>,
    },
    FetchAvailableReactions {
        hash: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::AvailableReactionsResponse>>,
    },
    DownloadMessageMedia {
        chat_id: i64,
        message_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<(PathBuf, String)>>>,
    },
    DownloadMessageThumb {
        chat_id: i64,
        message_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<PathBuf>>>,
    },
    DownloadDocument {
        document_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<(PathBuf, String)>>>,
    },
    DownloadDocumentThumb {
        document_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<(PathBuf, String)>>>,
    },
    WarmDocumentMeta {
        document_ids: Vec<i64>,
    },
    FetchChatInfo {
        chat_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<PeerInfoDetails>>,
    },
    FetchPeerGifts {
        chat_id: i64,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<StarGiftRecord>>>,
    },
    FetchPeerSavedMusic {
        chat_id: i64,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<tg_core::models::MusicTrack>>>,
    },
    FetchContacts {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<ContactRecord>>>,
    },
    SearchGlobalPeers {
        query: String,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<ChatRecord>>>,
    },
    SearchGlobal {
        query: String,
        limit: usize,
        include_messages: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<GlobalSearchRemoteResult>>,
    },
    JoinChannel {
        chat_id: i64,
        username: Option<String>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<ChatRecord>>,
    },
    FetchCallHistory {
        limit: usize,
        missed_only: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<CallLogRecord>>>,
    },
    EditMessage {
        chat_id: i64,
        message_id: i64,
        text: String,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<MessageRecord>>,
    },
    ForwardMessages {
        from_chat_id: i64,
        to_chat_id: i64,
        message_ids: Vec<i64>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<MessageRecord>>>,
    },
    PinMessage {
        chat_id: i64,
        message_id: i64,
        silent: bool,
        unpin: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<()>>,
    },
    SendReaction {
        chat_id: i64,
        message_id: i64,
        emoji: Option<String>,
        custom_emoji_id: Option<i64>,
        remove: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<MessageReactionRecord>>>,
    },
    FetchOlderHistory {
        chat_id: i64,
        before_id: i64,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<MessageRecord>>>,
    },
    MuteChat {
        chat_id: i64,
        muted: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    UploadProfilePhoto {
        file_path: PathBuf,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<String>>>,
    },
    UpdateProfileColor {
        for_profile: bool,
        color_id: Option<i32>,
        background_emoji_id: Option<i64>,
        collectible_id: Option<i64>,
        reset: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    UpdateProfileInfo {
        first_name: Option<String>,
        last_name: Option<String>,
        about: Option<String>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    UpdateEmojiStatus {
        document_id: Option<i64>,
        collectible_id: Option<i64>,
        clear: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchStickerSetByDoc {
        document_id: i64,
        chat_id: Option<i64>,
        message_id: Option<i64>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::StickerSetDetailsResponse>>,
    },
    SetStickerSetInstalled {
        set_id: i64,
        access_hash: i64,
        short_name: Option<String>,
        install: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchChatSharedTab {
        chat_id: i64,
        tab: String,
        limit: usize,
        offset_id: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::SharedTabResponse>>,
    },
    FetchChatParticipants {
        chat_id: i64,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<tg_core::models::GroupMemberRecord>>>,
    },
    LeaveChat {
        chat_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    ArchiveChat {
        chat_id: i64,
        archived: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    BlockPeer {
        chat_id: i64,
        blocked: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    StartCall {
        peer_id: i64,
        is_video: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::CallSessionInfo>>,
    },
    AcceptCall {
        call_id: i64,
        is_video: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::CallSessionInfo>>,
    },
    DiscardCall {
        call_id: i64,
        duration_secs: i32,
        reason: Option<String>,
        is_video: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SendCallSignaling {
        call_id: i64,
        data: Vec<u8>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchPeerPhotos {
        chat_id: i64,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<tg_core::models::PeerPhotoRecord>>>,
    },
    DownloadPeerPhoto {
        chat_id: i64,
        photo_id: i64,
        big: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<PathBuf>>>,
    },
    SearchGifs {
        query: String,
        limit: usize,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<tg_core::models::GifItem>>>,
    },
    ExportChatHistory {
        chat_id: i64,
        req: tg_core::ipc::ChatExportRequest,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::ChatExportResponse>>,
    },
    TranscribeAudio {
        chat_id: i64,
        message_id: i64,
        reply: tokio::sync::oneshot::Sender<Result<tg_core::ipc::TranscribeAudioResponse, String>>,
    },
    FetchPrivacyOverview {
        reply: tokio::sync::oneshot::Sender<
            anyhow::Result<tg_core::ipc::PrivacySecurityOverviewResponse>,
        >,
    },
    SetPrivacyRule {
        key: String,
        level: String,
        allow_user_ids: Option<Vec<i64>>,
        disallow_user_ids: Option<Vec<i64>>,
        allow_chat_ids: Option<Vec<i64>>,
        disallow_chat_ids: Option<Vec<i64>>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SetDefaultHistoryTtl {
        period: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SetGlobalPrivacyNoncontactPremium {
        require_premium: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchBlockedPeers {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Vec<tg_core::ipc::BlockedPeerRecord>>>,
    },
    UnblockUser {
        user_id: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchWebAuthorizations {
        reply: tokio::sync::oneshot::Sender<
            anyhow::Result<Vec<tg_core::ipc::WebAuthorizationRecord>>,
        >,
    },
    ResetWebAuthorization {
        hash: i64,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchProfileExtended {
        reply:
            tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::ProfileExtendedInfoResponse>>,
    },
    UpdateBirthday {
        day: Option<i32>,
        month: Option<i32>,
        year: Option<i32>,
        clear: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    UpdatePersonalChannel {
        channel_id: Option<i64>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    TranslateMessageText {
        chat_id: i64,
        message_id: i64,
        text: String,
        to_lang: String,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<String>>,
    },
    FetchGiftCatalog {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::GiftCatalogResponse>>,
    },
    SendGift {
        peer_id: i64,
        gift_id: Option<i64>,
        premium_months: Option<i32>,
        message: Option<String>,
        hide_name: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    GetPremiumPromo {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::PremiumPromoResponse>>,
    },
    OpenPremiumBot {
        start_param: Option<String>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::OpenPremiumBotResponse>>,
    },
    SaveStarGift {
        msg_id: Option<i32>,
        saved_id: Option<i64>,
        slug: Option<String>,
        peer_id: Option<i64>,
        unsave: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    FetchBackgroundEmojis {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::BackgroundEmojisResponse>>,
    },
    CheckUsername {
        username: String,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::CheckUsernameResponse>>,
    },
    UpdateUsername {
        username: String,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<String>>>,
    },
    FetchStoriesArchive {
        offset_id: i32,
        limit: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::StoriesListResponse>>,
    },
    FetchPinnedStories {
        peer_id: i64,
        offset_id: i32,
        limit: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<tg_core::ipc::StoriesListResponse>>,
    },
    ToggleStoryPinned {
        story_id: i32,
        pinned: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    DownloadStoryMedia {
        story_id: i32,
        thumb: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<Option<(PathBuf, String)>>>,
    },
    TerminateAllOtherSessions {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    ResetAllWebAuthorizations {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    Update2FaPassword {
        current_password: Option<String>,
        new_password: Option<String>,
        hint: Option<String>,
        email: Option<String>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SendLoginEmailCode {
        email: String,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<String>>,
    },
    VerifyLoginEmail {
        code: String,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    SetAccountTtl {
        days: i32,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    CreateGroup {
        title: String,
        user_ids: Vec<i64>,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<i64>>,
    },
    CreateChannel {
        title: String,
        about: String,
        megagroup: bool,
        reply: tokio::sync::oneshot::Sender<anyhow::Result<i64>>,
    },
    LogOut {
        reply: tokio::sync::oneshot::Sender<anyhow::Result<bool>>,
    },
    Reconnect,
}
