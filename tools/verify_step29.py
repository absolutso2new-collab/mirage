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

    # 1. Ghost Mode invariants (never send online status or read receipts)
    mtproto = read_text("crates/tg-daemon/src/mtproto.rs")
    mtproto_code = "\n".join(
        line for line in mtproto.splitlines() if not line.lstrip().startswith("//")
    )
    for forbidden in (
        "account::UpdateStatus",
        "messages::ReadHistory",
        "channels::ReadHistory",
    ):
        check(
            forbidden not in mtproto_code,
            f"Ghost Mode violation: `{forbidden}` found in mtproto.rs",
        )

    # 2. Official 333-emoji VoIP fingerprint table & sign-bit mask + DH validation + stale prune
    calls_rs = read_text("crates/tg-daemon/src/calls.rs")
    check("const CALL_EMOJI_TABLE: &[&str]" in calls_rs and "333" in calls_rs, "Expected 333-emoji table in calls.rs")
    check("& 0x7F" in calls_rs or "& 0x7f" in calls_rs, "Expected `& 0x7F` sign-bit mask in compute_call_emojis")
    check("prune_stale" in calls_rs, "Expected ActiveCallRegistry::prune_stale in calls.rs")

    # 3. Channel anti-delete -100... bot_api_dialog_id mapping & tray blocking loop
    check("bot_api_dialog_id" in mtproto, "Expected bot_api_dialog_id mapping in mtproto.rs")
    tray_rs = read_text("crates/tg-daemon/src/tray.rs")
    check("GetMessageW(&mut msg" in tray_rs, "Expected blocking GetMessageW loop in tray.rs")
    check("while" not in tray_rs.split("GetMessageW")[0].splitlines()[-1], "Expected blocking GetMessageW loop (no polling) in tray.rs")

    # 4. Storage O(log N) FTS map + memory shrink helper
    schema_rs = read_text("crates/tg-storage/src/schema.rs")
    vault_rs = read_text("crates/tg-storage/src/vault.rs")
    check("messages_fts_map" in schema_rs and "messages_fts_map" in vault_rs, "Expected messages_fts_map in schema/vault")
    check("journal_size_limit" in schema_rs, "Expected PRAGMA journal_size_limit in schema.rs")
    check("shrink_idle_memory" in vault_rs, "Expected shrink_idle_memory in vault.rs")

    # 5. RNNoise Audio + WebRTC Call Pipeline fixes
    denoise_rs = read_text("crates/tg-audio/src/denoise.rs")
    check("0.90" in denoise_rs and "0.10" in denoise_rs, "Expected tightened 0.90/0.10 Soft mix in denoise.rs")

    rnnoise_ts = read_text("apps/tg-ui/src/audio/rnnoisePipeline.ts")
    check("dry: 0.06" in rnnoise_ts and "wet: 0.94" in rnnoise_ts, "Expected 0.06/0.94 soft mix in rnnoisePipeline.ts")
    check("992" in rnnoise_ts, "Expected 992-sample delay compensation in rnnoisePipeline.ts")
    check("createDynamicsCompressor" in rnnoise_ts, "Expected post-RNNoise DynamicsCompressorNode")

    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    check(
        "settingsRef.current.audio.rnnoise_level" in app_tsx,
        "Expected settingsRef.current.audio.rnnoise_level in App.tsx SSE handler",
    )

    # 6. Deleted messages in-place inline trash icon + no Settings vault UI
    settings_rs = read_text("crates/tg-core/src/settings.rs")
    check(
        "translucent_deleted_messages: false" in settings_rs and "translucent_deleted_messages: false" in app_tsx,
        "Expected translucent_deleted_messages: false default in settings.rs and App.tsx",
    )

    icons_tsx = read_text("apps/tg-ui/src/components/Icons.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    inspector = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")

    check("export const IconDeletedMark" in icons_tsx, "Expected IconDeletedMark in Icons.tsx")
    check("ios-deleted-mark" in chat_view and "<IconDeletedMark" in chat_view, "Expected inline IconDeletedMark in ChatView.tsx")
    check("deleted-ghost" not in chat_view, "ChatView.tsx must not apply deleted-ghost class")
    check("<DeletedVaultView" not in app_tsx, "App.tsx must not render DeletedVaultView in Settings")
    check("onOpenVault" not in app_tsx and "onOpenVault" not in chat_view and "onOpenVault" not in inspector, "onOpenVault must be removed from chat/inspector menus")
    check("id: 'vault'" not in left_pane, "Settings nav in IosLeftPane.tsx must not contain 'vault'")

    # 7. Tauri single-instance + spawn_blocking + working set trim
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    check("trim_ui_working_set" in tauri_lib, "Expected trim_ui_working_set in src-tauri/src/lib.rs")
    check("EmptyWorkingSet" in tauri_lib, "Expected EmptyWorkingSet in src-tauri/src/lib.rs")
    check("MirageUiSingleInstanceMutex" in tauri_lib, "Expected single-instance mutex in src-tauri/src/lib.rs")
    check("spawn_blocking" in tauri_lib, "Expected spawn_blocking for mirage-cache in src-tauri/src/lib.rs")

    # 8. CSS performance hygiene + deleted-mark + scroll containment
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    check("backdrop-filter:" not in css, "Forbidden backdrop-filter: in iosLiquidGlass.css")
    check("content-visibility:" not in css, "Forbidden content-visibility: in iosLiquidGlass.css")
    check("transition: all" not in css, "Forbidden transition: all in iosLiquidGlass.css")
    check(".ios-deleted-mark" in css, "Expected .ios-deleted-mark rule in iosLiquidGlass.css")
    check("overscroll-behavior: contain" in css, "Expected overscroll-behavior: contain in iosLiquidGlass.css")
    check("text-box: trim-both cap alphabetic" in css, "Expected text-box: trim-both cap alphabetic in iosLiquidGlass.css")

    # 9. Compiled UI bundle present & Rust workspace checks
    check((ROOT / "apps/tg-ui/dist/index.html").exists(), "Expected built apps/tg-ui/dist/index.html")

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
        print("STEP 29 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 29 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
