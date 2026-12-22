#!/usr/bin/env python3
"""Step 24 verification script: zero call spam, fast batch SQLite + prewarm, HD avatar history,
official Telegram profile colors, Premium multi-reactions (up to 3), local read sync,
shared files/links fallback, folder click exits search, hover emoji/sticker picker, animated dark boot splash."""

from pathlib import Path
import json
import sys

ROOT = Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def main() -> int:
    checks: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append((name, ok, detail))

    # 1. Zero call-discard spam on startup/reconnect
    mtproto = read_text("crates/tg-daemon/src/mtproto.rs")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    check("mtproto_ignore_untracked_discarded_call", "let Some(st) = removed else {" in mtproto)
    check("mtproto_ignore_stale_requested_call", "unix_now().saturating_sub(req.date as i64) > 45" in mtproto)
    check("app_only_toast_discarded_when_active", "if (cur && (!cur.callIdStr || cur.callIdStr === info.call_id_str))" in app_tsx)

    # 2. Fast <1s history & photo loading + permanent disk cache + startup prewarm
    vault = read_text("crates/tg-storage/src/vault.rs")
    ipc = read_text("crates/tg-daemon/src/ipc.rs")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    check("vault_batch_save_single_tx", "pub fn save_messages_batch(" in vault)
    check("mtproto_batch_history_and_emoji_rpc", "async fn fetch_and_batch_save_history(" in mtproto and "GetCustomEmojiDocuments" in mtproto)
    check("mtproto_startup_prewarm_top_chats", "top_history_candidates" in mtproto)
    check("mtproto_higher_concurrency", "AVATAR_CONCURRENCY: usize = 20" in mtproto and "MEDIA_CONCURRENCY: usize = 18" in mtproto)
    check("ipc_stage1_nonblocking_local", "else if query.refresh == Some(false)" in ipc)
    check("media_cache_expanded_and_hd_photo_paths", "MAX_OBJECT_URLS = 2400" in media_cache and "photos/${msgMedia[1]}_${msgMedia[2]}.png" in media_cache)

    # 3. Premium custom emojis optimized (lazy + hoverPlay + 180 cache)
    fmt = read_text("apps/tg-ui/src/components/FormattedText.tsx")
    sp = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    check("formatted_text_lazy_hoverplay_emojis", fmt.count("hoverPlay") >= 2 and fmt.count("lazy") >= 2)
    check("sticker_player_180_cache", "MAX_CACHE_ENTRIES = 180" in sp)

    # 4. Comfortable spacing & refined Gift tiles + Gifts tab never clipped
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    inspector = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    check("css_chat_row_auto_height_no_overlap", "height: auto;\n    min-height: 68px;" in css)
    check("css_zero_backdrop_filter", "backdrop-filter" not in css)
    check("css_zero_content_visibility", "content-visibility" not in css)
    check("css_zero_transition_all", "transition: all" not in css)
    check("inspector_gift_smaller_sticker", "stickerSize={mode === 'modal' ? 60 : 52}" in inspector)
    check("inspector_tabs_raf_scroll_reset", "window.requestAnimationFrame(resetLeft)" in inspector)
    check("css_gift_pill_aligned", ".td-gift-star-pill {" in css and "height: 19px;" in css)

    # 5. Shared files/links reliable (MTProto entities/WebPage + SQLite fallback + never cache empty)
    check("mtproto_shared_parses_entities_and_webpage", "let parsed_entities = parse_tl_entities(mm.entities.as_ref());" in mtproto and "tl::enums::MessageMedia::WebPage(wp)" in mtproto)
    check("ipc_shared_sqlite_fallback", "Fallback to local SQLite vault scan" in ipc)
    check("inspector_no_empty_shared_cache", "if (rows.length > 0) {" in inspector)

    # 6. Folder click exits search mode
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    check("folder_click_exits_search", left_pane.count("setSearchFocused(false);\n                setSearchQuery('');") >= 1 and left_pane.count("setSearchFocused(false);\n                  setSearchQuery('');") >= 1)

    # 7. HD Avatars + Profile Photo History Gallery (photos::GetUserPhotos)
    check("media_cache_no_small_for_big_avatar", "if (extractQueryParam(rawUrl, 'size') === 'big') return [];" in media_cache)
    check("mtproto_get_user_photos", "photos::GetUserPhotos" in mtproto and "InputPhotoFileLocation" in mtproto)
    check("ipc_peer_photos_routes", "/api/chats/{chat_id}/photos" in ipc and "/api/chats/{chat_id}/photos/{photo_id}" in ipc)
    check("inspector_avatar_gallery_lightbox", ".getPeerPhotos(" in inspector and "Фотография ${idx + 1} из ${peerPhotos.length}" in inspector)

    # 8. Official Telegram profile colors (help::GetPeerProfileColors)
    check("mtproto_official_peer_profile_colors", "help::GetPeerProfileColors" in mtproto and "cache_official_profile_colors" in mtproto)

    # 9. Telegram Premium multi-reactions (up to 3)
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    check("mtproto_premium_multi_reactions", "existing_chosen" in mtproto and "while next.len() > 3" in mtproto)
    check("chatview_optimistic_single_remove", "if (idx >= 0 && out[idx].chosen)" in chat_view)

    # 10. Local Read Sync (Ghost Mode strictly preserved!)
    check("vault_mark_chat_read_local", "pub fn mark_chat_read_local(" in vault)
    check("ipc_read_local_route", "/api/chats/{chat_id}/read-local" in ipc)
    check("app_local_read_sync", "mirage_local_read_max_v1" in app_tsx and "markChatReadLocal" in app_tsx)
    check("ghost_no_update_status", "account::UpdateStatus" not in mtproto)
    check("ghost_no_read_history", "messages::ReadHistory" not in mtproto and "channels::ReadHistory" not in mtproto)

    # 11. Hover-open Emoji/Sticker picker + Animated dark boot splash (no white flash)
    check("chatview_picker_hover_open", "handlePickerHoverEnter" in chat_view and "onMouseEnter={handlePickerHoverEnter}" in chat_view)
    tauri_cfg = json.loads(read_text("apps/tg-ui/src-tauri/tauri.conf.json"))
    win0 = tauri_cfg.get("app", {}).get("windows", [{}])[0]
    check("tauri_black_background_no_white_flash", win0.get("backgroundColor") == "#000000" and win0.get("transparent") is False)
    index_html = read_text("apps/tg-ui/index.html")
    check("index_html_dark_preboot", "mirage-preboot" in index_html and "#000000" in index_html)
    check("app_animated_boot_splash", "td-boot-splash" in app_tsx and "td-workspace-enter" in app_tsx)

    failed = [c for c in checks if not c[1]]
    for name, ok, detail in checks:
        mark = "PASS" if ok else "FAIL"
        suffix = f" ({detail})" if detail else ""
        print(f"  [{mark}] {name}{suffix}")

    print(f"\nSummary: {len(checks) - len(failed)}/{len(checks)} checks passed.")
    if failed:
        print("STEP 24 VERIFICATION: FAIL")
        return 1
    print("STEP 24 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
