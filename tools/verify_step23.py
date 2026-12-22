#!/usr/bin/env python3
"""Step 23 verification script: ClearType sharpness, compact bubbles, Gifts tab, real MTProto+WebRTC calls, zero-shake cache."""

from pathlib import Path
import json
import re
import sys

ROOT = Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def main() -> int:
    checks: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append((name, ok, detail))

    # 1. ClearType sharpness: transparent: false in tauri.conf.json & subpixel-antialiased in CSS
    tauri_cfg = json.loads(read_text("apps/tg-ui/src-tauri/tauri.conf.json"))
    win0 = tauri_cfg.get("app", {}).get("windows", [{}])[0]
    check("tauri_window_opaque_cleartype", win0.get("transparent") is False, f"transparent={win0.get('transparent')}")

    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    check("css_subpixel_antialiased", "-webkit-font-smoothing: subpixel-antialiased" in css)
    check("css_no_optimize_legibility", "text-rendering: optimizeLegibility" not in css)
    check("css_zero_backdrop_filter", "backdrop-filter" not in css)
    check("css_zero_content_visibility", "content-visibility" not in css)
    check("css_zero_transition_all", "transition: all" not in css)

    # 2. Compact Telegram message bubbles (reactions + meta on ONE shared bottom row)
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    check("chatview_shared_bottom_row", "ios-bubble-bottom-row" in chat_view and "is-with-reactions" in chat_view)
    check("css_shared_bottom_row", ".ios-bubble-bottom-row" in css and ".msg-meta.is-with-reactions" in css)

    # 3. ProfileInspector Gifts tab never scrolled off-screen left
    inspector = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    check("inspector_tabs_ref_scroll_reset", "tabsRef.current.scrollLeft = 0" in inspector)
    check("inspector_gifts_tab_stable", "loadingGifts && (isPrivateUser || isBroadcastChannel)" in inspector)
    check("inspector_tabs_wheel_scroll", "e.currentTarget.scrollLeft += e.deltaY" in inspector)
    check("css_profile_tabs_no_anchor_shift", "overflow-anchor: none" in css and "scroll-snap-type: none" in css)

    # 4. Real MTProto Calls + DH-2048 + AES-256-IGE Signaling (NO fake stub!)
    calls_rs = read_text("crates/tg-daemon/src/calls.rs")
    check("calls_rs_dh_and_emojis", "pub fn dh_pow_mod" in calls_rs and "pub fn compute_call_emojis" in calls_rs)
    check("calls_rs_aes_ige_signaling", "pub fn encrypt_signaling_data" in calls_rs and "pub fn decrypt_signaling_data" in calls_rs)

    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    check("mtproto_request_call", "phone::RequestCall" in mtproto_rs)
    check("mtproto_accept_call", "phone::AcceptCall" in mtproto_rs)
    check("mtproto_confirm_call", "phone::ConfirmCall" in mtproto_rs)
    check("mtproto_discard_call", "phone::DiscardCall" in mtproto_rs)
    check("mtproto_received_call", "phone::ReceivedCall" in mtproto_rs)
    check("mtproto_send_signaling", "phone::SendSignalingData" in mtproto_rs)
    check("mtproto_update_phone_call", "tl::enums::Update::PhoneCall" in mtproto_rs and "tl::enums::Update::PhoneCallSignalingData" in mtproto_rs)

    # Strict Ghost Mode check
    check("ghost_no_update_status", "account::UpdateStatus" not in mtproto_rs)
    check("ghost_no_read_history", "messages::ReadHistory" not in mtproto_rs and "channels::ReadHistory" not in mtproto_rs)

    ipc_rs = read_text("crates/tg-daemon/src/ipc.rs")
    for route in ["/api/calls/start", "/api/calls/accept", "/api/calls/discard", "/api/calls/signaling"]:
        check(f"ipc_route_{route.split('/')[-1]}", route in ipc_rs)

    # 5. Frontend WebRTC Call Engine + Live Voice<->Video Switch + Incoming UI
    engine_ts = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    check("webrtc_get_user_media", "navigator.mediaDevices.getUserMedia" in engine_ts)
    check("webrtc_get_display_media", "navigator.mediaDevices.getDisplayMedia" in engine_ts)
    check("webrtc_peer_connection", "new RTCPeerConnection" in engine_ts)
    check("webrtc_live_camera_switch", "async setCameraEnabled" in engine_ts and "replaceTrack" in engine_ts)

    call_modal = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    check("call_modal_real_video_elements", "td-call-video-main" in call_modal and "td-call-pip-video" in call_modal)
    check("call_modal_incoming_accept", "onAcceptIncoming?.(false)" in call_modal and "onAcceptIncoming?.(true)" in call_modal)
    check("call_modal_no_fake_ghost_stub", "локальный контур" not in call_modal)

    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    check("app_no_fake_call_emojis", "deriveCallEmojis" not in app_tsx)
    check("app_real_start_call", "cli.startCall(peerId, isVideo)" in app_tsx)
    check("app_handles_phone_call_sse", "case 'PhoneCallUpdated'" in app_tsx and "case 'PhoneCallSignaling'" in app_tsx)

    # 6. Zero-Shake Chat Switching & Persistent Memory/Scroll Cache
    check("app_60_chat_lru_and_persisted", "mirage_recent_msgs_cache_v1" in app_tsx and "cache.size > 60" in app_tsx)
    check("app_refresh_throttle", "lastRefreshAtRef" in app_tsx and "15_000" in app_tsx)
    check("app_scroll_save_no_setchats", "scrollStatesRef.current[String(state.chat_id)] = state" in app_tsx)
    check("chatview_exact_scroll_and_media_cache", "exactScrollTopCacheRef" in chat_view and "mediaMapCacheRef" in chat_view)
    check("chatview_short_settle_guard", "startScrollSettleGuard('bottom', null, 140)" in chat_view)

    # 7. Security hygiene: no tempfile in non-dev deps
    daemon_toml = read_text("crates/tg-daemon/Cargo.toml")
    deps_only = daemon_toml.split("[dev-dependencies]")[0]
    check("no_tempfile_in_prod_deps", "tempfile" not in deps_only)

    failed = [c for c in checks if not c[1]]
    for name, ok, detail in checks:
        mark = "PASS" if ok else "FAIL"
        suffix = f" ({detail})" if detail else ""
        print(f"  [{mark}] {name}{suffix}")

    print(f"\nSummary: {len(checks) - len(failed)}/{len(checks)} checks passed.")
    if failed:
        print("STEP 23 VERIFICATION: FAIL")
        return 1
    print("STEP 23 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
