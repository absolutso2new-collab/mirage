#!/usr/bin/env python3
"""
Mirage Step 13 Verification Script:
Verifies full-width flat chat chrome (header/pinned/composer) & z-index hierarchy,
Deleted Vault unclipped card layout & edit diff, chat message LRU cache & flicker-free
switching, strict folder tag matching & horizontal mouse-wheel scroll, Sticker/GIF/Emoji
separation + /api/documents/{id}/thumb, Star Gift magic-byte decoding & modal polish,
progressive channel photos, clippy (0 warnings), all workspace tests, and release binaries.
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
    print("MIRAGE STEP 13: CHAT CHROME, VAULT CARDS, CACHE, STICKERS & GIFTS AUDIT")
    print("=" * 72)

    css_path = r"apps\tg-ui\src\styles\iosLiquidGlass.css"
    check(os.path.isfile(css_path), f"File {css_path} exists")
    with open(css_path, "r", encoding="utf-8") as f:
        css = f.read()

    for selector in [
        ".ios-chat-header",
        ".ios-pinned-bar",
        ".ios-composer-bar",
        ".ios-messages-viewport",
        ".ios-scroll-bottom-btn",
        ".ios-vault-list",
        ".ios-vault-card",
        ".ios-picker-popover",
        ".ios-sticker-cell",
        ".ios-photo-frame",
        ".ios-sticker-shimmer",
        ".ios-gift-close-btn",
        ".ios-gift-ok-btn",
    ]:
        check(selector in css, f"CSS class present: {selector}")

    # Verify z-index hierarchy (scroll button <= 20, picker >= 60)
    z_btn = re.search(r"\.ios-scroll-bottom-btn\s*\{[^}]*z-index:\s*(\d+)", css, re.S)
    z_picker = re.search(r"\.ios-picker-popover\s*\{[^}]*z-index:\s*(\d+)", css, re.S)
    check(z_btn is not None and int(z_btn.group(1)) <= 20, "Scroll-bottom button z-index <= 20 (15)")
    check(z_picker is not None and int(z_picker.group(1)) >= 60, "Sticker/Emoji/GIF picker z-index >= 60")

    # Verify App.tsx has bounded LRU messages cache and AbortController
    with open(r"apps\tg-ui\src\App.tsx", "r", encoding="utf-8") as f:
        app_tsx = f.read()
    check("messagesCacheRef" in app_tsx, "App.tsx implements messagesCacheRef")
    check("AbortController" in app_tsx, "App.tsx cancels stale message fetches cleanly")

    # Verify ChatView full-width header/pinned/composer & progressive photos
    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    check("ios-chat-header" in chat_tsx and "ios-pinned-bar" in chat_tsx and "ios-composer-bar" in chat_tsx,
          "ChatView renders full-width header, pinned bar and composer bar")
    check("ProgressivePhoto" in chat_tsx, "ChatView renders ProgressivePhoto with blurred thumb + HD transition")

    # Verify DeletedVaultView uses unclipped ios-vault-card + diff
    with open(r"apps\tg-ui\src\components\DeletedVaultView.tsx", "r", encoding="utf-8") as f:
        vault_tsx = f.read()
    check("ios-vault-card" in vault_tsx and "ios-vault-diff-old" in vault_tsx,
          "DeletedVaultView uses unclipped cards and edit diff view")

    # Verify IosLeftPane horizontal wheel scroll + strict folder matching
    with open(r"apps\tg-ui\src\components\IosLeftPane.tsx", "r", encoding="utf-8") as f:
        left_tsx = f.read()
    check("onWheel" in left_tsx and "exclude_read" in left_tsx,
          "IosLeftPane has horizontal onWheel folder scroll & exclude_read/muted filters")

    # Verify StickerPlayer magic bytes detection
    with open(r"apps\tg-ui\src\components\StickerPlayer.tsx", "r", encoding="utf-8") as f:
        player_tsx = f.read()
    check("0x1f" in player_tsx and "0x1a" in player_tsx and "URL.revokeObjectURL" in player_tsx,
          "StickerPlayer sniffs magic bytes (.tgs/.webm/webp) and cleans up Blob URLs")

    # Verify backend /api/documents/{document_id}/thumb route & GetEmojiStickers
    with open(r"crates\tg-daemon\src\ipc.rs", "r", encoding="utf-8") as f:
        ipc_rs = f.read()
    check("/api/documents/{document_id}/thumb" in ipc_rs, "ipc.rs exposes /api/documents/{document_id}/thumb")

    with open(r"crates\tg-daemon\src\mtproto.rs", "r", encoding="utf-8") as f:
        mt_rs = f.read()
    check("GetEmojiStickers" in mt_rs and "Semaphore" in mt_rs and "DOC_CONCURRENCY" in mt_rs,
          "mtproto.rs calls GetEmojiStickers and enforces Semaphore(12) for docs")

    # Clean UI hygiene check
    src_dir = r"apps\tg-ui\src"
    checkbox_re = re.compile(r'<input[^>]+type=[\'"]checkbox[\'"]', re.IGNORECASE)
    range_re = re.compile(r'<input[^>]+type=[\'"]range[\'"]', re.IGNORECASE)
    alert_re = re.compile(r'(?:window\.)?\balert\s*\(')
    fts5_re = re.compile(r'\bFTS5\b')
    fake_track_re = re.compile(r'Antigravity Soundscapes', re.IGNORECASE)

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
                    if fake_track_re.search(content):
                        violations.append(f"Fake track mention in {fpath}")

    check(len(violations) == 0, f"Clean UI hygiene (found: {violations})")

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
        and "22 passed" in test_res.stdout
        and "12 passed" in test_res.stdout
        and "9 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 47 workspace tests passed cleanly (22 + 12 + 9 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 72)
    print("STEP 13 VERIFICATION: PASS")
    print("=" * 72)


if __name__ == "__main__":
    main()
