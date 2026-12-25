use std::path::{Path, PathBuf};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use tg_core::models::{
    AvailableReactionRecord, CallLogRecord, ChatFolderRecord, ChatRecord, ChatScrollState,
    ChatType, MediaKind, MediaRecord, MessageEditRecord, MessageEntityRecord,
    MessageReactionRecord, MessageRecord, MusicTrack, ProfileBackdropInfo, SearchHit,
    ServiceActionRecord, UnreadChatsSummary, VaultItemRecord, WebPagePreviewRecord,
};
use tg_core::settings::MirageSettings;
use crate::error::StorageResult;
use crate::schema::apply_pragmas_and_migrations;

pub type PeerPhotoRow = (Option<i64>, Option<Vec<u8>>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerDirectoryEntry {
    pub chat_id: i64,
    pub chat_type: ChatType,
    pub title: String,
    pub username: Option<String>,
    pub access_hash: Option<i64>,
    pub participants_count: Option<i32>,
    pub is_verified: bool,
    pub is_premium: bool,
    pub is_bot: bool,
    pub can_send_messages: bool,
    pub photo_id: Option<i64>,
    pub stripped_thumb: Option<Vec<u8>>,
    pub updated_at: i64,
}

pub struct Vault {
    conn: Connection,
    media_root: PathBuf,
    cache_root: PathBuf,
}

fn ensure_cache_subdirs(cache_root: &Path) -> std::io::Result<()> {
    for sub in [
        "avatars",
        "photos",
        "thumbs",
        "doc_thumbs",
        "docs",
        "videos",
        "voice",
        "lottie",
    ] {
        std::fs::create_dir_all(cache_root.join(sub))?;
    }
    Ok(())
}

fn resolve_cache_root_for_db(db_path: &Path, media_root: &Path) -> PathBuf {
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            return parent.join("cache");
        }
    }
    media_root
        .parent()
        .map(|p| p.join("cache"))
        .unwrap_or_else(|| media_root.join("cache"))
}

impl Vault {
    pub fn open(db_path: impl AsRef<Path>, media_root: impl AsRef<Path>) -> StorageResult<Self> {
        let db_path = db_path.as_ref();
        let media_root = media_root.as_ref();

        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::create_dir_all(media_root)?;
        let cache_root = resolve_cache_root_for_db(db_path, media_root);
        ensure_cache_subdirs(&cache_root)?;

        let conn = match Self::open_and_validate_conn(db_path) {
            Ok(c) => c,
            Err(err) => {
                if Self::is_corrupt_db_error(&err) && db_path.exists() {
                    Self::quarantine_corrupt_db(db_path);
                    Self::open_and_validate_conn(db_path)?
                } else {
                    return Err(err);
                }
            }
        };

        Ok(Self {
            conn,
            media_root: media_root.to_path_buf(),
            cache_root,
        })
    }

    fn open_and_validate_conn(db_path: &Path) -> StorageResult<Connection> {
        let conn = Connection::open(db_path)?;
        apply_pragmas_and_migrations(&conn)?;
        let check: String = conn
            .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
            .unwrap_or_else(|_| "failed".to_string());
        if !check.eq_ignore_ascii_case("ok") {
            return Err(crate::error::StorageError::Sqlite(
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                    Some(format!("quick_check failed: {check}")),
                ),
            ));
        }
        Ok(conn)
    }

    fn is_corrupt_db_error(err: &crate::error::StorageError) -> bool {
        match err {
            crate::error::StorageError::Sqlite(rusqlite::Error::SqliteFailure(e, _)) => {
                matches!(
                    e.extended_code & 0xFF,
                    rusqlite::ffi::SQLITE_CORRUPT | rusqlite::ffi::SQLITE_NOTADB
                )
            }
            _ => false,
        }
    }

    fn quarantine_corrupt_db(db_path: &Path) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let base_name = db_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("mirage.db");
        let parent = db_path.parent().unwrap_or_else(|| Path::new("."));
        for suffix in ["", "-wal", "-shm"] {
            let src = if suffix.is_empty() {
                db_path.to_path_buf()
            } else {
                parent.join(format!("{base_name}{suffix}"))
            };
            if src.exists() {
                let dst = parent.join(format!("{base_name}{suffix}.corrupt.{ts}"));
                let _ = std::fs::rename(&src, &dst);
            }
        }
    }

    pub fn media_root(&self) -> &Path {
        &self.media_root
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache_root
    }

    pub fn open_in_memory(media_root: impl AsRef<Path>) -> StorageResult<Self> {
        let media_root = media_root.as_ref();
        std::fs::create_dir_all(media_root)?;
        let cache_root = media_root
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join("cache"))
            .unwrap_or_else(|| media_root.join("cache"));
        ensure_cache_subdirs(&cache_root)?;

        let conn = Connection::open_in_memory()?;
        apply_pragmas_and_migrations(&conn)?;

        Ok(Self {
            conn,
            media_root: media_root.to_path_buf(),
            cache_root,
        })
    }

    pub fn upsert_chat(&self, chat: &ChatRecord) -> StorageResult<()> {
        let folder_tags_json = serde_json::to_string(&chat.folder_tags).unwrap_or_else(|_| "[]".to_string());
        let existing_meta: StoredPeerStatusMeta = self
            .conn
            .query_row(
                "SELECT peer_status_json FROM chats WHERE chat_id = ?1",
                params![chat.chat_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .and_then(|raw| serde_json::from_str::<StoredPeerStatusMeta>(&raw).ok())
            .unwrap_or_default();
        let merged_read_outbox = match (existing_meta.read_outbox_max_id, chat.read_outbox_max_id) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let peer_status_meta = StoredPeerStatusMeta {
            is_online: chat.is_online,
            last_seen_text: chat.last_seen_text.clone().or(existing_meta.last_seen_text),
            is_verified: chat.is_verified || existing_meta.is_verified,
            is_premium: chat.is_premium || existing_meta.is_premium,
            emoji_status_doc_id_str: chat
                .emoji_status_doc_id_str
                .clone()
                .or(existing_meta.emoji_status_doc_id_str),
            profile_backdrop: chat
                .profile_backdrop
                .clone()
                .or(existing_meta.profile_backdrop),
            read_outbox_max_id: merged_read_outbox,
            status_was_online_at: chat
                .status_was_online_at
                .or(existing_meta.status_was_online_at),
            status_online_expires_at: chat
                .status_online_expires_at
                .or(existing_meta.status_online_expires_at),
        };
        let peer_status_json =
            serde_json::to_string(&peer_status_meta).unwrap_or_else(|_| "{}".to_string());
        self.conn.execute(
            r#"
            INSERT INTO chats (
                chat_id, chat_type, title, username, unread_count, last_message_id, updated_at,
                is_pinned, is_archived, is_muted, last_message_sender, folder_tags_json, is_bot, is_contact,
                participants_count, can_send_messages, photo_id, peer_status_json, read_inbox_max_id
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
            ON CONFLICT(chat_id) DO UPDATE SET
                chat_type = excluded.chat_type,
                title = CASE
                    WHEN TRIM(excluded.title) = ''
                      OR excluded.title = 'Unknown'
                      OR excluded.title LIKE 'User #%'
                      OR (
                          TRIM(chats.title) != ''
                          AND chats.title != 'Unknown'
                          AND chats.title NOT LIKE 'User #%'
                          AND (
                              (chats.is_contact = 1 AND excluded.is_contact = 0)
                              OR (excluded.username IS NOT NULL AND (excluded.title = excluded.username OR excluded.title = '@' || excluded.username))
                              OR (chats.username IS NOT NULL AND (excluded.title = chats.username OR excluded.title = '@' || chats.username))
                          )
                      )
                    THEN chats.title
                    ELSE excluded.title
                END,
                username = COALESCE(excluded.username, chats.username),
                unread_count = CASE
                    WHEN excluded.last_message_id IS NOT NULL
                      AND chats.last_message_id IS NOT NULL
                      AND excluded.last_message_id < chats.last_message_id
                    THEN chats.unread_count
                    ELSE excluded.unread_count
                END,
                last_message_id = CASE
                    WHEN chats.last_message_id IS NULL THEN excluded.last_message_id
                    WHEN excluded.last_message_id IS NULL THEN chats.last_message_id
                    ELSE MAX(chats.last_message_id, excluded.last_message_id)
                END,
                updated_at = MAX(chats.updated_at, excluded.updated_at),
                is_pinned = excluded.is_pinned,
                is_archived = excluded.is_archived,
                is_muted = excluded.is_muted,
                last_message_sender = COALESCE(excluded.last_message_sender, chats.last_message_sender),
                is_bot = excluded.is_bot,
                is_contact = CASE WHEN excluded.is_contact = 1 THEN 1 ELSE chats.is_contact END,
                participants_count = COALESCE(excluded.participants_count, chats.participants_count),
                can_send_messages = excluded.can_send_messages,
                photo_id = COALESCE(excluded.photo_id, chats.photo_id),
                peer_status_json = excluded.peer_status_json,
                read_inbox_max_id = CASE
                    WHEN chats.read_inbox_max_id IS NULL AND excluded.read_inbox_max_id IS NULL THEN NULL
                    ELSE MAX(COALESCE(chats.read_inbox_max_id, 0), COALESCE(excluded.read_inbox_max_id, 0))
                END,
                folder_tags_json = CASE
                    WHEN excluded.folder_tags_json != '[]' THEN excluded.folder_tags_json
                    ELSE chats.folder_tags_json
                END
            "#,
            params![
                chat.chat_id,
                chat.chat_type.as_str(),
                chat.title,
                chat.username,
                chat.unread_count,
                chat.last_message_id,
                chat.updated_at,
                chat.is_pinned as i32,
                chat.is_archived as i32,
                chat.is_muted as i32,
                chat.last_message_sender,
                folder_tags_json,
                chat.is_bot as i32,
                chat.is_contact as i32,
                chat.participants_count,
                chat.can_send_messages as i32,
                chat.photo_id,
                peer_status_json,
                chat.read_inbox_max_id,
            ],
        )?;
        Ok(())
    }

    pub fn update_contact_chat_title(
        &self,
        chat_id: i64,
        title: &str,
        username: Option<&str>,
    ) -> StorageResult<()> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE chats SET title = ?1, username = COALESCE(?2, username), is_contact = 1 WHERE chat_id = ?3",
            params![trimmed, username, chat_id],
        )?;
        Ok(())
    }

    pub fn update_user_status_meta(
        &self,
        user_id: i64,
        is_online: bool,
        last_seen_text: Option<&str>,
    ) -> StorageResult<()> {
        self.update_user_status_meta_with_ts(user_id, is_online, last_seen_text, None, None)
    }

    pub fn update_user_status_meta_with_ts(
        &self,
        user_id: i64,
        is_online: bool,
        last_seen_text: Option<&str>,
        was_online_at: Option<i64>,
        online_expires_at: Option<i64>,
    ) -> StorageResult<()> {
        let existing_raw: Option<String> = self
            .conn
            .query_row(
                "SELECT peer_status_json FROM chats WHERE chat_id = ?1",
                params![user_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(raw) = existing_raw {
            let mut meta: StoredPeerStatusMeta = serde_json::from_str(&raw).unwrap_or_default();
            let is_service_peer = matches!(user_id, 777000 | 42777 | 333000);
            meta.is_online = if is_service_peer { false } else { is_online };
            if is_service_peer {
                meta.last_seen_text = Some("служебные уведомления".to_string());
                meta.status_was_online_at = None;
                meta.status_online_expires_at = None;
            } else {
                if let Some(txt) = last_seen_text {
                    meta.last_seen_text = Some(txt.to_string());
                }
                meta.status_was_online_at = was_online_at;
                meta.status_online_expires_at = online_expires_at;
            }
            let next_json = serde_json::to_string(&meta).unwrap_or_else(|_| "{}".to_string());
            self.conn.execute(
                "UPDATE chats SET peer_status_json = ?1 WHERE chat_id = ?2",
                params![next_json, user_id],
            )?;
        }
        Ok(())
    }

    pub fn update_chat_mute(&self, chat_id: i64, is_muted: bool) -> StorageResult<bool> {
        let count = self.conn.execute(
            "UPDATE chats SET is_muted = ?1 WHERE chat_id = ?2",
            params![if is_muted { 1i32 } else { 0i32 }, chat_id],
        )?;
        Ok(count > 0)
    }

    pub fn set_all_chats_muted(&self, is_muted: bool) -> StorageResult<usize> {
        let count = self.conn.execute(
            "UPDATE chats SET is_muted = ?1",
            params![if is_muted { 1i32 } else { 0i32 }],
        )?;
        Ok(count)
    }

    pub fn normalize_saved_messages_outgoing(&self, me_user_id: i64) -> StorageResult<usize> {
        if me_user_id == 0 {
            return Ok(0);
        }
        let updated = self.conn.execute(
            "UPDATE messages SET is_outgoing = 1 WHERE chat_id = ?1 AND is_outgoing = 0",
            params![me_user_id],
        )?;
        self.conn.execute(
            "UPDATE chats SET unread_count = 0 WHERE chat_id = ?1",
            params![me_user_id],
        )?;
        Ok(updated)
    }

    pub fn delete_chat(&self, chat_id: i64) -> StorageResult<bool> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM messages_fts WHERE rowid IN (SELECT fts_rowid FROM messages_fts_map WHERE chat_id = ?1)",
            params![chat_id],
        )?;
        tx.execute("DELETE FROM messages_fts WHERE chat_id = ?1", params![chat_id])?;
        tx.execute("DELETE FROM messages_fts_map WHERE chat_id = ?1", params![chat_id])?;
        tx.execute("DELETE FROM message_edits WHERE chat_id = ?1", params![chat_id])?;
        tx.execute("DELETE FROM media_files WHERE chat_id = ?1", params![chat_id])?;
        tx.execute("DELETE FROM messages WHERE chat_id = ?1", params![chat_id])?;
        tx.execute("DELETE FROM chat_scroll_state WHERE chat_id = ?1", params![chat_id])?;
        let count = tx.execute("DELETE FROM chats WHERE chat_id = ?1", params![chat_id])?;
        tx.commit()?;
        let chat_media_dir = self.media_root.join(chat_id.to_string());
        if chat_media_dir.exists() {
            let _ = std::fs::remove_dir_all(&chat_media_dir);
        }
        Ok(count > 0)
    }

    pub fn update_chat_archived(&self, chat_id: i64, archived: bool) -> StorageResult<bool> {
        let count = self.conn.execute(
            "UPDATE chats SET is_archived = ?1 WHERE chat_id = ?2",
            params![if archived { 1i32 } else { 0i32 }, chat_id],
        )?;
        Ok(count > 0)
    }

    pub fn update_chat_pinned(&self, chat_id: i64, pinned: bool) -> StorageResult<bool> {
        let count = self.conn.execute(
            "UPDATE chats SET is_pinned = ?1 WHERE chat_id = ?2",
            params![if pinned { 1i32 } else { 0i32 }, chat_id],
        )?;
        Ok(count > 0)
    }

    pub fn update_chat_peer_meta(
        &self,
        chat_id: i64,
        participants_count: Option<i32>,
        can_send_messages: Option<bool>,
    ) -> StorageResult<()> {
        self.conn.execute(
            r#"
            UPDATE chats
            SET participants_count = COALESCE(?1, participants_count),
                can_send_messages = COALESCE(?2, can_send_messages)
            WHERE chat_id = ?3
            "#,
            params![participants_count, can_send_messages.map(|b| b as i32), chat_id],
        )?;
        Ok(())
    }

    pub fn upsert_peer_info_cache(
        &self,
        chat_id: i64,
        details_json: &str,
        cached_at: i64,
    ) -> StorageResult<()> {
        self.conn.execute(
            r#"
            INSERT INTO peer_info_cache (chat_id, details_json, cached_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(chat_id) DO UPDATE SET
                details_json = excluded.details_json,
                cached_at = excluded.cached_at
            "#,
            params![chat_id, details_json, cached_at],
        )?;
        Ok(())
    }

    pub fn get_peer_info_cache(
        &self,
        chat_id: i64,
        max_age_secs: i64,
        now: i64,
    ) -> StorageResult<Option<String>> {
        let row_opt: Option<(String, i64)> = self
            .conn
            .query_row(
                "SELECT details_json, cached_at FROM peer_info_cache WHERE chat_id = ?1",
                params![chat_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row_opt.and_then(|(json, ts)| {
            if now.saturating_sub(ts) < max_age_secs {
                Some(json)
            } else {
                None
            }
        }))
    }

    pub fn get_peer_info_cache_entry(&self, chat_id: i64) -> StorageResult<Option<(String, i64)>> {
        self.conn
            .query_row(
                "SELECT details_json, cached_at FROM peer_info_cache WHERE chat_id = ?1",
                params![chat_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn upsert_peer_gifts_cache(
        &self,
        chat_id: i64,
        gifts_json: &str,
        cached_at: i64,
    ) -> StorageResult<()> {
        self.conn.execute(
            r#"
            INSERT INTO peer_gifts_cache (chat_id, gifts_json, cached_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(chat_id) DO UPDATE SET
                gifts_json = excluded.gifts_json,
                cached_at = excluded.cached_at
            "#,
            params![chat_id, gifts_json, cached_at],
        )?;
        Ok(())
    }

    pub fn get_peer_gifts_cache(
        &self,
        chat_id: i64,
        max_age_secs: i64,
        now: i64,
    ) -> StorageResult<Option<String>> {
        let row_opt = self.get_peer_gifts_cache_entry(chat_id)?;
        Ok(row_opt.and_then(|(json, ts)| {
            if now.saturating_sub(ts) < max_age_secs {
                Some(json)
            } else {
                None
            }
        }))
    }

    pub fn get_peer_gifts_cache_entry(&self, chat_id: i64) -> StorageResult<Option<(String, i64)>> {
        self.conn
            .query_row(
                "SELECT gifts_json, cached_at FROM peer_gifts_cache WHERE chat_id = ?1",
                params![chat_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn save_sticker_catalog_cache(
        &self,
        catalog_json: &str,
        updated_at: i64,
    ) -> StorageResult<()> {
        self.conn.execute(
            r#"
            INSERT INTO sticker_catalog_cache (id, catalog_json, updated_at)
            VALUES (1, ?1, ?2)
            ON CONFLICT(id) DO UPDATE SET
                catalog_json = excluded.catalog_json,
                updated_at = excluded.updated_at
            "#,
            params![catalog_json, updated_at],
        )?;
        Ok(())
    }

    pub fn get_sticker_catalog_cache(&self) -> StorageResult<Option<(String, i64)>> {
        self.conn
            .query_row(
                "SELECT catalog_json, updated_at FROM sticker_catalog_cache WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn unread_chats_summary(&self) -> StorageResult<UnreadChatsSummary> {
        let (total, unmuted): (i64, i64) = self.conn.query_row(
            r#"
            SELECT
                COUNT(*),
                COALESCE(SUM(CASE WHEN is_muted = 0 THEN 1 ELSE 0 END), 0)
            FROM chats
            WHERE is_archived = 0 AND unread_count > 0
            "#,
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(UnreadChatsSummary {
            total_unread_chats: total.max(0) as usize,
            unmuted_unread_chats: unmuted.max(0) as usize,
        })
    }
}

pub fn chat_matches_folder(chat: &ChatRecord, folder: &ChatFolderRecord) -> bool {
    if folder.excluded_chat_ids.contains(&chat.chat_id) {
        return false;
    }
    // Official tdesktop rule (data_chat_filters.cpp): explicitly included/pinned peers
    // always belong to the folder even if archived, muted, or already read.
    if folder.included_chat_ids.contains(&chat.chat_id) {
        return true;
    }
    if folder.exclude_archived && chat.is_archived {
        return false;
    }
    if folder.exclude_muted && chat.is_muted {
        return false;
    }
    if folder.exclude_read && chat.unread_count <= 0 {
        return false;
    }
    match chat.chat_type {
        ChatType::Private => {
            if chat.is_bot {
                return folder.include_bots;
            }
            if folder.include_contacts || folder.include_non_contacts {
                (chat.is_contact && folder.include_contacts)
                    || (!chat.is_contact && folder.include_non_contacts)
            } else {
                folder.include_private
            }
        }
        ChatType::Group | ChatType::Supergroup => folder.include_groups,
        ChatType::Channel => folder.include_channels,
    }
}

fn resolve_folder_tags(chat: &ChatRecord, folders: &[ChatFolderRecord], stored_tags: Vec<String>) -> Vec<String> {
    if folders.is_empty() {
        return stored_tags;
    }
    folders
        .iter()
        .filter(|f| chat_matches_folder(chat, f))
        .map(|f| f.title.clone())
        .take(3)
        .collect()
}

fn infer_mime_for_kind(kind: MediaKind, original_name: Option<&str>) -> &'static str {
    if let Some(name) = original_name {
        let low = name.to_ascii_lowercase();
        if low.ends_with(".tgs") {
            return "application/x-tgsticker";
        }
        if low.ends_with(".webm") {
            return "video/webm";
        }
        if low.ends_with(".webp") {
            return "image/webp";
        }
        if low.ends_with(".png") {
            return "image/png";
        }
        if low.ends_with(".mp3") {
            return "audio/mpeg";
        }
        if low.ends_with(".m4a") {
            return "audio/mp4";
        }
        if low.ends_with(".wav") {
            return "audio/wav";
        }
        if low.ends_with(".ogg") {
            return "audio/ogg";
        }
    }
    match kind {
        MediaKind::Photo => "image/jpeg",
        MediaKind::Video | MediaKind::RoundVideo | MediaKind::Gif => "video/mp4",
        MediaKind::Voice => "audio/ogg",
        MediaKind::Audio => "audio/mpeg",
        MediaKind::Sticker => "image/webp",
        _ => "application/octet-stream",
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredPeerStatusMeta {
    #[serde(default, skip_serializing_if = "is_false")]
    is_online: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_seen_text: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    is_verified: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    is_premium: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    emoji_status_doc_id_str: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile_backdrop: Option<ProfileBackdropInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read_outbox_max_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status_was_online_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status_online_expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredMessageMediaMeta {
    #[serde(default, skip_serializing_if = "is_false")]
    has_media_spoiler: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    voice_waveform: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    web_page: Option<WebPagePreviewRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document_id_str: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    service_action: Option<ServiceActionRecord>,
}

fn map_message_row(row: &Row<'_>, base_col: usize) -> rusqlite::Result<MessageRecord> {
    let is_outgoing_num: i32 = row.get(base_col + 8)?;
    let is_deleted_num: i32 = row.get(base_col + 9)?;
    let has_media_num: i32 = row.get(base_col + 11)?;
    let media_kind_str: Option<String> = row.get(base_col + 12)?;
    let media_file_name: Option<String> = row.get(base_col + 13)?;
    let media_duration_secs: Option<i32> = row.get(base_col + 14)?;
    let media_size_bytes: Option<i64> = row.get(base_col + 15)?;
    let reactions_json: String = row.get(base_col + 16).unwrap_or_else(|_| "[]".to_string());
    let mut reactions: Vec<MessageReactionRecord> =
        serde_json::from_str(&reactions_json).unwrap_or_default();
    for r in &mut reactions {
        if let Some(cid) = r.custom_emoji_id {
            if r.custom_emoji_id_str.is_none() {
                r.custom_emoji_id_str = Some(cid.to_string());
            }
            if r.custom_emoji_url.is_none() {
                r.custom_emoji_url = Some(format!("/api/documents/{cid}"));
            }
        }
    }
    let fwd_from_name: Option<String> = row.get(base_col + 17).unwrap_or(None);
    let fwd_from_chat_id: Option<i64> = row.get(base_col + 18).unwrap_or(None);
    let fwd_from_msg_id: Option<i64> = row.get(base_col + 19).unwrap_or(None);
    let grouped_id: Option<i64> = row.get(base_col + 20).unwrap_or(None);
    let mut grouped_id_str: Option<String> = row.get(base_col + 21).unwrap_or(None);
    if grouped_id_str.is_none() {
        grouped_id_str = grouped_id.map(|id| id.to_string());
    }
    let views: Option<i32> = row.get(base_col + 22).unwrap_or(None);
    let forwards: Option<i32> = row.get(base_col + 23).unwrap_or(None);
    let post_author: Option<String> = row.get(base_col + 24).unwrap_or(None);
    let media_width: Option<i32> = row.get(base_col + 25).unwrap_or(None);
    let media_height: Option<i32> = row.get(base_col + 26).unwrap_or(None);
    let entities_json: String = row.get(base_col + 27).unwrap_or_else(|_| "[]".to_string());
    let entities: Vec<MessageEntityRecord> = serde_json::from_str(&entities_json).unwrap_or_default();
    let media_meta_json: String = row.get(base_col + 28).unwrap_or_else(|_| "{}".to_string());
    let media_meta: StoredMessageMediaMeta =
        serde_json::from_str(&media_meta_json).unwrap_or_default();
    let media_unread_num: i32 = row.get(base_col + 29).unwrap_or(0);

    Ok(MessageRecord {
        chat_id: row.get(base_col)?,
        message_id: row.get(base_col + 1)?,
        sender_id: row.get(base_col + 2)?,
        sender_name: row.get(base_col + 3)?,
        text: row.get(base_col + 4)?,
        reply_to_msg_id: row.get(base_col + 5)?,
        sent_at: row.get(base_col + 6)?,
        edited_at: row.get(base_col + 7)?,
        is_outgoing: is_outgoing_num != 0,
        is_deleted: is_deleted_num != 0,
        deleted_at: row.get(base_col + 10)?,
        has_media: has_media_num != 0,
        media_kind: media_kind_str.map(|s| MediaKind::from_str_lossy(&s)),
        media_file_name,
        media_duration_secs,
        media_size_bytes,
        reactions,
        fwd_from_name,
        fwd_from_chat_id,
        fwd_from_msg_id,
        grouped_id,
        grouped_id_str,
        views,
        forwards,
        post_author,
        media_width,
        media_height,
        entities,
        has_media_spoiler: media_meta.has_media_spoiler,
        voice_waveform: media_meta.voice_waveform,
        web_page: media_meta.web_page,
        document_id_str: media_meta.document_id_str,
        service_action: media_meta.service_action,
        media_unread: media_unread_num != 0,
    })
}

fn format_last_message_preview(
    text: &str,
    has_media: bool,
    media_kind: Option<MediaKind>,
) -> Option<String> {
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }
    if has_media || media_kind.is_some() {
        match media_kind {
            Some(MediaKind::Photo) => Some("Фотография".to_string()),
            Some(MediaKind::Video) => Some("Видео".to_string()),
            Some(MediaKind::RoundVideo) => Some("Видеосообщение".to_string()),
            Some(MediaKind::Voice) => Some("Голосовое сообщение".to_string()),
            Some(MediaKind::Audio) => Some("Аудио".to_string()),
            Some(MediaKind::Sticker) => Some("Стикер".to_string()),
            Some(MediaKind::Gif) => Some("GIF".to_string()),
            Some(MediaKind::Document) => Some("Файл".to_string()),
            _ => Some("Медиа".to_string()),
        }
    } else {
        None
    }
}

fn map_chat_row(row: &Row<'_>) -> rusqlite::Result<(ChatRecord, Vec<String>)> {
    let chat_type_str: String = row.get(1)?;
    let is_pinned_num: i32 = row.get(7)?;
    let is_archived_num: i32 = row.get(8)?;
    let is_muted_num: i32 = row.get(9)?;
    let stored_sender: Option<String> = row.get(10)?;
    let folder_tags_json: String = row.get(11)?;

    let text_opt: Option<String> = row.get(12)?;
    let msg_sent_at: Option<i64> = row.get(13)?;
    let is_outgoing_num: Option<i32> = row.get(14)?;
    let has_media_num: Option<i32> = row.get(15)?;
    let media_kind_str: Option<String> = row.get(16)?;
    let msg_sender: Option<String> = row.get(17)?;
    let is_bot_num: i32 = row.get(18).unwrap_or(0);
    let is_contact_num: i32 = row.get(19).unwrap_or(0);
    let scroll_anchor_id: Option<i64> = row.get(20).unwrap_or(None);
    let scroll_offset_px: i32 = row.get(21).unwrap_or(0);
    let scroll_at_bottom_num: Option<i32> = row.get(22).unwrap_or(None);
    let scroll_at_bottom = scroll_at_bottom_num.map(|n| n != 0);
    let participants_count: Option<i32> = row.get(23).unwrap_or(None);
    let can_send_num: i32 = row.get(24).unwrap_or(1);
    let photo_id: Option<i64> = row.get(25).unwrap_or(None);
    let stripped_thumb_blob: Option<Vec<u8>> = row.get(26).unwrap_or(None);
    let peer_status_raw: String = row.get(27).unwrap_or_else(|_| "{}".to_string());
    let peer_status: StoredPeerStatusMeta =
        serde_json::from_str(&peer_status_raw).unwrap_or_default();
    let read_inbox_max_id: Option<i64> = row.get(28).unwrap_or(None);
    let avatar_stripped_thumb = stripped_thumb_blob.and_then(|bytes| {
        if bytes.starts_with(b"data:") {
            String::from_utf8(bytes).ok()
        } else {
            tg_core::stripped_thumb_to_data_uri(&bytes)
        }
    });

    let has_media = has_media_num.unwrap_or(0) != 0;
    let media_kind = media_kind_str.map(|s| MediaKind::from_str_lossy(&s));
    let preview = format_last_message_preview(text_opt.as_deref().unwrap_or(""), has_media, media_kind);
    let last_message_outgoing = is_outgoing_num.unwrap_or(0) != 0;
    let last_message_sender = if last_message_outgoing {
        stored_sender
    } else {
        msg_sender
            .filter(|s| !s.trim().is_empty())
            .or(stored_sender)
    };
    let stored_tags: Vec<String> = serde_json::from_str(&folder_tags_json).unwrap_or_default();

    let chat_id: i64 = row.get(0)?;
    let is_service_peer = matches!(chat_id, 777000 | 42777 | 333000);
    let rec = ChatRecord {
        chat_id,
        chat_type: ChatType::from_str_lossy(&chat_type_str),
        title: row.get(2)?,
        username: row.get(3)?,
        unread_count: row.get(4)?,
        last_message_id: row.get(5)?,
        updated_at: row.get(6)?,
        last_message_preview: preview,
        last_message_date: msg_sent_at,
        last_message_outgoing,
        is_pinned: is_pinned_num != 0,
        is_archived: is_archived_num != 0,
        is_muted: is_muted_num != 0,
        last_message_sender,
        folder_tags: Vec::new(),
        is_bot: is_bot_num != 0,
        is_contact: is_contact_num != 0,
        participants_count,
        can_send_messages: can_send_num != 0,
        scroll_anchor_id,
        scroll_offset_px,
        scroll_at_bottom,
        photo_id,
        photo_id_str: photo_id.map(|id| id.to_string()),
        avatar_stripped_thumb,
        is_online: if is_service_peer || is_bot_num != 0 {
            false
        } else {
            peer_status.is_online
        },
        last_seen_text: if is_service_peer {
            Some("служебные уведомления".to_string())
        } else {
            peer_status.last_seen_text
        },
        is_verified: peer_status.is_verified,
        is_premium: peer_status.is_premium,
        emoji_status_doc_id_str: peer_status.emoji_status_doc_id_str,
        profile_backdrop: peer_status.profile_backdrop,
        read_outbox_max_id: peer_status.read_outbox_max_id,
        read_inbox_max_id,
        is_member: Some(true),
        status_was_online_at: if is_service_peer {
            None
        } else {
            peer_status.status_was_online_at
        },
        status_online_expires_at: if is_service_peer {
            None
        } else {
            peer_status.status_online_expires_at
        },
    };
    Ok((rec, stored_tags))
}

impl Vault {
    pub fn list_chats(&self, limit: usize) -> StorageResult<Vec<ChatRecord>> {
        let folders = self.list_folders().unwrap_or_default();
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT c.chat_id, c.chat_type, c.title, c.username, c.unread_count, c.last_message_id, c.updated_at,
                   c.is_pinned, c.is_archived, c.is_muted, c.last_message_sender, c.folder_tags_json,
                   m.text, m.sent_at, m.is_outgoing, m.has_media, m.media_kind, m.sender_name,
                   c.is_bot, c.is_contact,
                   s.anchor_message_id, CAST(COALESCE(s.anchor_offset_px, 0) AS INTEGER), s.at_bottom,
                   c.participants_count, c.can_send_messages,
                   COALESCE(p.photo_id, c.photo_id), COALESCE(p.stripped_thumb, c.stripped_thumb),
                   COALESCE(c.peer_status_json, '{}'), c.read_inbox_max_id
            FROM chats c
            LEFT JOIN messages m ON m.chat_id = c.chat_id AND m.message_id = (
                SELECT m2.message_id FROM messages m2
                WHERE m2.chat_id = c.chat_id
                ORDER BY m2.sent_at DESC, m2.message_id DESC
                LIMIT 1
            )
            LEFT JOIN chat_scroll_state s ON s.chat_id = c.chat_id
            LEFT JOIN peer_photos p ON p.peer_id = c.chat_id
            ORDER BY c.is_pinned DESC, c.updated_at DESC
            LIMIT ?1
            "#,
        )?;

        let rows = stmt.query_map(params![limit as i64], map_chat_row)?;

        let mut chats = Vec::new();
        for r in rows {
            let (mut chat, stored_tags) = r?;
            chat.folder_tags = resolve_folder_tags(&chat, &folders, stored_tags);
            chats.push(chat);
        }
        Ok(chats)
    }

    pub fn get_chat(&self, chat_id: i64) -> StorageResult<Option<ChatRecord>> {
        let folders = self.list_folders().unwrap_or_default();
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT c.chat_id, c.chat_type, c.title, c.username, c.unread_count, c.last_message_id, c.updated_at,
                   c.is_pinned, c.is_archived, c.is_muted, c.last_message_sender, c.folder_tags_json,
                   m.text, m.sent_at, m.is_outgoing, m.has_media, m.media_kind, m.sender_name,
                   c.is_bot, c.is_contact,
                   s.anchor_message_id, CAST(COALESCE(s.anchor_offset_px, 0) AS INTEGER), s.at_bottom,
                   c.participants_count, c.can_send_messages,
                   COALESCE(p.photo_id, c.photo_id), COALESCE(p.stripped_thumb, c.stripped_thumb),
                   COALESCE(c.peer_status_json, '{}'), c.read_inbox_max_id
            FROM chats c
            LEFT JOIN messages m ON m.chat_id = c.chat_id AND m.message_id = (
                SELECT m2.message_id FROM messages m2
                WHERE m2.chat_id = c.chat_id
                ORDER BY m2.sent_at DESC, m2.message_id DESC
                LIMIT 1
            )
            LEFT JOIN chat_scroll_state s ON s.chat_id = c.chat_id
            LEFT JOIN peer_photos p ON p.peer_id = c.chat_id
            WHERE c.chat_id = ?1
            "#,
        )?;

        let row_opt = stmt.query_row(params![chat_id], map_chat_row).optional()?;
        Ok(row_opt.map(|(mut chat, stored_tags)| {
            chat.folder_tags = resolve_folder_tags(&chat, &folders, stored_tags);
            chat
        }))
    }

    pub fn list_local_call_logs(&self, missed_only: bool, limit: usize) -> StorageResult<Vec<CallLogRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.is_outgoing, m.sent_at, COALESCE(m.media_meta_json, '{}'),
                   COALESCE(c.title, ''), c.username
            FROM messages m
            LEFT JOIN chats c ON c.chat_id = m.chat_id
            WHERE m.media_meta_json LIKE '%"phone_call"%'
            ORDER BY m.sent_at DESC
            LIMIT ?1
            "#,
        )?;
        let rows = stmt.query_map(params![(limit.max(1) * 3) as i64], |row| {
            let chat_id: i64 = row.get(0)?;
            let message_id: i64 = row.get(1)?;
            let is_out_num: i32 = row.get(2)?;
            let sent_at: i64 = row.get(3)?;
            let meta_raw: String = row.get(4)?;
            let title: String = row.get(5)?;
            let username: Option<String> = row.get(6)?;
            Ok((chat_id, message_id, is_out_num != 0, sent_at, meta_raw, title, username))
        })?;
        let mut out = Vec::new();
        for item in rows {
            let (chat_id, message_id, is_outgoing, sent_at, meta_raw, title, username) = item?;
            let meta: StoredMessageMediaMeta = serde_json::from_str(&meta_raw).unwrap_or_default();
            if let Some(sa) = meta.service_action {
                if sa.kind == "phone_call" {
                    if missed_only && !sa.is_missed {
                        continue;
                    }
                    let cid = sa.call_id.unwrap_or(message_id);
                    out.push(CallLogRecord {
                        call_id: cid,
                        call_id_str: cid.to_string(),
                        chat_id,
                        message_id,
                        peer_title: if title.trim().is_empty() {
                            format!("Пользователь #{chat_id}")
                        } else {
                            title
                        },
                        peer_username: username,
                        is_outgoing,
                        is_video: sa.is_video,
                        missed: sa.is_missed,
                        duration_secs: sa.duration_secs,
                        timestamp: sent_at,
                    });
                    if out.len() >= limit {
                        break;
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn save_message(&mut self, msg: &MessageRecord) -> StorageResult<()> {
        let tx = self.conn.transaction()?;
        let reactions_json =
            serde_json::to_string(&msg.reactions).unwrap_or_else(|_| "[]".to_string());
        let entities_json =
            serde_json::to_string(&msg.entities).unwrap_or_else(|_| "[]".to_string());
        let media_meta = StoredMessageMediaMeta {
            has_media_spoiler: msg.has_media_spoiler,
            voice_waveform: msg.voice_waveform.clone(),
            web_page: msg.web_page.clone(),
            document_id_str: msg.document_id_str.clone(),
            service_action: msg.service_action.clone(),
        };
        let media_meta_json =
            serde_json::to_string(&media_meta).unwrap_or_else(|_| "{}".to_string());
        let grouped_str = msg
            .grouped_id_str
            .clone()
            .or_else(|| msg.grouped_id.map(|id| id.to_string()));

        tx.execute(
            r#"
            INSERT INTO messages
                (chat_id, message_id, sender_id, sender_name, text, reply_to_msg_id,
                 sent_at, edited_at, is_outgoing, is_deleted, deleted_at, has_media,
                 media_kind, media_file_name, media_duration_secs, media_size_bytes, reactions_json,
                 fwd_from_name, fwd_from_chat_id, fwd_from_msg_id,
                 grouped_id, grouped_id_str, views, forwards, post_author, media_width, media_height, entities_json, media_meta_json, media_unread)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                    ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)
            ON CONFLICT(chat_id, message_id) DO UPDATE SET
                sender_id = COALESCE(excluded.sender_id, messages.sender_id),
                sender_name = COALESCE(excluded.sender_name, messages.sender_name),
                text = CASE WHEN messages.is_deleted = 1 THEN messages.text ELSE excluded.text END,
                reply_to_msg_id = COALESCE(excluded.reply_to_msg_id, messages.reply_to_msg_id),
                sent_at = excluded.sent_at,
                edited_at = CASE
                    WHEN messages.is_deleted = 1 THEN messages.edited_at
                    ELSE COALESCE(excluded.edited_at, messages.edited_at)
                END,
                is_outgoing = excluded.is_outgoing,
                is_deleted = CASE WHEN messages.is_deleted = 1 THEN 1 ELSE excluded.is_deleted END,
                deleted_at = COALESCE(messages.deleted_at, excluded.deleted_at),
                has_media = CASE WHEN excluded.has_media = 1 OR messages.has_media = 1 THEN 1 ELSE 0 END,
                media_kind = CASE
                    WHEN excluded.media_kind IS NOT NULL AND excluded.media_kind != 'other' THEN excluded.media_kind
                    ELSE COALESCE(messages.media_kind, excluded.media_kind)
                END,
                media_file_name = COALESCE(excluded.media_file_name, messages.media_file_name),
                media_duration_secs = COALESCE(excluded.media_duration_secs, messages.media_duration_secs),
                media_size_bytes = COALESCE(excluded.media_size_bytes, messages.media_size_bytes),
                reactions_json = excluded.reactions_json,
                fwd_from_name = COALESCE(excluded.fwd_from_name, messages.fwd_from_name),
                fwd_from_chat_id = COALESCE(excluded.fwd_from_chat_id, messages.fwd_from_chat_id),
                fwd_from_msg_id = COALESCE(excluded.fwd_from_msg_id, messages.fwd_from_msg_id),
                grouped_id = COALESCE(excluded.grouped_id, messages.grouped_id),
                grouped_id_str = COALESCE(excluded.grouped_id_str, messages.grouped_id_str),
                views = COALESCE(excluded.views, messages.views),
                forwards = COALESCE(excluded.forwards, messages.forwards),
                post_author = COALESCE(excluded.post_author, messages.post_author),
                media_width = COALESCE(excluded.media_width, messages.media_width),
                media_height = COALESCE(excluded.media_height, messages.media_height),
                entities_json = CASE
                    WHEN messages.is_deleted = 1 THEN messages.entities_json
                    ELSE excluded.entities_json
                END,
                media_meta_json = CASE
                    WHEN excluded.media_meta_json != '{}' THEN excluded.media_meta_json
                    ELSE messages.media_meta_json
                END,
                media_unread = CASE
                    WHEN excluded.media_unread = 0 THEN 0
                    ELSE messages.media_unread
                END
            "#,
            params![
                msg.chat_id,
                msg.message_id,
                msg.sender_id,
                msg.sender_name,
                msg.text,
                msg.reply_to_msg_id,
                msg.sent_at,
                msg.edited_at,
                msg.is_outgoing as i32,
                msg.is_deleted as i32,
                msg.deleted_at,
                msg.has_media as i32,
                msg.media_kind.as_ref().map(|k| k.as_str()),
                msg.media_file_name,
                msg.media_duration_secs,
                msg.media_size_bytes,
                reactions_json,
                msg.fwd_from_name,
                msg.fwd_from_chat_id,
                msg.fwd_from_msg_id,
                msg.grouped_id,
                grouped_str,
                msg.views,
                msg.forwards,
                msg.post_author,
                msg.media_width,
                msg.media_height,
                entities_json,
                media_meta_json,
                msg.media_unread as i32,
            ],
        )?;

        tx.execute(
            r#"
            UPDATE chats
            SET last_message_id = CASE
                    WHEN updated_at <= ?2 THEN ?3
                    ELSE COALESCE(last_message_id, ?3)
                END,
                last_message_sender = CASE
                    WHEN updated_at <= ?2 AND ?4 IS NOT NULL THEN ?4
                    ELSE last_message_sender
                END,
                updated_at = MAX(updated_at, ?2)
            WHERE chat_id = ?1
            "#,
            params![msg.chat_id, msg.sent_at, msg.message_id, msg.sender_name],
        )?;

        // Reindex is_edit = 0 in messages_fts via O(log N) rowid lookup (skips unchanged body)
        let existing_fts: Option<(i64, String)> = tx
            .query_row(
                r#"
                SELECT fmap.fts_rowid, m.text
                FROM messages m
                LEFT JOIN messages_fts_map fmap
                  ON fmap.chat_id = m.chat_id AND fmap.message_id = m.message_id
                WHERE m.chat_id = ?1 AND m.message_id = ?2
                "#,
                params![msg.chat_id, msg.message_id],
                |row| Ok((row.get::<_, Option<i64>>(0)?.unwrap_or(0), row.get::<_, String>(1)?)),
            )
            .optional()?;

        if let Some((old_rowid, final_text)) = existing_fts {
            if old_rowid > 0 {
                let fts_matches: bool = tx
                    .query_row(
                        "SELECT body = ?2 FROM messages_fts WHERE rowid = ?1",
                        params![old_rowid, &final_text],
                        |r| r.get(0),
                    )
                    .unwrap_or(false);
                if !fts_matches {
                    tx.execute("DELETE FROM messages_fts WHERE rowid = ?1", params![old_rowid])?;
                    tx.execute(
                        "INSERT INTO messages_fts (chat_id, message_id, is_edit, body) VALUES (?1, ?2, 0, ?3)",
                        params![msg.chat_id, msg.message_id, final_text],
                    )?;
                    let new_rowid = tx.last_insert_rowid();
                    tx.execute(
                        "INSERT OR REPLACE INTO messages_fts_map (chat_id, message_id, fts_rowid) VALUES (?1, ?2, ?3)",
                        params![msg.chat_id, msg.message_id, new_rowid],
                    )?;
                }
            } else {
                tx.execute(
                    "INSERT INTO messages_fts (chat_id, message_id, is_edit, body) VALUES (?1, ?2, 0, ?3)",
                    params![msg.chat_id, msg.message_id, final_text],
                )?;
                let new_rowid = tx.last_insert_rowid();
                tx.execute(
                    "INSERT OR REPLACE INTO messages_fts_map (chat_id, message_id, fts_rowid) VALUES (?1, ?2, ?3)",
                    params![msg.chat_id, msg.message_id, new_rowid],
                )?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// Saves a batch of messages inside ONE single SQLite transaction (100x faster than per-message autocommit).
    pub fn save_messages_batch(&mut self, msgs: &[MessageRecord]) -> StorageResult<usize> {
        if msgs.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut insert_stmt = tx.prepare_cached(
            r#"
            INSERT INTO messages
                (chat_id, message_id, sender_id, sender_name, text, reply_to_msg_id,
                 sent_at, edited_at, is_outgoing, is_deleted, deleted_at, has_media,
                 media_kind, media_file_name, media_duration_secs, media_size_bytes, reactions_json,
                 fwd_from_name, fwd_from_chat_id, fwd_from_msg_id,
                 grouped_id, grouped_id_str, views, forwards, post_author, media_width, media_height, entities_json, media_meta_json, media_unread)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                    ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)
            ON CONFLICT(chat_id, message_id) DO UPDATE SET
                sender_id = COALESCE(excluded.sender_id, messages.sender_id),
                sender_name = COALESCE(excluded.sender_name, messages.sender_name),
                text = CASE WHEN messages.is_deleted = 1 THEN messages.text ELSE excluded.text END,
                reply_to_msg_id = COALESCE(excluded.reply_to_msg_id, messages.reply_to_msg_id),
                sent_at = excluded.sent_at,
                edited_at = CASE
                    WHEN messages.is_deleted = 1 THEN messages.edited_at
                    ELSE COALESCE(excluded.edited_at, messages.edited_at)
                END,
                is_outgoing = excluded.is_outgoing,
                is_deleted = CASE WHEN messages.is_deleted = 1 THEN 1 ELSE excluded.is_deleted END,
                deleted_at = COALESCE(messages.deleted_at, excluded.deleted_at),
                has_media = CASE WHEN excluded.has_media = 1 OR messages.has_media = 1 THEN 1 ELSE 0 END,
                media_kind = CASE
                    WHEN excluded.media_kind IS NOT NULL AND excluded.media_kind != 'other' THEN excluded.media_kind
                    ELSE COALESCE(messages.media_kind, excluded.media_kind)
                END,
                media_file_name = COALESCE(excluded.media_file_name, messages.media_file_name),
                media_duration_secs = COALESCE(excluded.media_duration_secs, messages.media_duration_secs),
                media_size_bytes = COALESCE(excluded.media_size_bytes, messages.media_size_bytes),
                reactions_json = excluded.reactions_json,
                fwd_from_name = COALESCE(excluded.fwd_from_name, messages.fwd_from_name),
                fwd_from_chat_id = COALESCE(excluded.fwd_from_chat_id, messages.fwd_from_chat_id),
                fwd_from_msg_id = COALESCE(excluded.fwd_from_msg_id, messages.fwd_from_msg_id),
                grouped_id = COALESCE(excluded.grouped_id, messages.grouped_id),
                grouped_id_str = COALESCE(excluded.grouped_id_str, messages.grouped_id_str),
                views = COALESCE(excluded.views, messages.views),
                forwards = COALESCE(excluded.forwards, messages.forwards),
                post_author = COALESCE(excluded.post_author, messages.post_author),
                media_width = COALESCE(excluded.media_width, messages.media_width),
                media_height = COALESCE(excluded.media_height, messages.media_height),
                entities_json = CASE
                    WHEN messages.is_deleted = 1 THEN messages.entities_json
                    ELSE excluded.entities_json
                END,
                media_meta_json = CASE
                    WHEN excluded.media_meta_json != '{}' THEN excluded.media_meta_json
                    ELSE messages.media_meta_json
                END,
                media_unread = CASE
                    WHEN excluded.media_unread = 0 THEN 0
                    ELSE messages.media_unread
                END
            "#,
        )?;
        let mut lookup_fts_stmt = tx.prepare_cached(
            r#"
            SELECT fmap.fts_rowid, m.text, f.body
            FROM messages m
            LEFT JOIN messages_fts_map fmap
              ON fmap.chat_id = m.chat_id AND fmap.message_id = m.message_id
            LEFT JOIN messages_fts f
              ON f.rowid = fmap.fts_rowid
            WHERE m.chat_id = ?1 AND m.message_id = ?2
            "#,
        )?;
        let mut del_fts_stmt = tx.prepare_cached("DELETE FROM messages_fts WHERE rowid = ?1")?;
        let mut ins_fts_stmt = tx.prepare_cached(
            "INSERT INTO messages_fts (chat_id, message_id, is_edit, body) VALUES (?1, ?2, 0, ?3)",
        )?;
        let mut upsert_fts_map_stmt = tx.prepare_cached(
            "INSERT OR REPLACE INTO messages_fts_map (chat_id, message_id, fts_rowid) VALUES (?1, ?2, ?3)",
        )?;

        let mut latest_by_chat: std::collections::HashMap<i64, (i64, i64, Option<String>)> =
            std::collections::HashMap::new();

        for msg in msgs {
            let reactions_json =
                serde_json::to_string(&msg.reactions).unwrap_or_else(|_| "[]".to_string());
            let entities_json =
                serde_json::to_string(&msg.entities).unwrap_or_else(|_| "[]".to_string());
            let media_meta = StoredMessageMediaMeta {
                has_media_spoiler: msg.has_media_spoiler,
                voice_waveform: msg.voice_waveform.clone(),
                web_page: msg.web_page.clone(),
                document_id_str: msg.document_id_str.clone(),
                service_action: msg.service_action.clone(),
            };
            let media_meta_json =
                serde_json::to_string(&media_meta).unwrap_or_else(|_| "{}".to_string());
            let grouped_str = msg
                .grouped_id_str
                .clone()
                .or_else(|| msg.grouped_id.map(|id| id.to_string()));

            insert_stmt.execute(params![
                msg.chat_id,
                msg.message_id,
                msg.sender_id,
                msg.sender_name,
                msg.text,
                msg.reply_to_msg_id,
                msg.sent_at,
                msg.edited_at,
                msg.is_outgoing as i32,
                msg.is_deleted as i32,
                msg.deleted_at,
                msg.has_media as i32,
                msg.media_kind.as_ref().map(|k| k.as_str()),
                msg.media_file_name,
                msg.media_duration_secs,
                msg.media_size_bytes,
                reactions_json,
                msg.fwd_from_name,
                msg.fwd_from_chat_id,
                msg.fwd_from_msg_id,
                msg.grouped_id,
                grouped_str,
                msg.views,
                msg.forwards,
                msg.post_author,
                msg.media_width,
                msg.media_height,
                entities_json,
                media_meta_json,
                msg.media_unread as i32,
            ])?;

            let fts_info: Option<(Option<i64>, String, Option<String>)> = lookup_fts_stmt
                .query_row(params![msg.chat_id, msg.message_id], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })
                .optional()?;
            if let Some((old_rowid_opt, final_text, old_body_opt)) = fts_info {
                let already_synced = old_rowid_opt.is_some()
                    && old_body_opt.as_deref() == Some(final_text.as_str());
                if !already_synced {
                    if let Some(old_rowid) = old_rowid_opt {
                        del_fts_stmt.execute(params![old_rowid])?;
                    }
                    ins_fts_stmt.execute(params![msg.chat_id, msg.message_id, final_text])?;
                    let new_rowid = tx.last_insert_rowid();
                    upsert_fts_map_stmt.execute(params![msg.chat_id, msg.message_id, new_rowid])?;
                }
            }

            let entry = latest_by_chat.entry(msg.chat_id).or_insert((
                msg.sent_at,
                msg.message_id,
                msg.sender_name.clone(),
            ));
            if msg.sent_at > entry.0 || (msg.sent_at == entry.0 && msg.message_id > entry.1) {
                *entry = (msg.sent_at, msg.message_id, msg.sender_name.clone());
            }
        }
        drop(insert_stmt);
        drop(lookup_fts_stmt);
        drop(del_fts_stmt);
        drop(ins_fts_stmt);
        drop(upsert_fts_map_stmt);

        for (cid, (sent_at, mid, sender_name)) in latest_by_chat {
            tx.execute(
                r#"
                UPDATE chats
                SET last_message_id = CASE
                        WHEN updated_at <= ?2 THEN ?3
                        ELSE COALESCE(last_message_id, ?3)
                    END,
                    last_message_sender = CASE
                        WHEN updated_at <= ?2 AND ?4 IS NOT NULL THEN ?4
                        ELSE last_message_sender
                    END,
                    updated_at = MAX(updated_at, ?2)
                WHERE chat_id = ?1
                "#,
                params![cid, sent_at, mid, sender_name],
            )?;
        }

        tx.commit()?;
        Ok(msgs.len())
    }

    pub fn get_message(&self, chat_id: i64, message_id: i64) -> StorageResult<Option<MessageRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.sender_id, m.sender_name, m.text, m.reply_to_msg_id,
                   m.sent_at, m.edited_at, m.is_outgoing, m.is_deleted, m.deleted_at, m.has_media,
                   m.media_kind, m.media_file_name, m.media_duration_secs, m.media_size_bytes, m.reactions_json,
                   COALESCE(NULLIF(m.fwd_from_name, ''), fc.title), m.fwd_from_chat_id, m.fwd_from_msg_id,
                   m.grouped_id, m.grouped_id_str, m.views, m.forwards, m.post_author,
                   m.media_width, m.media_height, m.entities_json, m.media_meta_json, m.media_unread
            FROM messages m
            LEFT JOIN chats fc ON fc.chat_id = m.fwd_from_chat_id
            WHERE m.chat_id = ?1 AND m.message_id = ?2
            "#,
        )?;

        stmt.query_row(params![chat_id, message_id], |row| map_message_row(row, 0))
            .optional()
            .map_err(Into::into)
    }

    pub fn list_messages(
        &self,
        chat_id: i64,
        limit: usize,
        offset: usize,
    ) -> StorageResult<Vec<MessageRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.sender_id, m.sender_name, m.text, m.reply_to_msg_id,
                   m.sent_at, m.edited_at, m.is_outgoing, m.is_deleted, m.deleted_at, m.has_media,
                   m.media_kind, m.media_file_name, m.media_duration_secs, m.media_size_bytes, m.reactions_json,
                   COALESCE(NULLIF(m.fwd_from_name, ''), fc.title), m.fwd_from_chat_id, m.fwd_from_msg_id,
                   m.grouped_id, m.grouped_id_str, m.views, m.forwards, m.post_author,
                   m.media_width, m.media_height, m.entities_json, m.media_meta_json, m.media_unread
            FROM messages m
            LEFT JOIN chats fc ON fc.chat_id = m.fwd_from_chat_id
            WHERE m.chat_id = ?1
            ORDER BY m.sent_at DESC, m.message_id DESC
            LIMIT ?2 OFFSET ?3
            "#,
        )?;

        let rows = stmt.query_map(params![chat_id, limit as i64, offset as i64], |row| {
            map_message_row(row, 0)
        })?;

        let mut msgs = Vec::new();
        for r in rows {
            msgs.push(r?);
        }
        Ok(msgs)
    }

    pub fn list_all_messages_chronological(
        &self,
        chat_id: i64,
        max_limit: usize,
    ) -> StorageResult<Vec<MessageRecord>> {
        let mut msgs = self.list_messages(chat_id, max_limit.clamp(1, 50_000), 0)?;
        msgs.sort_by(|a, b| a.sent_at.cmp(&b.sent_at).then(a.message_id.cmp(&b.message_id)));
        Ok(msgs)
    }

    pub fn list_messages_before(
        &self,
        chat_id: i64,
        before_message_id: Option<i64>,
        limit: usize,
    ) -> StorageResult<Vec<MessageRecord>> {
        let Some(before_id) = before_message_id else {
            return self.list_messages(chat_id, limit, 0);
        };

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.sender_id, m.sender_name, m.text, m.reply_to_msg_id,
                   m.sent_at, m.edited_at, m.is_outgoing, m.is_deleted, m.deleted_at, m.has_media,
                   m.media_kind, m.media_file_name, m.media_duration_secs, m.media_size_bytes, m.reactions_json,
                   COALESCE(NULLIF(m.fwd_from_name, ''), fc.title), m.fwd_from_chat_id, m.fwd_from_msg_id,
                   m.grouped_id, m.grouped_id_str, m.views, m.forwards, m.post_author,
                   m.media_width, m.media_height, m.entities_json, m.media_meta_json, m.media_unread
            FROM messages m
            LEFT JOIN chats fc ON fc.chat_id = m.fwd_from_chat_id
            WHERE m.chat_id = ?1 AND m.message_id < ?2
            ORDER BY m.message_id DESC
            LIMIT ?3
            "#,
        )?;

        let rows = stmt.query_map(params![chat_id, before_id, limit as i64], |row| {
            map_message_row(row, 0)
        })?;

        let mut msgs = Vec::new();
        for r in rows {
            msgs.push(r?);
        }
        Ok(msgs)
    }

    pub fn list_messages_after(
        &self,
        chat_id: i64,
        after_message_id: i64,
        limit: usize,
    ) -> StorageResult<Vec<MessageRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.sender_id, m.sender_name, m.text, m.reply_to_msg_id,
                   m.sent_at, m.edited_at, m.is_outgoing, m.is_deleted, m.deleted_at, m.has_media,
                   m.media_kind, m.media_file_name, m.media_duration_secs, m.media_size_bytes, m.reactions_json,
                   COALESCE(NULLIF(m.fwd_from_name, ''), fc.title), m.fwd_from_chat_id, m.fwd_from_msg_id,
                   m.grouped_id, m.grouped_id_str, m.views, m.forwards, m.post_author,
                   m.media_width, m.media_height, m.entities_json, m.media_meta_json, m.media_unread
            FROM messages m
            LEFT JOIN chats fc ON fc.chat_id = m.fwd_from_chat_id
            WHERE m.chat_id = ?1 AND m.message_id > ?2
            ORDER BY m.message_id ASC
            LIMIT ?3
            "#,
        )?;

        let rows = stmt.query_map(params![chat_id, after_message_id, limit as i64], |row| {
            map_message_row(row, 0)
        })?;

        let mut msgs = Vec::new();
        for r in rows {
            msgs.push(r?);
        }
        Ok(msgs)
    }

    pub fn list_messages_around(
        &self,
        chat_id: i64,
        anchor_message_id: i64,
        before_count: usize,
        after_count: usize,
    ) -> StorageResult<(Vec<MessageRecord>, bool, bool)> {
        let older_limit = before_count.saturating_add(1) as i64;
        let newer_limit = after_count.saturating_add(1) as i64;

        let mut older_stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.sender_id, m.sender_name, m.text, m.reply_to_msg_id,
                   m.sent_at, m.edited_at, m.is_outgoing, m.is_deleted, m.deleted_at, m.has_media,
                   m.media_kind, m.media_file_name, m.media_duration_secs, m.media_size_bytes, m.reactions_json,
                   COALESCE(NULLIF(m.fwd_from_name, ''), fc.title), m.fwd_from_chat_id, m.fwd_from_msg_id,
                   m.grouped_id, m.grouped_id_str, m.views, m.forwards, m.post_author,
                   m.media_width, m.media_height, m.entities_json, m.media_meta_json, m.media_unread
            FROM messages m
            LEFT JOIN chats fc ON fc.chat_id = m.fwd_from_chat_id
            WHERE m.chat_id = ?1 AND m.message_id <= ?2
            ORDER BY m.message_id DESC
            LIMIT ?3
            "#,
        )?;
        let older_rows = older_stmt.query_map(params![chat_id, anchor_message_id, older_limit], |row| {
            map_message_row(row, 0)
        })?;
        let mut older = Vec::new();
        for r in older_rows {
            older.push(r?);
        }
        let has_more_older = older.len() > before_count;
        if has_more_older {
            older.truncate(before_count);
        }

        let mut newer = self.list_messages_after(chat_id, anchor_message_id, newer_limit as usize)?;
        let has_more_newer = newer.len() > after_count;
        if has_more_newer {
            newer.truncate(after_count);
        }

        older.extend(newer);
        older.sort_by(|a, b| a.sent_at.cmp(&b.sent_at).then(a.message_id.cmp(&b.message_id)));
        Ok((older, has_more_older, has_more_newer))
    }

    pub fn save_chat_scroll_state(
        &self,
        chat_id: i64,
        anchor_message_id: Option<i64>,
        anchor_offset_px: f64,
        at_bottom: bool,
        updated_at: i64,
    ) -> StorageResult<ChatScrollState> {
        let effective_anchor = if at_bottom { None } else { anchor_message_id };
        let effective_offset = if at_bottom { 0.0 } else { anchor_offset_px };
        self.conn.execute(
            r#"
            INSERT INTO chat_scroll_state (chat_id, anchor_message_id, anchor_offset_px, at_bottom, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(chat_id) DO UPDATE SET
                anchor_message_id = excluded.anchor_message_id,
                anchor_offset_px = excluded.anchor_offset_px,
                at_bottom = excluded.at_bottom,
                updated_at = excluded.updated_at
            "#,
            params![
                chat_id,
                effective_anchor,
                effective_offset,
                if at_bottom { 1i32 } else { 0i32 },
                updated_at
            ],
        )?;
        Ok(ChatScrollState {
            chat_id,
            anchor_message_id: effective_anchor,
            anchor_offset_px: effective_offset,
            at_bottom,
            updated_at,
        })
    }

    pub fn get_chat_scroll_state(&self, chat_id: i64) -> StorageResult<ChatScrollState> {
        let row_opt = self
            .conn
            .query_row(
                "SELECT chat_id, anchor_message_id, anchor_offset_px, at_bottom, updated_at FROM chat_scroll_state WHERE chat_id = ?1",
                params![chat_id],
                |row| {
                    let at_bottom_num: i32 = row.get(3)?;
                    Ok(ChatScrollState {
                        chat_id: row.get(0)?,
                        anchor_message_id: row.get(1)?,
                        anchor_offset_px: row.get(2)?,
                        at_bottom: at_bottom_num != 0,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row_opt.unwrap_or(ChatScrollState {
            chat_id,
            anchor_message_id: None,
            anchor_offset_px: 0.0,
            at_bottom: true,
            updated_at: 0,
        }))
    }

    pub fn update_message_reactions(
        &self,
        chat_id: i64,
        message_id: i64,
        reactions: &[MessageReactionRecord],
    ) -> StorageResult<bool> {
        let reactions_json = serde_json::to_string(reactions)?;
        let count = self.conn.execute(
            "UPDATE messages SET reactions_json = ?1 WHERE chat_id = ?2 AND message_id = ?3",
            params![reactions_json, chat_id, message_id],
        )?;
        Ok(count > 0)
    }

    pub fn update_message_text(
        &mut self,
        chat_id: i64,
        message_id: i64,
        new_text: &str,
        edited_at: i64,
        save_history: bool,
    ) -> StorageResult<bool> {
        let tx = self.conn.transaction()?;

        let old_text_opt: Option<String> = tx
            .query_row(
                "SELECT text FROM messages WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, message_id],
                |row| row.get(0),
            )
            .optional()?;

        let old_text = match old_text_opt {
            Some(t) => t,
            None => return Ok(false),
        };

        if old_text == new_text {
            return Ok(false);
        }

        if save_history {
            // Save old_text in message_edits
            tx.execute(
                "INSERT INTO message_edits (chat_id, message_id, old_text, edited_at) VALUES (?1, ?2, ?3, ?4)",
                params![chat_id, message_id, old_text, edited_at],
            )?;

            // Archive old_text into messages_fts with is_edit = 1
            tx.execute(
                "INSERT INTO messages_fts (chat_id, message_id, is_edit, body) VALUES (?1, ?2, 1, ?3)",
                params![chat_id, message_id, old_text],
            )?;
        }

        // Update messages table with new text and edited_at (never overwrite deleted message)
        let updated = tx.execute(
            "UPDATE messages SET text = ?1, edited_at = ?2 WHERE chat_id = ?3 AND message_id = ?4 AND is_deleted = 0",
            params![new_text, edited_at, chat_id, message_id],
        )?;
        if updated == 0 {
            return Ok(false);
        }

        // Reindex is_edit = 0 in messages_fts via O(log N) rowid lookup
        let old_rowid: Option<i64> = tx
            .query_row(
                "SELECT fts_rowid FROM messages_fts_map WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, message_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(rowid) = old_rowid {
            tx.execute("DELETE FROM messages_fts WHERE rowid = ?1", params![rowid])?;
        } else {
            tx.execute(
                "DELETE FROM messages_fts WHERE chat_id = ?1 AND message_id = ?2 AND is_edit = 0",
                params![chat_id, message_id],
            )?;
        }

        tx.execute(
            "INSERT INTO messages_fts (chat_id, message_id, is_edit, body) VALUES (?1, ?2, 0, ?3)",
            params![chat_id, message_id, new_text],
        )?;
        let new_rowid = tx.last_insert_rowid();
        tx.execute(
            "INSERT OR REPLACE INTO messages_fts_map (chat_id, message_id, fts_rowid) VALUES (?1, ?2, ?3)",
            params![chat_id, message_id, new_rowid],
        )?;

        tx.commit()?;
        Ok(true)
    }

    pub fn update_message_entities(
        &mut self,
        chat_id: i64,
        message_id: i64,
        entities: &[MessageEntityRecord],
    ) -> StorageResult<()> {
        let json = serde_json::to_string(entities).unwrap_or_else(|_| "[]".to_string());
        self.conn.execute(
            "UPDATE messages SET entities_json = ?1 WHERE chat_id = ?2 AND message_id = ?3 AND is_deleted = 0",
            params![json, chat_id, message_id],
        )?;
        Ok(())
    }

    pub fn hard_delete_messages(
        &mut self,
        chat_id: i64,
        message_ids: &[i64],
    ) -> StorageResult<usize> {
        if message_ids.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut removed = 0usize;
        for &mid in message_ids {
            let old_rowid: Option<i64> = tx
                .query_row(
                    "SELECT fts_rowid FROM messages_fts_map WHERE chat_id = ?1 AND message_id = ?2",
                    params![chat_id, mid],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(rowid) = old_rowid {
                tx.execute("DELETE FROM messages_fts WHERE rowid = ?1", params![rowid])?;
            }
            tx.execute(
                "DELETE FROM messages_fts WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, mid],
            )?;
            tx.execute(
                "DELETE FROM messages_fts_map WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, mid],
            )?;
            tx.execute(
                "DELETE FROM message_edits WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, mid],
            )?;
            tx.execute(
                "DELETE FROM media_files WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, mid],
            )?;
            removed += tx.execute(
                "DELETE FROM messages WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, mid],
            )?;
        }
        Self::refresh_chat_last_message_tx(&tx, chat_id)?;
        tx.commit()?;
        Ok(removed)
    }

    fn refresh_chat_last_message_tx(tx: &rusqlite::Transaction<'_>, chat_id: i64) -> StorageResult<()> {
        let latest: Option<(i64, Option<String>, i64)> = tx
            .query_row(
                "SELECT message_id, sender_name, sent_at FROM messages WHERE chat_id = ?1 ORDER BY sent_at DESC, message_id DESC LIMIT 1",
                params![chat_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if let Some((last_id, last_sender, last_at)) = latest {
            tx.execute(
                "UPDATE chats SET last_message_id = ?1, last_message_sender = ?2, updated_at = ?3 WHERE chat_id = ?4",
                params![last_id, last_sender, last_at, chat_id],
            )?;
        } else {
            tx.execute(
                "UPDATE chats SET last_message_id = NULL, last_message_sender = NULL WHERE chat_id = ?1",
                params![chat_id],
            )?;
        }
        Ok(())
    }

    pub fn hard_delete_messages_global(&mut self, message_ids: &[i64]) -> StorageResult<usize> {
        if message_ids.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut removed = 0usize;
        let mut affected_chats = std::collections::HashSet::new();
        for &mid in message_ids {
            let chat_ids: Vec<i64> = {
                let mut stmt = tx.prepare(
                    "SELECT m.chat_id FROM messages m JOIN chats c ON c.chat_id = m.chat_id WHERE m.message_id = ?1 AND c.chat_type IN ('private', 'group')",
                )?;
                let rows = stmt.query_map(params![mid], |r| r.get(0))?;
                rows.filter_map(Result::ok).collect()
            };
            for cid in chat_ids {
                affected_chats.insert(cid);
                let old_rowid: Option<i64> = tx
                    .query_row(
                        "SELECT fts_rowid FROM messages_fts_map WHERE chat_id = ?1 AND message_id = ?2",
                        params![cid, mid],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(rowid) = old_rowid {
                    tx.execute("DELETE FROM messages_fts WHERE rowid = ?1", params![rowid])?;
                }
                tx.execute(
                    "DELETE FROM messages_fts WHERE chat_id = ?1 AND message_id = ?2",
                    params![cid, mid],
                )?;
                tx.execute(
                    "DELETE FROM messages_fts_map WHERE chat_id = ?1 AND message_id = ?2",
                    params![cid, mid],
                )?;
                tx.execute(
                    "DELETE FROM message_edits WHERE chat_id = ?1 AND message_id = ?2",
                    params![cid, mid],
                )?;
                tx.execute(
                    "DELETE FROM media_files WHERE chat_id = ?1 AND message_id = ?2",
                    params![cid, mid],
                )?;
                removed += tx.execute(
                    "DELETE FROM messages WHERE chat_id = ?1 AND message_id = ?2",
                    params![cid, mid],
                )?;
            }
        }
        for cid in affected_chats {
            Self::refresh_chat_last_message_tx(&tx, cid)?;
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn record_message_edit(
        &mut self,
        chat_id: i64,
        message_id: i64,
        new_text: &str,
        edited_at: i64,
    ) -> StorageResult<bool> {
        self.update_message_text(chat_id, message_id, new_text, edited_at, true)
    }

    pub fn get_edit_history(
        &self,
        chat_id: i64,
        message_id: i64,
    ) -> StorageResult<Vec<MessageEditRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT id, chat_id, message_id, old_text, edited_at
            FROM message_edits
            WHERE chat_id = ?1 AND message_id = ?2
            ORDER BY edited_at ASC, id ASC
            "#,
        )?;

        let rows = stmt.query_map(params![chat_id, message_id], |row| {
            Ok(MessageEditRecord {
                id: row.get(0)?,
                chat_id: row.get(1)?,
                message_id: row.get(2)?,
                old_text: row.get(3)?,
                edited_at: row.get(4)?,
            })
        })?;

        let mut edits = Vec::new();
        for r in rows {
            edits.push(r?);
        }
        Ok(edits)
    }

    pub fn mark_messages_deleted(
        &mut self,
        chat_id: i64,
        message_ids: &[i64],
        deleted_at: i64,
    ) -> StorageResult<usize> {
        if message_ids.is_empty() {
            return Ok(0);
        }

        let tx = self.conn.transaction()?;
        let mut affected = 0;

        for &mid in message_ids {
            let count = tx.execute(
                r#"
                UPDATE messages
                SET is_deleted = 1, deleted_at = ?1
                WHERE chat_id = ?2 AND message_id = ?3 AND is_deleted = 0
                "#,
                params![deleted_at, chat_id, mid],
            )?;
            affected += count;
        }

        tx.commit()?;
        Ok(affected)
    }

    pub fn mark_messages_deleted_global(
        &mut self,
        message_ids: &[i64],
        deleted_at: i64,
    ) -> StorageResult<usize> {
        self.mark_messages_deleted_global_filtered(message_ids, deleted_at, false)
    }

    pub fn mark_messages_deleted_global_filtered(
        &mut self,
        message_ids: &[i64],
        deleted_at: i64,
        exclude_bot_chats: bool,
    ) -> StorageResult<usize> {
        if message_ids.is_empty() {
            return Ok(0);
        }

        let tx = self.conn.transaction()?;
        let mut affected = 0;

        for &mid in message_ids {
            let count = if exclude_bot_chats {
                tx.execute(
                    r#"
                    UPDATE messages
                    SET is_deleted = 1, deleted_at = ?1
                    WHERE message_id = ?2
                      AND is_deleted = 0
                      AND chat_id IN (
                        SELECT chat_id FROM chats
                        WHERE chat_type IN ('private', 'group')
                          AND NOT (
                            is_bot = 1
                            OR (
                              chat_type = 'private'
                              AND username IS NOT NULL
                              AND lower(trim(username)) LIKE '%bot'
                            )
                          )
                      )
                    "#,
                    params![deleted_at, mid],
                )?
            } else {
                tx.execute(
                    r#"
                    UPDATE messages
                    SET is_deleted = 1, deleted_at = ?1
                    WHERE message_id = ?2
                      AND is_deleted = 0
                      AND chat_id IN (SELECT chat_id FROM chats WHERE chat_type IN ('private', 'group'))
                    "#,
                    params![deleted_at, mid],
                )?
            };
            affected += count;
        }

        tx.commit()?;
        Ok(affected)
    }

    pub fn sanitize_media_filename(original_name: Option<&str>) -> String {
        let raw_name = original_name.unwrap_or("file.bin");
        let extracted = raw_name
            .replace('\\', "/")
            .split('/')
            .next_back()
            .unwrap_or("file.bin")
            .replace("..", "")
            .trim_matches(['.', ' ', '/'])
            .to_string();

        let safe_name: String = extracted
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
            .collect();

        if safe_name.is_empty() || safe_name.chars().all(|c| c == '.') {
            "file.bin".to_string()
        } else if safe_name.chars().count() > 80 {
            if let Some(dot_idx) = safe_name.rfind('.') {
                let ext: String = safe_name[dot_idx..].chars().take(12).collect();
                let stem_budget = 80usize.saturating_sub(ext.chars().count()).max(1);
                let stem: String = safe_name[..dot_idx].chars().take(stem_budget).collect();
                format!("{stem}{ext}")
            } else {
                safe_name.chars().take(80).collect()
            }
        } else {
            safe_name
        }
    }

    pub fn media_file_path(
        &self,
        chat_id: i64,
        message_id: i64,
        original_name: Option<&str>,
    ) -> PathBuf {
        let safe_name = Self::sanitize_media_filename(original_name);
        let chat_dir = self.media_root.join(chat_id.to_string());
        let filename = format!("{}_{}", message_id, safe_name);
        chat_dir.join(filename)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_existing_media(
        &self,
        chat_id: i64,
        message_id: i64,
        kind: MediaKind,
        local_path: &Path,
        original_name: Option<&str>,
        mime_type: Option<&str>,
        is_ttl: bool,
        saved_at: i64,
        size_bytes: i64,
    ) -> StorageResult<MediaRecord> {
        let local_path_str = local_path.to_string_lossy().to_string();

        let (duration_secs, msg_sent_at): (Option<i32>, Option<i64>) = self
            .conn
            .query_row(
                "SELECT media_duration_secs, sent_at FROM messages WHERE chat_id = ?1 AND message_id = ?2",
                params![chat_id, message_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .unwrap_or((None, None));

        let existing_id: Option<i64> = self
            .conn
            .query_row(
                r#"
                SELECT id FROM media_files
                WHERE chat_id = ?1 AND message_id = ?2 AND (local_path = ?3 OR (?4 IS NOT NULL AND original_name = ?4))
                ORDER BY id ASC LIMIT 1
                "#,
                params![chat_id, message_id, local_path_str, original_name],
                |row| row.get(0),
            )
            .optional()?;

        let id = if let Some(existing_id) = existing_id {
            self.conn.execute(
                r#"
                UPDATE media_files
                SET kind = ?1, local_path = ?2, original_name = ?3, mime_type = ?4,
                    size_bytes = ?5, is_ttl = ?6, saved_at = ?7,
                    duration_secs = COALESCE(?8, duration_secs)
                WHERE id = ?9
                "#,
                params![
                    kind.as_str(),
                    local_path_str,
                    original_name,
                    mime_type,
                    size_bytes,
                    is_ttl as i32,
                    saved_at,
                    duration_secs,
                    existing_id,
                ],
            )?;
            existing_id
        } else {
            self.conn.execute(
                r#"
                INSERT INTO media_files
                    (chat_id, message_id, kind, local_path, original_name, mime_type, size_bytes, is_ttl, saved_at, duration_secs)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                "#,
                params![
                    chat_id,
                    message_id,
                    kind.as_str(),
                    local_path_str,
                    original_name,
                    mime_type,
                    size_bytes,
                    is_ttl as i32,
                    saved_at,
                    duration_secs,
                ],
            )?;
            self.conn.last_insert_rowid()
        };

        Ok(MediaRecord {
            id,
            chat_id,
            message_id,
            kind,
            local_path: local_path_str,
            original_name: original_name.map(|s| s.to_string()),
            mime_type: mime_type.map(|s| s.to_string()),
            size_bytes,
            is_ttl,
            saved_at,
            duration_secs,
            date: msg_sent_at.or(Some(saved_at)),
            stream_url: Some(format!("/api/media/{id}")),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_media_bytes(
        &self,
        chat_id: i64,
        message_id: i64,
        kind: MediaKind,
        original_name: Option<&str>,
        mime_type: Option<&str>,
        is_ttl: bool,
        saved_at: i64,
        bytes: &[u8],
    ) -> StorageResult<MediaRecord> {
        let local_path = self.media_file_path(chat_id, message_id, original_name);
        if let Some(parent) = local_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&local_path, bytes)?;

        self.register_existing_media(
            chat_id,
            message_id,
            kind,
            &local_path,
            original_name,
            mime_type,
            is_ttl,
            saved_at,
            bytes.len() as i64,
        )
    }

    pub fn list_media_for_message(
        &self,
        chat_id: i64,
        message_id: i64,
    ) -> StorageResult<Vec<MediaRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT mf.id, mf.chat_id, mf.message_id, mf.kind, mf.local_path, mf.original_name,
                   mf.mime_type, mf.size_bytes, mf.is_ttl, mf.saved_at,
                   COALESCE(mf.duration_secs, m.media_duration_secs),
                   COALESCE(m.sent_at, mf.saved_at)
            FROM media_files mf
            LEFT JOIN messages m ON m.chat_id = mf.chat_id AND m.message_id = mf.message_id
            WHERE mf.chat_id = ?1 AND mf.message_id = ?2
            ORDER BY mf.id ASC
            "#,
        )?;

        let rows = stmt.query_map(params![chat_id, message_id], |row| {
            let id: i64 = row.get(0)?;
            let kind_str: String = row.get(3)?;
            let is_ttl_num: i32 = row.get(8)?;

            Ok(MediaRecord {
                id,
                chat_id: row.get(1)?,
                message_id: row.get(2)?,
                kind: MediaKind::from_str_lossy(&kind_str),
                local_path: row.get(4)?,
                original_name: row.get(5)?,
                mime_type: row.get(6)?,
                size_bytes: row.get(7)?,
                is_ttl: is_ttl_num != 0,
                saved_at: row.get(9)?,
                duration_secs: row.get(10)?,
                date: row.get(11)?,
                stream_url: Some(format!("/api/media/{id}")),
            })
        })?;

        let mut media_list = Vec::new();
        for r in rows {
            media_list.push(r?);
        }
        Ok(media_list)
    }

    pub fn list_media_for_messages(
        &self,
        chat_id: i64,
        message_ids: &[i64],
    ) -> StorageResult<std::collections::HashMap<i64, Vec<MediaRecord>>> {
        let mut out: std::collections::HashMap<i64, Vec<MediaRecord>> =
            std::collections::HashMap::with_capacity(message_ids.len());
        if message_ids.is_empty() {
            return Ok(out);
        }
        for chunk in message_ids.chunks(200) {
            let placeholders = (0..chunk.len())
                .map(|i| format!("?{}", i + 2))
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                r#"
                SELECT mf.id, mf.chat_id, mf.message_id, mf.kind, mf.local_path, mf.original_name,
                       mf.mime_type, mf.size_bytes, mf.is_ttl, mf.saved_at,
                       COALESCE(mf.duration_secs, m.media_duration_secs),
                       COALESCE(m.sent_at, mf.saved_at)
                FROM media_files mf
                LEFT JOIN messages m ON m.chat_id = mf.chat_id AND m.message_id = mf.message_id
                WHERE mf.chat_id = ?1 AND mf.message_id IN ({placeholders})
                ORDER BY mf.message_id ASC, mf.id ASC
                "#
            );
            let mut param_vals: Vec<rusqlite::types::Value> = Vec::with_capacity(chunk.len() + 1);
            param_vals.push(rusqlite::types::Value::Integer(chat_id));
            for &mid in chunk {
                param_vals.push(rusqlite::types::Value::Integer(mid));
            }
            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(param_vals), |row| {
                let id: i64 = row.get(0)?;
                let kind_str: String = row.get(3)?;
                let is_ttl_num: i32 = row.get(8)?;
                Ok(MediaRecord {
                    id,
                    chat_id: row.get(1)?,
                    message_id: row.get(2)?,
                    kind: MediaKind::from_str_lossy(&kind_str),
                    local_path: row.get(4)?,
                    original_name: row.get(5)?,
                    mime_type: row.get(6)?,
                    size_bytes: row.get(7)?,
                    is_ttl: is_ttl_num != 0,
                    saved_at: row.get(9)?,
                    duration_secs: row.get(10)?,
                    date: row.get(11)?,
                    stream_url: Some(format!("/api/media/{id}")),
                })
            })?;
            for r in rows {
                let rec = r?;
                out.entry(rec.message_id).or_default().push(rec);
            }
        }
        Ok(out)
    }

    pub fn get_media_by_id(&self, media_id: i64) -> StorageResult<Option<MediaRecord>> {
        self.conn
            .query_row(
                r#"
                SELECT mf.id, mf.chat_id, mf.message_id, mf.kind, mf.local_path, mf.original_name,
                       mf.mime_type, mf.size_bytes, mf.is_ttl, mf.saved_at,
                       COALESCE(mf.duration_secs, m.media_duration_secs),
                       COALESCE(m.sent_at, mf.saved_at)
                FROM media_files mf
                LEFT JOIN messages m ON m.chat_id = mf.chat_id AND m.message_id = mf.message_id
                WHERE mf.id = ?1
                "#,
                params![media_id],
                |row| {
                    let id: i64 = row.get(0)?;
                    let kind_str: String = row.get(3)?;
                    let is_ttl_num: i32 = row.get(8)?;

                    Ok(MediaRecord {
                        id,
                        chat_id: row.get(1)?,
                        message_id: row.get(2)?,
                        kind: MediaKind::from_str_lossy(&kind_str),
                        local_path: row.get(4)?,
                        original_name: row.get(5)?,
                        mime_type: row.get(6)?,
                        size_bytes: row.get(7)?,
                        is_ttl: is_ttl_num != 0,
                        saved_at: row.get(9)?,
                        duration_secs: row.get(10)?,
                        date: row.get(11)?,
                        stream_url: Some(format!("/api/media/{id}")),
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn list_chat_media(
        &self,
        chat_id: i64,
        kinds: Option<&[MediaKind]>,
        limit: usize,
    ) -> StorageResult<Vec<MediaRecord>> {
        let fetch_limit = (limit.max(1) * 4) as i64;
        let mut downloaded_by_msg = std::collections::HashMap::<i64, MediaRecord>::new();

        {
            let mut stmt = self.conn.prepare_cached(
                r#"
                SELECT mf.id, mf.chat_id, mf.message_id, mf.kind, mf.local_path, mf.original_name,
                       mf.mime_type, mf.size_bytes, mf.is_ttl, mf.saved_at,
                       COALESCE(mf.duration_secs, m.media_duration_secs),
                       COALESCE(m.sent_at, mf.saved_at)
                FROM media_files mf
                LEFT JOIN messages m ON m.chat_id = mf.chat_id AND m.message_id = mf.message_id
                WHERE mf.chat_id = ?1
                ORDER BY COALESCE(m.sent_at, mf.saved_at) DESC, mf.id DESC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![chat_id, fetch_limit], |row| {
                let id: i64 = row.get(0)?;
                let kind_str: String = row.get(3)?;
                let is_ttl_num: i32 = row.get(8)?;
                Ok(MediaRecord {
                    id,
                    chat_id: row.get(1)?,
                    message_id: row.get(2)?,
                    kind: MediaKind::from_str_lossy(&kind_str),
                    local_path: row.get(4)?,
                    original_name: row.get(5)?,
                    mime_type: row.get(6)?,
                    size_bytes: row.get(7)?,
                    is_ttl: is_ttl_num != 0,
                    saved_at: row.get(9)?,
                    duration_secs: row.get(10)?,
                    date: row.get(11)?,
                    stream_url: Some(format!("/api/media/{id}")),
                })
            })?;

            for r in rows {
                let rec = r?;
                if let Some(allowed) = kinds {
                    if !allowed.contains(&rec.kind) {
                        continue;
                    }
                }
                downloaded_by_msg.entry(rec.message_id).or_insert(rec);
            }
        }

        // Also include undownloaded media messages from synced message history
        // so Inspector Media/Voice/Files/Music tabs show real items immediately with stream URLs.
        {
            let mut m_stmt = self.conn.prepare_cached(
                r#"
                SELECT message_id, media_kind, media_file_name, sent_at, media_duration_secs, media_size_bytes
                FROM messages
                WHERE chat_id = ?1 AND has_media = 1 AND is_deleted = 0 AND media_kind IS NOT NULL
                ORDER BY sent_at DESC, message_id DESC
                LIMIT ?2
                "#,
            )?;
            let m_rows = m_stmt.query_map(params![chat_id, fetch_limit], |row| {
                let message_id: i64 = row.get(0)?;
                let kind_str: String = row.get(1)?;
                let original_name: Option<String> = row.get(2)?;
                let sent_at: i64 = row.get(3)?;
                let duration_secs: Option<i32> = row.get(4)?;
                let size_bytes: Option<i64> = row.get(5)?;
                let kind = MediaKind::from_str_lossy(&kind_str);
                let mime = infer_mime_for_kind(kind, original_name.as_deref()).to_string();

                Ok(MediaRecord {
                    id: -message_id.abs(),
                    chat_id,
                    message_id,
                    kind,
                    local_path: String::new(),
                    original_name,
                    mime_type: Some(mime),
                    size_bytes: size_bytes.unwrap_or(0),
                    is_ttl: false,
                    saved_at: sent_at,
                    duration_secs,
                    date: Some(sent_at),
                    stream_url: Some(format!("/api/chats/{chat_id}/messages/{message_id}/media")),
                })
            })?;

            for r in m_rows {
                let rec = r?;
                if let Some(allowed) = kinds {
                    if !allowed.contains(&rec.kind) {
                        continue;
                    }
                }
                downloaded_by_msg.entry(rec.message_id).or_insert(rec);
            }
        }

        let mut list: Vec<MediaRecord> = downloaded_by_msg.into_values().collect();
        list.sort_by(|a, b| {
            let da = a.date.unwrap_or(a.saved_at);
            let db = b.date.unwrap_or(b.saved_at);
            db.cmp(&da).then_with(|| b.message_id.cmp(&a.message_id))
        });
        list.truncate(limit);
        Ok(list)
    }

    pub fn list_vault_items(
        &self,
        filter: Option<&str>,
        limit: usize,
    ) -> StorageResult<Vec<VaultItemRecord>> {
        let condition = match filter.unwrap_or("all") {
            "deleted" => "m.is_deleted = 1",
            "edited" => "m.edited_at IS NOT NULL",
            _ => "(m.is_deleted = 1 OR m.edited_at IS NOT NULL)",
        };

        let sql = format!(
            r#"
            SELECT
                m.chat_id, m.message_id, m.sender_id, m.sender_name, m.text, m.reply_to_msg_id,
                m.sent_at, m.edited_at, m.is_outgoing, m.is_deleted, m.deleted_at, m.has_media,
                m.media_kind, m.media_file_name, m.media_duration_secs, m.media_size_bytes, m.reactions_json,
                COALESCE(NULLIF(m.fwd_from_name, ''), fc.title), m.fwd_from_chat_id, m.fwd_from_msg_id,
                m.grouped_id, m.grouped_id_str, m.views, m.forwards, m.post_author,
                m.media_width, m.media_height, m.entities_json, m.media_meta_json, m.media_unread,
                COALESCE(c.title, 'Чат #' || m.chat_id), c.username, COALESCE(c.chat_type, 'private')
            FROM messages m
            LEFT JOIN chats c ON c.chat_id = m.chat_id
            LEFT JOIN chats fc ON fc.chat_id = m.fwd_from_chat_id
            WHERE {condition}
            ORDER BY COALESCE(m.deleted_at, m.edited_at, m.sent_at) DESC, m.message_id DESC
            LIMIT ?1
            "#
        );

        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let message = map_message_row(row, 0)?;
            let chat_type_str: String = row.get(32)?;

            Ok(VaultItemRecord {
                message,
                chat_title: row.get(30)?,
                chat_username: row.get(31)?,
                chat_type: ChatType::from_str_lossy(&chat_type_str),
            })
        })?;

        let mut items = Vec::new();
        for r in rows {
            items.push(r?);
        }
        Ok(items)
    }

    pub fn list_audio_tracks(&self, limit: usize) -> StorageResult<Vec<MusicTrack>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT m.chat_id, m.message_id, m.sender_name, m.media_file_name, m.text, c.title,
                   COALESCE(m.media_duration_secs, 0)
            FROM messages m
            LEFT JOIN chats c ON c.chat_id = m.chat_id
            WHERE m.has_media = 1 AND m.media_kind = 'audio' AND m.is_deleted = 0
            ORDER BY m.sent_at DESC
            LIMIT ?1
            "#,
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let chat_id: i64 = row.get(0)?;
            let message_id: i64 = row.get(1)?;
            let sender_name: Option<String> = row.get(2)?;
            let file_name: Option<String> = row.get(3)?;
            let caption: String = row.get(4)?;
            let chat_title: Option<String> = row.get(5)?;
            let dur: i32 = row.get(6)?;

            let title = file_name
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    let t = caption.trim().to_string();
                    if t.is_empty() { None } else { Some(t) }
                })
                .unwrap_or_else(|| format!("Аудио #{message_id}"));

            let artist = sender_name
                .filter(|s| !s.trim().is_empty())
                .or(chat_title)
                .unwrap_or_else(|| "Telegram Audio".to_string());

            Ok(MusicTrack {
                id: format!("chat_{chat_id}_msg_{message_id}"),
                title,
                artist,
                duration_secs: dur.max(0) as u32,
                url: format!("/api/chats/{chat_id}/messages/{message_id}/media"),
                cover_url: Some(format!("/api/chats/{chat_id}/messages/{message_id}/thumb")),
                chat_id: Some(chat_id),
                message_id: Some(message_id),
                is_profile_track: false,
                size_bytes: None,
            })
        })?;

        let mut tracks = Vec::new();
        for r in rows {
            tracks.push(r?);
        }
        Ok(tracks)
    }

    pub fn search_messages(
        &self,
        query: &str,
        chat_id: Option<i64>,
        include_deleted: bool,
        limit: usize,
    ) -> StorageResult<Vec<SearchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        // Sanitize tokens safely for FTS5: extract alphanumeric tokens, wrap in double quotes with prefix *
        let tokens: Vec<String> = trimmed
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(|s| format!("\"{}\"*", s.replace('"', "\"\"")))
            .collect();

        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let fts_query = tokens.join(" ");

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT
                fts.chat_id,
                fts.message_id,
                fts.body,
                fts.is_edit,
                m.is_deleted,
                m.sent_at,
                c.title,
                c.username,
                c.chat_type,
                m.sender_name
            FROM messages_fts fts
            JOIN messages m ON m.chat_id = fts.chat_id AND m.message_id = fts.message_id
            LEFT JOIN chats c ON c.chat_id = fts.chat_id
            WHERE messages_fts MATCH ?1
              AND (?2 IS NULL OR fts.chat_id = ?2)
              AND (?3 = 1 OR m.is_deleted = 0)
            ORDER BY rank
            LIMIT ?4
            "#,
        )?;

        let include_deleted_flag = if include_deleted { 1i32 } else { 0i32 };
        let rows = stmt.query_map(
            params![fts_query, chat_id, include_deleted_flag, limit as i64],
            |row| {
                let cid: i64 = row.get(0)?;
                let mid: i64 = row.get(1)?;
                let is_edit_num: i32 = row.get(3)?;
                let is_deleted_num: i32 = row.get(4)?;
                let chat_type_str: Option<String> = row.get(8).unwrap_or(None);

                Ok(SearchHit {
                    chat_id: cid,
                    message_id: mid,
                    snippet: row.get(2)?,
                    is_from_edit_history: is_edit_num != 0,
                    is_deleted: is_deleted_num != 0,
                    timestamp: row.get(5)?,
                    chat_id_str: cid.to_string(),
                    message_id_str: mid.to_string(),
                    chat_title: row.get(6).unwrap_or(None),
                    chat_username: row.get(7).unwrap_or(None),
                    chat_type: chat_type_str.map(|s| ChatType::from_str_lossy(&s)),
                    sender_name: row.get(9).unwrap_or(None),
                    is_global: false,
                })
            },
        )?;

        let mut hits = Vec::new();
        for r in rows {
            hits.push(r?);
        }
        Ok(hits)
    }

    pub fn save_settings(&self, settings: &MirageSettings, updated_at: i64) -> StorageResult<()> {
        let json = serde_json::to_string(settings)?;
        self.conn.execute(
            r#"
            INSERT INTO app_settings (key, value_json, updated_at)
            VALUES ('mirage_settings', ?1, ?2)
            ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at
            "#,
            params![json, updated_at],
        )?;
        Ok(())
    }

    pub fn load_settings(&self) -> StorageResult<MirageSettings> {
        let opt: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'mirage_settings'",
                [],
                |row| row.get(0),
            )
            .optional()?;

        match opt {
            Some(json) => {
                let settings = serde_json::from_str(&json)?;
                Ok(settings)
            }
            None => Ok(MirageSettings::default()),
        }
    }

    pub fn check_pragmas(&self) -> StorageResult<(String, i64)> {
        let journal_mode: String =
            self.conn.query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
        let cache_size: i64 =
            self.conn.query_row("PRAGMA cache_size;", [], |row| row.get(0))?;
        Ok((journal_mode, cache_size))
    }

    pub fn upsert_folder(&self, folder: &ChatFolderRecord) -> StorageResult<()> {
        let inc_json = serde_json::to_string(&folder.included_chat_ids)?;
        let exc_json = serde_json::to_string(&folder.excluded_chat_ids)?;
        self.conn.execute(
            r#"
            INSERT INTO chat_folders (
                id, title, icon, include_private, include_groups, include_channels, include_bots,
                include_contacts, include_non_contacts, exclude_muted, exclude_read, exclude_archived,
                included_chat_ids_json, excluded_chat_ids_json, sort_order
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                icon = excluded.icon,
                include_private = excluded.include_private,
                include_groups = excluded.include_groups,
                include_channels = excluded.include_channels,
                include_bots = excluded.include_bots,
                include_contacts = excluded.include_contacts,
                include_non_contacts = excluded.include_non_contacts,
                exclude_muted = excluded.exclude_muted,
                exclude_read = excluded.exclude_read,
                exclude_archived = excluded.exclude_archived,
                included_chat_ids_json = excluded.included_chat_ids_json,
                excluded_chat_ids_json = excluded.excluded_chat_ids_json,
                sort_order = excluded.sort_order
            "#,
            params![
                folder.id,
                folder.title,
                folder.icon,
                folder.include_private as i32,
                folder.include_groups as i32,
                folder.include_channels as i32,
                folder.include_bots as i32,
                folder.include_contacts as i32,
                folder.include_non_contacts as i32,
                folder.exclude_muted as i32,
                folder.exclude_read as i32,
                folder.exclude_archived as i32,
                inc_json,
                exc_json,
                folder.sort_order,
            ],
        )?;
        Ok(())
    }

    pub fn replace_folders(&mut self, folders: &[ChatFolderRecord]) -> StorageResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM chat_folders", [])?;
        for folder in folders {
            let inc_json = serde_json::to_string(&folder.included_chat_ids)?;
            let exc_json = serde_json::to_string(&folder.excluded_chat_ids)?;
            tx.execute(
                r#"
                INSERT INTO chat_folders (
                    id, title, icon, include_private, include_groups, include_channels, include_bots,
                    include_contacts, include_non_contacts, exclude_muted, exclude_read, exclude_archived,
                    included_chat_ids_json, excluded_chat_ids_json, sort_order
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                "#,
                params![
                    folder.id,
                    folder.title,
                    folder.icon,
                    folder.include_private as i32,
                    folder.include_groups as i32,
                    folder.include_channels as i32,
                    folder.include_bots as i32,
                    folder.include_contacts as i32,
                    folder.include_non_contacts as i32,
                    folder.exclude_muted as i32,
                    folder.exclude_read as i32,
                    folder.exclude_archived as i32,
                    inc_json,
                    exc_json,
                    folder.sort_order,
                ],
            )?;
        }
        tx.commit()?;
        self.recompute_all_folder_tags()
    }

    pub fn recompute_all_folder_tags(&mut self) -> StorageResult<()> {
        let folders = self.list_folders()?;
        let chats = self.list_chats(5000)?;
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE chats SET folder_tags_json = ?1 WHERE chat_id = ?2",
            )?;
            for chat in chats {
                let tags = resolve_folder_tags(&chat, &folders, Vec::new());
                if tags == chat.folder_tags {
                    continue;
                }
                let json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".to_string());
                stmt.execute(params![json, chat.chat_id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_doc_meta_batch(&mut self, items: &[(i64, Vec<u8>, i64)]) -> StorageResult<usize> {
        if items.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut count = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                r#"
                INSERT INTO doc_meta (document_id, raw_tl, updated_at)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(document_id) DO UPDATE SET
                    raw_tl = excluded.raw_tl,
                    updated_at = excluded.updated_at
                "#,
            )?;
            for (doc_id, raw_tl, updated_at) in items {
                stmt.execute(params![doc_id, raw_tl, updated_at])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn prune_stale_caches(&mut self, now_unix: i64) -> StorageResult<usize> {
        let tx = self.conn.transaction()?;
        let mut deleted = 0usize;
        let stale_30d = now_unix.saturating_sub(30 * 86_400);
        let stale_7d = now_unix.saturating_sub(7 * 86_400);
        deleted += tx.execute(
            "DELETE FROM doc_meta WHERE updated_at < ?1 AND document_id NOT IN (SELECT document_id FROM doc_meta ORDER BY updated_at DESC LIMIT 20000)",
            params![stale_30d],
        )?;
        deleted += tx.execute(
            "DELETE FROM peer_info_cache WHERE updated_at < ?1 AND chat_id NOT IN (SELECT chat_id FROM peer_info_cache ORDER BY updated_at DESC LIMIT 2000)",
            params![stale_30d],
        )?;
        deleted += tx.execute(
            "DELETE FROM peer_gifts_cache WHERE updated_at < ?1 AND chat_id NOT IN (SELECT chat_id FROM peer_gifts_cache ORDER BY updated_at DESC LIMIT 2000)",
            params![stale_30d],
        )?;
        deleted += tx.execute(
            "DELETE FROM avatar_cache_state WHERE updated_at < ?1",
            params![stale_7d],
        )?;
        tx.commit()?;
        Ok(deleted)
    }

    pub fn wal_checkpoint_truncate(&self) {
        let _ = self
            .conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA shrink_memory;");
    }

    pub fn upsert_doc_meta(&self, document_id: i64, raw_tl: &[u8], updated_at: i64) -> StorageResult<()> {
        self.conn.execute(
            r#"
            INSERT INTO doc_meta (document_id, raw_tl, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(document_id) DO UPDATE SET
                raw_tl = excluded.raw_tl,
                updated_at = excluded.updated_at
            "#,
            params![document_id, raw_tl, updated_at],
        )?;
        Ok(())
    }

    pub fn get_doc_meta(&self, document_id: i64) -> StorageResult<Option<Vec<u8>>> {
        self.conn
            .query_row(
                "SELECT raw_tl FROM doc_meta WHERE document_id = ?1",
                params![document_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn list_folders(&self) -> StorageResult<Vec<ChatFolderRecord>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT id, title, icon, include_private, include_groups, include_channels, include_bots,
                   include_contacts, include_non_contacts, exclude_muted, exclude_read, exclude_archived,
                   included_chat_ids_json, excluded_chat_ids_json, sort_order
            FROM chat_folders
            ORDER BY sort_order ASC, id ASC
            "#,
        )?;
        let rows = stmt.query_map([], |row| {
            let id: i32 = row.get(0)?;
            let title: String = row.get(1)?;
            let icon: String = row.get(2)?;
            let inc_priv: i32 = row.get(3)?;
            let inc_grp: i32 = row.get(4)?;
            let inc_chan: i32 = row.get(5)?;
            let inc_bots: i32 = row.get(6)?;
            let inc_contacts: i32 = row.get(7)?;
            let inc_non_contacts: i32 = row.get(8)?;
            let exc_muted: i32 = row.get(9)?;
            let exc_read: i32 = row.get(10)?;
            let exc_archived: i32 = row.get(11)?;
            let inc_json: String = row.get(12)?;
            let exc_json: String = row.get(13)?;
            let sort_order: i32 = row.get(14)?;

            let included_chat_ids: Vec<i64> = serde_json::from_str(&inc_json).unwrap_or_default();
            let excluded_chat_ids: Vec<i64> = serde_json::from_str(&exc_json).unwrap_or_default();

            Ok(ChatFolderRecord {
                id,
                title,
                icon,
                include_private: inc_priv != 0,
                include_groups: inc_grp != 0,
                include_channels: inc_chan != 0,
                include_bots: inc_bots != 0,
                include_contacts: inc_contacts != 0,
                include_non_contacts: inc_non_contacts != 0,
                exclude_muted: exc_muted != 0,
                exclude_read: exc_read != 0,
                exclude_archived: exc_archived != 0,
                included_chat_ids,
                excluded_chat_ids,
                sort_order,
            })
        })?;

        let mut folders = Vec::new();
        for r in rows {
            folders.push(r?);
        }
        Ok(folders)
    }

    pub fn delete_folder(&self, folder_id: i32) -> StorageResult<bool> {
        let count = self
            .conn
            .execute("DELETE FROM chat_folders WHERE id = ?1", params![folder_id])?;
        Ok(count > 0)
    }

    pub fn mark_all_chats_read(&mut self) -> StorageResult<usize> {
        let count = self
            .conn
            .execute("UPDATE chats SET unread_count = 0 WHERE unread_count > 0", [])?;
        Ok(count)
    }

    pub fn mark_chat_read_local(&self, chat_id: i64) -> StorageResult<bool> {
        let changed = self.conn.execute(
            "UPDATE chats SET unread_count = 0 WHERE chat_id = ?1 AND unread_count > 0",
            params![chat_id],
        )?;
        Ok(changed > 0)
    }

    pub fn increment_unread_count(&self, chat_id: i64) -> StorageResult<i32> {
        self.conn.execute(
            "UPDATE chats SET unread_count = unread_count + 1 WHERE chat_id = ?1",
            params![chat_id],
        )?;
        let count: i32 = self
            .conn
            .query_row(
                "SELECT unread_count FROM chats WHERE chat_id = ?1",
                params![chat_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        Ok(count)
    }

    pub fn set_unread_count(&self, chat_id: i64, unread_count: i32) -> StorageResult<bool> {
        let clamped = unread_count.max(0);
        let changed = self.conn.execute(
            "UPDATE chats SET unread_count = ?2 WHERE chat_id = ?1 AND unread_count != ?2",
            params![chat_id, clamped],
        )?;
        Ok(changed > 0)
    }

    pub fn mark_chat_read_up_to(&self, chat_id: i64, max_id: i64) -> StorageResult<bool> {
        let unread_remaining: i32 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE chat_id = ?1 AND message_id > ?2 AND is_outgoing = 0",
                params![chat_id, max_id],
                |row| row.get(0),
            )
            .unwrap_or(0);
        self.set_unread_count(chat_id, unread_remaining)
    }

    pub fn shrink_idle_memory(&self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA shrink_memory;");
    }

    pub fn shrink_idle_memory_passive(&self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE); PRAGMA shrink_memory;");
    }

    pub fn update_chat_read_outbox(
        &self,
        chat_id: i64,
        max_id: i64,
    ) -> StorageResult<Option<ChatRecord>> {
        let existing_json: Option<String> = self
            .conn
            .query_row(
                "SELECT peer_status_json FROM chats WHERE chat_id = ?1",
                params![chat_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(raw) = existing_json else {
            return Ok(None);
        };
        let mut meta: StoredPeerStatusMeta = serde_json::from_str(&raw).unwrap_or_default();
        if meta.read_outbox_max_id.unwrap_or(0) < max_id {
            meta.read_outbox_max_id = Some(max_id);
            let updated_json =
                serde_json::to_string(&meta).unwrap_or_else(|_| "{}".to_string());
            self.conn.execute(
                "UPDATE chats SET peer_status_json = ?2 WHERE chat_id = ?1",
                params![chat_id, updated_json],
            )?;
        }
        self.get_chat(chat_id)
    }

    pub fn update_chat_read_inbox(
        &self,
        chat_id: i64,
        max_id: i64,
        still_unread_count: Option<i32>,
    ) -> StorageResult<Option<ChatRecord>> {
        let existing: Option<(Option<i64>, Option<i64>)> = self
            .conn
            .query_row(
                "SELECT read_inbox_max_id, last_message_id FROM chats WHERE chat_id = ?1",
                params![chat_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((prev_max_opt, last_msg_opt)) = existing else {
            return Ok(None);
        };
        let effective_max = prev_max_opt.unwrap_or(0).max(max_id);
        let new_unread: i32 = match still_unread_count {
            Some(cnt) => cnt.max(0),
            None => {
                if effective_max >= last_msg_opt.unwrap_or(0) {
                    0
                } else {
                    self.conn
                        .query_row(
                            "SELECT COUNT(*) FROM messages WHERE chat_id = ?1 AND is_outgoing = 0 AND is_deleted = 0 AND message_id > ?2",
                            params![chat_id, effective_max],
                            |row| row.get(0),
                        )
                        .unwrap_or(0)
                }
            }
        };
        self.conn.execute(
            "UPDATE chats SET read_inbox_max_id = ?2, unread_count = ?3 WHERE chat_id = ?1",
            params![chat_id, effective_max, new_unread],
        )?;
        self.get_chat(chat_id)
    }

    pub fn mark_messages_contents_read(
        &self,
        chat_id: Option<i64>,
        message_ids: &[i64],
    ) -> StorageResult<Vec<(i64, i64)>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut affected = Vec::new();
        for &mid in message_ids {
            if let Some(cid) = chat_id {
                let changed = self.conn.execute(
                    "UPDATE messages SET media_unread = 0 WHERE chat_id = ?1 AND message_id = ?2 AND media_unread != 0",
                    params![cid, mid],
                )?;
                if changed > 0 {
                    affected.push((cid, mid));
                }
            } else {
                let mut stmt = self.conn.prepare_cached(
                    "SELECT m.chat_id FROM messages m JOIN chats c ON c.chat_id = m.chat_id WHERE m.message_id = ?1 AND m.media_unread != 0 AND c.chat_type IN ('private', 'group')",
                )?;
                let cids: Vec<i64> = stmt
                    .query_map(params![mid], |r| r.get(0))?
                    .filter_map(|r| r.ok())
                    .collect();
                for cid in cids {
                    let changed = self.conn.execute(
                        "UPDATE messages SET media_unread = 0 WHERE chat_id = ?1 AND message_id = ?2 AND media_unread != 0",
                        params![cid, mid],
                    )?;
                    if changed > 0 {
                        affected.push((cid, mid));
                    }
                }
            }
        }
        Ok(affected)
    }

    pub fn upsert_peer_directory_entry(&self, entry: &PeerDirectoryEntry) -> StorageResult<()> {
        self.conn.execute(
            r#"
            INSERT INTO peer_directory (
                chat_id, chat_type, title, username, access_hash, participants_count,
                is_verified, is_premium, is_bot, can_send_messages, photo_id, stripped_thumb, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(chat_id) DO UPDATE SET
                chat_type = excluded.chat_type,
                title = excluded.title,
                username = COALESCE(excluded.username, peer_directory.username),
                access_hash = COALESCE(excluded.access_hash, peer_directory.access_hash),
                participants_count = COALESCE(excluded.participants_count, peer_directory.participants_count),
                is_verified = excluded.is_verified,
                is_premium = excluded.is_premium,
                is_bot = excluded.is_bot,
                can_send_messages = excluded.can_send_messages,
                photo_id = COALESCE(excluded.photo_id, peer_directory.photo_id),
                stripped_thumb = COALESCE(excluded.stripped_thumb, peer_directory.stripped_thumb),
                updated_at = excluded.updated_at
            "#,
            params![
                entry.chat_id,
                entry.chat_type.as_str(),
                entry.title,
                entry.username,
                entry.access_hash,
                entry.participants_count,
                entry.is_verified as i32,
                entry.is_premium as i32,
                entry.is_bot as i32,
                entry.can_send_messages as i32,
                entry.photo_id,
                entry.stripped_thumb,
                entry.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_peer_directory_entry(&self, chat_id: i64) -> StorageResult<Option<PeerDirectoryEntry>> {
        self.conn
            .query_row(
                r#"
                SELECT chat_id, chat_type, title, username, access_hash, participants_count,
                       is_verified, is_premium, is_bot, can_send_messages, photo_id, stripped_thumb, updated_at
                FROM peer_directory
                WHERE chat_id = ?1
                "#,
                params![chat_id],
                |row| {
                    let ct: String = row.get(1)?;
                    Ok(PeerDirectoryEntry {
                        chat_id: row.get(0)?,
                        chat_type: ChatType::from_str_lossy(&ct),
                        title: row.get(2)?,
                        username: row.get(3)?,
                        access_hash: row.get(4)?,
                        participants_count: row.get(5)?,
                        is_verified: row.get::<_, i32>(6)? != 0,
                        is_premium: row.get::<_, i32>(7)? != 0,
                        is_bot: row.get::<_, i32>(8)? != 0,
                        can_send_messages: row.get::<_, i32>(9)? != 0,
                        photo_id: row.get(10)?,
                        stripped_thumb: row.get(11)?,
                        updated_at: row.get(12)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn set_avatar_cache_state(
        &self,
        peer_id: i64,
        has_avatar: bool,
        checked_at: i64,
    ) -> StorageResult<()> {
        self.conn.execute(
            r#"
            INSERT INTO avatar_cache_state (peer_id, has_avatar, checked_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(peer_id) DO UPDATE SET
                has_avatar = excluded.has_avatar,
                checked_at = excluded.checked_at
            "#,
            params![peer_id, if has_avatar { 1i32 } else { 0i32 }, checked_at],
        )?;
        Ok(())
    }

    pub fn has_recent_no_avatar(&self, peer_id: i64, ttl_secs: i64, now: i64) -> bool {
        let opt: Option<(i32, i64)> = self
            .conn
            .query_row(
                "SELECT has_avatar, checked_at FROM avatar_cache_state WHERE peer_id = ?1",
                params![peer_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();
        match opt {
            Some((0, checked_at)) => now.saturating_sub(checked_at) < ttl_secs,
            _ => false,
        }
    }

    pub fn cache_avatar_path(&self, peer_id: i64) -> PathBuf {
        self.cache_root.join("avatars").join(format!("{peer_id}.jpg"))
    }

    pub fn cache_avatar_path_by_photo(&self, peer_id: i64, photo_id: i64, size: &str) -> PathBuf {
        let path = self
            .cache_root
            .join(tg_core::cache_avatar_rel_path(peer_id, photo_id, size));
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        path
    }

    pub fn find_cached_avatar_by_photo(
        &self,
        peer_id: i64,
        photo_id: i64,
        size: &str,
    ) -> Option<PathBuf> {
        find_cached_avatar_by_photo_in_root(&self.cache_root, peer_id, photo_id, size)
    }

    pub fn find_cached_avatar(&self, peer_id: i64) -> Option<PathBuf> {
        if let Ok(Some((Some(photo_id), _))) = self.get_peer_photo(peer_id) {
            if let Some(found) = self.find_cached_avatar_by_photo(peer_id, photo_id, "small") {
                return Some(found);
            }
            if let Some(found) = self.find_cached_avatar_by_photo(peer_id, photo_id, "big") {
                return Some(found);
            }
        }
        find_cached_avatar_fallback_in_root(&self.cache_root, &self.media_root, peer_id)
    }

    pub fn upsert_peer_photo(
        &self,
        peer_id: i64,
        photo_id: Option<i64>,
        stripped_thumb: Option<&[u8]>,
        updated_at: i64,
    ) -> StorageResult<Option<i64>> {
        let prev_photo_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT COALESCE(p.photo_id, c.photo_id) FROM chats c LEFT JOIN peer_photos p ON p.peer_id = c.chat_id WHERE c.chat_id = ?1",
                params![peer_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten()
            .or_else(|| {
                self.conn
                    .query_row(
                        "SELECT photo_id FROM peer_photos WHERE peer_id = ?1",
                        params![peer_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .ok()
                    .flatten()
                    .flatten()
            });

        self.conn.execute(
            r#"
            INSERT INTO peer_photos (peer_id, photo_id, stripped_thumb, updated_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(peer_id) DO UPDATE SET
                photo_id = excluded.photo_id,
                stripped_thumb = COALESCE(excluded.stripped_thumb, peer_photos.stripped_thumb),
                updated_at = excluded.updated_at
            "#,
            params![peer_id, photo_id, stripped_thumb, updated_at],
        )?;
        let _ = self.conn.execute(
            r#"
            UPDATE chats
            SET photo_id = ?1,
                stripped_thumb = COALESCE(?2, stripped_thumb)
            WHERE chat_id = ?3
            "#,
            params![photo_id, stripped_thumb, peer_id],
        )?;
        Ok(prev_photo_id)
    }

    pub fn get_peer_photo(&self, peer_id: i64) -> StorageResult<Option<PeerPhotoRow>> {
        self.conn
            .query_row(
                r#"
                SELECT COALESCE(p.photo_id, c.photo_id), COALESCE(p.stripped_thumb, c.stripped_thumb)
                FROM peer_photos p
                LEFT JOIN chats c ON c.chat_id = p.peer_id
                WHERE p.peer_id = ?1
                "#,
                params![peer_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn cleanup_old_peer_avatars(&self, peer_id: i64, keep_photo_id: Option<i64>) -> usize {
        let mut removed = 0usize;
        let prefix = format!("{peer_id}_");
        let shard_dir = self
            .cache_root
            .join("avatars")
            .join(tg_core::cache_avatar_prefix(peer_id));
        if let Ok(entries) = std::fs::read_dir(&shard_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name_str) = name.to_str() else {
                    continue;
                };
                if let Some(rest) = name_str.strip_prefix(&prefix) {
                    let parsed_photo_id = rest.split('_').next().and_then(|p| p.parse::<i64>().ok());
                    let should_delete = match (keep_photo_id, parsed_photo_id) {
                        (Some(keep), Some(found)) => found != keep,
                        (None, _) => true,
                        _ => false,
                    };
                    if should_delete && std::fs::remove_file(entry.path()).is_ok() {
                        removed += 1;
                    }
                }
            }
        }
        if keep_photo_id.is_none() {
            for ext in ["jpg", "webp", "png"] {
                let legacy = self.cache_root.join("avatars").join(format!("{peer_id}.{ext}"));
                if legacy.exists() && std::fs::remove_file(legacy).is_ok() {
                    removed += 1;
                }
            }
        }
        removed
    }

    pub fn save_available_reactions(
        &self,
        hash: i32,
        reactions: &[AvailableReactionRecord],
        updated_at: i64,
    ) -> StorageResult<()> {
        let json = serde_json::to_string(reactions)?;
        self.conn.execute(
            r#"
            INSERT INTO available_reactions_cache (id, hash, reactions_json, updated_at)
            VALUES (1, ?1, ?2, ?3)
            ON CONFLICT(id) DO UPDATE SET
                hash = excluded.hash,
                reactions_json = excluded.reactions_json,
                updated_at = excluded.updated_at
            "#,
            params![hash, json, updated_at],
        )?;
        Ok(())
    }

    pub fn get_available_reactions(
        &self,
    ) -> StorageResult<Option<(i32, Vec<AvailableReactionRecord>, i64)>> {
        let row_opt: Option<(i32, String, i64)> = self
            .conn
            .query_row(
                "SELECT hash, reactions_json, updated_at FROM available_reactions_cache WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        match row_opt {
            Some((hash, json, updated_at)) => {
                let reactions: Vec<AvailableReactionRecord> = serde_json::from_str(&json)?;
                Ok(Some((hash, reactions, updated_at)))
            }
            None => Ok(None),
        }
    }

    pub fn cache_lottie_path(&self, document_id: i64) -> PathBuf {
        self.cache_root
            .join("lottie")
            .join(format!("{document_id}.json"))
    }

    pub fn find_or_unpack_lottie_json(&self, document_id: i64) -> Option<PathBuf> {
        find_or_unpack_lottie_json_in_root(&self.cache_root, &self.media_root, document_id)
    }

    pub fn cache_webpage_photo_path(&self, chat_id: i64, message_id: i64) -> PathBuf {
        self.cache_root
            .join("photos")
            .join(format!("wp_{chat_id}_{message_id}.jpg"))
    }

    pub fn find_cached_webpage_photo(&self, chat_id: i64, message_id: i64) -> Option<PathBuf> {
        find_cached_webpage_photo_in_root(&self.cache_root, chat_id, message_id)
    }

    pub fn cache_thumb_path(&self, chat_id: i64, message_id: i64) -> PathBuf {
        self.cache_root
            .join("thumbs")
            .join(format!("{chat_id}_{message_id}.jpg"))
    }

    pub fn find_cached_message_thumb(&self, chat_id: i64, message_id: i64) -> Option<PathBuf> {
        find_cached_message_thumb_in_root(&self.cache_root, &self.media_root, chat_id, message_id)
    }

    pub fn cache_message_media_path(
        &self,
        chat_id: i64,
        message_id: i64,
        kind: MediaKind,
        original_name: Option<&str>,
        mime_type: Option<&str>,
    ) -> PathBuf {
        let bucket = match kind {
            MediaKind::Photo => "photos",
            MediaKind::Video | MediaKind::RoundVideo | MediaKind::Gif => "videos",
            MediaKind::Voice | MediaKind::Audio => "voice",
            MediaKind::Sticker | MediaKind::Document | MediaKind::Other => "docs",
        };
        let safe_name = Self::sanitize_media_filename(original_name);
        let ext = Path::new(&safe_name)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| {
                let m = mime_type.unwrap_or("").to_ascii_lowercase();
                if m.contains("webp") {
                    "webp"
                } else if m.contains("png") {
                    "png"
                } else if m.contains("gif") {
                    "gif"
                } else if m.contains("webm") {
                    "webm"
                } else if m.contains("mp4") {
                    "mp4"
                } else if m.contains("ogg") || m.contains("opus") {
                    "ogg"
                } else if m.contains("wav") {
                    "wav"
                } else if m.contains("mpeg") || m.contains("mp3") {
                    "mp3"
                } else if kind == MediaKind::Photo {
                    "jpg"
                } else {
                    "bin"
                }
            });
        self.cache_root
            .join(bucket)
            .join(format!("{chat_id}_{message_id}.{ext}"))
    }

    pub fn find_cached_message_media_file(
        &self,
        chat_id: i64,
        message_id: i64,
    ) -> Option<(PathBuf, Option<MediaKind>)> {
        find_cached_message_media_in_root(&self.cache_root, chat_id, message_id)
    }

    pub fn find_cached_document(&self, document_id: i64) -> Option<(PathBuf, &'static str)> {
        find_cached_document_in_root(&self.cache_root, &self.media_root, document_id)
    }

    pub fn find_cached_document_thumb(&self, document_id: i64) -> Option<(PathBuf, &'static str)> {
        find_cached_document_thumb_in_root(&self.cache_root, &self.media_root, document_id)
    }
}

pub fn find_cached_avatar_by_photo_in_root(
    cache_root: &Path,
    peer_id: i64,
    photo_id: i64,
    size: &str,
) -> Option<PathBuf> {
    if photo_id == 0 {
        return None;
    }
    let candidate = cache_root.join(tg_core::cache_avatar_rel_path(peer_id, photo_id, size));
    if std::fs::metadata(&candidate).map(|m| m.len() > 0).unwrap_or(false) {
        return Some(candidate);
    }
    None
}

pub fn find_cached_avatar_fallback_in_root(
    cache_root: &Path,
    media_root: &Path,
    peer_id: i64,
) -> Option<PathBuf> {
    [
        cache_root.join("avatars").join(format!("{peer_id}.jpg")),
        cache_root.join("avatars").join(format!("{peer_id}.webp")),
        cache_root.join("avatars").join(format!("{peer_id}.png")),
        media_root.join("avatars").join(format!("{peer_id}.jpg")),
    ]
    .into_iter()
    .find(|candidate| std::fs::metadata(candidate).map(|m| m.len() > 0).unwrap_or(false))
}

pub fn find_cached_webpage_photo_in_root(
    cache_root: &Path,
    chat_id: i64,
    message_id: i64,
) -> Option<PathBuf> {
    let candidate = cache_root
        .join("photos")
        .join(format!("wp_{chat_id}_{message_id}.jpg"));
    if std::fs::metadata(&candidate).map(|m| m.len() > 0).unwrap_or(false) {
        Some(candidate)
    } else {
        None
    }
}

pub fn find_cached_message_thumb_in_root(
    cache_root: &Path,
    media_root: &Path,
    chat_id: i64,
    message_id: i64,
) -> Option<PathBuf> {
    [
        cache_root.join("thumbs").join(format!("{chat_id}_{message_id}.jpg")),
        cache_root.join("thumbs").join(format!("{chat_id}_{message_id}.webp")),
        cache_root.join("thumbs").join(format!("{chat_id}_{message_id}.png")),
        media_root.join("thumbs").join(format!("{chat_id}_{message_id}.jpg")),
    ]
    .into_iter()
    .find(|candidate| std::fs::metadata(candidate).map(|m| m.len() > 0).unwrap_or(false))
}

pub fn find_cached_message_media_in_root(
    cache_root: &Path,
    chat_id: i64,
    message_id: i64,
) -> Option<(PathBuf, Option<MediaKind>)> {
    for (bucket, kind, exts) in [
        ("photos", MediaKind::Photo, &["jpg", "jpeg", "png", "webp"][..]),
        ("videos", MediaKind::Video, &["mp4", "webm", "gif"][..]),
        ("voice", MediaKind::Voice, &["ogg", "opus", "wav", "mp3", "m4a"][..]),
        ("docs", MediaKind::Document, &["tgs", "webp", "pdf", "zip", "bin"][..]),
    ] {
        let dir = cache_root.join(bucket);
        for ext in exts {
            let candidate = dir.join(format!("{chat_id}_{message_id}.{ext}"));
            if std::fs::metadata(&candidate).map(|m| m.len() > 0).unwrap_or(false) {
                return Some((candidate, Some(kind)));
            }
        }
    }
    None
}

pub fn find_cached_document_in_root(
    cache_root: &Path,
    media_root: &Path,
    document_id: i64,
) -> Option<(PathBuf, &'static str)> {
    let dirs = [
        cache_root.join("docs"),
        media_root.join("docs"),
        media_root.join("documents"),
    ];
    for dir in dirs {
        for (ext, mime) in [
            ("tgs", "application/x-tgsticker"),
            ("webm", "video/webm"),
            ("webp", "image/webp"),
            ("mp4", "video/mp4"),
            ("gif", "image/gif"),
            ("mp3", "audio/mpeg"),
            ("m4a", "audio/mp4"),
            ("ogg", "audio/ogg"),
            ("wav", "audio/wav"),
            ("flac", "audio/flac"),
            ("aac", "audio/aac"),
            ("png", "image/png"),
            ("jpg", "image/jpeg"),
            ("bin", "application/octet-stream"),
        ] {
            let candidate = dir.join(format!("{document_id}.{ext}"));
            if std::fs::metadata(&candidate).map(|m| m.len() > 0).unwrap_or(false) {
                return Some((candidate, mime));
            }
        }
    }
    None
}

pub fn find_cached_document_thumb_in_root(
    cache_root: &Path,
    media_root: &Path,
    document_id: i64,
) -> Option<(PathBuf, &'static str)> {
    let thumb_dirs = [
        cache_root.join("doc_thumbs"),
        media_root.join("doc_thumbs"),
    ];
    for dir in thumb_dirs {
        for (ext, mime) in [
            ("webp", "image/webp"),
            ("jpg", "image/jpeg"),
            ("jpeg", "image/jpeg"),
            ("png", "image/png"),
            ("gif", "image/gif"),
        ] {
            let candidate = dir.join(format!("{document_id}.{ext}"));
            if std::fs::metadata(&candidate).map(|m| m.len() > 0).unwrap_or(false) {
                return Some((candidate, mime));
            }
        }
    }
    None
}

pub fn find_or_unpack_lottie_json_in_root(
    cache_root: &Path,
    media_root: &Path,
    document_id: i64,
) -> Option<PathBuf> {
    let out_path = cache_root.join("lottie").join(format!("{document_id}.json"));
    if std::fs::metadata(&out_path).map(|m| m.len() > 0).unwrap_or(false) {
        return Some(out_path);
    }
    let (doc_path, mime) = find_cached_document_in_root(cache_root, media_root, document_id)?;
    let ext_is_tgs = doc_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("tgs"))
        .unwrap_or(false);
    if mime != "application/x-tgsticker" && !ext_is_tgs {
        return None;
    }
    const MAX_RAW_TGS_BYTES: u64 = 4 * 1024 * 1024;
    let file_len = std::fs::metadata(&doc_path).ok()?.len();
    if file_len == 0 || file_len > MAX_RAW_TGS_BYTES {
        return None;
    }
    let bytes = std::fs::read(&doc_path).ok()?;
    let json_bytes = tg_core::gunzip_tgs_to_json(&bytes).ok()?;
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp_path = out_path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&tmp_path, &json_bytes).is_ok() {
        if std::fs::rename(&tmp_path, &out_path).is_ok() {
            return Some(out_path);
        }
        let _ = std::fs::remove_file(&tmp_path);
        if std::fs::metadata(&out_path).map(|m| m.len() > 0).unwrap_or(false) {
            return Some(out_path);
        }
    }
    None
}

#[cfg(test)]
mod folder_parity_tests {
    use super::*;

    #[test]
    fn archived_chat_explicitly_included_in_folder_always_matches() {
        let archived_channel = ChatRecord {
            chat_id: -1001234567890,
            chat_type: ChatType::Channel,
            title: "Demo Channel".to_string(),
            is_archived: true,
            unread_count: 3,
            ..Default::default()
        };
        let folder = ChatFolderRecord {
            id: 5,
            title: "Demo Folder".to_string(),
            exclude_archived: false,
            included_chat_ids: vec![-1001234567890],
            ..Default::default()
        };
        assert!(chat_matches_folder(&archived_channel, &folder));
        assert_eq!(
            resolve_folder_tags(&archived_channel, std::slice::from_ref(&folder), Vec::new()),
            vec!["Demo Folder".to_string()]
        );

        // Even with exclude_archived = true, explicit include_peers wins per tdesktop semantics
        let strict_folder = ChatFolderRecord {
            exclude_archived: true,
            ..folder
        };
        assert!(chat_matches_folder(&archived_channel, &strict_folder));
    }

    #[test]
    fn step42_read_inbox_media_unread_and_peer_directory() {
        let dir = std::env::temp_dir().join(format!(
            "mirage_step42_vault_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut vault = Vault::open_in_memory(dir.join("media")).expect("vault");

        let chat = ChatRecord {
            chat_id: 777,
            chat_type: ChatType::Private,
            title: "Test Peer".to_string(),
            unread_count: 2,
            last_message_id: Some(12),
            updated_at: 1000,
            ..Default::default()
        };
        vault.upsert_chat(&chat).expect("upsert chat");
        vault
            .save_message(&MessageRecord {
                chat_id: 777,
                message_id: 11,
                text: "voice 1".to_string(),
                sent_at: 990,
                has_media: true,
                media_kind: Some(MediaKind::Voice),
                media_unread: true,
                ..Default::default()
            })
            .expect("save msg 11");
        vault
            .save_message(&MessageRecord {
                chat_id: 777,
                message_id: 12,
                text: "msg 2".to_string(),
                sent_at: 1000,
                ..Default::default()
            })
            .expect("save msg 12");

        // Monotonic read_inbox_max_id and unread_count recalc
        let updated1 = vault
            .update_chat_read_inbox(777, 11, None)
            .expect("update inbox 11")
            .expect("chat present");
        assert_eq!(updated1.read_inbox_max_id, Some(11));
        assert_eq!(updated1.unread_count, 1);

        let updated2 = vault
            .update_chat_read_inbox(777, 12, None)
            .expect("update inbox 12")
            .expect("chat present");
        assert_eq!(updated2.read_inbox_max_id, Some(12));
        assert_eq!(updated2.unread_count, 0);

        // Downgrade max_id must NOT lower read_inbox_max_id
        let updated3 = vault
            .update_chat_read_inbox(777, 5, Some(0))
            .expect("monotonic check")
            .expect("chat present");
        assert_eq!(updated3.read_inbox_max_id, Some(12));

        // Mark media_unread = false
        let affected = vault
            .mark_messages_contents_read(Some(777), &[11])
            .expect("mark contents read");
        assert_eq!(affected, vec![(777, 11)]);
        let m11 = vault.get_message(777, 11).expect("get m11").expect("m11");
        assert!(!m11.media_unread);

        // Peer directory upsert & get
        let entry = PeerDirectoryEntry {
            chat_id: -1001234567890,
            chat_type: ChatType::Channel,
            title: "Public Channel".to_string(),
            username: Some("public_chan".to_string()),
            access_hash: Some(998877665544),
            participants_count: Some(42000),
            is_verified: true,
            is_premium: false,
            is_bot: false,
            can_send_messages: false,
            photo_id: Some(12345),
            stripped_thumb: None,
            updated_at: 2000,
        };
        vault.upsert_peer_directory_entry(&entry).expect("upsert peer");
        let loaded = vault
            .get_peer_directory_entry(-1001234567890)
            .expect("get peer")
            .expect("peer exists");
        assert_eq!(loaded.access_hash, Some(998877665544));
        assert_eq!(loaded.participants_count, Some(42000));
        assert!(loaded.is_verified);
        assert!(!loaded.can_send_messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_step45_contact_title_protection_and_no_stale_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = Vault::open(dir.path().join("mirage.db"), dir.path().join("media")).unwrap();
        let contact_chat = ChatRecord {
            chat_id: 5001,
            chat_type: ChatType::Private,
            title: "Любимая".to_string(),
            username: Some("kate_dev".to_string()),
            unread_count: 3,
            last_message_id: Some(105),
            updated_at: 2000,
            is_contact: true,
            read_outbox_max_id: Some(90),
            ..Default::default()
        };
        vault.upsert_chat(&contact_chat).unwrap();

        // Stale non-contact / min update with lower last_message_id and username title must NOT overwrite contact name or rollback last_message_id
        let stale = ChatRecord {
            chat_id: 5001,
            chat_type: ChatType::Private,
            title: "kate_dev".to_string(),
            username: Some("kate_dev".to_string()),
            unread_count: 1,
            last_message_id: Some(104),
            updated_at: 1900,
            is_contact: false,
            read_outbox_max_id: None,
            ..Default::default()
        };
        vault.upsert_chat(&stale).unwrap();

        let loaded = vault.get_chat(5001).unwrap().unwrap();
        assert_eq!(loaded.title, "Любимая");
        assert!(loaded.is_contact);
        assert_eq!(loaded.last_message_id, Some(105));
        assert_eq!(loaded.unread_count, 3);
        assert_eq!(loaded.read_outbox_max_id, Some(90));

        // Channel vs private global mark_messages_contents_read
        vault
            .upsert_chat(&ChatRecord {
                chat_id: -100999,
                chat_type: ChatType::Channel,
                title: "News".to_string(),
                updated_at: 2000,
                ..Default::default()
            })
            .unwrap();
        for cid in [5001_i64, -100999_i64] {
            vault
                .save_message(&MessageRecord {
                    chat_id: cid,
                    message_id: 10,
                    text: "voice".to_string(),
                    sent_at: 2001,
                    media_unread: true,
                    ..Default::default()
                })
                .unwrap();
        }
        let affected = vault.mark_messages_contents_read(None, &[10]).unwrap();
        assert_eq!(affected, vec![(5001, 10)]);
        assert!(!vault.get_message(5001, 10).unwrap().unwrap().media_unread);
        assert!(vault.get_message(-100999, 10).unwrap().unwrap().media_unread);

        // Hard delete updates chats.last_message_id and cleans FTS edit rows
        vault
            .save_message(&MessageRecord {
                chat_id: 5001,
                message_id: 11,
                text: "second".to_string(),
                sent_at: 2002,
                ..Default::default()
            })
            .unwrap();
        vault.hard_delete_messages(5001, &[11]).unwrap();
        assert_eq!(vault.get_chat(5001).unwrap().unwrap().last_message_id, Some(10));

        // FTS5 underscores query must not error
        assert!(vault.search_messages("___", None, true, 10).unwrap().is_empty());

        // Long filename capped
        let long_name = format!("{}.pdf", "a".repeat(300));
        assert!(Vault::sanitize_media_filename(Some(&long_name)).chars().count() <= 80);

        // Batch doc_meta + prune
        assert_eq!(
            vault
                .upsert_doc_meta_batch(&[(1, vec![1, 2], 100), (2, vec![3, 4], 200)])
                .unwrap(),
            2
        );
        assert_eq!(vault.get_doc_meta(1).unwrap(), Some(vec![1, 2]));
    }

    #[test]
    fn test_step45_corrupt_db_quarantine_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("mirage.db");
        std::fs::write(&db_path, b"NOT_A_VALID_SQLITE_DATABASE_HEADER_12345").unwrap();
        let vault = Vault::open(&db_path, dir.path().join("media")).expect("auto-recover corrupt db");
        assert!(vault.list_chats(10).unwrap().is_empty());
        let has_corrupt = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(has_corrupt);
    }
}
