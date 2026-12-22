pub mod error;
pub mod schema;
pub mod vault;

pub use error::{StorageError, StorageResult};
pub use vault::{chat_matches_folder, PeerDirectoryEntry, Vault};

/// Read-only check whether a `grammers-session` SQLite file actually contains an
/// authorized user (not merely DC metadata created during an uncompleted QR/phone flow).
pub fn sqlite_session_has_authorized_user(path: &std::path::Path) -> bool {
    if !path.exists() {
        return false;
    }
    let flags =
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = rusqlite::Connection::open_with_flags(path, flags) else {
        return false;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(500));

    let has_self_peer = conn
        .query_row(
            "SELECT 1 FROM peer_info WHERE (subtype & 1) != 0 LIMIT 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .is_ok();
    if has_self_peer {
        return true;
    }

    conn.query_row("SELECT 1 FROM update_state LIMIT 1", [], |row| {
        row.get::<_, i64>(0)
    })
    .is_ok()
}

/// Clears revoked guest DC `auth_key` entries (never touching `home_dc_id`) in a `grammers-session`
/// SQLite file so `grammers` regenerates fresh guest DC keys and runs `exportAuthorization`/`importAuthorization`.
pub fn clear_guest_dc_auth_key(session_path: &std::path::Path, guest_dc_id: Option<i32>) -> bool {
    if !session_path.exists() {
        return false;
    }
    let Ok(conn) = rusqlite::Connection::open(session_path) else {
        return false;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(1500));
    let Ok(home_dc) = conn.query_row("SELECT dc_id FROM dc_home LIMIT 1", [], |row| row.get::<_, i32>(0)) else {
        return false;
    };
    let updated = match guest_dc_id {
        Some(dc) if dc != home_dc => conn
            .execute(
                "UPDATE dc_option SET auth_key = NULL WHERE dc_id = ?1",
                rusqlite::params![dc],
            )
            .unwrap_or(0),
        None => conn
            .execute(
                "UPDATE dc_option SET auth_key = NULL WHERE dc_id != ?1",
                rusqlite::params![home_dc],
            )
            .unwrap_or(0),
        _ => 0,
    };
    updated > 0
}

/// Проверка связи модуля хранилища с ядром.
pub fn storage_ready() -> String {
    format!("{}:storage-ok", tg_core::health_check())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use tg_core::models::{ChatRecord, ChatType, MediaKind, MessageRecord};
    use tg_core::settings::{MirageSettings, NoiseSuppressionLevel};

    #[test]
    fn test_storage_ready() {
        assert_eq!(storage_ready(), "tg-core:ok:storage-ok");
    }

    #[test]
    fn test_wal_and_low_ram_cache_pragma() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test.db");
        let media_root = tmp.path().join("media");

        let vault = Vault::open(&db_path, &media_root).expect("open vault");
        let (journal_mode, cache_size) = vault.check_pragmas().expect("check pragmas");

        assert_eq!(journal_mode.to_lowercase(), "wal");
        assert_eq!(cache_size, -8000);
    }

    #[test]
    fn test_full_lifecycle_edit_delete_and_russian_fts5() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test_fts.db");
        let media_root = tmp.path().join("media");

        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        let chat_id = 1001i64;
        let message_id = 555i64;
        let msg = MessageRecord {
            chat_id,
            message_id,
            sender_id: Some(10),
            sender_name: Some("Иван".to_string()),
            text: "Встречаемся завтра у вокзала в 18:00".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000000,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: false,
            ..Default::default()
        };
        vault.save_message(&msg).expect("save original message");

        // 2 edits
        let edit1_ok = vault
            .record_message_edit(
                chat_id,
                message_id,
                "Переносим на послезавтра в кафе",
                1700000060,
            )
            .expect("record edit 1");
        assert!(edit1_ok);

        let edit2_ok = vault
            .record_message_edit(
                chat_id,
                message_id,
                "Отмена, созвонимся в пятницу",
                1700000120,
            )
            .expect("record edit 2");
        assert!(edit2_ok);

        // Deletion
        let deleted_count = vault
            .mark_messages_deleted(chat_id, &[message_id], 1700000200)
            .expect("mark deleted");
        assert_eq!(deleted_count, 1);

        // Verification:
        // 1. get_message is_deleted == true
        let fetched = vault
            .get_message(chat_id, message_id)
            .expect("get message")
            .expect("message exists");
        assert!(fetched.is_deleted);
        assert_eq!(fetched.text, "Отмена, созвонимся в пятницу");
        assert_eq!(fetched.deleted_at, Some(1700000200));

        // 2. get_edit_history: exactly 2 entries in correct order
        let edits = vault
            .get_edit_history(chat_id, message_id)
            .expect("get edit history");
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].old_text, "Встречаемся завтра у вокзала в 18:00");
        assert_eq!(edits[0].edited_at, 1700000060);
        assert_eq!(edits[1].old_text, "Переносим на послезавтра в кафе");
        assert_eq!(edits[1].edited_at, 1700000120);

        // 3. search_messages("пятницу", None, true, 10): is_deleted == true, is_from_edit_history == false
        let hits_friday = vault
            .search_messages("пятницу", None, true, 10)
            .expect("search friday deleted");
        assert_eq!(hits_friday.len(), 1);
        assert!(hits_friday[0].is_deleted);
        assert!(!hits_friday[0].is_from_edit_history);

        // 4. search_messages("вокзала", None, true, 10): is_deleted == true, is_from_edit_history == true
        let hits_station = vault
            .search_messages("вокзала", None, true, 10)
            .expect("search station history");
        assert_eq!(hits_station.len(), 1);
        assert!(hits_station[0].is_deleted);
        assert!(hits_station[0].is_from_edit_history);

        // 5. search_messages("пятницу", None, false, 10): empty (since is_deleted == true)
        let hits_no_deleted = vault
            .search_messages("пятницу", None, false, 10)
            .expect("search friday non-deleted");
        assert!(hits_no_deleted.is_empty());

        // 6. search_messages("test-query: (123)", None, true, 10): safe with special chars
        let res = vault.search_messages("test-query: (123)", None, true, 10);
        assert!(res.is_ok());
    }

    #[test]
    fn test_media_vault_and_ttl_and_path_sanitization() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test_media.db");
        let media_root = tmp.path().join("media");

        let vault = Vault::open(&db_path, &media_root).expect("open vault");

        let chat_id = 2002i64;
        let message_id = 777i64;
        let photo_bytes = b"JPEG_BINARY_DATA_TEST_12345";
        let dangerous_name = "../../evil/secret photo.jpg";

        let record = vault
            .save_media_bytes(
                chat_id,
                message_id,
                MediaKind::Photo,
                Some(dangerous_name),
                Some("image/jpeg"),
                true,
                1700000500,
                photo_bytes,
            )
            .expect("save media bytes");

        assert!(record.is_ttl);
        assert_eq!(record.size_bytes, photo_bytes.len() as i64);

        let expected_dir = media_root.join(chat_id.to_string());
        let local_file = Path::new(&record.local_path);
        assert!(local_file.starts_with(&expected_dir));
        assert!(local_file.exists());

        let read_bytes = std::fs::read(local_file).expect("read written media");
        assert_eq!(read_bytes, photo_bytes);

        let list = vault
            .list_media_for_message(chat_id, message_id)
            .expect("list media for message");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, record.id);
        assert_eq!(list[0].local_path, record.local_path);
        assert!(list[0].is_ttl);

        let by_id = vault.get_media_by_id(record.id).expect("get media by id");
        assert_eq!(by_id, Some(record));

        let not_found = vault.get_media_by_id(999_999).expect("get nonexistent media");
        assert_eq!(not_found, None);
    }

    #[test]
    fn test_settings_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test_settings.db");
        let media_root = tmp.path().join("media");

        let vault = Vault::open(&db_path, &media_root).expect("open vault");

        // Default settings on empty database
        let default_settings = vault.load_settings().expect("load default settings");
        assert_eq!(default_settings, MirageSettings::default());

        // Save modified settings
        let mut modified = MirageSettings::default();
        modified.theme.accent_color = "#00FFAA".to_string();
        modified.theme.opacity = 0.85;
        modified.audio.rnnoise_level = NoiseSuppressionLevel::Max;
        modified.ghost.hide_read_receipts = true;

        vault
            .save_settings(&modified, 1700001000)
            .expect("save settings");

        // Read modified settings
        let loaded = vault.load_settings().expect("load updated settings");
        assert_eq!(loaded, modified);
        assert_eq!(loaded.theme.accent_color, "#00FFAA");
        assert_eq!(loaded.audio.rnnoise_level, NoiseSuppressionLevel::Max);
        assert!(loaded.ghost.hide_read_receipts);
    }

    #[test]
    fn test_global_delete_private_chat_without_chat_id() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test_global_del.db");
        let media_root = tmp.path().join("media");

        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        // 1. Create two chats: private (100) and channel (-100500)
        let private_chat = tg_core::models::ChatRecord {
            chat_id: 100,
            chat_type: tg_core::models::ChatType::Private,
            title: "Private Chat".to_string(),
            username: Some("user100".to_string()),
            unread_count: 0,
            last_message_id: Some(42),
            updated_at: 1700000000,
            ..Default::default()
        };
        vault.upsert_chat(&private_chat).expect("upsert private chat");

        let channel_chat = tg_core::models::ChatRecord {
            chat_id: -100500,
            chat_type: tg_core::models::ChatType::Channel,
            title: "Channel".to_string(),
            username: Some("channel500".to_string()),
            unread_count: 0,
            last_message_id: Some(42),
            updated_at: 1700000000,
            ..Default::default()
        };
        vault.upsert_chat(&channel_chat).expect("upsert channel chat");

        // 2. Save messages with SAME message_id = 42
        let msg_private = MessageRecord {
            chat_id: 100,
            message_id: 42,
            sender_id: Some(100),
            sender_name: Some("User".to_string()),
            text: "Hello in private".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000100,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: false,
            ..Default::default()
        };
        vault.save_message(&msg_private).expect("save private msg");

        let msg_channel = MessageRecord {
            chat_id: -100500,
            message_id: 42,
            sender_id: Some(-100500),
            sender_name: Some("Channel".to_string()),
            text: "Hello in channel".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000100,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: false,
            ..Default::default()
        };
        vault.save_message(&msg_channel).expect("save channel msg");

        // 3. Mark deleted global for message_id = 42
        let deleted = vault
            .mark_messages_deleted_global(&[42], 1700000999)
            .expect("mark deleted global");
        assert_eq!(deleted, 1);

        // 4. Verify: private chat message is deleted, channel message is NOT deleted
        let priv_msg = vault.get_message(100, 42).expect("get").expect("exists");
        assert!(priv_msg.is_deleted);
        assert_eq!(priv_msg.deleted_at, Some(1700000999));

        let chan_msg = vault.get_message(-100500, 42).expect("get").expect("exists");
        assert!(!chan_msg.is_deleted);
        assert_eq!(chan_msg.deleted_at, None);
    }

    #[test]
    fn test_chat_folders_crud_and_mark_all_read() {
        use tg_core::models::{ChatFolderRecord, ChatRecord, ChatType};

        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test_folders.db");
        let media_root = tmp.path().join("media");
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        // 1. Folders CRUD
        let f1 = ChatFolderRecord {
            id: 1,
            title: "Личные".to_string(),
            icon: "user".to_string(),
            include_private: true,
            include_groups: false,
            include_channels: false,
            include_bots: false,
            included_chat_ids: vec![101, 102],
            excluded_chat_ids: vec![],
            sort_order: 2,
            ..Default::default()
        };
        let f2 = ChatFolderRecord {
            id: 2,
            title: "Работа".to_string(),
            icon: "briefcase".to_string(),
            include_private: false,
            include_groups: true,
            include_channels: false,
            include_bots: true,
            included_chat_ids: vec![201],
            excluded_chat_ids: vec![202],
            sort_order: 1,
            ..Default::default()
        };

        vault.upsert_folder(&f1).expect("upsert f1");
        vault.upsert_folder(&f2).expect("upsert f2");

        let folders = vault.list_folders().expect("list folders");
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].id, 2); // sort_order 1
        assert_eq!(folders[1].id, 1); // sort_order 2
        assert_eq!(folders[0].included_chat_ids, vec![201]);

        // Update f1 sort_order
        let mut f1_updated = f1.clone();
        f1_updated.sort_order = 0;
        vault.upsert_folder(&f1_updated).expect("update f1");

        let folders_reordered = vault.list_folders().expect("list folders");
        assert_eq!(folders_reordered[0].id, 1); // now sort_order 0

        // Delete f2
        let deleted = vault.delete_folder(2).expect("delete f2");
        assert!(deleted);
        let folders_after_del = vault.list_folders().expect("list folders");
        assert_eq!(folders_after_del.len(), 1);
        assert_eq!(folders_after_del[0].id, 1);

        // 2. mark_all_chats_read
        let c1 = ChatRecord {
            chat_id: 10,
            chat_type: ChatType::Private,
            title: "Chat 1".to_string(),
            username: None,
            unread_count: 5,
            last_message_id: None,
            updated_at: 100,
            ..Default::default()
        };
        let c2 = ChatRecord {
            chat_id: 20,
            chat_type: ChatType::Group,
            title: "Chat 2".to_string(),
            username: None,
            unread_count: 3,
            last_message_id: None,
            updated_at: 100,
            ..Default::default()
        };
        let c3 = ChatRecord {
            chat_id: 30,
            chat_type: ChatType::Channel,
            title: "Chat 3".to_string(),
            username: None,
            unread_count: 0,
            last_message_id: None,
            updated_at: 100,
            ..Default::default()
        };
        vault.upsert_chat(&c1).expect("upsert c1");
        vault.upsert_chat(&c2).expect("upsert c2");
        vault.upsert_chat(&c3).expect("upsert c3");

        let fetched_c1 = vault.get_chat(10).expect("get c1").expect("c1 exists");
        assert_eq!(fetched_c1.title, "Chat 1");
        assert_eq!(fetched_c1.unread_count, 5);
        let fetched_none = vault.get_chat(9999).expect("get non-existent");
        assert!(fetched_none.is_none());

        let marked = vault.mark_all_chats_read().expect("mark all read");
        assert_eq!(marked, 2);

        let chats = vault.list_chats(100).expect("list chats");
        for chat in chats {
            assert_eq!(chat.unread_count, 0);
        }
    }

    #[test]
    fn test_security_fts5_special_chars_no_crash() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("mirage_fts_sec.db");
        let media_root = tmp.path().join("media");
        let vault = Vault::open(&db_path, &media_root).expect("open vault");

        let dangerous_queries = [
            "\"hello",
            "***",
            "OR AND ( )",
            "'; DROP TABLE messages; --",
            "NEAR/5 (a b)",
            "body:test",
            "NOT MATCH",
            "",
            "   ",
            "(((((((((()",
            "\"\"\"\"\"\"\"*",
            "Привет * * (мир) OR AND NOT",
        ];

        for q in dangerous_queries {
            let res = vault.search_messages(q, None, true, 20);
            assert!(
                res.is_ok(),
                "Query '{q}' failed with SQLite error: {:?}",
                res.err()
            );
        }
    }

    #[test]
    fn test_last_message_preview_and_media_kind_migration() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("test_migration.db");
        let media_root = tmp.path().join("media");

        // 1. Manually create legacy schema without media_kind and media_file_name
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite");
            conn.execute_batch(
                r#"
                CREATE TABLE messages (
                    chat_id INTEGER NOT NULL,
                    message_id INTEGER NOT NULL,
                    sender_id INTEGER,
                    sender_name TEXT,
                    text TEXT NOT NULL,
                    reply_to_msg_id INTEGER,
                    sent_at INTEGER NOT NULL,
                    edited_at INTEGER,
                    is_outgoing INTEGER NOT NULL DEFAULT 0,
                    is_deleted INTEGER NOT NULL DEFAULT 0,
                    deleted_at INTEGER,
                    has_media INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (chat_id, message_id)
                );
                "#,
            )
            .expect("create legacy table");
        }

        // 2. Open via Vault - should safely run migrations and add columns
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault with migration");

        // 3. Insert chat and messages
        let chat = ChatRecord {
            chat_id: 5050,
            chat_type: ChatType::Private,
            title: "Alice".to_string(),
            username: Some("alice".to_string()),
            unread_count: 2,
            last_message_id: Some(102),
            updated_at: 1700000200,
            ..Default::default()
        };
        vault.upsert_chat(&chat).expect("upsert chat");

        let msg1 = MessageRecord {
            chat_id: 5050,
            message_id: 101,
            sender_id: Some(5050),
            sender_name: Some("Alice".to_string()),
            text: "Hello!".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000100,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: false,
            ..Default::default()
        };
        vault.save_message(&msg1).expect("save msg1");

        // Check list_chats returns msg1 text
        let chats = vault.list_chats(10).expect("list chats");
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].last_message_preview.as_deref(), Some("Hello!"));
        assert_eq!(chats[0].last_message_date, Some(1700000100));
        assert!(!chats[0].last_message_outgoing);

        // Save photo message without text
        let msg2 = MessageRecord {
            chat_id: 5050,
            message_id: 102,
            sender_id: Some(999),
            sender_name: Some("Me".to_string()),
            text: String::new(),
            reply_to_msg_id: None,
            sent_at: 1700000200,
            edited_at: None,
            is_outgoing: true,
            is_deleted: false,
            deleted_at: None,
            has_media: true,
            media_kind: Some(MediaKind::Photo),
            media_file_name: Some("photo_102.jpg".to_string()),
            ..Default::default()
        };
        vault.save_message(&msg2).expect("save msg2 photo");

        let chats2 = vault.list_chats(10).expect("list chats after photo");
        assert_eq!(chats2.len(), 1);
        assert_eq!(chats2[0].last_message_preview.as_deref(), Some("Фотография"));
        assert_eq!(chats2[0].last_message_date, Some(1700000200));
        assert!(chats2[0].last_message_outgoing);

        // Check get_message retrieves media_kind and media_file_name
        let fetched_msg2 = vault.get_message(5050, 102).expect("get msg2").unwrap();
        assert_eq!(fetched_msg2.media_kind, Some(MediaKind::Photo));
        assert_eq!(fetched_msg2.media_file_name.as_deref(), Some("photo_102.jpg"));
    }

    #[test]
    fn test_vault_items_media_dedup_and_pagination() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut vault = Vault::open_in_memory(tmp.path()).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 901,
                chat_type: ChatType::Group,
                title: "Dev Team".to_string(),
                username: Some("dev_team".to_string()),
                unread_count: 1,
                last_message_id: Some(10),
                updated_at: 1000,
                ..Default::default()
            })
            .expect("upsert chat");

        for mid in [10i64, 20, 30] {
            vault
                .save_message(&MessageRecord {
                    chat_id: 901,
                    message_id: mid,
                    sender_id: Some(1),
                    sender_name: Some("Dev".to_string()),
                    text: format!("Msg {mid}"),
                    sent_at: 1000 + mid,
                    has_media: mid == 20,
                    media_kind: if mid == 20 {
                        Some(MediaKind::Audio)
                    } else {
                        None
                    },
                    media_file_name: if mid == 20 {
                        Some("track.mp3".to_string())
                    } else {
                        None
                    },
                    ..Default::default()
                })
                .expect("save msg");
        }

        // Edit msg 10 and delete msg 30
        vault
            .record_message_edit(901, 10, "Msg 10 edited", 1500)
            .expect("edit");
        vault
            .mark_messages_deleted(901, &[30], 1600)
            .expect("delete");

        // Re-syncing msg 30 from Telegram must NOT wipe out its is_deleted state
        vault
            .save_message(&MessageRecord {
                chat_id: 901,
                message_id: 30,
                sender_id: Some(1),
                sender_name: Some("Dev".to_string()),
                text: "Msg 30".to_string(),
                sent_at: 1030,
                ..Default::default()
            })
            .expect("re-sync deleted msg");
        let after_resync = vault.get_message(901, 30).unwrap().unwrap();
        assert!(after_resync.is_deleted);

        // Single-query vault items
        let all_vault = vault.list_vault_items(None, 50).expect("list vault");
        assert_eq!(all_vault.len(), 2);
        assert_eq!(all_vault[0].message.message_id, 30);
        assert_eq!(all_vault[0].chat_title, "Dev Team");
        assert_eq!(all_vault[1].message.message_id, 10);

        let only_deleted = vault.list_vault_items(Some("deleted"), 50).expect("deleted");
        assert_eq!(only_deleted.len(), 1);
        assert_eq!(only_deleted[0].message.message_id, 30);

        // Media deduplication
        let r1 = vault
            .save_media_bytes(
                901,
                20,
                MediaKind::Audio,
                Some("track.mp3"),
                Some("audio/mpeg"),
                false,
                2000,
                b"fake-mp3-1",
            )
            .expect("save media 1");
        let r2 = vault
            .save_media_bytes(
                901,
                20,
                MediaKind::Audio,
                Some("track.mp3"),
                Some("audio/mpeg"),
                false,
                2001,
                b"fake-mp3-22",
            )
            .expect("save media 2");
        assert_eq!(r1.id, r2.id);
        assert_eq!(r2.size_bytes, 11);

        let chat_media = vault
            .list_chat_media(901, Some(&[MediaKind::Audio]), 20)
            .expect("chat media");
        assert_eq!(chat_media.len(), 1);

        let tracks = vault.list_audio_tracks(20).expect("audio tracks");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "track.mp3");

        // Cursor pagination before_message_id
        let page = vault.list_messages_before(901, Some(30), 10).expect("before 30");
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].message_id, 20);
        assert_eq!(page[1].message_id, 10);
    }

    #[test]
    fn test_unread_chats_count_and_chat_flags_migration() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("legacy_chats.db");
        let media_root = tmp.path().join("media");

        // 1. Legacy chats table without is_pinned / is_archived / is_muted / last_message_sender / folder_tags_json
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite");
            conn.execute_batch(
                r#"
                CREATE TABLE chats (
                    chat_id INTEGER PRIMARY KEY,
                    chat_type TEXT NOT NULL,
                    title TEXT NOT NULL,
                    username TEXT,
                    unread_count INTEGER NOT NULL DEFAULT 0,
                    last_message_id INTEGER,
                    updated_at INTEGER NOT NULL
                );
                "#,
            )
            .expect("create legacy chats table");
        }

        // 2. Open Vault - safely migrates columns onto chats table
        let mut vault = Vault::open(&db_path, &media_root).expect("open migrated vault");

        vault
            .upsert_folder(&tg_core::models::ChatFolderRecord {
                id: 7,
                title: "Тренды".to_string(),
                icon: "fire".to_string(),
                include_private: false,
                include_groups: true,
                include_channels: true,
                include_bots: false,
                included_chat_ids: vec![],
                excluded_chat_ids: vec![],
                sort_order: 1,
                ..Default::default()
            })
            .expect("upsert folder");

        // Regular unmuted chat with 4 unread messages -> counts as 1 unread chat
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 111,
                chat_type: ChatType::Private,
                title: "Анна".to_string(),
                unread_count: 4,
                updated_at: 1000,
                is_pinned: false,
                is_muted: false,
                is_archived: false,
                ..Default::default()
            })
            .expect("upsert 111");

        // Muted mega-channel with 150_000 unread messages -> total += 1, unmuted += 0 (NOT +150_000!)
        vault
            .upsert_chat(&ChatRecord {
                chat_id: -100111,
                chat_type: ChatType::Channel,
                title: "News Feed".to_string(),
                unread_count: 150_000,
                updated_at: 1500,
                is_pinned: true,
                is_muted: true,
                is_archived: false,
                ..Default::default()
            })
            .expect("upsert -100111");

        // Archived chat with 900 unread messages -> excluded from unread_chats_summary
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 222,
                chat_type: ChatType::Group,
                title: "Old Archive".to_string(),
                unread_count: 900,
                updated_at: 2000,
                is_pinned: false,
                is_muted: true,
                is_archived: true,
                ..Default::default()
            })
            .expect("upsert 222");

        // Save an undownloaded voice message with duration & size
        vault
            .save_message(&MessageRecord {
                chat_id: 111,
                message_id: 55,
                sender_id: Some(111),
                sender_name: Some("Анна".to_string()),
                text: String::new(),
                sent_at: 1100,
                has_media: true,
                media_kind: Some(MediaKind::Voice),
                media_file_name: Some("voice_55.ogg".to_string()),
                media_duration_secs: Some(18),
                media_size_bytes: Some(48_000),
                ..Default::default()
            })
            .expect("save voice msg");

        let summary = vault.unread_chats_summary().expect("unread summary");
        assert_eq!(summary.total_unread_chats, 2);
        assert_eq!(summary.unmuted_unread_chats, 1);

        let chats = vault.list_chats(50).expect("list chats");
        assert_eq!(chats.len(), 3);
        // Pinned chat (-100111) comes first!
        assert_eq!(chats[0].chat_id, -100111);
        assert!(chats[0].is_pinned);
        assert!(chats[0].is_muted);
        assert!(chats[0].folder_tags.contains(&"Тренды".to_string()));

        let c_anna = chats.iter().find(|c| c.chat_id == 111).unwrap();
        assert_eq!(c_anna.last_message_sender.as_deref(), Some("Анна"));

        let c_arch = chats.iter().find(|c| c.chat_id == 222).unwrap();
        assert!(c_arch.is_archived);

        // Undownloaded voice appears in list_chat_media with duration & stream_url
        let voice_items = vault
            .list_chat_media(111, Some(&[MediaKind::Voice]), 20)
            .expect("list voice media");
        assert_eq!(voice_items.len(), 1);
        assert_eq!(voice_items[0].duration_secs, Some(18));
        assert_eq!(voice_items[0].size_bytes, 48_000);
        assert_eq!(
            voice_items[0].stream_url.as_deref(),
            Some("/api/chats/111/messages/55/media")
        );
    }

    #[test]
    fn test_save_message_on_conflict_updates_has_media_and_media_kind() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("conflict_media.db");
        let media_root = tmp.path().join("media");
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&tg_core::models::ChatRecord {
                chat_id: -100777,
                chat_type: tg_core::models::ChatType::Channel,
                title: "Ro1ka".to_string(),
                updated_at: 1000,
                ..Default::default()
            })
            .expect("upsert chat");

        // Initial incomplete record (has_media=false, media_kind=None)
        vault
            .save_message(&tg_core::models::MessageRecord {
                chat_id: -100777,
                message_id: 284,
                text: String::new(),
                sent_at: 1000,
                has_media: false,
                media_kind: None,
                ..Default::default()
            })
            .expect("save initial");

        // Re-sync with real Photo media metadata
        vault
            .save_message(&tg_core::models::MessageRecord {
                chat_id: -100777,
                message_id: 284,
                text: "Пост с фото".to_string(),
                sent_at: 1000,
                edited_at: Some(1050),
                has_media: true,
                media_kind: Some(tg_core::models::MediaKind::Photo),
                media_file_name: Some("photo_-100777_284.jpg".to_string()),
                media_size_bytes: Some(125_000),
                ..Default::default()
            })
            .expect("save photo update");

        let saved = vault
            .get_message(-100777, 284)
            .expect("get_message")
            .expect("message present");
        assert!(saved.has_media);
        assert_eq!(saved.media_kind, Some(tg_core::models::MediaKind::Photo));
        assert_eq!(saved.media_file_name.as_deref(), Some("photo_-100777_284.jpg"));
        assert_eq!(saved.media_size_bytes, Some(125_000));

        // Even if a later update arrives without media_kind, existing Photo is preserved
        vault
            .save_message(&tg_core::models::MessageRecord {
                chat_id: -100777,
                message_id: 284,
                text: "Отредактированный пост".to_string(),
                sent_at: 1000,
                edited_at: Some(1090),
                has_media: false,
                media_kind: None,
                ..Default::default()
            })
            .expect("save partial update");

        let after_partial = vault
            .get_message(-100777, 284)
            .expect("get_message")
            .expect("message present");
        assert!(after_partial.has_media);
        assert_eq!(after_partial.media_kind, Some(tg_core::models::MediaKind::Photo));
    }

    #[test]
    fn test_reactions_migration_roundtrip_and_list_messages_before() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("legacy_no_reactions.db");
        let media_root = tmp.path().join("media");

        // Create legacy schema WITHOUT reactions_json to verify safe ALTER TABLE migration
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open legacy conn");
            conn.execute_batch(
                r#"
                CREATE TABLE chats (
                    chat_id INTEGER PRIMARY KEY,
                    chat_type TEXT NOT NULL,
                    title TEXT NOT NULL,
                    username TEXT,
                    unread_count INTEGER NOT NULL DEFAULT 0,
                    last_message_id INTEGER,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE messages (
                    chat_id INTEGER NOT NULL,
                    message_id INTEGER NOT NULL,
                    sender_id INTEGER,
                    sender_name TEXT,
                    text TEXT NOT NULL,
                    reply_to_msg_id INTEGER,
                    sent_at INTEGER NOT NULL,
                    edited_at INTEGER,
                    is_outgoing INTEGER NOT NULL DEFAULT 0,
                    is_deleted INTEGER NOT NULL DEFAULT 0,
                    deleted_at INTEGER,
                    has_media INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (chat_id, message_id)
                );
                INSERT INTO messages (chat_id, message_id, text, sent_at) VALUES (900, 1, 'legacy msg', 100);
                "#,
            )
            .expect("seed legacy tables");
        }

        let mut vault = Vault::open(&db_path, &media_root).expect("open migrated vault");

        // Legacy row remains readable with empty reactions
        let legacy = vault.get_message(900, 1).expect("get legacy").expect("legacy present");
        assert_eq!(legacy.text, "legacy msg");
        assert!(legacy.reactions.is_empty());

        // Save 4 messages with reactions for pagination test
        for mid in 2..=5 {
            vault
                .save_message(&tg_core::models::MessageRecord {
                    chat_id: 900,
                    message_id: mid,
                    text: format!("msg #{mid}"),
                    sent_at: 100 + mid,
                    reactions: if mid == 4 {
                        vec![
                            tg_core::models::MessageReactionRecord {
                                emoji: "❤️".to_string(),
                                custom_emoji_id: None,
                                count: 3,
                                chosen: true,
                                ..Default::default()
                            },
                            tg_core::models::MessageReactionRecord {
                                emoji: "✨".to_string(),
                                custom_emoji_id: Some(777888),
                                count: 1,
                                chosen: false,
                                ..Default::default()
                            },
                        ]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                })
                .expect("save msg");
        }

        let page1 = vault
            .list_messages_before(900, Some(5), 2)
            .expect("list_messages_before <5");
        assert_eq!(page1.len(), 2);
        assert_eq!(page1[0].message_id, 4);
        assert_eq!(page1[1].message_id, 3);
        assert_eq!(page1[0].reactions.len(), 2);
        assert_eq!(page1[0].reactions[0].emoji, "❤️");
        assert!(page1[0].reactions[0].chosen);
        assert_eq!(page1[0].reactions[1].custom_emoji_id, Some(777888));

        // Update reactions directly and confirm roundtrip
        vault
            .update_message_reactions(
                900,
                3,
                &[tg_core::models::MessageReactionRecord {
                    emoji: "🔥".to_string(),
                    custom_emoji_id: None,
                    count: 2,
                    chosen: true,
                    ..Default::default()
                }],
            )
            .expect("update_message_reactions");
        let m3 = vault.get_message(900, 3).expect("get m3").expect("present");
        assert_eq!(m3.reactions.len(), 1);
        assert_eq!(m3.reactions[0].emoji, "🔥");

        let page2 = vault
            .list_messages_before(900, Some(3), 10)
            .expect("list_messages_before <3");
        assert_eq!(page2.iter().map(|m| m.message_id).collect::<Vec<_>>(), vec![2, 1]);
    }

    #[test]
    fn test_chat_scroll_state_and_list_messages_around() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("scroll_state.db");
        let media_root = tmp.path().join("media");
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 950,
                chat_type: ChatType::Private,
                title: "Scroll Chat".to_string(),
                updated_at: 1_700_000_000,
                ..Default::default()
            })
            .expect("upsert chat");

        for mid in 1..=10 {
            vault
                .save_message(&MessageRecord {
                    chat_id: 950,
                    message_id: mid,
                    sender_id: Some(950),
                    sender_name: Some("Peer".to_string()),
                    text: format!("Msg #{mid}"),
                    sent_at: 1_700_000_000 + mid * 10,
                    ..Default::default()
                })
                .expect("save msg");
        }

        // Empty scroll state defaults to at_bottom = true
        let initial = vault.get_chat_scroll_state(950).expect("get default scroll state");
        assert!(initial.at_bottom);
        assert_eq!(initial.anchor_message_id, None);

        // Save mid-chat anchor and verify it comes back via get_chat / list_chats / get_chat_scroll_state
        let saved = vault
            .save_chat_scroll_state(950, Some(5), -18.5, false, 1_700_001_000)
            .expect("save scroll state");
        assert!(!saved.at_bottom);
        assert_eq!(saved.anchor_message_id, Some(5));
        assert!((saved.anchor_offset_px - (-18.5)).abs() < 0.01);

        let chat = vault.get_chat(950).expect("get_chat").expect("present");
        assert_eq!(chat.scroll_anchor_id, Some(5));
        assert_eq!(chat.scroll_at_bottom, Some(false));
        assert_eq!(chat.scroll_offset_px, -18);

        let (around, has_older, has_newer) = vault
            .list_messages_around(950, 5, 3, 2)
            .expect("list_messages_around");
        assert_eq!(
            around.iter().map(|m| m.message_id).collect::<Vec<_>>(),
            vec![3, 4, 5, 6, 7]
        );
        assert!(has_older);
        assert!(has_newer);

        let after = vault.list_messages_after(950, 8, 10).expect("list_messages_after");
        assert_eq!(after.iter().map(|m| m.message_id).collect::<Vec<_>>(), vec![9, 10]);

        // Returning to bottom clears anchor_message_id cleanly
        let bottom = vault
            .save_chat_scroll_state(950, Some(10), -12.0, true, 1_700_002_000)
            .expect("save at_bottom");
        assert!(bottom.at_bottom);
        assert_eq!(bottom.anchor_message_id, None);
    }

    #[test]
    fn test_channel_parity_and_album_entities_migration() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("legacy_v15.db");
        let media_root = tmp.path().join("media");

        // Seed minimal legacy chats + messages tables WITHOUT Task 16 columns
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open raw legacy db");
            conn.execute_batch(
                r#"
                CREATE TABLE chats (
                    chat_id INTEGER PRIMARY KEY,
                    chat_type TEXT NOT NULL,
                    title TEXT NOT NULL,
                    username TEXT,
                    unread_count INTEGER NOT NULL DEFAULT 0,
                    last_message_id INTEGER,
                    updated_at INTEGER NOT NULL
                );
                INSERT INTO chats (chat_id, chat_type, title, username, unread_count, updated_at)
                VALUES (-100999, 'channel', 'Legacy Channel', 'legacy_ch', 5, 1700000000);
                CREATE TABLE messages (
                    chat_id INTEGER NOT NULL,
                    message_id INTEGER NOT NULL,
                    sender_id INTEGER,
                    sender_name TEXT,
                    text TEXT NOT NULL,
                    reply_to_msg_id INTEGER,
                    sent_at INTEGER NOT NULL,
                    edited_at INTEGER,
                    is_outgoing INTEGER NOT NULL DEFAULT 0,
                    is_deleted INTEGER NOT NULL DEFAULT 0,
                    deleted_at INTEGER,
                    has_media INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (chat_id, message_id)
                );
                "#,
            )
            .expect("seed legacy v15 tables");
        }

        let mut vault = Vault::open(&db_path, &media_root).expect("open & migrate legacy v15 db");
        let migrated_chat = vault.get_chat(-100999).expect("get_chat").expect("present");
        assert_eq!(migrated_chat.participants_count, None);
        assert!(migrated_chat.can_send_messages);
        assert!(!migrated_chat.is_muted);

        // Upsert broadcast channel metadata & toggle mute
        vault
            .upsert_chat(&ChatRecord {
                chat_id: -100777,
                chat_type: ChatType::Channel,
                title: "News Channel".to_string(),
                username: Some("news_channel_example".to_string()),
                unread_count: 2,
                updated_at: 1_732_000_000,
                is_muted: false,
                participants_count: Some(1_214_385),
                can_send_messages: false,
                ..Default::default()
            })
            .expect("upsert broadcast channel");
        assert!(vault.update_chat_mute(-100777, true).expect("mute channel"));
        let updated_chan = vault.get_chat(-100777).expect("get channel").expect("present");
        assert_eq!(updated_chan.participants_count, Some(1_214_385));
        assert!(updated_chan.is_muted);
        assert!(!updated_chan.can_send_messages);

        // Save album message with 64-bit grouped_id_str, views, media dimensions, and entities
        let big_gid: i64 = 138_923_456_789_012_345;
        vault
            .save_message(&tg_core::models::MessageRecord {
                chat_id: -100777,
                message_id: 501,
                text: "Курс сегодня на сайте".to_string(),
                sent_at: 1_732_000_100,
                has_media: true,
                media_kind: Some(tg_core::models::MediaKind::Photo),
                media_width: Some(1280),
                media_height: Some(720),
                grouped_id: Some(big_gid),
                grouped_id_str: Some(big_gid.to_string()),
                views: Some(419_120),
                forwards: Some(1_240),
                post_author: Some("Редакция".to_string()),
                entities: vec![tg_core::models::MessageEntityRecord {
                    kind: "text_url".to_string(),
                    offset: 13,
                    length: 8,
                    url: Some("https://t.me/ecotopor".to_string()),
                    custom_emoji_id_str: None,
                }],
                ..Default::default()
            })
            .expect("save album message");

        let loaded = vault.get_message(-100777, 501).expect("get msg").expect("present");
        assert_eq!(loaded.grouped_id, Some(big_gid));
        assert_eq!(loaded.grouped_id_str.as_deref(), Some("138923456789012345"));
        assert_eq!(loaded.views, Some(419_120));
        assert_eq!(loaded.forwards, Some(1_240));
        assert_eq!(loaded.post_author.as_deref(), Some("Редакция"));
        assert_eq!(loaded.media_width, Some(1280));
        assert_eq!(loaded.media_height, Some(720));
        assert_eq!(loaded.entities.len(), 1);
        assert_eq!(loaded.entities[0].kind, "text_url");
        assert_eq!(loaded.entities[0].url.as_deref(), Some("https://t.me/ecotopor"));
    }

    #[test]
    fn test_persistent_cache_dir_and_no_avatar_ttl() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("mirage.db");
        let media_root = tmp.path().join("media_vault");

        let vault = Vault::open(&db_path, &media_root).expect("open vault");
        assert_eq!(vault.cache_root(), tmp.path().join("cache").as_path());
        for sub in ["avatars", "photos", "thumbs", "doc_thumbs", "docs", "videos", "voice", "lottie"] {
            assert!(vault.cache_root().join(sub).is_dir(), "missing cache/{sub}");
        }

        // Write avatar & lookup
        let av_path = vault.cache_avatar_path(777);
        std::fs::write(&av_path, b"JPEGDATA").expect("write avatar");
        assert_eq!(vault.find_cached_avatar(777), Some(av_path));

        // Reopen vault: persistent disk cache & no_avatar state survive restarts
        vault.set_avatar_cache_state(888, false, 1_700_000_000).expect("set no_avatar");
        drop(vault);

        let reopened = Vault::open(&db_path, &media_root).expect("reopen");
        assert!(reopened.find_cached_avatar(777).is_some());
        assert!(reopened.has_recent_no_avatar(888, 1800, 1_700_000_500));
        assert!(!reopened.has_recent_no_avatar(888, 1800, 1_700_003_000));
    }

    #[test]
    fn test_photo_id_avatar_cache_cleanup_available_reactions_and_media_meta() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("mirage.db");
        let media_root = tmp.path().join("media_vault");

        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 9001,
                chat_type: ChatType::Private,
                title: "Avatar Peer".to_string(),
                updated_at: 1_733_000_000,
                ..Default::default()
            })
            .expect("upsert chat");

        let stripped = vec![0x01, 0x10, 0x10, 0xaa, 0xbb, 0xcc];
        let prev = vault
            .upsert_peer_photo(9001, Some(111222333), Some(&stripped), 1_733_000_010)
            .expect("upsert photo v1");
        assert_eq!(prev, None);

        let p1_small = vault.cache_avatar_path_by_photo(9001, 111222333, "small");
        let p1_big = vault.cache_avatar_path_by_photo(9001, 111222333, "big");
        std::fs::write(&p1_small, b"AVATAR_V1_SMALL").unwrap();
        std::fs::write(&p1_big, b"AVATAR_V1_BIG").unwrap();
        assert_eq!(
            vault.find_cached_avatar_by_photo(9001, 111222333, "small"),
            Some(p1_small.clone())
        );

        let chat = vault.get_chat(9001).unwrap().unwrap();
        assert_eq!(chat.photo_id, Some(111222333));
        assert_eq!(chat.photo_id_str.as_deref(), Some("111222333"));
        assert!(chat
            .avatar_stripped_thumb
            .as_deref()
            .unwrap_or("")
            .starts_with("data:image/jpeg;base64,"));

        // Rotate photo_id -> old files cleaned up, new file resolves
        let prev2 = vault
            .upsert_peer_photo(9001, Some(444555666), None, 1_733_000_020)
            .expect("upsert photo v2");
        assert_eq!(prev2, Some(111222333));
        let p2_small = vault.cache_avatar_path_by_photo(9001, 444555666, "small");
        std::fs::write(&p2_small, b"AVATAR_V2_SMALL").unwrap();
        let removed = vault.cleanup_old_peer_avatars(9001, Some(444555666));
        assert_eq!(removed, 2);
        assert!(!p1_small.exists());
        assert!(!p1_big.exists());
        assert!(p2_small.exists());

        // Available reactions DB cache roundtrip
        let reactions = vec![tg_core::models::AvailableReactionRecord {
            emoji: "👍".to_string(),
            title: "Thumbs Up".to_string(),
            center_icon_doc_id: Some(9876543210),
            center_icon_doc_id_str: Some("9876543210".to_string()),
            around_doc_id: Some(1234567890),
            around_doc_id_str: Some("1234567890".to_string()),
            ..Default::default()
        }];
        vault
            .save_available_reactions(42, &reactions, 1_733_000_100)
            .expect("save available reactions");
        let (hash, loaded_rx, ts) = vault
            .get_available_reactions()
            .expect("get available reactions")
            .expect("present");
        assert_eq!(hash, 42);
        assert_eq!(ts, 1_733_000_100);
        assert_eq!(loaded_rx.len(), 1);
        assert_eq!(loaded_rx[0].emoji, "👍");
        assert_eq!(loaded_rx[0].around_doc_id, Some(1234567890));

        // media_meta_json (spoiler + waveform + web_page) roundtrip
        vault
            .save_message(&MessageRecord {
                chat_id: 9001,
                message_id: 1,
                text: "Check https://example.org".to_string(),
                sent_at: 1_733_000_200,
                has_media: true,
                media_kind: Some(MediaKind::Voice),
                has_media_spoiler: true,
                voice_waveform: Some(vec![0, 12, 31, 5]),
                web_page: Some(tg_core::models::WebPagePreviewRecord {
                    url: "https://example.org".to_string(),
                    site_name: Some("Example".to_string()),
                    title: Some("Hello World".to_string()),
                    is_small_media: true,
                    has_photo: true,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .expect("save rich message");
        let loaded_msg = vault.get_message(9001, 1).unwrap().unwrap();
        assert!(loaded_msg.has_media_spoiler);
        assert_eq!(loaded_msg.voice_waveform, Some(vec![0, 12, 31, 5]));
        assert_eq!(
            loaded_msg.web_page.as_ref().and_then(|w| w.title.as_deref()),
            Some("Hello World")
        );
    }

    #[test]
    fn test_peer_status_persistence_service_calls_and_doc_id_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("step19_status_calls.db");
        let media_root = tmp.path().join("media");
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 4242,
                chat_type: ChatType::Private,
                title: "Alice".to_string(),
                updated_at: 1_733_100_000,
                is_online: true,
                last_seen_text: Some("в сети".to_string()),
                is_verified: true,
                is_premium: true,
                emoji_status_doc_id_str: Some("538877665544".to_string()),
                ..Default::default()
            })
            .expect("upsert chat with status");

        let c1 = vault.get_chat(4242).unwrap().unwrap();
        assert!(c1.is_online);
        assert_eq!(c1.last_seen_text.as_deref(), Some("в сети"));
        assert!(c1.is_verified);
        assert!(c1.is_premium);
        assert_eq!(c1.emoji_status_doc_id_str.as_deref(), Some("538877665544"));

        vault
            .update_user_status_meta(4242, false, Some("был(а) сегодня в 19:30"))
            .expect("update status");
        let c2 = vault.get_chat(4242).unwrap().unwrap();
        assert!(!c2.is_online);
        assert_eq!(c2.last_seen_text.as_deref(), Some("был(а) сегодня в 19:30"));
        assert_eq!(c2.emoji_status_doc_id_str.as_deref(), Some("538877665544"));

        // Save missed + answered phone call service messages + sticker document_id_str
        vault
            .save_message(&MessageRecord {
                chat_id: 4242,
                message_id: 10,
                text: "Звонок · 2:15".to_string(),
                sent_at: 1_733_100_050,
                is_outgoing: true,
                service_action: Some(tg_core::models::ServiceActionRecord {
                    kind: "phone_call".to_string(),
                    call_id: Some(9001),
                    is_video: false,
                    is_missed: false,
                    duration_secs: Some(135),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .expect("save answered call");

        vault
            .save_message(&MessageRecord {
                chat_id: 4242,
                message_id: 11,
                text: "Пропущенный видеозвонок".to_string(),
                sent_at: 1_733_100_090,
                is_outgoing: false,
                service_action: Some(tg_core::models::ServiceActionRecord {
                    kind: "phone_call".to_string(),
                    call_id: Some(9002),
                    is_video: true,
                    is_missed: true,
                    duration_secs: None,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .expect("save missed call");

        vault
            .save_message(&MessageRecord {
                chat_id: 4242,
                message_id: 12,
                text: "🐱".to_string(),
                sent_at: 1_733_100_120,
                has_media: true,
                media_kind: Some(MediaKind::Sticker),
                document_id_str: Some("5299887766554433221".to_string()),
                ..Default::default()
            })
            .expect("save sticker doc id");

        let sticker_loaded = vault.get_message(4242, 12).unwrap().unwrap();
        assert_eq!(
            sticker_loaded.document_id_str.as_deref(),
            Some("5299887766554433221")
        );

        let all_calls = vault.list_local_call_logs(false, 20).expect("list all calls");
        assert_eq!(all_calls.len(), 2);
        assert_eq!(all_calls[0].call_id, 9002);
        assert!(all_calls[0].missed);
        assert!(all_calls[0].is_video);
        assert_eq!(all_calls[0].peer_title, "Alice");

        let missed_calls = vault.list_local_call_logs(true, 20).expect("list missed calls");
        assert_eq!(missed_calls.len(), 1);
        assert_eq!(missed_calls[0].call_id, 9002);
    }

    #[test]
    fn test_step22_archive_and_delete_chat() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("step22_archive_delete.db");
        let media_root = tmp.path().join("media");
        let vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: -100123456,
                chat_type: ChatType::Supergroup,
                title: "Test Group".to_string(),
                updated_at: 1_733_200_000,
                is_archived: false,
                ..Default::default()
            })
            .expect("upsert group");

        vault
            .update_chat_archived(-100123456, true)
            .expect("archive chat");
        let archived = vault.get_chat(-100123456).unwrap().unwrap();
        assert!(archived.is_archived);

        vault
            .update_chat_archived(-100123456, false)
            .expect("unarchive chat");
        let unarchived = vault.get_chat(-100123456).unwrap().unwrap();
        assert!(!unarchived.is_archived);

        vault.delete_chat(-100123456).expect("delete chat");
        assert!(vault.get_chat(-100123456).unwrap().is_none());
    }

    #[test]
    fn test_step24_save_messages_batch_single_tx() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("step24_batch.db");
        let media_root = tmp.path().join("media");
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 424242,
                chat_type: ChatType::Private,
                title: "Fast Batch Peer".to_string(),
                updated_at: 1_733_200_000,
                ..Default::default()
            })
            .expect("upsert chat");

        let batch: Vec<MessageRecord> = (1..=50)
            .map(|i| MessageRecord {
                chat_id: 424242,
                message_id: i,
                sender_id: Some(424242),
                sender_name: Some("Fast Batch Peer".to_string()),
                text: format!("Быстрое сообщение #{i}"),
                sent_at: 1_733_200_000 + i,
                is_outgoing: i % 2 == 0,
                ..Default::default()
            })
            .collect();

        let saved = vault.save_messages_batch(&batch).expect("batch save");
        assert_eq!(saved, 50);

        let loaded = vault.list_messages(424242, 60, 0).expect("list messages");
        assert_eq!(loaded.len(), 50);
        assert_eq!(loaded[0].message_id, 50);
        assert_eq!(loaded[49].message_id, 1);

        let hits = vault
            .search_messages("сообщение", Some(424242), false, 10)
            .expect("fts search");
        assert_eq!(hits.len(), 10);

        // Verify local-only read mark resets unread_count cleanly
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 424242,
                chat_type: ChatType::Private,
                title: "Fast Batch Peer".to_string(),
                unread_count: 5,
                updated_at: 1_733_200_100,
                ..Default::default()
            })
            .expect("upsert unread");
        vault.mark_chat_read_local(424242).expect("mark read local");
        let after = vault.get_chat(424242).expect("get chat").expect("exists");
        assert_eq!(after.unread_count, 0);
    }

    #[test]
    fn test_step25_catalog_gifts_backdrop_and_chronological_export() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut vault = Vault::open_in_memory(tmp.path()).expect("vault");

        let backdrop = tg_core::models::ProfileBackdropInfo {
            color_id: Some(7),
            bg_colors: vec!["#6b3fa0".to_string(), "#3a1f63".to_string()],
            accent_color: Some("#8f5bd8".to_string()),
            background_emoji_id_str: Some("5368324170671202286".to_string()),
            gift_emoji_id_str: None,
        };
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 909090,
                chat_type: ChatType::Private,
                title: "Алиса".to_string(),
                unread_count: 0,
                updated_at: 1_735_000_000,
                profile_backdrop: Some(backdrop.clone()),
                ..Default::default()
            })
            .expect("upsert chat with backdrop");

        let loaded_chat = vault.get_chat(909090).expect("get chat").expect("exists");
        assert_eq!(loaded_chat.profile_backdrop, Some(backdrop));

        vault
            .save_sticker_catalog_cache(r#"{"stickers":[],"custom_emojis":[],"gifs":[],"effective_premium":true}"#, 1000)
            .expect("save sticker catalog");
        let (cat_json, cat_ts) = vault
            .get_sticker_catalog_cache()
            .expect("get sticker catalog")
            .expect("catalog present");
        assert_eq!(cat_ts, 1000);
        assert!(cat_json.contains("effective_premium"));

        vault
            .upsert_peer_gifts_cache(909090, r#"[{"id":1,"title":"Rose"}]"#, 2000)
            .expect("save peer gifts");
        let gifts_hit = vault
            .get_peer_gifts_cache(909090, 3600, 2500)
            .expect("get peer gifts")
            .expect("fresh hit");
        assert!(gifts_hit.contains("Rose"));

        let msgs = vec![
            MessageRecord {
                chat_id: 909090,
                message_id: 3,
                text: "Третье".to_string(),
                sent_at: 300,
                ..Default::default()
            },
            MessageRecord {
                chat_id: 909090,
                message_id: 1,
                text: "Первое".to_string(),
                sent_at: 100,
                ..Default::default()
            },
            MessageRecord {
                chat_id: 909090,
                message_id: 2,
                text: "Второе".to_string(),
                sent_at: 200,
                ..Default::default()
            },
        ];
        vault.save_messages_batch(&msgs).expect("save batch");
        let chrono = vault
            .list_all_messages_chronological(909090, 500)
            .expect("chrono export");
        assert_eq!(chrono.len(), 3);
        assert_eq!(chrono[0].message_id, 1);
        assert_eq!(chrono[1].message_id, 2);
        assert_eq!(chrono[2].message_id, 3);
    }

    #[test]
    fn test_step26_read_outbox_status_timestamps_and_service_peer() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("step26_meta.db");
        let media_root = tmp.path().join("media");
        let vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 5511,
                chat_type: ChatType::Private,
                title: "Алиса".to_string(),
                is_online: true,
                last_seen_text: Some("в сети".to_string()),
                read_outbox_max_id: Some(100),
                status_online_expires_at: Some(1_800_000_300),
                ..Default::default()
            })
            .expect("upsert user chat");

        let loaded = vault.get_chat(5511).unwrap().unwrap();
        assert_eq!(loaded.read_outbox_max_id, Some(100));
        assert_eq!(loaded.status_online_expires_at, Some(1_800_000_300));
        assert!(loaded.is_online);

        // Advancing read_outbox_max_id monotonically
        let updated = vault.update_chat_read_outbox(5511, 125).unwrap().unwrap();
        assert_eq!(updated.read_outbox_max_id, Some(125));
        // Smaller max_id must not regress
        let non_regressed = vault.update_chat_read_outbox(5511, 90).unwrap().unwrap();
        assert_eq!(non_regressed.read_outbox_max_id, Some(125));

        // Transition to offline with exact was_online timestamp
        vault
            .update_user_status_meta_with_ts(
                5511,
                false,
                Some("был(а) только что"),
                Some(1_800_000_120),
                None,
            )
            .expect("update offline status");
        let offline = vault.get_chat(5511).unwrap().unwrap();
        assert!(!offline.is_online);
        assert_eq!(offline.status_was_online_at, Some(1_800_000_120));
        assert_eq!(offline.status_online_expires_at, None);

        // Telegram service account 777000 must NEVER appear online
        vault
            .upsert_chat(&ChatRecord {
                chat_id: 777000,
                chat_type: ChatType::Private,
                title: "Telegram".to_string(),
                is_online: true,
                ..Default::default()
            })
            .expect("upsert service chat");
        let tg_service = vault.get_chat(777000).unwrap().unwrap();
        assert!(!tg_service.is_online);
        assert_eq!(
            tg_service.last_seen_text.as_deref(),
            Some("служебные уведомления")
        );
    }

    #[test]
    fn test_step29_fts_map_no_duplicates_and_unread_memory_helpers() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("step29_fts_map.db");
        let media_root = tmp.path().join("media");
        let mut vault = Vault::open(&db_path, &media_root).expect("open vault");

        vault
            .upsert_chat(&ChatRecord {
                chat_id: 4242,
                chat_type: ChatType::Private,
                title: "Step 29 Peer".to_string(),
                unread_count: 0,
                ..Default::default()
            })
            .expect("upsert chat");

        let msg = MessageRecord {
            chat_id: 4242,
            message_id: 10,
            text: "Первая версия документа".to_string(),
            sent_at: 1_700_000_000,
            ..Default::default()
        };
        vault.save_message(&msg).expect("save_message 1");
        vault.save_message(&msg).expect("save_message identical");
        vault
            .save_messages_batch(&[MessageRecord {
                text: "Обновлённый батч документа".to_string(),
                ..msg.clone()
            }])
            .expect("save_messages_batch update");
        vault
            .record_message_edit(4242, 10, "Финальная редакция документа", 1_700_000_050)
            .expect("record edit");

        let hits_old = vault
            .search_messages("Обновлённый", Some(4242), true, 10)
            .expect("search old");
        assert_eq!(hits_old.len(), 1);
        assert!(hits_old[0].is_from_edit_history);

        let hits_cur = vault
            .search_messages("Финальная", Some(4242), true, 10)
            .expect("search current");
        assert_eq!(hits_cur.len(), 1);
        assert!(!hits_cur[0].is_from_edit_history);

        let hits_dropped = vault
            .search_messages("Первая", Some(4242), true, 10)
            .expect("search dropped");
        assert!(hits_dropped.is_empty());

        assert_eq!(vault.increment_unread_count(4242).unwrap(), 1);
        assert_eq!(vault.increment_unread_count(4242).unwrap(), 2);
        assert!(vault.set_unread_count(4242, 0).unwrap());
        assert_eq!(vault.get_chat(4242).unwrap().unwrap().unread_count, 0);

        vault.shrink_idle_memory();
        vault.shrink_idle_memory_passive();

        let updated = vault.set_all_chats_muted(true).unwrap();
        assert!(updated >= 1);
        assert!(vault.get_chat(4242).unwrap().unwrap().is_muted);
        let unmuted = vault.set_all_chats_muted(false).unwrap();
        assert!(unmuted >= 1);
        assert!(!vault.get_chat(4242).unwrap().unwrap().is_muted);

        let me_id = 777_888_i64;
        vault
            .upsert_chat(&ChatRecord {
                chat_id: me_id,
                chat_type: ChatType::Private,
                title: "Избранное".to_string(),
                unread_count: 3,
                last_message_outgoing: false,
                ..Default::default()
            })
            .unwrap();
        vault
            .save_message(&MessageRecord {
                chat_id: me_id,
                message_id: 1,
                sender_id: Some(me_id),
                text: "saved note".to_string(),
                sent_at: 100,
                is_outgoing: false,
                ..Default::default()
            })
            .unwrap();
        let fixed = vault.normalize_saved_messages_outgoing(me_id).unwrap();
        assert_eq!(fixed, 1);
        let saved_msgs = vault.list_messages(me_id, 10, 0).unwrap();
        assert!(saved_msgs[0].is_outgoing);
        let saved_chat = vault.get_chat(me_id).unwrap().unwrap();
        assert!(saved_chat.last_message_outgoing);
        assert_eq!(saved_chat.unread_count, 0);
    }

    #[test]
    fn test_sqlite_session_has_authorized_user() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let missing = tmp.path().join("missing.session");
        assert!(!sqlite_session_has_authorized_user(&missing));

        let create_schema = |p: &Path| {
            let conn = rusqlite::Connection::open(p).expect("create session db");
            conn.execute_batch(
                "CREATE TABLE dc_home (dc_id INTEGER NOT NULL, PRIMARY KEY(dc_id));
                 CREATE TABLE dc_option (dc_id INTEGER NOT NULL, ipv4 TEXT NOT NULL, ipv6 TEXT NOT NULL, auth_key BLOB, PRIMARY KEY (dc_id));
                 CREATE TABLE peer_info (peer_id INTEGER NOT NULL, hash INTEGER, subtype INTEGER, PRIMARY KEY (peer_id));
                 CREATE TABLE update_state (pts INTEGER NOT NULL, qts INTEGER NOT NULL, date INTEGER NOT NULL, seq INTEGER NOT NULL);
                 CREATE TABLE channel_state (peer_id INTEGER NOT NULL, pts INTEGER NOT NULL, PRIMARY KEY (peer_id));
                 INSERT INTO dc_option (dc_id, ipv4, ipv6, auth_key) VALUES (2, '149.154.167.41:443', '[::1]:443', X'00112233');",
            )
            .expect("init schema");
            conn
        };

        let pending_qr_path = tmp.path().join("pending_qr.session");
        {
            let conn = create_schema(&pending_qr_path);
            assert!(!sqlite_session_has_authorized_user(&pending_qr_path));

            conn.execute(
                "INSERT INTO peer_info (peer_id, hash, subtype) VALUES (123, 456, 1)",
                [],
            )
            .expect("insert self peer");
        }
        assert!(sqlite_session_has_authorized_user(&pending_qr_path));

        let update_state_only = tmp.path().join("update_state_only.session");
        {
            let conn = create_schema(&update_state_only);
            conn.execute(
                "INSERT INTO update_state (pts, qts, date, seq) VALUES (1, 1, 1700000000, 1)",
                [],
            )
            .expect("insert update_state");
        }
        assert!(sqlite_session_has_authorized_user(&update_state_only));
    }
}
