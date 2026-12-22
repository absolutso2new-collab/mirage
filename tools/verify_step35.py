import argparse
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def run_cmd(cmd: list[str], cwd: pathlib.Path | None = None) -> tuple[int, str]:
    res = subprocess.run(
        cmd,
        cwd=str(cwd or ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return res.returncode, res.stdout


def static_checks() -> list[str]:
    errors: list[str] = []

    def check(cond: bool, msg: str) -> None:
        if not cond:
            errors.append(msg)

    settings_rs = read_text("crates/tg-core/src/settings.rs")
    core_lib = read_text("crates/tg-core/src/lib.rs")
    core_ipc = read_text("crates/tg-core/src/ipc.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    daemon_ipc = read_text("crates/tg-daemon/src/ipc.rs")
    daemon_notifs = read_text("crates/tg-daemon/src/notifications.rs")
    daemon_tray = read_text("crates/tg-daemon/src/tray.rs")
    daemon_cargo = read_text("crates/tg-daemon/Cargo.toml")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")

    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    voice_player = read_text("apps/tg-ui/src/components/VoiceNotePlayer.tsx")
    round_player = read_text("apps/tg-ui/src/components/RoundVideoPlayer.tsx")
    top_player = read_text("apps/tg-ui/src/components/TopMusicPlayer.tsx")
    notif_app = read_text("apps/tg-ui/src/components/NotificationOverlayApp.tsx")
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    settings_view = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    call_modal = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    inspector = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    webrtc_ts = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    mirage_client = read_text("apps/tg-ui/src/api/mirageClient.ts")
    ogg_opus_ts = read_text("apps/tg-ui/src/audio/oggOpusEncoder.ts")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    # 1. Ghost Mode defaults OFF + Policy-gated real Telegram sync
    check(
        "hide_read_receipts: false" in settings_rs
        and "hide_online_status: false" in settings_rs
        and "hide_typing: false" in settings_rs
        and "hide_story_views: false" in settings_rs,
        "GhostModeConfig non-antidelete defaults must be false in settings.rs",
    )
    check(
        "hide_read_receipts: false" in app_tsx
        and "hide_online_status: false" in app_tsx
        and "hide_typing: false" in app_tsx
        and "hide_story_views: false" in app_tsx,
        "DEFAULT_SETTINGS.ghost non-antidelete defaults must be false in App.tsx",
    )
    check(
        "messages::ReadHistory" in mtproto_rs
        and "channels::ReadHistory" in mtproto_rs
        and "account::UpdateStatus" in mtproto_rs
        and "messages::SetTyping" in mtproto_rs
        and "GhostPolicy::should_send_read_receipt" in mtproto_rs
        and "GhostPolicy::should_send_online" in mtproto_rs
        and "GhostPolicy::should_send_typing" in mtproto_rs,
        "mtproto.rs must execute ReadHistory/UpdateStatus/SetTyping gated by GhostPolicy",
    )
    check(
        "/api/chats/{chat_id}/read" in daemon_ipc
        and "/api/chats/{chat_id}/typing" in daemon_ipc
        and "/api/account/presence" in daemon_ipc,
        "Daemon IPC missing read/typing/presence endpoints",
    )
    check(
        "UpdateOnlineStatus" in daemon_tray,
        "tray.rs toggle_ghost should trigger UpdateOnlineStatus sync",
    )

    # 2. Voice messages: real OGG/Opus + 5-bit waveform + compact inline timestamp
    check(
        "encodePcmToOggOpus" in ogg_opus_ts and "OggS" in ogg_opus_ts,
        "oggOpusEncoder.ts must encode OGG/Opus with OggS framing",
    )
    check(
        "encode_waveform_5bit" in core_lib and "test_step35_waveform_5bit_encode_decode_roundtrip" in core_lib,
        "tg-core missing encode_waveform_5bit / roundtrip test",
    )
    check(
        "voice: true" in mtproto_rs and "DocumentAttributeAudio" in mtproto_rs,
        "mtproto.rs SendVoice must send DocumentAttributeAudio { voice: true }",
    )
    send_voice_block = mtproto_rs.split("OutboundCommand::SendVoice")[1][:2200] if "OutboundCommand::SendVoice" in mtproto_rs else ""
    check(
        "DocumentAttributeFilename" not in send_voice_block,
        "SendVoice must NOT attach DocumentAttributeFilename (renders as file instead of voice bubble)",
    )
    check(
        "inlineMeta" in voice_player and "is-voice-inline" in voice_player,
        "VoiceNotePlayer.tsx missing inlineMeta Telegram-compact footer",
    )

    # 3. CS2-safe notifications, display resolution watcher & incoming call alert + custom ringtone
    check(
        "SHQueryUserNotificationState" in tauri_lib
        and "should_notif_use_topmost" in tauri_lib
        and "compute_notif_rect_for_work_area" in tauri_lib
        and "SPI_GETWORKAREA" in tauri_lib
        and "start_notif_display_watcher" in tauri_lib
        and "reposition_notif_window_if_visible" in tauri_lib
        and "test_step35_notif_topmost_policy_cs2_safe" in tauri_lib
        and "test_step35_notif_reposition_on_resolution_change" in tauri_lib,
        "tauri lib.rs missing CS2-safe topmost policy or resolution-change notification repositioning",
    )
    check(
        "call_ringtone_enabled" in settings_rs
        and "custom_call_ringtone" in settings_rs
        and "/api/settings/call-ringtone" in daemon_ipc
        and "start_call_ringtone" in tauri_lib
        and "stop_call_ringtone" in tauri_lib,
        "Missing custom call ringtone backend/Tauri support",
    )
    check(
        "show_background_toast" in daemon_notifs and "start_background_ringtone" in daemon_notifs,
        "notifications.rs missing background PhoneCallUpdated toast + ringtone",
    )
    check(
        "tg-notif-card is-call" in notif_app
        and "respond_incoming_call_from_notification" in notif_app,
        "NotificationOverlayApp.tsx missing incoming call overlay card",
    )
    check(
        "call_ringtone_volume" in settings_view and "show_seconds_in_time" in settings_view,
        "SettingsView.tsx missing ringtone upload/volume or show_seconds_in_time controls",
    )

    # 4. Layout / typography / drawer / round video / reactions / 60fps call / 4GB upload progress / premium cleanup
    check(
        "td-drawer-backdrop" in left_pane and "estimateSize" in left_pane,
        "IosLeftPane.tsx missing drawer or updated chat list item height estimator",
    )
    check(
        "round-video-pause-overlay" in round_player
        and "subscribeTrack" in round_player
        and "kind === 'voice' || track.kind === 'round_video'" in top_player,
        "RoundVideoPlayer / TopMusicPlayer integration missing",
    )
    check(
        "td-call-window" in call_modal
        and "is-controls-hidden" in call_modal
        and "toggleFullscreen" in call_modal
        and "frameRate: { ideal: 60, max: 60 }" in webrtc_ts
        and "playoutDelayHint" in webrtc_ts,
        "60fps screen share, 3s auto-hide controls, or fullscreen call mode missing",
    )
    check(
        "XMLHttpRequest" in mirage_client
        and "onProgress" in mirage_client
        and "DefaultBodyLimit::disable()" in daemon_ipc
        and "DaemonPushEvent::UploadProgress" in mtproto_rs
        and "UploadProgress" in core_ipc
        and "td-upload-progress-dock" in chat_view,
        "4GB streaming upload & progress indicator missing",
    )
    check(
        "maxReactions = isSelfPremium ? 3 : 1" in chat_view
        and "data-reaction-pill" in chat_view
        and "max_reactions" in daemon_ipc
        and "is_premium" in mtproto_rs,
        "Reaction limit (1/3), reaction pill effect anchor, or premium expiration cleanup missing",
    )
    check(
        "profile?.is_premium && profile?.emoji_status_doc_id_str" in left_pane
        and "targetIsPremium ? rawEmojiStatusDoc : null" in inspector
        and "peerHasPremium" in chat_view,
        "Premium status gating missing in UI components",
    )

    # 5. tempfile rule & CSS invariants
    check("tempfile" in daemon_cargo, "Unexpected tg-daemon/Cargo.toml layout")
    if "dependencies]" in daemon_cargo and "[dev-dependencies]" in daemon_cargo:
        main_deps = daemon_cargo.split("[dev-dependencies]")[0]
        check("tempfile" not in main_deps, "tempfile MUST only be in [dev-dependencies]")

    check("backdrop-filter:" not in css, "Forbidden backdrop-filter: in iosLiquidGlass.css")
    check("content-visibility:" not in css, "Forbidden content-visibility: in iosLiquidGlass.css")
    check("transition: all" not in css, "Forbidden transition: all in iosLiquidGlass.css")
    check(
        ".td-call-topbar {\n    position: relative;\n    z-index: 20;" in css.replace("\r\n", "\n"),
        ".td-call-topbar must have z-index: 20 above .td-call-stage",
    )

    return errors


def run_build_and_unit_tests() -> list[str]:
    errors: list[str] = []
    checks = [
        ("npm run build", ["npm.cmd", "--prefix", "apps/tg-ui", "run", "build"]),
        (
            "cargo clippy --workspace",
            ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        ),
        (
            "cargo clippy tg-ui",
            [
                "cargo",
                "clippy",
                "--manifest-path",
                "apps/tg-ui/src-tauri/Cargo.toml",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("cargo test --workspace", ["cargo", "test", "--workspace"]),
        (
            "cargo test tg-ui",
            ["cargo", "test", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--lib"],
        ),
    ]
    for label, cmd in checks:
        rc, out = run_cmd(cmd)
        if rc != 0:
            errors.append(f"{label} failed (exit {rc}):\n{out[-1800:]}")
        else:
            print(f"[PASS] {label}")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build-checks", action="store_true")
    args = parser.parse_args()

    errors = static_checks()
    if not args.skip_build_checks:
        errors.extend(run_build_and_unit_tests())

    if errors:
        print("STEP 35 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 35 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
