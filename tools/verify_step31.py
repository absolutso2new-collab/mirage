import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def main() -> int:
    errors: list[str] = []

    def check(cond: bool, msg: str) -> None:
        if not cond:
            errors.append(msg)

    # 1. Core settings & IPC contracts
    settings_rs = read_text("crates/tg-core/src/settings.rs")
    ipc_core_rs = read_text("crates/tg-core/src/ipc.rs")
    for field in (
        "notifications_enabled",
        "notification_sound_enabled",
        "notification_sound_volume",
        "custom_notification_sound",
        "custom_notification_sound_name",
    ):
        check(field in settings_rs, f"Expected `{field}` in AdvancedConfig")
    check("TranscribeAudioResponse" in ipc_core_rs, "Expected TranscribeAudioResponse in tg-core/ipc.rs")
    check("VoiceTranscriptionUpdated" in ipc_core_rs, "Expected VoiceTranscriptionUpdated event in tg-core/ipc.rs")
    check("NotificationSoundUploadResponse" in ipc_core_rs, "Expected NotificationSoundUploadResponse in tg-core/ipc.rs")

    # 2. Daemon official transcription, custom sound endpoints & background notifier
    outbound_rs = read_text("crates/tg-daemon/src/outbound.rs")
    ipc_daemon_rs = read_text("crates/tg-daemon/src/ipc.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    notif_rs = read_text("crates/tg-daemon/src/notifications.rs")
    main_rs = read_text("crates/tg-daemon/src/main.rs")

    check("TranscribeAudio {" in outbound_rs, "Expected OutboundCommand::TranscribeAudio")
    check("/api/chats/{chat_id}/messages/{message_id}/transcribe" in ipc_daemon_rs, "Expected transcribe endpoint")
    check("/api/settings/notification-sound" in ipc_daemon_rs, "Expected notification-sound endpoint")
    check("TrackedSseStream" in ipc_daemon_rs and "active_sse_clients" in ipc_daemon_rs, "Expected active SSE client tracking")
    check("tl::functions::messages::TranscribeAudio" in mtproto_rs, "Expected official messages.transcribeAudio MTProto call")
    check("tl::enums::Update::TranscribedAudio" in mtproto_rs, "Expected updateTranscribedAudio handler")
    check("spawn_background_notifier" in notif_rs and "spawn_background_notifier" in main_rs, "Expected tray background notifier wired in main.rs")
    check("mciSendStringW" in notif_rs and "ToastNotificationManager" in notif_rs, "Expected Windows toast + sound in notifications.rs")

    # 3. Tauri WebView2 <200MB optimizations, non-blocking async commands, native drag/close/minimize
    tauri_cargo = read_text("apps/tg-ui/src-tauri/Cargo.toml")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    caps_json = read_text("apps/tg-ui/src-tauri/capabilities/default.json")

    check("webview2-com" in tauri_cargo, "Expected webview2-com dependency in src-tauri/Cargo.toml")
    max_old_m = re.search(r"--max-old-space-size=(\d+)", tauri_lib)
    check("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS" in tauri_lib and max_old_m is not None and int(max_old_m.group(1)) <= 128, "Expected lean WebView2 browser flags")
    check("COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW" in tauri_lib, "Expected WebView2 Low memory target level")
    check("TrySuspend" not in tauri_lib, "TrySuspend must not be used (freezes UI/SSE)")
    check("pub async fn show_desktop_notification" in tauri_lib and "sync_notif_window_async" in tauri_lib, "Expected async non-deadlocking notification commands")
    check("pub async fn start_window_drag" in tauri_lib and "pub async fn window_close_app" in tauri_lib and "pub async fn window_minimize" in tauri_lib, "Expected async native window controls")
    check("SetProcessWorkingSetSize" in tauri_lib and "EmptyWorkingSet" in tauri_lib, "Expected working set trimming")
    check("core:window:allow-destroy" in caps_json, "Expected window destroy capability")

    # 4. Frontend Global Audio Store, Unified Top Bar, Voice Transcription, TitleBar Drag, Settings & RAM caps
    global_audio = read_text("apps/tg-ui/src/audio/globalAudioStore.ts")
    top_player = read_text("apps/tg-ui/src/components/TopMusicPlayer.tsx")
    voice_player = read_text("apps/tg-ui/src/components/VoiceNotePlayer.tsx")
    round_player = read_text("apps/tg-ui/src/components/RoundVideoPlayer.tsx")
    titlebar = read_text("apps/tg-ui/src/components/TitleBar.tsx")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    sticker_player = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    settings_view = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    check("subscribeTrack" in global_audio and "setVolume" in global_audio and "setSpeed" in global_audio, "Expected globalAudioStore")
    check("td-volume-popover" in top_player and "td-speed-popover" in top_player and "td-top-media-progress-hit" in top_player, "Expected volume/speed/scrub controls in TopMusicPlayer")
    check("globalAudioStore" in voice_player and "onToggleTranscribe" in voice_player, "Expected global sync + transcription in VoiceNotePlayer")
    check("removeAttribute('src')" in round_player and "removeAttribute('src')" in sticker_player, "Expected video src release on unmount")
    check("start_window_drag" in titlebar and "window_close_app" in titlebar and "handleHeaderMouseDown" in titlebar, "Expected bulletproof drag & close in TitleBar")
    obj_m = re.search(r"MAX_OBJECT_URLS\s*=\s*(\d+)", media_cache)
    raw_m = re.search(r"MAX_RAW_BYTES_TOTAL\s*=\s*(\d+)\s*\*\s*1024\s*\*\s*1024", media_cache)
    check(obj_m is not None and int(obj_m.group(1)) <= 140 and raw_m is not None and int(raw_m.group(1)) <= 6, "Expected tight mediaCache RAM caps")
    stk_m = re.search(r"MAX_CACHE_ENTRIES\s*=\s*(\d+)", sticker_player)
    check(stk_m is not None and int(stk_m.group(1)) <= 24, "Expected tight StickerPlayer RAM cap")
    check("Уведомления и свой звук" in settings_view and "uploadNotificationSound" in settings_view and "Тест уведомления" in settings_view, "Expected notification sound settings UI")
    check("VoiceTranscriptionUpdated" in app_tsx and "handleToggleTranscribe" in app_tsx and "playConfiguredNotificationSound" in app_tsx, "Expected transcription & custom sound wiring in App.tsx")
    check("formatVoiceSubtitle" in chat_view and "round-transcribe-btn" in chat_view, "Expected voice queue & round transcription in ChatView")
    check("clip-path: circle(50% at 50% 50%)" in css and "td-range-slider-vertical" in css and "voice-transcribe-btn" in css, "Expected circle hover fix, slider CSS, and transcription styles")

    # 5. Invariants preserved: Ghost Mode + CSS hygiene
    mtproto_code = "\n".join(line for line in mtproto_rs.splitlines() if not line.lstrip().startswith("//"))
    for forbidden in ("account::UpdateStatus", "messages::ReadHistory", "channels::ReadHistory"):
        check(forbidden not in mtproto_code, f"Ghost Mode violation: `{forbidden}`")
    check("backdrop-filter:" not in css, "Forbidden backdrop-filter:")
    check("content-visibility:" not in css, "Forbidden content-visibility:")
    check("transition: all" not in css, "Forbidden transition: all")

    if not errors:
        cmds = [
            ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
            ["cargo", "clippy", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--all-targets", "--", "-D", "warnings"],
            ["cargo", "test", "--workspace"],
        ]
        for cmd in cmds:
            proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
            if proc.returncode != 0:
                errors.append(f"Command failed ({' '.join(cmd)}):\n{proc.stdout}\n{proc.stderr}")

    if errors:
        print("STEP 31 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 31 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
