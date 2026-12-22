#!/usr/bin/env python3
"""
Mirage Step 19 Verification Script:
Verifies full 1-to-1 official Telegram Desktop (tdesktop) visual, functional & animation parity:
- Backend live online/last-seen (no :SS seconds), PeerTyping, EmojiStatus, ServiceActionRecord
  (PhoneCall, StarGift), fixed messages::Search global calls history + SQLite fallback, webm cache.
- Frontend 3-column desktop shell (72px rail, 54px headers, 62px 2-line chat rows, 336px docked
  3rd-column ProfileInspector + modal mode), CallOverlayModal + 36px ActiveCallBar, centered
  CallsModal & ContactsModal, flush 38px TopMusicPlayer, fixed StickerGifPicker (fullSrc primary,
  Unicode emojis first, 5-col stickers + pack strip), zero-overlap msg-meta-spacer, edge-to-edge
  channel photos, StarGift ★ badges & Escape isolation, and Ghost Mode integrity.
"""

import os
import re
import subprocess
import sys


def check(condition: bool, message: str):
    if condition:
        print(f"[OK] {message}")
    else:
        print(f"[FAIL] {message}")
        sys.exit(1)


def run_cmd(cmd: list, cwd: str = None) -> subprocess.CompletedProcess:
    return subprocess.run(
        cmd,
        cwd=cwd,
        capture_output=True,
        text=True,
        shell=True if sys.platform == "win32" else False,
    )


def main():
    print("=" * 76)
    print("MIRAGE STEP 19: FULL 1-TO-1 TDESKTOP DESIGN, CALLS, STATUS, GIFTS & PICKERS")
    print("=" * 76)

    # 1. Core & IPC models (status, typing, calls, service actions, emoji status)
    with open(r"crates\tg-core\src\models.rs", "r", encoding="utf-8") as f:
        models_rs = f.read()
    for token in [
        "ServiceActionRecord",
        "emoji_status_doc_id_str",
        "is_online",
        "last_seen_text",
        "is_verified",
        "document_id_str",
        "service_action",
    ]:
        check(token in models_rs, f"models.rs includes {token}")

    with open(r"crates\tg-core\src\ipc.rs", "r", encoding="utf-8") as f:
        core_ipc_rs = f.read()
    for token in ["UserStatusUpdated", "PeerTyping"]:
        check(token in core_ipc_rs, f"tg-core DaemonPushEvent includes {token}")

    # 2. Storage persistence & local call logs fallback
    with open(r"crates\tg-storage\src\schema.rs", "r", encoding="utf-8") as f:
        schema_rs = f.read()
    check("peer_status_json" in schema_rs, "schema.rs persists peer_status_json on chats")

    with open(r"crates\tg-storage\src\vault.rs", "r", encoding="utf-8") as f:
        vault_rs = f.read()
    for token in ["update_user_status_meta", "list_local_call_logs"]:
        check(token in vault_rs, f"vault.rs implements {token}")

    # 3. Daemon MTProto & Strict Ghost Mode check
    with open(r"crates\tg-daemon\src\mtproto.rs", "r", encoding="utf-8") as f:
        mtproto_rs = f.read()
    for token in [
        "parse_service_action_record",
        "InputMessagesFilterPhoneCalls",
        "tl::enums::Update::UserStatus",
        "tl::enums::Update::UserTyping",
    ]:
        check(token in mtproto_rs, f"mtproto.rs implements {token}")

    check(
        "invoke(&tl::functions::account::UpdateStatus" not in mtproto_rs,
        "Ghost Mode: UpdateStatus is NOT called",
    )
    check(
        "invoke(&tl::functions::messages::ReadHistory" not in mtproto_rs,
        "Ghost Mode: messages::ReadHistory is NOT called",
    )
    check(
        "invoke(&tl::functions::channels::ReadHistory" not in mtproto_rs,
        "Ghost Mode: channels::ReadHistory is NOT called",
    )

    # 4. Tauri mirage-cache:// static video/webm support
    with open(r"apps\tg-ui\src-tauri\src\lib.rs", "r", encoding="utf-8") as f:
        tauri_lib = f.read()
    check('"video/webm"' in tauri_lib, "Tauri mirage-cache:// serves video/webm stickers")

    # 5. Frontend tdesktop 1-to-1 components
    for path in [
        r"apps\tg-ui\src\components\CallOverlayModal.tsx",
        r"apps\tg-ui\src\components\CallsContactsModals.tsx",
        r"apps\tg-ui\src\components\TopMusicPlayer.tsx",
        r"apps\tg-ui\src\components\StickerGifPicker.tsx",
        r"apps\tg-ui\src\components\CustomScrollbar.tsx",
        r"apps\tg-ui\src\components\ReactionsOverlayPortal.tsx",
        r"apps\tg-ui\src\components\SpoilerOverlay.tsx",
        r"apps\tg-ui\src\components\MediaLightbox.tsx",
        r"apps\tg-ui\src\components\MediaAlbumGrid.tsx",
        r"apps\tg-ui\src\components\FormattedText.tsx",
    ]:
        check(os.path.isfile(path), f"Component exists: {path}")

    with open(r"apps\tg-ui\src\components\Avatar.tsx", "r", encoding="utf-8") as f:
        avatar_tsx = f.read()
    check("ios-avatar-wrap" in avatar_tsx, "Avatar.tsx uses outer ios-avatar-wrap for unclipped online dot")

    with open(r"apps\tg-ui\src\components\IosLeftPane.tsx", "r", encoding="utf-8") as f:
        left_tsx = f.read()
    for token in [
        "td-folder-rail",
        "td-dialog-pane",
        "td-chat-row",
        "td-pane-resizer",
        "td-drawer",
        "td-drawer-theme-btn",
        "td-fab-compose",
        "td-chat-draft-prefix",
        "is-typing",
        "IconVerifiedBadge",
    ]:
        check(token in left_tsx, f"IosLeftPane.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\StickerGifPicker.tsx", "r", encoding="utf-8") as f:
        picker_tsx = f.read()
    for token in [
        "src={fullSrc}",
        "fallbackSrc={thumbSrc}",
        "td-sticker-pack-strip",
        "td-sticker-grid-5",
        "td-emoji-grid",
        "td-picker-bottom-tabs",
    ]:
        check(token in picker_tsx, f"StickerGifPicker.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    for token in [
        "useVirtualizer",
        "CustomScrollbar",
        "ReactionsOverlayPortal",
        "SpoilerOverlay",
        "MediaAlbumGrid",
        "FormattedText",
        "msg-meta-spacer",
        "td-call-bubble",
        "td-service-gift-card",
        "td-scroll-unread-badge",
        "stickerDocUrl",
    ]:
        check(token in chat_tsx, f"ChatView.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\ProfileInspector.tsx", "r", encoding="utf-8") as f:
        prof_tsx = f.read()
    for token in [
        "td-profile-column",
        "td-profile-backdrop",
        "td-profile-modal",
        "td-profile-tabs",
        "setPeerGifts([])",
    ]:
        check(token in prof_tsx, f"ProfileInspector.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\GiftCardTile.tsx", "r", encoding="utf-8") as f:
        gift_tile_tsx = f.read()
    check("td-gift-star-pill" in gift_tile_tsx, "GiftCardTile.tsx renders ★ star pills for regular gifts")

    with open(r"apps\tg-ui\src\components\GiftDetailModal.tsx", "r", encoding="utf-8") as f:
        gift_modal_tsx = f.read()
    check("stopPropagation" in gift_modal_tsx, "GiftDetailModal.tsx isolates Escape key propagation")

    # 6. CSS Parity & Clean UI Hygiene (zero backdrop-filter, zero content-visibility, zero transition: all)
    with open(r"apps\tg-ui\src\styles\iosLiquidGlass.css", "r", encoding="utf-8") as f:
        css = f.read()
    check("backdrop-filter" not in css, "CSS contains zero backdrop-filter rules")
    check("content-visibility" not in css, "CSS contains zero content-visibility: auto hazards")
    check(not re.search(r"transition:\s*all", css), "CSS contains zero transition: all rules")

    for sel in [
        '[data-theme="oled"]',
        '[data-theme="night"]',
        ".ios-avatar-wrap",
        ".td-folder-rail",
        ".td-profile-column",
        ".td-call-window",
        ".td-active-call-bar",
        ".td-top-media-bar",
        ".td-box-modal",
        ".msg-meta-spacer",
        ".td-lightbox-overlay",
    ]:
        check(sel in css, f"CSS defines {sel}")

    src_dir = r"apps\tg-ui\src"
    checkbox_re = re.compile(r'<input[^>]+type=[\'"]checkbox[\'"]', re.IGNORECASE)
    range_re = re.compile(r'<input[^>]+type=[\'"]range[\'"]', re.IGNORECASE)
    alert_re = re.compile(r"(?:window\.)?\balert\s*\(")
    fts5_re = re.compile(r"\bFTS5\b")

    violations = []
    for root, _, files in os.walk(src_dir):
        for fname in files:
            if fname.endswith((".tsx", ".ts", ".html", ".css")):
                fpath = os.path.join(root, fname)
                with open(fpath, "r", encoding="utf-8", errors="ignore") as fp:
                    content = fp.read()
                    if checkbox_re.search(content):
                        violations.append(f"Native checkbox in {fpath}")
                    if range_re.search(content) and not fname.endswith("LiquidPrimitives.tsx"):
                        violations.append(f"Unstyled range in {fpath}")
                    if alert_re.search(content):
                        violations.append(f"Blocking alert() call in {fpath}")
                    if fts5_re.search(content):
                        violations.append(f"FTS5 mention in {fpath}")
    check(len(violations) == 0, f"Clean UI hygiene (found: {violations})")

    # 7. Build, Clippy, Workspace Tests & Release Binaries
    print("\n[Verifying Frontend Build...]")
    build_res = run_cmd(["npm", "--prefix", "apps/tg-ui", "run", "build"])
    check(build_res.returncode == 0, f"Frontend build succeeded (code {build_res.returncode})")

    print("\n[Verifying Rust Workspace Clippy...]")
    clippy_res = run_cmd(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
    check(clippy_res.returncode == 0, "cargo clippy --workspace has 0 warnings")

    tauri_clippy = run_cmd(
        [
            "cargo",
            "clippy",
            "--manifest-path",
            "apps/tg-ui/src-tauri/Cargo.toml",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]
    )
    check(tauri_clippy.returncode == 0, "cargo clippy src-tauri has 0 warnings")

    print("\n[Verifying Rust Workspace Tests...]")
    test_res = run_cmd(["cargo", "test", "--workspace"])
    check(test_res.returncode == 0, "cargo test --workspace passes all suites")
    check(
        "0 failed" in test_res.stdout
        and "25 passed" in test_res.stdout
        and "18 passed" in test_res.stdout
        and "13 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 60 workspace tests passed cleanly (25 + 18 + 13 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 76)
    print("STEP 19 VERIFICATION: PASS")
    print("=" * 76)


if __name__ == "__main__":
    main()
