use rusqlite::Connection;
use crate::error::StorageResult;

pub(crate) fn apply_pragmas_and_migrations(conn: &Connection) -> StorageResult<()> {
    conn.execute_batch(
        r#"
        PRAGMA busy_timeout = 5000;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA cache_size = -8000;
        PRAGMA mmap_size = 0;
        PRAGMA journal_size_limit = 8388608;
        PRAGMA temp_store = MEMORY;

        CREATE TABLE IF NOT EXISTS chats (
            chat_id INTEGER PRIMARY KEY,
            chat_type TEXT NOT NULL,
            title TEXT NOT NULL,
            username TEXT,
            unread_count INTEGER NOT NULL DEFAULT 0,
            last_message_id INTEGER,
            updated_at INTEGER NOT NULL,
            is_pinned INTEGER NOT NULL DEFAULT 0,
            is_archived INTEGER NOT NULL DEFAULT 0,
            is_muted INTEGER NOT NULL DEFAULT 0,
            last_message_sender TEXT,
            folder_tags_json TEXT NOT NULL DEFAULT '[]',
            is_bot INTEGER NOT NULL DEFAULT 0,
            is_contact INTEGER NOT NULL DEFAULT 0,
            participants_count INTEGER,
            can_send_messages INTEGER NOT NULL DEFAULT 1,
            photo_id INTEGER,
            stripped_thumb BLOB,
            peer_status_json TEXT NOT NULL DEFAULT '{}',
            read_inbox_max_id INTEGER
        );

        CREATE TABLE IF NOT EXISTS messages (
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
            media_kind TEXT,
            media_file_name TEXT,
            media_duration_secs INTEGER,
            media_size_bytes INTEGER,
            reactions_json TEXT NOT NULL DEFAULT '[]',
            fwd_from_name TEXT,
            fwd_from_chat_id INTEGER,
            fwd_from_msg_id INTEGER,
            grouped_id INTEGER,
            grouped_id_str TEXT,
            views INTEGER,
            forwards INTEGER,
            post_author TEXT,
            media_width INTEGER,
            media_height INTEGER,
            entities_json TEXT NOT NULL DEFAULT '[]',
            media_meta_json TEXT NOT NULL DEFAULT '{}',
            media_unread INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (chat_id, message_id)
        );

        CREATE INDEX IF NOT EXISTS idx_messages_chat_time ON messages (chat_id, sent_at DESC);
        CREATE INDEX IF NOT EXISTS idx_messages_msg_id ON messages (message_id);

        CREATE TABLE IF NOT EXISTS message_edits (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            chat_id INTEGER NOT NULL,
            message_id INTEGER NOT NULL,
            old_text TEXT NOT NULL,
            edited_at INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_edits_msg ON message_edits (chat_id, message_id, edited_at ASC);

        CREATE TABLE IF NOT EXISTS media_files (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            chat_id INTEGER NOT NULL,
            message_id INTEGER NOT NULL,
            kind TEXT NOT NULL,
            local_path TEXT NOT NULL,
            original_name TEXT,
            mime_type TEXT,
            size_bytes INTEGER NOT NULL,
            is_ttl INTEGER NOT NULL DEFAULT 0,
            saved_at INTEGER NOT NULL,
            duration_secs INTEGER
        );

        CREATE INDEX IF NOT EXISTS idx_media_msg ON media_files (chat_id, message_id);

        CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
            chat_id UNINDEXED,
            message_id UNINDEXED,
            is_edit UNINDEXED,
            body,
            tokenize='unicode61'
        );

        CREATE TABLE IF NOT EXISTS chat_folders (
            id INTEGER PRIMARY KEY,
            title TEXT NOT NULL,
            icon TEXT NOT NULL DEFAULT 'folder',
            include_private INTEGER NOT NULL DEFAULT 0,
            include_groups INTEGER NOT NULL DEFAULT 0,
            include_channels INTEGER NOT NULL DEFAULT 0,
            include_bots INTEGER NOT NULL DEFAULT 0,
            include_contacts INTEGER NOT NULL DEFAULT 0,
            include_non_contacts INTEGER NOT NULL DEFAULT 0,
            exclude_muted INTEGER NOT NULL DEFAULT 0,
            exclude_read INTEGER NOT NULL DEFAULT 0,
            exclude_archived INTEGER NOT NULL DEFAULT 0,
            included_chat_ids_json TEXT NOT NULL DEFAULT '[]',
            excluded_chat_ids_json TEXT NOT NULL DEFAULT '[]',
            sort_order INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS doc_meta (
            document_id INTEGER PRIMARY KEY,
            raw_tl BLOB NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS chat_scroll_state (
            chat_id INTEGER PRIMARY KEY,
            anchor_message_id INTEGER,
            anchor_offset_px REAL NOT NULL DEFAULT 0,
            at_bottom INTEGER NOT NULL DEFAULT 1,
            updated_at INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS peer_info_cache (
            chat_id INTEGER PRIMARY KEY,
            details_json TEXT NOT NULL,
            cached_at INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS avatar_cache_state (
            peer_id INTEGER PRIMARY KEY,
            has_avatar INTEGER NOT NULL DEFAULT 0,
            checked_at INTEGER NOT NULL DEFAULT 0
        );
        "#,
    )?;

    // Safe migrations for existing databases
    {
        let mut chat_stmt = conn.prepare("PRAGMA table_info(chats)")?;
        let chat_cols: Vec<String> = chat_stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .collect();

        if !chat_cols.is_empty() {
            if !chat_cols.iter().any(|c| c == "is_pinned") {
                conn.execute("ALTER TABLE chats ADD COLUMN is_pinned INTEGER NOT NULL DEFAULT 0", [])?;
            }
            if !chat_cols.iter().any(|c| c == "is_archived") {
                conn.execute("ALTER TABLE chats ADD COLUMN is_archived INTEGER NOT NULL DEFAULT 0", [])?;
            }
            if !chat_cols.iter().any(|c| c == "is_muted") {
                conn.execute("ALTER TABLE chats ADD COLUMN is_muted INTEGER NOT NULL DEFAULT 0", [])?;
            }
            if !chat_cols.iter().any(|c| c == "last_message_sender") {
                conn.execute("ALTER TABLE chats ADD COLUMN last_message_sender TEXT", [])?;
            }
            if !chat_cols.iter().any(|c| c == "folder_tags_json") {
                conn.execute(
                    "ALTER TABLE chats ADD COLUMN folder_tags_json TEXT NOT NULL DEFAULT '[]'",
                    [],
                )?;
            }
            if !chat_cols.iter().any(|c| c == "is_bot") {
                conn.execute("ALTER TABLE chats ADD COLUMN is_bot INTEGER NOT NULL DEFAULT 0", [])?;
            }
            if !chat_cols.iter().any(|c| c == "is_contact") {
                conn.execute("ALTER TABLE chats ADD COLUMN is_contact INTEGER NOT NULL DEFAULT 0", [])?;
            }
            if !chat_cols.iter().any(|c| c == "participants_count") {
                conn.execute("ALTER TABLE chats ADD COLUMN participants_count INTEGER", [])?;
            }
            if !chat_cols.iter().any(|c| c == "can_send_messages") {
                conn.execute("ALTER TABLE chats ADD COLUMN can_send_messages INTEGER NOT NULL DEFAULT 1", [])?;
            }
            if !chat_cols.iter().any(|c| c == "photo_id") {
                conn.execute("ALTER TABLE chats ADD COLUMN photo_id INTEGER", [])?;
            }
            if !chat_cols.iter().any(|c| c == "stripped_thumb") {
                conn.execute("ALTER TABLE chats ADD COLUMN stripped_thumb BLOB", [])?;
            }
            if !chat_cols.iter().any(|c| c == "peer_status_json") {
                conn.execute(
                    "ALTER TABLE chats ADD COLUMN peer_status_json TEXT NOT NULL DEFAULT '{}'",
                    [],
                )?;
            }
            if !chat_cols.iter().any(|c| c == "read_inbox_max_id") {
                conn.execute("ALTER TABLE chats ADD COLUMN read_inbox_max_id INTEGER", [])?;
            }
        }
    }

    let mut stmt = conn.prepare("PRAGMA table_info(messages)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();

    if !cols.iter().any(|c| c == "media_kind") {
        conn.execute("ALTER TABLE messages ADD COLUMN media_kind TEXT", [])?;
    }
    if !cols.iter().any(|c| c == "media_file_name") {
        conn.execute("ALTER TABLE messages ADD COLUMN media_file_name TEXT", [])?;
    }
    if !cols.iter().any(|c| c == "media_duration_secs") {
        conn.execute("ALTER TABLE messages ADD COLUMN media_duration_secs INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "media_size_bytes") {
        conn.execute("ALTER TABLE messages ADD COLUMN media_size_bytes INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "reactions_json") {
        conn.execute(
            "ALTER TABLE messages ADD COLUMN reactions_json TEXT NOT NULL DEFAULT '[]'",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "fwd_from_name") {
        conn.execute("ALTER TABLE messages ADD COLUMN fwd_from_name TEXT", [])?;
    }
    if !cols.iter().any(|c| c == "fwd_from_chat_id") {
        conn.execute("ALTER TABLE messages ADD COLUMN fwd_from_chat_id INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "fwd_from_msg_id") {
        conn.execute("ALTER TABLE messages ADD COLUMN fwd_from_msg_id INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "grouped_id") {
        conn.execute("ALTER TABLE messages ADD COLUMN grouped_id INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "grouped_id_str") {
        conn.execute("ALTER TABLE messages ADD COLUMN grouped_id_str TEXT", [])?;
    }
    if !cols.iter().any(|c| c == "views") {
        conn.execute("ALTER TABLE messages ADD COLUMN views INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "forwards") {
        conn.execute("ALTER TABLE messages ADD COLUMN forwards INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "post_author") {
        conn.execute("ALTER TABLE messages ADD COLUMN post_author TEXT", [])?;
    }
    if !cols.iter().any(|c| c == "media_width") {
        conn.execute("ALTER TABLE messages ADD COLUMN media_width INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "media_height") {
        conn.execute("ALTER TABLE messages ADD COLUMN media_height INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "entities_json") {
        conn.execute(
            "ALTER TABLE messages ADD COLUMN entities_json TEXT NOT NULL DEFAULT '[]'",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "media_meta_json") {
        conn.execute(
            "ALTER TABLE messages ADD COLUMN media_meta_json TEXT NOT NULL DEFAULT '{}'",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "media_unread") {
        conn.execute(
            "ALTER TABLE messages ADD COLUMN media_unread INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }

    let mut media_stmt = conn.prepare("PRAGMA table_info(media_files)")?;
    let media_cols: Vec<String> = media_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !media_cols.iter().any(|c| c == "duration_secs") {
        conn.execute("ALTER TABLE media_files ADD COLUMN duration_secs INTEGER", [])?;
    }

    let mut folder_stmt = conn.prepare("PRAGMA table_info(chat_folders)")?;
    let folder_cols: Vec<String> = folder_stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();

    if !folder_cols.iter().any(|c| c == "include_bots") {
        conn.execute(
            "ALTER TABLE chat_folders ADD COLUMN include_bots INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !folder_cols.iter().any(|c| c == "include_contacts") {
        conn.execute(
            "ALTER TABLE chat_folders ADD COLUMN include_contacts INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !folder_cols.iter().any(|c| c == "include_non_contacts") {
        conn.execute(
            "ALTER TABLE chat_folders ADD COLUMN include_non_contacts INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !folder_cols.iter().any(|c| c == "exclude_muted") {
        conn.execute(
            "ALTER TABLE chat_folders ADD COLUMN exclude_muted INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !folder_cols.iter().any(|c| c == "exclude_read") {
        conn.execute(
            "ALTER TABLE chat_folders ADD COLUMN exclude_read INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !folder_cols.iter().any(|c| c == "exclude_archived") {
        conn.execute(
            "ALTER TABLE chat_folders ADD COLUMN exclude_archived INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }

    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS peer_photos (
            peer_id INTEGER PRIMARY KEY,
            photo_id INTEGER,
            stripped_thumb BLOB,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS available_reactions_cache (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            hash INTEGER NOT NULL DEFAULT 0,
            reactions_json TEXT NOT NULL DEFAULT '[]',
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS sticker_catalog_cache (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            catalog_json TEXT NOT NULL DEFAULT '{}',
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS peer_gifts_cache (
            chat_id INTEGER PRIMARY KEY,
            gifts_json TEXT NOT NULL DEFAULT '[]',
            cached_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS peer_directory (
            chat_id INTEGER PRIMARY KEY,
            chat_type TEXT NOT NULL,
            title TEXT NOT NULL,
            username TEXT,
            access_hash INTEGER,
            participants_count INTEGER,
            is_verified INTEGER NOT NULL DEFAULT 0,
            is_premium INTEGER NOT NULL DEFAULT 0,
            is_bot INTEGER NOT NULL DEFAULT 0,
            can_send_messages INTEGER NOT NULL DEFAULT 1,
            photo_id INTEGER,
            stripped_thumb BLOB,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_peer_directory_username ON peer_directory (username);
        CREATE TABLE IF NOT EXISTS messages_fts_map (
            chat_id INTEGER NOT NULL,
            message_id INTEGER NOT NULL,
            fts_rowid INTEGER NOT NULL,
            PRIMARY KEY (chat_id, message_id)
        );
        CREATE INDEX IF NOT EXISTS idx_messages_deleted ON messages (is_deleted, deleted_at DESC);
        CREATE INDEX IF NOT EXISTS idx_messages_edited ON messages (edited_at);
        CREATE INDEX IF NOT EXISTS idx_chats_order ON chats (is_pinned DESC, updated_at DESC);
        CREATE INDEX IF NOT EXISTS idx_messages_chat_sent_id ON messages (chat_id, sent_at DESC, message_id DESC);
        CREATE INDEX IF NOT EXISTS idx_messages_media_kind ON messages (media_kind, sent_at DESC) WHERE has_media = 1 AND is_deleted = 0;
        CREATE INDEX IF NOT EXISTS idx_messages_chat_media_sent ON messages (chat_id, sent_at DESC, message_id DESC) WHERE has_media = 1 AND is_deleted = 0 AND media_kind IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_media_files_chat_saved ON media_files (chat_id, saved_at DESC, id DESC);
        "#,
    )?;

    let has_fts_map: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM messages_fts_map LIMIT 1)",
            [],
            |r| r.get::<_, i32>(0),
        )
        .unwrap_or(0)
        != 0;
    if !has_fts_map {
        let _ = conn.execute(
            "INSERT OR REPLACE INTO messages_fts_map (chat_id, message_id, fts_rowid) SELECT chat_id, message_id, rowid FROM messages_fts WHERE is_edit = 0",
            [],
        );
    }

    Ok(())
}
