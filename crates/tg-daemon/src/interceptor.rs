use tg_core::models::{ChatRecord, MediaKind, MessageRecord};
use tg_core::settings::MirageSettings;
use tg_storage::{StorageResult, Vault};

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum IncomingEvent {
    ChatUpsert(ChatRecord),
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
    },
    MediaCaptured {
        chat_id: i64,
        message_id: i64,
        kind: MediaKind,
        original_name: Option<String>,
        mime_type: Option<String>,
        is_ttl: bool,
        saved_at: i64,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessOutcome {
    ChatSaved(i64),
    MessageSaved {
        chat_id: i64,
        message_id: i64,
    },
    EditRecorded {
        chat_id: i64,
        message_id: i64,
        changed: bool,
    },
    DeletionMarked {
        count: usize,
    },
    HardDeleted {
        count: usize,
    },
    MediaSaved {
        path: String,
        size_bytes: i64,
        is_ttl: bool,
    },
    SkippedByPolicy(&'static str),
}

pub struct GhostPolicy;

impl GhostPolicy {
    pub fn should_send_read_receipt(settings: &MirageSettings) -> bool {
        !(settings.ghost.ghost_mode_enabled || settings.ghost.hide_read_receipts)
    }

    pub fn should_send_read_contents(settings: &MirageSettings) -> bool {
        !(settings.ghost.ghost_mode_enabled || settings.ghost.dont_listen_voice)
    }

    pub fn should_send_online(settings: &MirageSettings) -> bool {
        !(settings.ghost.ghost_mode_enabled || settings.ghost.hide_online_status)
    }

    pub fn should_send_typing(settings: &MirageSettings) -> bool {
        !(settings.ghost.ghost_mode_enabled || settings.ghost.hide_typing)
    }

    pub fn should_send_story_views(settings: &MirageSettings) -> bool {
        !(settings.ghost.ghost_mode_enabled || settings.ghost.hide_story_views)
    }

    pub fn should_send_read_after_reply(settings: &MirageSettings) -> bool {
        settings.ghost.send_read_after_reply
    }

    pub fn should_auto_save_media(
        settings: &MirageSettings,
        size_bytes: u64,
        is_ttl: bool,
        max_auto_bytes: u64,
    ) -> bool {
        if is_ttl {
            settings.ghost.auto_save_ttl_media
        } else {
            settings.ghost.save_deleted_messages && size_bytes <= max_auto_bytes
        }
    }

    pub fn is_bot_chat(vault: &Vault, chat_id: i64) -> bool {
        if chat_id <= 0 {
            return false;
        }
        if let Ok(Some(chat)) = vault.get_chat(chat_id) {
            if let Some(u) = chat.username.as_deref() {
                if u.trim().to_ascii_lowercase().ends_with("bot") {
                    return true;
                }
            }
        }
        false
    }
}

pub struct EventProcessor {
    vault: Vault,
    settings: MirageSettings,
    max_auto_media_bytes: u64,
}

impl EventProcessor {
    pub fn new(vault: Vault, max_auto_media_bytes: u64) -> StorageResult<Self> {
        let settings = vault.load_settings()?;
        Ok(Self {
            vault,
            settings,
            max_auto_media_bytes,
        })
    }

    pub fn settings(&self) -> &MirageSettings {
        &self.settings
    }

    pub fn max_auto_media_bytes(&self) -> u64 {
        self.max_auto_media_bytes
    }

    pub fn reload_settings(&mut self) -> StorageResult<()> {
        self.settings = self.vault.load_settings()?;
        Ok(())
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn vault_mut(&mut self) -> &mut Vault {
        &mut self.vault
    }

    pub fn handle_event(&mut self, event: IncomingEvent) -> StorageResult<ProcessOutcome> {
        match event {
            IncomingEvent::ChatUpsert(chat) => {
                let chat_id = chat.chat_id;
                self.vault.upsert_chat(&chat)?;
                Ok(ProcessOutcome::ChatSaved(chat_id))
            }
            IncomingEvent::NewMessage(msg) => {
                let chat_id = msg.chat_id;
                let message_id = msg.message_id;
                self.vault.save_message(&msg)?;
                Ok(ProcessOutcome::MessageSaved {
                    chat_id,
                    message_id,
                })
            }
            IncomingEvent::MessageEdited {
                chat_id,
                message_id,
                new_text,
                edited_at,
            } => {
                let is_bot = !self.settings.ghost.save_bot_chats
                    && GhostPolicy::is_bot_chat(&self.vault, chat_id);
                let save_history = self.settings.ghost.save_edit_history && !is_bot;
                let changed = self.vault.update_message_text(
                    chat_id,
                    message_id,
                    &new_text,
                    edited_at,
                    save_history,
                )?;
                Ok(ProcessOutcome::EditRecorded {
                    chat_id,
                    message_id,
                    changed,
                })
            }
            IncomingEvent::MessagesDeleted {
                chat_id,
                message_ids,
                deleted_at,
            } => {
                if !self.settings.ghost.save_deleted_messages {
                    let count = match chat_id {
                        Some(cid) => self.vault.hard_delete_messages(cid, &message_ids)?,
                        None => self.vault.hard_delete_messages_global(&message_ids)?,
                    };
                    return Ok(ProcessOutcome::HardDeleted { count });
                }
                if let Some(cid) = chat_id {
                    if !self.settings.ghost.save_bot_chats
                        && GhostPolicy::is_bot_chat(&self.vault, cid)
                    {
                        let count = self.vault.hard_delete_messages(cid, &message_ids)?;
                        return Ok(ProcessOutcome::HardDeleted { count });
                    }
                }
                let count = match chat_id {
                    Some(cid) => self.vault.mark_messages_deleted(cid, &message_ids, deleted_at)?,
                    None => self.vault.mark_messages_deleted_global_filtered(
                        &message_ids,
                        deleted_at,
                        !self.settings.ghost.save_bot_chats,
                    )?,
                };
                Ok(ProcessOutcome::DeletionMarked { count })
            }
            IncomingEvent::MediaCaptured {
                chat_id,
                message_id,
                kind,
                original_name,
                mime_type,
                is_ttl,
                saved_at,
                bytes,
            } => {
                let allowed = GhostPolicy::should_auto_save_media(
                    &self.settings,
                    bytes.len() as u64,
                    is_ttl,
                    self.max_auto_media_bytes,
                );
                if !allowed {
                    return Ok(ProcessOutcome::SkippedByPolicy("media_policy_skip"));
                }

                let record = self.vault.save_media_bytes(
                    chat_id,
                    message_id,
                    kind,
                    original_name.as_deref(),
                    mime_type.as_deref(),
                    is_ttl,
                    saved_at,
                    &bytes,
                )?;

                Ok(ProcessOutcome::MediaSaved {
                    path: record.local_path,
                    size_bytes: record.size_bytes,
                    is_ttl: record.is_ttl,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ghost_policy_master_and_granular_flags() {
        let mut s = MirageSettings::default();
        assert!(GhostPolicy::should_send_read_receipt(&s));
        assert!(GhostPolicy::should_send_read_contents(&s));
        assert!(GhostPolicy::should_send_online(&s));
        assert!(GhostPolicy::should_send_typing(&s));
        assert!(GhostPolicy::should_send_story_views(&s));
        assert!(!GhostPolicy::should_send_read_after_reply(&s));

        // Master switch blocks all outbound privacy signals
        s.ghost.ghost_mode_enabled = true;
        assert!(!GhostPolicy::should_send_read_receipt(&s));
        assert!(!GhostPolicy::should_send_read_contents(&s));
        assert!(!GhostPolicy::should_send_online(&s));
        assert!(!GhostPolicy::should_send_typing(&s));
        assert!(!GhostPolicy::should_send_story_views(&s));

        // Granular flags work independently when master switch is off
        s.ghost.ghost_mode_enabled = false;
        s.ghost.dont_listen_voice = true;
        s.ghost.send_read_after_reply = true;
        assert!(GhostPolicy::should_send_read_receipt(&s));
        assert!(!GhostPolicy::should_send_read_contents(&s));
        assert!(GhostPolicy::should_send_read_after_reply(&s));
    }
}
