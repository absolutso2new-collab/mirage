export type ChatType = 'private' | 'group' | 'supergroup' | 'channel';

export interface ChatRecord {
  chat_id: number;
  chat_type: ChatType;
  title: string;
  username: string | null;
  unread_count: number;
  last_message_id: number | null;
  updated_at: number;
  last_message_preview?: string | null;
  last_message_date?: number | null;
  last_message_outgoing?: boolean;
  is_pinned?: boolean;
  is_archived?: boolean;
  is_muted?: boolean;
  last_message_sender?: string | null;
  folder_tags?: string[];
  is_bot?: boolean;
  is_contact?: boolean;
  participants_count?: number | null;
  can_send_messages?: boolean;
  scroll_anchor_id?: number | null;
  scroll_offset_px?: number | null;
  scroll_at_bottom?: boolean | null;
  photo_id?: number | null;
  photo_id_str?: string | null;
  avatar_stripped_thumb?: string | null;
  is_online?: boolean;
  last_seen_text?: string | null;
  is_verified?: boolean;
  is_premium?: boolean;
  emoji_status_doc_id_str?: string | null;
  profile_backdrop?: ProfileBackdropInfo | null;
  read_outbox_max_id?: number | null;
  read_inbox_max_id?: number | null;
  is_member?: boolean | null;
  status_was_online_at?: number | null;
  status_online_expires_at?: number | null;
}

export interface ChatScrollState {
  chat_id: number;
  anchor_message_id: number | null;
  anchor_offset_px: number;
  at_bottom: boolean;
  updated_at: number;
}

export type ChatSummary = ChatRecord;

export interface MessageEntityRecord {
  kind:
    | 'url'
    | 'text_url'
    | 'mention'
    | 'hashtag'
    | 'bold'
    | 'italic'
    | 'underline'
    | 'strike'
    | 'code'
    | 'pre'
    | 'spoiler'
    | 'blockquote'
    | 'custom_emoji'
    | string;
  offset: number;
  length: number;
  url?: string | null;
  custom_emoji_id_str?: string | null;
}

export interface MessageReactionRecord {
  emoji: string;
  custom_emoji_id?: number | null;
  custom_emoji_id_str?: string | null;
  custom_emoji_url?: string | null;
  count: number;
  chosen: boolean;
}

export interface MessageRecord {
  chat_id: number;
  message_id: number;
  sender_id: number | null;
  sender_name: string | null;
  text: string;
  reply_to_msg_id: number | null;
  sent_at: number;
  edited_at: number | null;
  is_outgoing: boolean;
  is_deleted: boolean;
  deleted_at: number | null;
  has_media: boolean;
  media_kind?: MediaKind | string | null;
  media_file_name?: string | null;
  media_duration_secs?: number | null;
  media_size_bytes?: number | null;
  reactions?: MessageReactionRecord[];
  fwd_from_name?: string | null;
  fwd_from_chat_id?: number | null;
  fwd_from_msg_id?: number | null;
  grouped_id?: number | null;
  grouped_id_str?: string | null;
  views?: number | null;
  forwards?: number | null;
  post_author?: string | null;
  media_width?: number | null;
  media_height?: number | null;
  entities?: MessageEntityRecord[];
  has_media_spoiler?: boolean;
  voice_waveform?: number[] | null;
  web_page?: WebPagePreviewRecord | null;
  document_id_str?: string | null;
  service_action?: ServiceActionRecord | null;
  media_unread?: boolean;
}

export interface ServiceActionRecord {
  kind: 'phone_call' | 'group_call' | 'star_gift' | 'gift_premium' | 'gift_stars' | 'pin_message' | 'service' | string;
  call_id?: number | null;
  is_video?: boolean;
  is_missed?: boolean;
  is_busy?: boolean;
  duration_secs?: number | null;
  gift?: StarGiftRecord | null;
  months_or_days?: number | null;
  stars?: number | null;
}

export interface MessagesPageResponse {
  messages: MessageRecord[];
  has_more: boolean;
  has_more_older?: boolean;
  has_more_newer?: boolean;
}

export interface ForwardMessagesResponse {
  messages: MessageRecord[];
  delivered_to_telegram: boolean;
}

export interface MessageEditRecord {
  id: number;
  chat_id: number;
  message_id: number;
  old_text: string;
  edited_at: number;
}

export type MediaKind =
  | 'photo'
  | 'video'
  | 'round_video'
  | 'voice'
  | 'audio'
  | 'document'
  | 'sticker'
  | 'gif'
  | 'other';

export interface MediaRecord {
  id: number;
  chat_id: number;
  message_id: number;
  kind: MediaKind;
  local_path: string;
  original_name: string | null;
  mime_type: string | null;
  size_bytes: number;
  is_ttl: boolean;
  saved_at: number;
  duration_secs?: number | null;
  date?: number | null;
  stream_url?: string | null;
}

export interface SearchHit {
  chat_id: number;
  message_id: number;
  snippet: string;
  is_deleted: boolean;
  is_from_edit_history: boolean;
  timestamp?: number;
  chat_id_str?: string;
  message_id_str?: string;
  chat_title?: string | null;
  chat_username?: string | null;
  chat_type?: ChatType | null;
  sender_name?: string | null;
  is_global?: boolean;
}

export interface GlobalSearchResponse {
  query: string;
  local_chats: ChatRecord[];
  my_results: ChatRecord[];
  global_results: ChatRecord[];
  local_messages: SearchHit[];
  global_messages: SearchHit[];
  from_cache?: boolean;
  flood_wait_secs?: number | null;
  remote_skipped?: boolean;
}

export interface GhostModeConfig {
  ghost_mode_enabled: boolean;
  hide_read_receipts: boolean;
  hide_online_status: boolean;
  hide_typing: boolean;
  hide_story_views: boolean;
  dont_listen_voice: boolean;
  send_read_after_reply: boolean;
  save_deleted_messages: boolean;
  save_edit_history: boolean;
  auto_save_ttl_media: boolean;
  save_bot_chats?: boolean;
}

export type NoiseSuppressionLevel = 'off' | 'soft' | 'max';

export interface AudioConfig {
  rnnoise_level: NoiseSuppressionLevel;
  high_bitrate_voice: boolean;
}

export interface NetworkConfig {
  proxy_url: string | null;
  preload_media_on_scroll: boolean;
  send_photos_uncompressed: boolean;
}

export interface LiquidGlassConfig {
  opacity: number;
  blur_radius: number;
  refraction_strength: number;
  accent_color: string;
  font_family: string;
  water_ripple_enabled: boolean;
  custom_icons_dir: string | null;
  ui_scale_percent: number;
  bubble_radius: number;
  avatar_radius: number;
  hide_bubble_tails: boolean;
  translucent_deleted_messages: boolean;
  deleted_label: string;
  edited_label: string;
  show_seconds_in_time: boolean;
  show_chat_id: boolean;
  hide_folder_badges: boolean;
  hide_all_chats_folder: boolean;
  local_telegram_premium: boolean;
  theme_mode?: string;
  show_folder_tags?: boolean;
  wallpaper_blur?: number;
  wallpaper_dim?: number;
}

export interface PrivacySecurityConfig {
  passcode_enabled: boolean;
  passcode_salt: string | null;
  passcode_hash: string | null;
  auto_lock_minutes: number;
  hide_sponsored_ads: boolean;
  hide_similar_channels: boolean;
  shadow_ban_blocked_users: boolean;
  filter_zalgo_text: boolean;
}

export interface AdvancedConfig {
  auto_download_private: boolean;
  auto_download_groups: boolean;
  auto_download_channels: boolean;
  download_dir: string | null;
  power_saving_disable_animations: boolean;
  show_tray_icon: boolean;
  show_unread_in_title: boolean;
  notification_corner: string;
  notify_all_accounts: boolean;
  notifications_enabled?: boolean;
  notification_sound_enabled?: boolean;
  notification_sound_volume?: number;
  custom_notification_sound?: string | null;
  custom_notification_sound_name?: string | null;
  call_ringtone_enabled?: boolean;
  call_ringtone_volume?: number;
  custom_call_ringtone?: string | null;
  custom_call_ringtone_name?: string | null;
  preferred_mic_id: string | null;
  preferred_speaker_id: string | null;
  notification_mode?: string;
  notification_whitelist_ids?: number[];
  notification_muted_ids?: number[];
  mute_new_private_chats?: boolean;
  mute_new_groups?: boolean;
  mute_new_channels?: boolean;
  ui_language?: string;
  show_translate_button?: boolean;
  translate_entire_chats?: boolean;
  do_not_translate_langs?: string[];
}

export interface MirageSettings {
  ghost: GhostModeConfig;
  audio: AudioConfig;
  network: NetworkConfig;
  theme: LiquidGlassConfig;
  privacy: PrivacySecurityConfig;
  advanced: AdvancedConfig;
}

export interface IpcConnectionInfo {
  host: string;
  port: number;
  token: string;
  pid: number;
}

export interface DaemonStatus {
  app_name: string;
  version: string;
  pid: number;
  working_set_bytes: number;
  ghost_mode_active: boolean;
  telegram_connected: boolean;
  needs_auth?: boolean;
  has_api_credentials?: boolean;
}

export interface TrimRamResponse {
  before_bytes: number;
  after_bytes: number;
  trimmed: boolean;
}

export interface AccountSlot {
  id: string;
  display_name: string;
  username: string | null;
  phone_masked: string | null;
  user_id: number | null;
  dc_id: number | null;
  is_premium: boolean;
  background_sync_24_7: boolean;
  is_active: boolean;
  created_at: number;
}

export interface ProfileBackdropInfo {
  color_id?: number | null;
  bg_colors: string[];
  accent_color?: string | null;
  background_emoji_id_str?: string | null;
  gift_emoji_id_str?: string | null;
}

export interface GroupMemberRecord {
  user_id: number;
  full_name: string;
  username?: string | null;
  photo_id_str?: string | null;
  is_online: boolean;
  status_text: string;
  role?: 'owner' | 'admin' | string | null;
  is_bot: boolean;
  is_premium: boolean;
}

export interface AccountProfile {
  account_id: string;
  user_id: number;
  full_name: string;
  username: string | null;
  phone_masked: string | null;
  bio: string | null;
  dc_id: number;
  dc_label?: string | null;
  is_premium: boolean;
  local_premium_enabled: boolean;
  estimated_created: string;
  saved_messages_chat_id: number;
  photo_id_str?: string | null;
  avatar_stripped_thumb?: string | null;
  emoji_status_doc_id_str?: string | null;
  profile_backdrop?: ProfileBackdropInfo | null;
  read_outbox_max_id?: number | null;
  status_was_online_at?: number | null;
  status_online_expires_at?: number | null;
}

export interface AccountMetadata {
  chat_id: number;
  estimated_created: string;
  is_exact: boolean;
}

export interface ChatFolderRecord {
  id: number;
  title: string;
  icon: string;
  include_private: boolean;
  include_groups: boolean;
  include_channels: boolean;
  include_bots?: boolean;
  include_contacts?: boolean;
  include_non_contacts?: boolean;
  exclude_muted?: boolean;
  exclude_read?: boolean;
  exclude_archived?: boolean;
  included_chat_ids: number[];
  excluded_chat_ids: number[];
  sort_order: number;
  unread_count?: number;
}

export interface ActiveSessionRecord {
  hash: number;
  hash_str?: string;
  device_model: string;
  platform: string;
  system_version: string;
  app_name: string;
  ip: string;
  country: string;
  current: boolean;
  date_active: number;
}

export interface AddAccountRequest {
  display_name: string;
  username?: string | null;
  background_sync_24_7: boolean;
}

export interface UpdateAccountRequest {
  display_name?: string | null;
  background_sync_24_7?: boolean | null;
}

export interface SetPasscodeRequest {
  current_passcode?: string | null;
  new_passcode?: string | null;
}

export interface UnlockRequest {
  passcode: string;
}

export interface LockStatusResponse {
  passcode_enabled: boolean;
  locked: boolean;
}

export type DaemonPushEvent =
  | { type: 'ChatUpdated'; payload: ChatRecord }
  | { type: 'NewMessage'; payload: MessageRecord }
  | {
      type: 'MessageEdited';
      payload: {
        chat_id: number;
        message_id: number;
        new_text: string;
        edited_at: number;
      };
    }
  | {
      type: 'MessagesDeleted';
      payload: {
        chat_id: number | null;
        message_ids: number[];
        deleted_at: number;
        hard_delete?: boolean;
      };
    }
  | { type: 'MediaSaved'; payload: MediaRecord }
  | { type: 'SettingsUpdated'; payload: MirageSettings }
  | { type: 'AccountSwitched'; payload: AccountSlot }
  | { type: 'FoldersUpdated'; payload: ChatFolderRecord[] }
  | {
      type: 'MessageReactionsUpdated';
      payload: {
        chat_id: number;
        message_id: number;
        reactions: MessageReactionRecord[];
      };
    }
  | {
      type: 'MessagePinned';
      payload: {
        chat_id: number;
        message_id: number;
        unpinned: boolean;
      };
    }
    | {
        type: 'PeerPhotoUpdated';
        payload: {
          peer_id: number;
          photo_id: number | null;
          photo_id_str?: string | null;
          stripped_thumb?: string | null;
        };
      }
    | {
        type: 'UserStatusUpdated';
        payload: {
          user_id: number;
          is_online: boolean;
          status_text: string;
          was_online_at?: number | null;
          online_expires_at?: number | null;
        };
      }
    | {
        type: 'PeerTyping';
        payload: {
          chat_id: number;
          sender_name?: string | null;
          action_label?: string | null;
        };
      }
    | {
        type: 'PhoneCallUpdated';
        payload: CallSessionInfo;
      }
    | {
        type: 'PhoneCallSignaling';
        payload: {
          call_id_str: string;
          data_base64: string;
        };
      }
    | {
        type: 'VoiceTranscriptionUpdated';
        payload: {
          chat_id: number;
          message_id: number;
          transcription_id: number;
          text: string;
          pending: boolean;
        };
      }
    | {
        type: 'UploadProgress';
        payload: UploadProgressPayload;
      }
    | {
        type: 'ConnectionStatusChanged';
        payload: { telegram_connected: boolean };
      }
    | {
        type: 'AuthStateChanged';
        payload: { needs_auth: boolean; has_api_credentials: boolean };
      }
    | {
        type: 'MessagesContentsRead';
        payload: {
          chat_id?: number | null;
          chat_id_str?: string | null;
          message_ids: number[];
        };
      }
    | {
        type: 'ResyncRequired';
        payload: { lagged: number };
      };

export interface AuthStateResponse {
  has_api_credentials: boolean;
  has_session: boolean;
  telegram_connected: boolean;
  needs_auth: boolean;
  proxy_url?: string | null;
}

export interface AuthFlowResult {
  state: 'qr_ready' | 'code_sent' | 'password_required' | 'authorized' | string;
  qr_url?: string | null;
  expires?: number | null;
  expires_in_sec?: number | null;
  hint?: string | null;
  error?: string | null;
  error_code?: string | null;
  wait_seconds?: number | null;
}

export interface PrivacyExceptionPeer {
  id_str: string;
  name: string;
  kind: 'user' | 'chat' | string;
}

export interface PrivacyRuleSummary {
  level: 'everybody' | 'contacts' | 'nobody' | string;
  allow_count: number;
  disallow_count: number;
  allow_peers?: PrivacyExceptionPeer[];
  disallow_peers?: PrivacyExceptionPeer[];
}

export interface PrivacySecuritySummary {
  has_password: boolean;
  password_hint?: string | null;
  login_email_pattern?: string | null;
  default_ttl_seconds: number;
  account_ttl_days?: number;
  blocked_count: number;
  web_auth_count: number;
  active_sessions_count: number;
  noncontact_require_premium: boolean;
}

export interface PrivacySecurityOverviewResponse {
  security: PrivacySecuritySummary;
  rules: Record<string, PrivacyRuleSummary>;
}

export interface StorageCategoryStat {
  id: string;
  label: string;
  bytes: number;
  files_count: number;
  clearable: boolean;
}

export interface StorageStatsResponse {
  total_bytes: number;
  clearable_bytes: number;
  vault_protected_bytes: number;
  categories: StorageCategoryStat[];
}

export interface StorageClearResponse {
  ok: boolean;
  freed_bytes: number;
  cleared_categories: string[];
}

export interface LogoutResponse {
  ok: boolean;
  freed_bytes: number;
  archive_path?: string | null;
}

export interface BlockedPeerRecord {
  user_id: number;
  full_name: string;
  username?: string | null;
}

export interface WebAuthorizationRecord {
  hash_str: string;
  domain: string;
  browser: string;
  platform: string;
  ip: string;
  region: string;
  date_active: number;
}

export interface BirthdayInfo {
  day: number;
  month: number;
  year?: number | null;
}

export interface ChannelSummaryItem {
  chat_id: number;
  title: string;
  username?: string | null;
}

export interface ProfileExtendedInfoResponse {
  birthday?: BirthdayInfo | null;
  personal_channel_id?: number | null;
  personal_channel_title?: string | null;
  admined_channels: ChannelSummaryItem[];
}

export interface GiftCatalogItem {
  id_str: string;
  title: string;
  stars: number;
  convert_stars: number;
  limited: boolean;
  sold_out: boolean;
  require_premium: boolean;
  availability_remains?: number | null;
  availability_total?: number | null;
  sticker_doc_id_str?: string | null;
  sticker_url?: string | null;
  sticker_thumb_url?: string | null;
  emoji?: string | null;
}

export interface GiftCatalogResponse {
  stars_balance: number;
  gifts: GiftCatalogItem[];
}

export interface PremiumSubscriptionOption {
  months: number;
  currency: string;
  amount: number;
  bot_url: string;
  current: boolean;
  can_purchase_upgrade: boolean;
}

export interface PremiumPromoResponse {
  status_text: string;
  period_options: PremiumSubscriptionOption[];
}

export interface OpenPremiumBotResponse {
  chat_id: number;
  username: string;
}

export interface TranscribeAudioResponse {
  transcription_id: number;
  text: string;
  pending: boolean;
  trial_remains_num?: number | null;
  trial_remains_until_date?: number | null;
}

export interface CallConnectionInfo {
  id_str: string;
  ip: string;
  ipv6: string;
  port: number;
  username: string;
  password: string;
  stun: boolean;
  turn: boolean;
  is_webrtc: boolean;
}

export interface CallSessionInfo {
  call_id_str: string;
  access_hash_str: string;
  peer_id: number;
  peer_title: string;
  is_outgoing: boolean;
  is_video: boolean;
  state: 'requested' | 'waiting' | 'ringing' | 'accepted' | 'active' | 'discarded' | string;
  key_emojis?: [string, string, string, string] | null;
  connections: CallConnectionInfo[];
  p2p_allowed: boolean;
  protocol_version?: string | null;
  discard_reason?: string | null;
}

export interface StickerItem {
  document_id: number;
  document_id_str?: string;
  emoji: string;
  pack_title: string;
  pack_short_name?: string | null;
  format: 'webp' | 'webm' | 'tgs' | 'emoji' | string;
  is_premium: boolean;
  text_color?: boolean;
  preview_url: string | null;
  full_url?: string | null;
}

export interface GifItem {
  document_id: number;
  document_id_str?: string;
  title: string;
  mime_type: string;
  preview_url: string | null;
}

export interface MusicTrack {
  id: string;
  title: string;
  artist: string;
  duration_secs: number;
  url: string;
  cover_url?: string | null;
  chat_id: number | null;
  message_id: number | null;
  is_profile_track: boolean;
  size_bytes?: number | null;
  kind?: 'music' | 'voice' | 'round_video';
  subtitle?: string | null;
  sent_at?: number | null;
}

export interface WallpaperItem {
  id: string;
  name: string;
  url: string;
  size_bytes: number;
  created_at: number;
}

export interface StarGiftRecord {
  id: number;
  title: string;
  slug?: string | null;
  emoji: string;
  sticker_doc_id?: number | null;
  sticker_doc_id_str?: string | null;
  sticker_url?: string | null;
  sticker_mime?: string | null;
  pattern_doc_id?: number | null;
  pattern_doc_id_str?: string | null;
  pattern_url?: string | null;
  stars_cost: number;
  is_unique: boolean;
  unique_number: number | null;
  model_name?: string | null;
  model_rarity_permille?: number | null;
  pattern_name?: string | null;
  pattern_rarity_permille?: number | null;
  backdrop_name?: string | null;
  backdrop_rarity_permille?: number | null;
  backdrop_color: string;
  backdrop_center_color?: string | null;
  backdrop_edge_color?: string | null;
  backdrop_pattern_color?: string | null;
  backdrop_text_color?: string | null;
  availability_issued?: number | null;
  availability_total?: number | null;
  owner_name?: string | null;
  from_name: string | null;
  from_peer_id?: number | null;
  from_avatar_url?: string | null;
  received_at: number;
  saved_to_profile: boolean;
  resell_stars?: number | null;
  message?: string | null;
  pinned_to_top?: boolean;
  msg_id?: number | null;
  saved_id?: number | null;
}

export interface BackgroundEmojiPack {
  id: string;
  title: string;
  short_name?: string | null;
  icon_doc_id_str?: string | null;
  emojis: StickerItem[];
}

export interface BackgroundEmojisResponse {
  default_emojis: StickerItem[];
  adaptive_packs: BackgroundEmojiPack[];
}

export interface CheckUsernameResponse {
  available: boolean;
  error?: string | null;
}

export interface StoryItemRecord {
  id: number;
  date: number;
  expire_date: number;
  pinned: boolean;
  public: boolean;
  close_friends: boolean;
  contacts: boolean;
  caption?: string | null;
  media_kind: string;
  duration_secs?: number | null;
  views_count?: number | null;
  width?: number | null;
  height?: number | null;
  thumb_url?: string | null;
  media_url?: string | null;
}

export interface StoriesListResponse {
  count: number;
  stories: StoryItemRecord[];
  has_more?: boolean;
}

export interface SharedTabResponse {
  items: MessageRecord[];
  total_count?: number | null;
  has_more: boolean;
  next_offset_id?: number | null;
}

export interface SendMessageRequest {
  text: string;
  reply_to_msg_id?: number | null;
  custom_emoji_ids?: Array<number | string> | null;
  sticker_document_id?: number | string | null;
}

export interface UploadProgressPayload {
  upload_id: string;
  chat_id: number;
  file_name?: string;
  filename?: string;
  phase: 'reading' | 'uploading_daemon' | 'uploading_telegram' | 'done' | 'error';
  uploaded_bytes?: number;
  sent_bytes?: number;
  total_bytes: number;
  speed_bps?: number;
}

export interface SendMessageResponse {
  message: MessageRecord;
  delivered_to_telegram: boolean;
  used_local_premium_fallback: boolean;
}

export interface StickerCatalogResponse {
  stickers: StickerItem[];
  custom_emojis: StickerItem[];
  gifs: GifItem[];
  effective_premium: boolean;
}

export interface ProfileShowcaseResponse {
  profile_music: MusicTrack | null;
  gifts: StarGiftRecord[];
  tracks: MusicTrack[];
  bio?: string | null;
  profile_backdrop?: ProfileBackdropInfo | null;
  name_color?: ProfileBackdropInfo | null;
}

export interface StickerSetDetailsResponse {
  id: number;
  id_str: string;
  access_hash: number;
  access_hash_str: string;
  short_name: string;
  title: string;
  installed: boolean;
  archived: boolean;
  is_emoji: boolean;
  count: number;
  stickers: StickerItem[];
}

export interface AudioDenoiseRequest {
  wav_base64: string;
  level?: NoiseSuppressionLevel | null;
}

export interface AudioDenoiseResponse {
  wav_base64: string;
  frames_processed: number;
  input_rms: number;
  output_rms: number;
  avg_vad_prob: number;
}

export interface SendVoiceRequest {
  wav_base64?: string;
  ogg_base64?: string;
  waveform_5bit_base64?: string;
  duration_secs: number;
}

export interface BatchDeleteRequest {
  message_ids: number[];
  revoke_for_all: boolean;
}

export interface BatchDeleteResponse {
  requested: number;
  marked_local: number;
  chunks_sent: number;
  delivered_to_telegram: boolean;
}

export interface SendDocumentRequest {
  document_id: number | string;
  kind: MediaKind;
  emoji?: string | null;
  mime_type?: string | null;
  reply_to_msg_id?: number | null;
}

export interface VaultItemRecord {
  message: MessageRecord;
  chat_title: string;
  chat_username: string | null;
  chat_type: ChatType;
}

export interface ContactRecord {
  user_id: number;
  full_name: string;
  username: string | null;
  phone: string | null;
  is_mutual: boolean;
  is_bot: boolean;
  is_premium: boolean;
  status_text: string;
  is_online: boolean;
}

export interface CallLogRecord {
  call_id: number;
  call_id_str?: string;
  chat_id: number;
  message_id: number;
  peer_title: string;
  peer_username: string | null;
  is_outgoing: boolean;
  is_video: boolean;
  missed: boolean;
  duration_secs: number | null;
  timestamp: number;
}

export interface PeerInfoDetails {
  chat_id: number;
  title: string;
  username: string | null;
  bio: string | null;
  phone: string | null;
  participants_count: number | null;
  online_count: number | null;
  verified: boolean;
  is_bot: boolean;
  common_chats_count: number | null;
  last_seen_text?: string | null;
  birthday?: string | null;
  dc_id?: number | null;
  dc_label?: string | null;
  personal_channel_id?: number | null;
  personal_channel_title?: string | null;
  personal_channel_username?: string | null;
  personal_channel_photo_id_str?: string | null;
  personal_channel_subscribers?: number | null;
  personal_channel_last_post?: string | null;
  profile_music?: MusicTrack | null;
  pinned_message_id?: number | null;
  pinned_message_preview?: string | null;
  pinned_messages?: PinnedMessageSummary[];
  gifts_count?: number;
  is_online?: boolean;
  is_premium?: boolean;
  emoji_status_doc_id_str?: string | null;
  profile_backdrop?: ProfileBackdropInfo | null;
  status_was_online_at?: number | null;
  status_online_expires_at?: number | null;
  is_member?: boolean | null;
}

export interface ActiveCallSession {
  callIdStr?: string | null;
  accessHashStr?: string | null;
  peerId: number;
  peerTitle: string;
  peerAvatarUrl?: string | null;
  peerStrippedThumb?: string | null;
  isOutgoing: boolean;
  isVideo: boolean;
  state: 'requesting' | 'waiting' | 'ringing' | 'incoming' | 'connecting' | 'active' | 'ended';
  startedAt: number;
  isMuted: boolean;
  isCameraOn: boolean;
  isScreenSharing: boolean;
  isMinimized: boolean;
  rnnoiseLevel: NoiseSuppressionLevel;
  keyEmojis: readonly [string, string, string, string] | null;
  connections?: CallConnectionInfo[];
  p2pAllowed?: boolean;
  remoteVideoActive?: boolean;
  mediaStateLabel?: string | null;
  discardReason?: string | null;
}

export interface PinnedMessageSummary {
  message_id: number;
  sender_name?: string | null;
  preview: string;
  has_media?: boolean;
  media_kind?: MediaKind | null;
  sent_at?: number;
}

export interface WebPagePreviewRecord {
  url: string;
  site_name?: string | null;
  title?: string | null;
  description?: string | null;
  page_type?: string | null;
  is_small_media: boolean;
  has_photo: boolean;
  has_document: boolean;
  photo_width?: number | null;
  photo_height?: number | null;
  media_url?: string | null;
  stripped_thumb?: string | null;
}

export interface AvailableReactionRecord {
  emoji: string;
  title: string;
  inactive?: boolean;
  premium?: boolean;
  static_icon_doc_id?: number | null;
  static_icon_doc_id_str?: string | null;
  appear_doc_id?: number | null;
  appear_doc_id_str?: string | null;
  select_doc_id?: number | null;
  select_doc_id_str?: string | null;
  activate_doc_id?: number | null;
  activate_doc_id_str?: string | null;
  effect_doc_id?: number | null;
  effect_doc_id_str?: string | null;
  center_icon_doc_id?: number | null;
  center_icon_doc_id_str?: string | null;
  around_doc_id?: number | null;
  around_doc_id_str?: string | null;
  static_icon_url?: string | null;
  appear_url?: string | null;
  select_url?: string | null;
  activate_url?: string | null;
  effect_url?: string | null;
  center_icon_url?: string | null;
  around_url?: string | null;
}

export interface AvailableReactionsResponse {
  hash: number;
  reactions: AvailableReactionRecord[];
}

export interface PeerPhotoRecord {
  photo_id_str: string;
  date: number;
  url: string;
  thumb_url: string;
}

export interface ChatExportRequest {
  include_photos: boolean;
  include_videos: boolean;
  include_voice: boolean;
  include_round_videos: boolean;
  include_stickers: boolean;
  include_gifs: boolean;
  include_files: boolean;
  max_size_mb: number;
  format: 'html' | 'json' | 'both' | string;
  limit_messages?: number | null;
}

export interface ChatExportResponse {
  chat_id: number;
  chat_title: string;
  export_dir: string;
  html_path?: string | null;
  json_path?: string | null;
  messages_exported: number;
  media_files_exported: number;
  total_bytes: number;
}

export interface ChatThemeConfig {
  id: string;
  emoji: string;
  label: string;
  accent: string;
  outgoingBg: string;
  incomingBg: string;
  cardBg: string;
  wallpaperPreset?: string;
}
