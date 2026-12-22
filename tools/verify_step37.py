import argparse
import pathlib
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def run_cmd(cmd: list[str], cwd: pathlib.Path | None = None) -> tuple[int, str]:
    res = subprocess.run(
        cmd,
        cwd=str(cwd or ROOT),
        shell=(sys.platform == "win32" and cmd[0] == "npm"),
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

    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    auth_screen = read_text("apps/tg-ui/src/components/AuthScreen.tsx")
    sticker_player = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    gift_bg = read_text("apps/tg-ui/src/components/GiftBackdropPattern.tsx")
    profile_insp = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    send_gift = read_text("apps/tg-ui/src/components/SendGiftModal.tsx")
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    ctx_menu = read_text("apps/tg-ui/src/components/MessageContextMenu.tsx")
    color_modal = read_text("apps/tg-ui/src/components/ProfileColorEditorModal.tsx")
    audio_store = read_text("apps/tg-ui/src/audio/globalAudioStore.ts")
    round_player = read_text("apps/tg-ui/src/components/RoundVideoPlayer.tsx")
    settings_view = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    interceptor_rs = read_text("crates/tg-daemon/src/interceptor.rs")
    build_release = read_text("tools/build_release.py")

    # 1. CSS Performance Invariants
    check(
        css.count("backdrop-filter:") == 0,
        f"CSS invariant failed: found {css.count('backdrop-filter:')} 'backdrop-filter:'",
    )
    check(
        css.count("content-visibility:") == 0,
        f"CSS invariant failed: found {css.count('content-visibility:')} 'content-visibility:'",
    )
    check(
        css.count("transition: all") == 0,
        f"CSS invariant failed: found {css.count('transition: all')} 'transition: all'",
    )

    # 2. Anti-OOM, 240 FPS Scroll & Sticker/Gift Optimization
    check(
        "--max-old-space-size=1024" in tauri_lib,
        "tauri lib.rs missing --max-old-space-size=1024",
    )
    check(
        "DecompressionStream" in sticker_player and "STATIC_FRAME_CACHE" in sticker_player,
        "StickerPlayer.tsx missing DecompressionStream or STATIC_FRAME_CACHE",
    )
    check(
        "IntersectionObserver" in gift_bg and "ResizeObserver" not in gift_bg,
        "GiftBackdropPattern.tsx must use IntersectionObserver and not per-card ResizeObserver",
    )
    check(
        "giftsGridHostRef" in profile_insp and "relScroll" in profile_insp,
        "ProfileInspector.tsx missing 3-column gifts virtualization",
    )
    check(
        "measureElement" not in left_pane,
        "IosLeftPane.tsx should use fixed row heights without measureElement for smooth scroll",
    )
    check(
        "activeBurstSlug" in chat_view and "Promise.allSettled" in chat_view,
        "ChatView.tsx missing activeBurstSlug row isolation or batched listMedia",
    )

    # 3. UI Zoom Fix (no root.zoom!)
    check(
        "(root as unknown as { zoom?: string }).zoom" not in app_tsx,
        "App.tsx must NOT use broken root.style.zoom",
    )
    check(
        "pub async fn set_ui_zoom" in tauri_lib and "set_ui_zoom" in app_tsx,
        "Native set_ui_zoom command missing in lib.rs or App.tsx",
    )

    # 4. GUI Auth Screen + Connection Status Push + Clean Zip
    check(
        "needs_auth" in app_tsx and "AuthScreen" in app_tsx and "startQrLogin" in auth_screen,
        "AuthScreen or needs_auth wiring missing",
    )
    check(
        "ConnectionStatusChanged" in app_tsx and "ConnectionStatusChanged" in mtproto_rs,
        "ConnectionStatusChanged SSE push missing",
    )
    check(
        "Mirage_Portable.zip" in build_release,
        "tools/build_release.py missing clean Mirage_Portable.zip builder",
    )

    # 5. Audio/RoundVideo Scrubbing & Ringtone Fix
    check(
        "beginScrub" in audio_store and "commitScrub" in audio_store,
        "globalAudioStore.ts missing scrub-and-commit seeking",
    )
    check(
        "round-pause-indicator" in round_player and "playbackSnap?.isScrubbing" in round_player,
        "RoundVideoPlayer.tsx missing smooth Telegram play/pause animation",
    )
    check(
        "ringtonePreviewCtxRef" in settings_view and "mci_status_mode" in tauri_lib,
        "Ringtone stop fix missing AudioContext ref cleanup or non-blocking MCI handling",
    )

    # 6. Inline Document Bubble, Light Theme, Expandable Reactions, Triple Colors, Gifts, Privacy, Spy Mode, Language
    check(
        "isDocInlineMeta" in chat_view and "is-inline-bubble" in chat_view,
        "ChatView.tsx missing inline document metadata layout",
    )
    check(
        '[data-color-scheme="light"] .lg-context-menu' in css
        and '[data-color-scheme="light"] .td-archive-row' in css
        and '[data-color-scheme="light"] .stg-notif-chat-list' in css,
        "iosLiquidGlass.css missing light theme fixes for context menu, archive row, or notif list",
    )
    check(
        "FULL_TELEGRAM_REACTIONS" in ctx_menu and "onTranslate" in ctx_menu,
        "MessageContextMenu.tsx missing full reactions picker or translate action",
    )
    check(
        "buildReplyStripeBackground" in color_modal and "buildReplyStripeBackground" in chat_view,
        "Triple-color reply stripe missing in ProfileColorEditorModal or ChatView",
    )
    check(
        "SendGiftModal" in send_gift and "SendGiftModal" in profile_insp,
        "SendGiftModal missing or not wired in ProfileInspector",
    )
    check(
        "PRIVACY_KEY_NAMES" in mtproto_rs
        and "save_bot_chats" in interceptor_rs
        and "save_bot_chats" in settings_view
        and "normalizedSection === 'language'" in settings_view,
        "Privacy/Security, Spy Mode save_bot_chats, or Language settings missing",
    )

    # 7. Clean portable zip check if present on disk
    zip_path = ROOT / "dist_release" / "Mirage_Portable.zip"
    if zip_path.exists():
        with zipfile.ZipFile(zip_path, "r") as zf:
            names = zf.namelist()
            for n in names:
                low = n.lower()
                if (
                    low.endswith("/.env")
                    or low.endswith("\\.env")
                    or "/data/" in low
                    or "\\data\\" in low
                    or low.endswith(".db")
                    or low.endswith(".session")
                ):
                    errors.append(f"Dirty private file found in Mirage_Portable.zip: {n}")

    return errors


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    errors = static_checks()

    if not args.skip_build:
        checks = [
            ("npm run build", ["npm", "--prefix", "apps/tg-ui", "run", "build"]),
            (
                "cargo clippy workspace",
                ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
            ),
            (
                "cargo clippy src-tauri",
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
            ("cargo test workspace", ["cargo", "test", "--workspace"]),
            (
                "cargo test src-tauri",
                [
                    "cargo",
                    "test",
                    "--manifest-path",
                    "apps/tg-ui/src-tauri/Cargo.toml",
                    "--lib",
                ],
            ),
        ]
        for label, cmd in checks:
            print(f"[VERIFY] Running {label}...")
            rc, out = run_cmd(cmd)
            if rc != 0:
                errors.append(f"{label} failed (exit {rc}):\n{out[-2000:]}")
            else:
                print(f"[VERIFY] {label}: OK")

    if errors:
        print("\nSTEP 37 VERIFICATION: FAIL")
        for err in errors:
            print(" -", err)
        sys.exit(1)

    print("\nSTEP 37 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
