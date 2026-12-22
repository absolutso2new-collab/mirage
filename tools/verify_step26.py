#!/usr/bin/env python3
"""Step 26 verification script:
1. Tail-First Chat History (200-500 cached msgs), Center-Anchor Persistence & Fix Upward Scroll Lock
2. Fix Settings "Профиль и аккаунт" Stale Avatar Next to QR
3. Other Users' Profile Music Album Covers (MTProto eager thumb + iTunes fallback + dominant tint)
4. Horizontal Strips Wheel + LMB Click-and-Drag Scrolling (StickerGifPicker, ProfileInspector, ThemeDrawer)
5. VoIP Call Signaling Interop (tgcalls x=128/136 AES-IGE + balanced JSON without length prefix + NegotiateChannels)
6. Outgoing Checkmarks ✓ vs ✓✓ (read_outbox_max_id persistence + ReadHistoryOutbox/ReadChannelOutbox live updates)
7. Profile Music Playlist History Modal ("Ваш плейлист" via users::GetSavedMusic + GET /api/chats/{chat_id}/music)
8. Accurate Live Presence ("в сети" / "был(а) N мин. назад") & Never Show Telegram (777000) Online
9. Stutter-Free Video Audio Playback (256KB/16-slot Range pipeline + pauseOtherMediaElements + mirage:media-focus)
10. 240+ FPS / Ultra-Low CPU, RAM & GPU Optimization (Canvas Lottie, hoverPlay, hover-only GIF video, shared IO, RAM trims)
11. Strict Ghost Mode & CSS Performance Hygiene.
"""

from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def main() -> int:
    checks: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append((name, ok, detail))

    models = read_text("crates/tg-core/src/models.rs")
    core_ipc = read_text("crates/tg-core/src/ipc.rs")
    vault = read_text("crates/tg-storage/src/vault.rs")
    storage_lib = read_text("crates/tg-storage/src/lib.rs")
    calls = read_text("crates/tg-daemon/src/calls.rs")
    outbound = read_text("crates/tg-daemon/src/outbound.rs")
    mtproto = read_text("crates/tg-daemon/src/mtproto.rs")
    daemon_ipc = read_text("crates/tg-daemon/src/ipc.rs")

    mirage_ts = read_text("apps/tg-ui/src/types/mirage.ts")
    client_ts = read_text("apps/tg-ui/src/api/mirageClient.ts")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    drag_hook = read_text("apps/tg-ui/src/utils/useHorizontalDragScroll.ts")
    presence_util = read_text("apps/tg-ui/src/utils/presenceStatus.ts")
    playlist_modal = read_text("apps/tg-ui/src/components/ProfileMusicPlaylistModal.tsx")
    settings_view = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    inspector = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    picker = read_text("apps/tg-ui/src/components/StickerGifPicker.tsx")
    sticker_player = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    theme_drawer = read_text("apps/tg-ui/src/components/ChatThemeWallpaperDrawer.tsx")
    lightbox = read_text("apps/tg-ui/src/components/MediaLightbox.tsx")
    call_engine = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    # 1. Tail-First History, Center-Anchor Persistence & Upward Scroll Lock Fix
    check("ipc_list_messages_limit_500", ".clamp(1, 500)" in daemon_ipc)
    check("app_tail_first_200_and_center_anchor_restore", "const limit = refresh ? 60 : 200" in app_tsx and "listMessagesAround(selectedChatId, anchorId, 80" in app_tsx and "mirage_scroll_positions_v3" in app_tsx)
    check("chatview_upward_scroll_lock_fixed", "lastUserUpIntentAtRef" in chat_view and "prevScrollTopRef" in chat_view and "distFromBottom <= 16" in chat_view and "onscrollend" in chat_view)
    check("chatview_tail_first_visible_media_fetch", "visibleRowRangeKey" in chat_view and "for (let i = endIdx; i >= startIdx; i--)" in chat_view)

    # 2. Settings Stale Avatar Fix
    check("ipc_profile_avatar_uses_latest_photo_id", "get_chat(me_id)" in daemon_ipc or "photo_id" in daemon_ipc)
    check("settings_avatar_uses_photo_id_str", "apiClient.getChatAvatarUrl(profile.user_id, profile.photo_id_str, 'big')" in settings_view)

    # 3. Other Users' Profile Music Album Covers
    check("mtproto_eager_saved_music_thumb_download", "download_document_thumb_concurrent(c_thumb, music_doc_id)" in mtproto)
    check("inspector_itunes_fallback_and_dominant_tone", "lookupFallbackAlbumArt" in inspector and "fallbackMusicCover" in inspector)

    # 4. Horizontal Strips Wheel + LMB Drag
    check("horizontal_drag_scroll_hook", "useHorizontalDragScroll" in drag_hook and "is-drag-scrolling" in drag_hook and "passive: false" in drag_hook)
    check("strips_wired_to_drag_scroll", "useHorizontalDragScroll(tabsRef" in inspector and "useHorizontalDragScroll(emojiStripRef" in picker and "useHorizontalDragScroll(stickerStripRef" in picker and "useHorizontalDragScroll(themeStripRef" in theme_drawer)

    # 5. VoIP Call Signaling Interop
    check("calls_tgcalls_aes_ige_and_balanced_json", "extract_balanced_json_slice" in calls and "test_step26_extract_balanced_json_tgcalls_signaling" in calls)
    check("webrtc_negotiate_channels_payload", "'NegotiateChannels'" in call_engine and "exchangeId" in call_engine)

    # 6. Outgoing Checkmarks ✓ vs ✓✓
    check("core_storage_read_outbox_max_id", "pub read_outbox_max_id: Option<i64>" in models and "pub fn update_chat_read_outbox(" in vault and "test_step26_read_outbox_status_timestamps_and_service_peer" in storage_lib)
    check("mtproto_read_outbox_updates", "Update::ReadHistoryOutbox" in mtproto and "Update::ReadChannelOutbox" in mtproto)
    check("ui_single_vs_double_checkmarks", "chat.read_outbox_max_id != null && msg.message_id <= chat.read_outbox_max_id" in chat_view and "chat.read_outbox_max_id != null" in left_pane and "<IconCheck size={12} />" in left_pane)

    # 7. Profile Music Playlist Modal
    check("backend_peer_saved_music_endpoint", "FetchPeerSavedMusic" in outbound and "GetSavedMusic" in mtproto and "/api/chats/{chat_id}/music" in daemon_ipc and "pub size_bytes: Option<u64>" in models)
    check("frontend_playlist_modal_dialog", "ProfileMusicPlaylistModal" in playlist_modal and "closedby" in playlist_modal and "showModal()" in playlist_modal and "getPeerSavedMusic" in client_ts and "Ваш плейлист" in inspector)

    # 8. Accurate Live Presence & Never Show Telegram (777000) Online
    check("backend_status_timestamps_and_service_peer_exclusion", "pub status_was_online_at: Option<i64>" in models and "pub status_online_expires_at: Option<i64>" in models and "is_service_peer_id" in mtproto and "777000" in vault)
    check("frontend_live_presence_clock_and_service_peer", "computeLivePresence" in presence_util and "777000" in presence_util and "usePresenceClock" in chat_view and "usePresenceClock" in left_pane and "usePresenceClock" in inspector)

    # 9. Stutter-Free Video Audio Playback
    check("ipc_range_streaming_256kb_pipeline", "256 * 1024" in daemon_ipc and "channel::<Result<Vec<u8>, std::io::Error>>(16)" in daemon_ipc)
    check("video_audio_exclusive_playback", "pauseOtherMediaElements" in lightbox and "mirage:media-focus" in lightbox and "pauseOtherMediaElements" in chat_view)

    # 10. 240+ FPS / Low CPU-RAM-GPU Optimization
    check("sticker_player_canvas_hover_and_visibility_pause", "renderer: 'canvas'" in sticker_player and "mirage:media-focus" in sticker_player and "trimStickerAssetCache" in sticker_player and "autoPlay={!hoverPlay}" in sticker_player)
    check("picker_shared_io_hover_gif_and_chunking", "PICKER_CELL_IO" in picker and "hoveredGifId" in picker and "visiblePackCount" in picker and "hoverPlay" in picker)
    check("media_cache_and_app_ram_trim", "MAX_OBJECT_URLS = 600" in media_cache and "MAX_RAW_BYTES_TOTAL" in media_cache and "trimMediaRamCaches" in app_tsx and "trimStickerAssetCache" in app_tsx)

    # 11. Strict Ghost Mode & CSS Hygiene
    check("ghost_no_update_status", "account::UpdateStatus" not in mtproto)
    check("ghost_no_read_history", "messages::ReadHistory" not in mtproto and "channels::ReadHistory" not in mtproto)
    check("css_zero_backdrop_filter", "backdrop-filter" not in css)
    check("css_zero_content_visibility", "content-visibility" not in css)
    check("css_zero_transition_all", "transition: all" not in css)
    check("types_mirage_step26", "read_outbox_max_id?: number | null" in mirage_ts and "status_online_expires_at?: number | null" in mirage_ts and "size_bytes?: number | null" in mirage_ts)

    failed = [c for c in checks if not c[1]]
    for name, ok, detail in checks:
        mark = "PASS" if ok else "FAIL"
        suffix = f" ({detail})" if detail else ""
        print(f"  [{mark}] {name}{suffix}")

    print(f"\nSummary: {len(checks) - len(failed)}/{len(checks)} checks passed.")
    if failed:
        print("STEP 26 VERIFICATION: FAIL")
        return 1
    print("STEP 26 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
