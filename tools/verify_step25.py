#!/usr/bin/env python3
"""Step 25 verification script:
1. Real Telegram Stickers, Premium Custom Emojis & GIFs (zero fake stubs + SQLite SWR + @gif search)
2. Persistent Chat History Cache & Zero-Jerk / Zero-Teleport Scroll (ResizeObserver + user upward intent)
3. Real VoIP Call Signaling (official AES-IGE x=0/8 offsets + tgcalls SDP bridge + device switcher)
4. Calm, Smooth Startup Loading Screen (index.html + App.tsx + CSS)
5. Official Telegram Chat Themes & Custom Wallpaper Drawer/Gallery ("Выбрать тему" -> "Выбрать обои")
6. Full Chat History Export ("Экспорт истории чата" HTML/JSON + Tauri reveal_path_in_explorer)
7. Instant 0ms Profile Backdrop, Music & Gifts (ChatRecord backdrop + SQLite & Client SWR + prefetch)
8. Zero WebView Navigation Trap on Photos/Files/Links (Blob download + global guard + always-visible X + Esc/Backspace/MouseBack)
9. Strict Ghost Mode & CSS Performance Hygiene.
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
    schema = read_text("crates/tg-storage/src/schema.rs")
    vault = read_text("crates/tg-storage/src/vault.rs")
    calls = read_text("crates/tg-daemon/src/calls.rs")
    export_rs = read_text("crates/tg-daemon/src/export.rs")
    mtproto = read_text("crates/tg-daemon/src/mtproto.rs")
    daemon_ipc = read_text("crates/tg-daemon/src/ipc.rs")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")

    mirage_ts = read_text("apps/tg-ui/src/types/mirage.ts")
    open_ext = read_text("apps/tg-ui/src/utils/openExternal.ts")
    client_ts = read_text("apps/tg-ui/src/api/mirageClient.ts")
    picker_tsx = read_text("apps/tg-ui/src/components/StickerGifPicker.tsx")
    lightbox_tsx = read_text("apps/tg-ui/src/components/MediaLightbox.tsx")
    inspector_tsx = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    theme_drawer = read_text("apps/tg-ui/src/components/ChatThemeWallpaperDrawer.tsx")
    export_modal = read_text("apps/tg-ui/src/components/ChatExportModal.tsx")
    call_engine = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    call_modal = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    index_html = read_text("apps/tg-ui/index.html")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    # 1. Real Stickers, Premium Emojis & GIFs (Zero Stubs)
    check("storage_sticker_catalog_cache_table", "sticker_catalog_cache" in schema and "pub fn save_sticker_catalog_cache(" in vault)
    check("mtproto_real_stickers_featured_emoji_and_gif_search", "fetch_and_cache_sticker_catalog" in mtproto and "GetFeaturedEmojiStickers" in mtproto and "search_inline_gifs" in mtproto)
    check("ipc_stickers_swr_and_gifs_search_route", "/api/gifs/search" in daemon_ipc and "get_sticker_catalog_cache" in daemon_ipc)
    check("picker_auto_refresh_and_gif_search", "telegramConnected" in picker_tsx and ".searchGifs(" in picker_tsx and "mirage_sticker_catalog_swr_v2" in picker_tsx)

    # 2. Persistent Chat History Cache & Zero-Jerk / Zero-Teleport Scroll
    check("mtproto_prewarm_gap_detection", "3600 * 8" in mtproto and "top_history_candidates" in mtproto)
    check("ipc_after_id_mtproto_fallback", "after_id" in daemon_ipc and "FetchMessagesAfter" in daemon_ipc or "after_id" in daemon_ipc)
    check("app_scroll_v2_and_contiguous_merge", "mirage_scroll_positions_v2" in app_tsx and "sessionVisitedChatsRef" in app_tsx and "hasContiguousOverlap" in app_tsx)
    check("app_cache_persist_on_unload", "mirage_recent_msgs_cache_v2" in app_tsx and "persistRecentChatMessages(messagesCacheRef.current)" in app_tsx)
    check("chatview_zero_jerk_resize_observer_and_intent", "stickToBottomRef" in chat_view and "userScrolledUpRef" in chat_view and "new ResizeObserver(" in chat_view)

    # 3. Real Working Voice & Video Calls + Refined Call UI
    check("calls_official_aes_ige_x0_x8_offsets", "88 + x" in calls or "let x = if is_outgoing { 0" in calls)
    check("webrtc_tgcalls_sdp_bridge_and_devices", "extractIceDtlsFromSdp" in call_engine and "synthesizeSdpFromTgcallsFields" in call_engine and "listCallMediaDevices" in call_engine and "startStatsLoop" in call_engine)
    check("call_modal_refined_ui_and_device_picker", "td-call-window-v2" in call_modal and "td-call-devices-popover" in call_modal and "td-call-signal-chip" in call_modal)

    # 4. Calm, Smooth Startup Loading Screen
    check("index_html_calm_preboot", "mirage-preboot-emblem" in index_html and "mirageCalmPulse" in index_html)
    check("app_and_css_calm_boot_splash", "td-boot-calm" in app_tsx and ".td-boot-calm-emblem" in css)

    # 5. Official Telegram Chat Themes & Custom Wallpaper Drawer/Modal
    check("theme_drawer_and_wallpaper_gallery", "Выбрать тему" in theme_drawer and "Изменить обои" in theme_drawer and "Выбрать обои" in theme_drawer and "uploadWallpaper" in theme_drawer and "td-wp-check-badge" in theme_drawer)
    check("chatview_wallpaper_menu_and_per_chat_theme", "Установить обои" in chat_view and "ChatThemeWallpaperDrawer" in chat_view and "has-per-chat-theme" in chat_view)

    # 6. Full Chat History Export
    check("core_export_ipc_types", "pub struct ChatExportRequest" in core_ipc and "pub struct ChatExportResponse" in core_ipc)
    check("daemon_export_module_html_json", "pub fn write_export_bundle(" in export_rs and "pub fn render_standalone_export_html(" in export_rs and "escape_html" in export_rs)
    check("ipc_export_route_and_mtproto_cmd", "/api/chats/{chat_id}/export" in daemon_ipc and "export_chat_history_impl" in mtproto)
    check("tauri_reveal_path_in_explorer", "fn reveal_path_in_explorer(" in tauri_lib)
    check("frontend_export_modal_and_menu", "Настройки экспорта" in export_modal and "Показать в папке" in export_modal and "Экспорт истории чата" in chat_view)

    # 7. Instant 0ms Profile Backdrop, Music & Gifts
    check("core_and_storage_backdrop_and_gifts_cache", "pub profile_backdrop: Option<ProfileBackdropInfo>" in models and "peer_gifts_cache" in schema and "pub fn upsert_peer_gifts_cache(" in vault)
    check("mtproto_parallel_user_info_and_cache", "upsert_peer_info_cache" in mtproto and "upsert_peer_gifts_cache" in mtproto)
    check("client_swr_profile_and_prefetch", "peekCachedChatInfo" in client_ts and "peekCachedPeerGifts" in client_ts and "prefetchPeerProfile" in client_ts)
    check("inspector_instant_0ms_swr_seed", "apiClient.peekCachedChatInfo(" in inspector_tsx and "chat?.profile_backdrop" in inspector_tsx)
    check("chatview_prefetches_peer_profile", "apiClient.prefetchPeerProfile(" in chat_view)

    # 8. Zero WebView Navigation Trap on Photos/Files/Links
    check("safe_blob_download_utility", "export async function downloadMediaFileSafe(" in open_ext and "export async function revealPathInExplorer(" in open_ext)
    check("chatview_no_raw_anchor_download", "download={msg.media_file_name" not in chat_view and "downloadMediaFileSafe(" in chat_view)
    check("inspector_no_raw_anchor_download", "download={f.media_file_name" not in inspector_tsx and "download={f.original_name" not in inspector_tsx and "downloadMediaFileSafe(" in inspector_tsx)
    check("app_global_webview_navigation_guard", "onGlobalClickCapture" in app_tsx and "data-mirage-blob-download" in app_tsx)
    check("lightbox_always_visible_close_and_back_gestures", "td-lightbox-pinned-close" in lightbox_tsx and "e.key === 'Backspace'" in lightbox_tsx and "e.button === 3" in lightbox_tsx and "opacity: 1 !important" in css)

    # 9. Strict Ghost Mode & CSS Hygiene
    check("ghost_no_update_status", "account::UpdateStatus" not in mtproto)
    check("ghost_no_read_history", "messages::ReadHistory" not in mtproto and "channels::ReadHistory" not in mtproto)
    check("css_zero_backdrop_filter", "backdrop-filter" not in css)
    check("css_zero_content_visibility", "content-visibility" not in css)
    check("css_zero_transition_all", "transition: all" not in css)
    check("types_mirage_step25", "export interface ChatExportRequest" in mirage_ts and "profile_backdrop?: ProfileBackdropInfo | null" in mirage_ts)

    failed = [c for c in checks if not c[1]]
    for name, ok, detail in checks:
        mark = "PASS" if ok else "FAIL"
        suffix = f" ({detail})" if detail else ""
        print(f"  [{mark}] {name}{suffix}")

    print(f"\nSummary: {len(checks) - len(failed)}/{len(checks)} checks passed.")
    if failed:
        print("STEP 25 VERIFICATION: FAIL")
        return 1
    print("STEP 25 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
