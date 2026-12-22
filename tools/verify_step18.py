#!/usr/bin/env python3
"""
Mirage Step 18 Verification Script:
Verifies tdesktop 7.4.x pixel parity (OLED/Night themes, repeating SVG wallpaper,
430px bubbles, msg-meta-spacer & .msg-meta), @tanstack/react-virtual message feed,
CustomScrollbar overlay, immutable photo_id sharded avatar cache + 206 streaming,
real .tgs reactions + ReactionsOverlayPortal, MediaLightbox, cyclic PinnedBar,
spoiler canvas scatter, waveform 5-bit decoding, Ghost Mode integrity, and builds.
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
    print("=" * 72)
    print("MIRAGE STEP 18: TDESKTOP 7.4.X PARITY, VIRTUAL SCROLL & MEDIA DELIVERY")
    print("=" * 72)

    # 1. Core helpers (Block 1 & Block 5)
    with open(r"crates\tg-core\src\lib.rs", "r", encoding="utf-8") as f:
        core_lib = f.read()
    for token in [
        "cache_avatar_rel_path",
        "stripped_thumb_to_data_uri",
        "decode_waveform_5bit",
        "resample_waveform",
        "gunzip_tgs_to_json",
    ]:
        check(token in core_lib, f"tg-core implements {token}")

    with open(r"crates\tg-core\src\models.rs", "r", encoding="utf-8") as f:
        models_rs = f.read()
    for token in [
        "AvailableReactionRecord",
        "WebPagePreviewRecord",
        "PinnedMessageSummary",
        "has_media_spoiler",
        "voice_waveform",
        "photo_id_str",
    ]:
        check(token in models_rs, f"models.rs includes {token}")

    # 2. Storage schema & vault (immutable photo_id cache, peer_photos, reactions cache, lottie unpacking)
    with open(r"crates\tg-storage\src\schema.rs", "r", encoding="utf-8") as f:
        schema_rs = f.read()
    for token in [
        "CREATE TABLE IF NOT EXISTS peer_photos",
        "CREATE TABLE IF NOT EXISTS available_reactions_cache",
        "ALTER TABLE messages ADD COLUMN media_meta_json",
        "ALTER TABLE chats ADD COLUMN stripped_thumb",
    ]:
        check(token in schema_rs, f"schema.rs includes {token}")

    with open(r"crates\tg-daemon\src\ipc.rs", "r", encoding="utf-8") as f:
        ipc_rs = f.read()
    for token in [
        "/api/avatars/{peer_id}/{photo_id}",
        "/api/reactions/available",
        "/api/lottie/{document_id}",
        "PARTIAL_CONTENT",
    ]:
        check(token in ipc_rs, f"Daemon IPC implements {token}")

    # Ghost Mode check
    with open(r"crates\tg-daemon\src\mtproto.rs", "r", encoding="utf-8") as f:
        mtproto_rs = f.read()
    check("invoke(&tl::functions::account::UpdateStatus" not in mtproto_rs, "Ghost Mode: UpdateStatus is NOT called")
    check("invoke(&tl::functions::messages::ReadHistory" not in mtproto_rs, "Ghost Mode: ReadHistory is NOT called")
    check("invoke(&tl::functions::channels::ReadHistory" not in mtproto_rs, "Ghost Mode: channels::ReadHistory is NOT called")

    # 3. Tauri mirage-cache:// static guard & handlers
    with open(r"apps\tg-ui\src-tauri\src\lib.rs", "r", encoding="utf-8") as f:
        tauri_lib = f.read()
    for token in [
        "MAX_STATIC_CACHE_BYTES",
        "cache_avatar_rel_path",
        "gunzip_tgs_to_json",
        'register_asynchronous_uri_scheme_protocol("mirage-cache"',
    ]:
        check(token in tauri_lib, f"Tauri lib.rs implements {token}")

    # 4. Frontend components (Block 2, 3, 4, 5)
    for path in [
        r"apps\tg-ui\src\components\CustomScrollbar.tsx",
        r"apps\tg-ui\src\components\ReactionsOverlayPortal.tsx",
        r"apps\tg-ui\src\components\SpoilerOverlay.tsx",
        r"apps\tg-ui\src\components\MediaLightbox.tsx",
        r"apps\tg-ui\src\components\VoiceNotePlayer.tsx",
        r"apps\tg-ui\src\components\RoundVideoPlayer.tsx",
    ]:
        check(os.path.isfile(path), f"Component exists: {path}")

    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    for token in [
        "useVirtualizer",
        "@tanstack/react-virtual",
        "CustomScrollbar",
        "ReactionsOverlayPortal",
        "SpoilerOverlay",
        "msg-meta-spacer",
        "tg-webpage-card",
        "tg-pinned-bar-wrap",
        "is-reply-flash",
        "MediaAlbumGrid",
        "FormattedText",
    ]:
        check(token in chat_tsx, f"ChatView.tsx implements {token}")

    # 5. CSS Parity & Clean UI Hygiene (preserving Step 17 zero-blur / zero-all rules)
    with open(r"apps\tg-ui\src\styles\iosLiquidGlass.css", "r", encoding="utf-8") as f:
        css = f.read()
    check("backdrop-filter" not in css, "CSS contains zero backdrop-filter rules")
    check("content-visibility" not in css, "CSS contains zero content-visibility: auto hazards")
    check(not re.search(r"transition:\s*all", css), "CSS contains zero transition: all rules")

    for sel in [
        '[data-theme="oled"]',
        '[data-theme="night"]',
        "--bubble-in-bg: #121212;",
        "--bubble-out-bg: #1e354d;",
        "--bubble-in-bg: #182533;",
        "--bubble-out-bg: #2b5278;",
        "contain: strict;",
        "overflow-anchor: none;",
        "scrollbar-width: none;",
        ".tg-custom-scrollbar",
        ".msg-meta-spacer",
        ".msg-meta",
        ".tg-pinned-bar-wrap",
        ".bubble-reply-quote",
        ".tg-webpage-card",
        ".tg-spoiler-overlay",
        ".reaction-effect-anchor",
        ".td-lightbox-overlay",
    ]:
        check(sel in css, f"CSS defines {sel}")

    src_dir = r"apps\tg-ui\src"
    checkbox_re = re.compile(r'<input[^>]+type=[\'"]checkbox[\'"]', re.IGNORECASE)
    range_re = re.compile(r'<input[^>]+type=[\'"]range[\'"]', re.IGNORECASE)
    alert_re = re.compile(r'(?:window\.)?\balert\s*\(')
    fts5_re = re.compile(r'\bFTS5\b')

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

    # 6. Build, Clippy, Workspace Tests & Release Binaries
    print("\n[Verifying Frontend Build...]")
    build_res = run_cmd(["npm", "--prefix", "apps/tg-ui", "run", "build"])
    check(build_res.returncode == 0, f"Frontend build succeeded (code {build_res.returncode})")

    print("\n[Verifying Rust Workspace Clippy...]")
    clippy_res = run_cmd(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
    check(clippy_res.returncode == 0, "cargo clippy --workspace has 0 warnings")

    tauri_clippy = run_cmd(
        ["cargo", "clippy", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--all-targets", "--", "-D", "warnings"]
    )
    check(tauri_clippy.returncode == 0, "cargo clippy src-tauri has 0 warnings")

    print("\n[Verifying Rust Workspace Tests...]")
    test_res = run_cmd(["cargo", "test", "--workspace"])
    check(test_res.returncode == 0, "cargo test --workspace passes all suites")
    check(
        "0 failed" in test_res.stdout
        and "24 passed" in test_res.stdout
        and "17 passed" in test_res.stdout
        and "13 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 58 workspace tests passed cleanly (24 + 17 + 13 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 72)
    print("STEP 18 VERIFICATION: PASS")
    print("=" * 72)


if __name__ == "__main__":
    main()
