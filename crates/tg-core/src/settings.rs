use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_opacity() -> f32 {
    0.72
}

fn default_blur_radius() -> f32 {
    18.0
}

fn default_refraction_strength() -> f32 {
    0.35
}

fn default_accent_color() -> String {
    "#8E8E93".to_string()
}

fn default_font_family() -> String {
    "Segoe UI".to_string()
}

fn default_ui_scale_percent() -> u16 {
    100
}

fn default_bubble_radius() -> u16 {
    16
}

fn default_avatar_radius() -> u16 {
    50
}

fn default_deleted_label() -> String {
    "Удалено".to_string()
}

fn default_edited_label() -> String {
    "изменено".to_string()
}

fn default_theme_mode() -> String {
    "oled".to_string()
}

fn default_wallpaper_dim() -> f32 {
    0.35
}

fn default_notification_corner() -> String {
    "bottom-right".to_string()
}

fn default_notification_sound_volume() -> u8 {
    80
}

fn default_notification_mode() -> String {
    "default".to_string()
}

fn default_ui_language() -> String {
    "ru".to_string()
}

fn default_do_not_translate_langs() -> Vec<String> {
    vec!["ru".to_string()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoiseSuppressionLevel {
    #[serde(alias = "Off")]
    Off,
    #[default]
    #[serde(alias = "Soft")]
    Soft,
    #[serde(alias = "Max")]
    Max,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhostModeConfig {
    #[serde(default)]
    pub ghost_mode_enabled: bool,
    #[serde(default, alias = "dont_read_messages")]
    pub hide_read_receipts: bool,
    #[serde(default, alias = "dont_send_online")]
    pub hide_online_status: bool,
    #[serde(default)]
    pub hide_typing: bool,
    #[serde(default, alias = "dont_read_stories")]
    pub hide_story_views: bool,
    #[serde(default, alias = "hide_voice_listened")]
    pub dont_listen_voice: bool,
    #[serde(default)]
    pub send_read_after_reply: bool,
    #[serde(default = "default_true")]
    pub save_deleted_messages: bool,
    #[serde(default = "default_true")]
    pub save_edit_history: bool,
    #[serde(default = "default_true")]
    pub auto_save_ttl_media: bool,
    #[serde(default)]
    pub save_bot_chats: bool,
}

impl GhostModeConfig {
    /// Returns true if any active privacy-hiding mode is enabled.
    pub fn is_ghost_active(&self) -> bool {
        self.ghost_mode_enabled
            || self.hide_read_receipts
            || self.hide_online_status
            || self.hide_typing
            || self.hide_story_views
            || self.dont_listen_voice
    }
}

impl Default for GhostModeConfig {
    fn default() -> Self {
        Self {
            ghost_mode_enabled: false,
            hide_read_receipts: false,
            hide_online_status: false,
            hide_typing: false,
            hide_story_views: false,
            dont_listen_voice: false,
            send_read_after_reply: false,
            save_deleted_messages: true,
            save_edit_history: true,
            auto_save_ttl_media: true,
            save_bot_chats: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioConfig {
    #[serde(default)]
    pub rnnoise_level: NoiseSuppressionLevel,
    #[serde(default = "default_true")]
    pub high_bitrate_voice: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            rnnoise_level: NoiseSuppressionLevel::Soft,
            high_bitrate_voice: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkConfig {
    #[serde(default)]
    pub proxy_url: Option<String>,
    #[serde(default = "default_true")]
    pub preload_media_on_scroll: bool,
    #[serde(default)]
    pub send_photos_uncompressed: bool,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            proxy_url: None,
            preload_media_on_scroll: true,
            send_photos_uncompressed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiquidGlassConfig {
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default = "default_blur_radius")]
    pub blur_radius: f32,
    #[serde(default = "default_refraction_strength")]
    pub refraction_strength: f32,
    #[serde(default = "default_true")]
    pub water_ripple_enabled: bool,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default)]
    pub custom_icons_dir: Option<String>,
    #[serde(default = "default_ui_scale_percent")]
    pub ui_scale_percent: u16,
    #[serde(default = "default_bubble_radius")]
    pub bubble_radius: u16,
    #[serde(default = "default_avatar_radius")]
    pub avatar_radius: u16,
    #[serde(default = "default_true")]
    pub hide_bubble_tails: bool,
    #[serde(default)]
    pub translucent_deleted_messages: bool,
    #[serde(default = "default_deleted_label")]
    pub deleted_label: String,
    #[serde(default = "default_edited_label")]
    pub edited_label: String,
    #[serde(default)]
    pub show_seconds_in_time: bool,
    #[serde(default = "default_true")]
    pub show_chat_id: bool,
    #[serde(default)]
    pub hide_folder_badges: bool,
    #[serde(default)]
    pub hide_all_chats_folder: bool,
    #[serde(default)]
    pub local_telegram_premium: bool,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_true")]
    pub show_folder_tags: bool,
    #[serde(default)]
    pub wallpaper_blur: f32,
    #[serde(default = "default_wallpaper_dim")]
    pub wallpaper_dim: f32,
}

impl Default for LiquidGlassConfig {
    fn default() -> Self {
        Self {
            opacity: 0.72,
            blur_radius: 18.0,
            refraction_strength: 0.35,
            water_ripple_enabled: true,
            accent_color: "#4082bc".to_string(),
            font_family: default_font_family(),
            custom_icons_dir: None,
            ui_scale_percent: 100,
            bubble_radius: 15,
            avatar_radius: 50,
            hide_bubble_tails: false,
            translucent_deleted_messages: false,
            deleted_label: "Удалено".to_string(),
            edited_label: "изменено".to_string(),
            show_seconds_in_time: false,
            show_chat_id: true,
            hide_folder_badges: false,
            hide_all_chats_folder: false,
            local_telegram_premium: false,
            theme_mode: default_theme_mode(),
            show_folder_tags: true,
            wallpaper_blur: 0.0,
            wallpaper_dim: default_wallpaper_dim(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySecurityConfig {
    #[serde(default)]
    pub passcode_enabled: bool,
    #[serde(default)]
    pub passcode_salt: Option<String>,
    #[serde(default)]
    pub passcode_hash: Option<String>,
    #[serde(default)]
    pub auto_lock_minutes: u32,
    #[serde(default = "default_true")]
    pub hide_sponsored_ads: bool,
    #[serde(default)]
    pub hide_similar_channels: bool,
    #[serde(default = "default_true")]
    pub shadow_ban_blocked_users: bool,
    #[serde(default = "default_true")]
    pub filter_zalgo_text: bool,
}

impl Default for PrivacySecurityConfig {
    fn default() -> Self {
        Self {
            passcode_enabled: false,
            passcode_salt: None,
            passcode_hash: None,
            auto_lock_minutes: 0,
            hide_sponsored_ads: true,
            hide_similar_channels: false,
            shadow_ban_blocked_users: true,
            filter_zalgo_text: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancedConfig {
    #[serde(default = "default_true")]
    pub auto_download_private: bool,
    #[serde(default = "default_true")]
    pub auto_download_groups: bool,
    #[serde(default)]
    pub auto_download_channels: bool,
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default)]
    pub power_saving_disable_animations: bool,
    #[serde(default = "default_true")]
    pub show_tray_icon: bool,
    #[serde(default = "default_true")]
    pub show_unread_in_title: bool,
    #[serde(default = "default_notification_corner")]
    pub notification_corner: String,
    #[serde(default = "default_true")]
    pub notify_all_accounts: bool,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub notification_sound_enabled: bool,
    #[serde(default = "default_notification_sound_volume")]
    pub notification_sound_volume: u8,
    #[serde(default)]
    pub custom_notification_sound: Option<String>,
    #[serde(default)]
    pub custom_notification_sound_name: Option<String>,
    #[serde(default = "default_true")]
    pub call_ringtone_enabled: bool,
    #[serde(default = "default_notification_sound_volume")]
    pub call_ringtone_volume: u8,
    #[serde(default)]
    pub custom_call_ringtone: Option<String>,
    #[serde(default)]
    pub custom_call_ringtone_name: Option<String>,
    #[serde(default)]
    pub preferred_mic_id: Option<String>,
    #[serde(default)]
    pub preferred_speaker_id: Option<String>,
    #[serde(default = "default_notification_mode")]
    pub notification_mode: String,
    #[serde(default)]
    pub notification_whitelist_ids: Vec<i64>,
    #[serde(default)]
    pub notification_muted_ids: Vec<i64>,
    #[serde(default)]
    pub mute_new_private_chats: bool,
    #[serde(default)]
    pub mute_new_groups: bool,
    #[serde(default)]
    pub mute_new_channels: bool,
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    #[serde(default = "default_true")]
    pub show_translate_button: bool,
    #[serde(default)]
    pub translate_entire_chats: bool,
    #[serde(default = "default_do_not_translate_langs")]
    pub do_not_translate_langs: Vec<String>,
}

impl Default for AdvancedConfig {
    fn default() -> Self {
        Self {
            auto_download_private: true,
            auto_download_groups: true,
            auto_download_channels: false,
            download_dir: None,
            power_saving_disable_animations: false,
            show_tray_icon: true,
            show_unread_in_title: true,
            notification_corner: "bottom-right".to_string(),
            notify_all_accounts: true,
            notifications_enabled: true,
            notification_sound_enabled: true,
            notification_sound_volume: 80,
            custom_notification_sound: None,
            custom_notification_sound_name: None,
            call_ringtone_enabled: true,
            call_ringtone_volume: 80,
            custom_call_ringtone: None,
            custom_call_ringtone_name: None,
            preferred_mic_id: None,
            preferred_speaker_id: None,
            notification_mode: "default".to_string(),
            notification_whitelist_ids: Vec::new(),
            notification_muted_ids: Vec::new(),
            mute_new_private_chats: false,
            mute_new_groups: false,
            mute_new_channels: false,
            ui_language: default_ui_language(),
            show_translate_button: true,
            translate_entire_chats: false,
            do_not_translate_langs: default_do_not_translate_langs(),
        }
    }
}

impl AdvancedConfig {
    /// Returns normalized notification routing mode: `"whitelist"`, `"mute_all"`, or `"default"`.
    pub fn normalized_notification_mode(&self) -> &str {
        match self.notification_mode.trim().to_ascii_lowercase().as_str() {
            "whitelist" => "whitelist",
            "mute_all" | "mute-all" | "muteall" => "mute_all",
            _ => "default",
        }
    }

    /// Returns whether a newly discovered dialog of `chat_type` should start muted.
    pub fn should_mute_new_chat(&self, chat_type: crate::models::ChatType) -> bool {
        use crate::models::ChatType;
        match chat_type {
            ChatType::Private => self.mute_new_private_chats,
            ChatType::Group | ChatType::Supergroup => self.mute_new_groups,
            ChatType::Channel => self.mute_new_channels,
        }
    }

    /// Evaluates whether an incoming message should trigger a notification/sound.
    /// Saved Messages (self chat / self sender) and outgoing messages never notify.
    pub fn should_notify_message(
        &self,
        chat_id: i64,
        chat: Option<&crate::models::ChatRecord>,
        self_user_id: Option<i64>,
        is_outgoing: bool,
        sender_id: Option<i64>,
    ) -> bool {
        if !self.notifications_enabled || is_outgoing {
            return false;
        }
        if self_user_id.is_some_and(|me| me != 0 && (chat_id == me || sender_id == Some(me))) {
            return false;
        }
        match self.normalized_notification_mode() {
            "mute_all" => false,
            "whitelist" => self.notification_whitelist_ids.contains(&chat_id),
            _ => {
                if self.notification_muted_ids.contains(&chat_id) {
                    return false;
                }
                if self.notification_whitelist_ids.contains(&chat_id) {
                    return true;
                }
                if let Some(c) = chat {
                    return !c.is_muted;
                }
                if chat_id > 0 {
                    !self.mute_new_private_chats
                } else {
                    !self.mute_new_groups
                }
            }
        }
    }

    pub fn should_notify_message_for_type(
        &self,
        chat_id: i64,
        chat_type: Option<crate::models::ChatType>,
        sender_id: Option<i64>,
        is_outgoing: bool,
        self_user_id: Option<i64>,
        chat: Option<&crate::models::ChatRecord>,
    ) -> bool {
        if chat.is_some() {
            return self.should_notify_message(chat_id, chat, self_user_id, is_outgoing, sender_id);
        }
        if !self.notifications_enabled || is_outgoing {
            return false;
        }
        if self_user_id.is_some_and(|me| me != 0 && (chat_id == me || sender_id == Some(me))) {
            return false;
        }
        match self.normalized_notification_mode() {
            "mute_all" => false,
            "whitelist" => self.notification_whitelist_ids.contains(&chat_id),
            _ => {
                if self.notification_muted_ids.contains(&chat_id) {
                    return false;
                }
                if self.notification_whitelist_ids.contains(&chat_id) {
                    return true;
                }
                if let Some(ct) = chat_type {
                    !self.should_mute_new_chat(ct)
                } else if chat_id > 0 {
                    !self.mute_new_private_chats
                } else {
                    !self.mute_new_groups
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MirageSettings {
    #[serde(default)]
    pub ghost: GhostModeConfig,
    #[serde(default)]
    pub audio: AudioConfig,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub theme: LiquidGlassConfig,
    #[serde(default)]
    pub privacy: PrivacySecurityConfig,
    #[serde(default)]
    pub advanced: AdvancedConfig,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ghost_mode_config_defaults_and_aliases() {
        let def = GhostModeConfig::default();
        assert!(!def.ghost_mode_enabled);
        assert!(!def.hide_read_receipts);
        assert!(!def.dont_listen_voice);
        assert!(!def.send_read_after_reply);
        assert!(!def.is_ghost_active());

        // Backward compatibility with legacy JSON without new fields
        let legacy: GhostModeConfig = serde_json::from_str(
            r#"{"hide_read_receipts":true,"hide_online_status":false,"hide_typing":false,"hide_story_views":false,"save_deleted_messages":true,"save_edit_history":true,"auto_save_ttl_media":true}"#,
        )
        .expect("legacy json");
        assert!(!legacy.ghost_mode_enabled);
        assert!(legacy.hide_read_receipts);
        assert!(!legacy.dont_listen_voice);
        assert!(!legacy.send_read_after_reply);
        assert!(legacy.is_ghost_active());

        // Aliases support
        let aliased: GhostModeConfig = serde_json::from_str(
            r#"{"dont_read_messages":true,"dont_send_online":true,"dont_read_stories":true,"hide_voice_listened":true,"send_read_after_reply":true}"#,
        )
        .expect("aliased json");
        assert!(aliased.hide_read_receipts);
        assert!(aliased.hide_online_status);
        assert!(aliased.hide_story_views);
        assert!(aliased.dont_listen_voice);
        assert!(aliased.send_read_after_reply);
        assert!(aliased.is_ghost_active());
    }
}
