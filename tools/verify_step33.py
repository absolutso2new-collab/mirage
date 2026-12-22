import pathlib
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

    settings_rs = read_text("crates/tg-core/src/settings.rs")
    core_lib_rs = read_text("crates/tg-core/src/lib.rs")
    vault_rs = read_text("crates/tg-storage/src/vault.rs")
    ipc_rs = read_text("crates/tg-daemon/src/ipc.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    notif_rs = read_text("crates/tg-daemon/src/notifications.rs")
    memory_rs = read_text("crates/tg-daemon/src/memory.rs")
    daemon_main_rs = read_text("crates/tg-daemon/src/main.rs")
    tauri_lib_rs = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    index_html = read_text("apps/tg-ui/index.html")
    win_act_ts = read_text("apps/tg-ui/src/utils/windowActivity.ts")
    notif_policy_ts = read_text("apps/tg-ui/src/utils/notificationPolicy.ts")
    notif_app_tsx = read_text("apps/tg-ui/src/components/NotificationOverlayApp.tsx")
    settings_tsx = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    sticker_picker_tsx = read_text("apps/tg-ui/src/components/StickerGifPicker.tsx")
    sticker_player_tsx = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    chat_view_tsx = read_text("apps/tg-ui/src/components/ChatView.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    # 1. Reliable voice transcription poller + race-safe cache + UI fallback
    check(
        "spawn_transcription_poller" in mtproto_rs
        and "transcription_pollers" in ipc_rs
        and "VoiceTranscriptionUpdated" in mtproto_rs,
        "Expected background transcription poller & race-safe cache in mtproto.rs / ipc.rs",
    )
    check(
        "transcriptionFallbackTimersRef" in app_tsx
        and "scheduleFallback" in app_tsx,
        "Expected transcription fallback safety timer and race guard in App.tsx",
    )

    # 2. Saved Messages silence + notification whitelist/mute rules
    check(
        "should_notify_message" in settings_rs
        and "should_mute_new_chat" in settings_rs
        and "notification_whitelist_ids" in settings_rs
        and "notification_muted_ids" in settings_rs
        and "mute_new_private_chats" in settings_rs
        and "mute_new_groups" in settings_rs
        and "mute_new_channels" in settings_rs,
        "Expected notification policy & new-chat mute fields in settings.rs",
    )
    check(
        "test_step33_notification_policy_and_settings_roundtrip" in core_lib_rs,
        "Expected Step 33 unit test in tg-core/src/lib.rs",
    )
    check(
        "set_all_chats_muted" in vault_rs
        and "shrink_idle_memory_passive" in vault_rs,
        "Expected set_all_chats_muted & shrink_idle_memory_passive in vault.rs",
    )
    check(
        "/api/notifications/bulk-mute" in ipc_rs and "bulk_mute_chats_handler" in ipc_rs,
        "Expected /api/notifications/bulk-mute route in ipc.rs",
    )
    check(
        "should_notify_message" in notif_rs
        and "test_step33_background_notification_filtering" in notif_rs,
        "Expected should_notify_message & test in notifications.rs",
    )
    check(
        "shouldNotifyIncomingMessage" in notif_policy_ts
        and "shouldNotifyIncomingMessage" in app_tsx,
        "Expected shouldNotifyIncomingMessage in notificationPolicy.ts and App.tsx",
    )
    check(
        "notification_mode" in settings_tsx
        and "notification_whitelist_ids" in settings_tsx
        and "mute_new_private_chats" in settings_tsx
        and "mute_new_groups" in settings_tsx
        and "mute_new_channels" in settings_tsx
        and "Выключить звук всем" in settings_tsx
        and "Включить звук всем" in settings_tsx,
        "Expected notification whitelist/mute/new-chat UI controls in SettingsView.tsx",
    )

    # 3. Smooth max-2 reused notification window & zero preboot flash
    check(
        "MAX_DESKTOP_NOTIFS: usize = 2" in tauri_lib_rs
        and "SetWindowPos" in tauri_lib_rs
        and "SW_HIDE" in tauri_lib_rs
        and "WS_EX_NOACTIVATE" in tauri_lib_rs
        and "notif_overlay_ready" in tauri_lib_rs
        and "hide_desktop_notification_window" in tauri_lib_rs,
        "Expected max-2 reused atomic notification window in lib.rs",
    )
    check(
        "html.mirage-notif-window .mirage-preboot" in index_html,
        "Expected preboot flash suppression for notification window in index.html",
    )
    check(
        "notif_overlay_ready" in notif_app_tsx
        and "hide_desktop_notification_window" in notif_app_tsx
        and "scheduleNextExpiry" in notif_app_tsx,
        "Expected ready handshake, hide call, and single-shot expiry timer in NotificationOverlayApp.tsx",
    )
    check(
        "@keyframes tgNotifIn" in css and "@keyframes tgNotifOut" in css,
        "Expected smooth GPU notification enter/exit animations in iosLiquidGlass.css",
    )

    # 4. Gaming / CS2 EcoQoS, background throttling, and zero latency spikes
    check(
        "apply_daemon_background_qos" in memory_rs
        and "BELOW_NORMAL_PRIORITY_CLASS" in memory_rs
        and "SetProcessInformation" in memory_rs,
        "Expected Windows EcoQoS & priority throttling in tg-daemon/src/memory.rs",
    )
    check(
        "apply_daemon_background_qos" in daemon_main_rs
        and "shrink_idle_memory_passive" in daemon_main_rs,
        "Expected daemon startup EcoQoS & passive WAL trim in tg-daemon/src/main.rs",
    )
    check(
        "apply_ui_tree_background_qos" in tauri_lib_rs
        and "BELOW_NORMAL_PRIORITY_CLASS" in tauri_lib_rs
        and "IntensiveWakeUpThrottling" in tauri_lib_rs,
        "Expected WebView2/UI process tree EcoQoS & throttling flags in lib.rs",
    )
    focus_false_block = tauri_lib_rs.split("tauri::WindowEvent::Focused(false)", 1)[1].split("_ => {}", 1)[0]
    check(
        "trim_ui_working_set_impl" not in focus_false_block,
        "Expected no EmptyWorkingSet/trim_ui_working_set_impl on Focused(false) to prevent gaming RAM latency spikes",
    )
    check("TrySuspend" not in tauri_lib_rs, "TrySuspend must not be used")
    check(
        "mirage-bg-idle" in win_act_ts
        and "mirage-bg-idle" in css
        and "animation-play-state: paused" in css,
        "Expected windowActivity.ts & CSS animation pause when unfocused",
    )
    check(
        "pendingBgChatsRef" in app_tsx and "pendingBgMessagesRef" in app_tsx,
        "Expected background SSE coalescing in App.tsx",
    )

    # 4b. Step 33.1 Saved Messages outgoing alignment + Sticker/Emoji OOM & smooth scrolling
    check(
        "normalize_saved_messages_outgoing" in vault_rs
        and "normalize_self_message_outgoing" in mtproto_rs
        and "test_step33_saved_messages_always_outgoing" in mtproto_rs,
        "Expected Saved Messages outgoing normalization in vault.rs and mtproto.rs",
    )
    check(
        "effectiveMessages" in chat_view_tsx,
        "Expected effectiveMessages Saved Messages normalization in ChatView.tsx",
    )
    check(
        "--max-old-space-size=256" in tauri_lib_rs,
        "Expected --max-old-space-size=256 in lib.rs",
    )
    check(
        "VirtualPickerCell" in sticker_picker_tsx
        and "observePickerCellVisibility" in sticker_picker_tsx,
        "Expected bidirectional VirtualPickerCell virtualization in StickerGifPicker.tsx",
    )
    check(
        "MAX_CONCURRENT_LOADS" in sticker_player_tsx,
        "Expected MAX_CONCURRENT_LOADS queue in StickerPlayer.tsx",
    )

    # 5. Ghost Mode & CSS hygiene invariants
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
            ["npm", "--prefix", "apps/tg-ui", "run", "build"],
        ]
        for cmd in cmds:
            proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, shell=(cmd[0] == "npm"))
            if proc.returncode != 0:
                errors.append(f"Command failed ({' '.join(cmd)}):\n{proc.stdout}\n{proc.stderr}")

    if errors:
        print("STEP 33 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 33 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
