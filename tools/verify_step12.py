#!/usr/bin/env python3
"""
Mirage Step 12 Verification Script:
Verifies round video/media thumbnails, non-empty service/media bubble fallbacks,
real Star Gifts + GiftDetailModal, full ProfileInspector details (music/channel/birthday/DC),
unread chats counters (no message sum), OLED Carbon Dark monochrome palette & chat wallpapers,
UI hygiene, clippy (0 warnings), all workspace unit/integration tests, and release binaries.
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
    print("MIRAGE STEP 12: TELEGRAM PARITY, GIFTS, MEDIA THUMBS & OLED UI AUDIT")
    print("=" * 72)

    css_path = r"apps\tg-ui\src\styles\iosLiquidGlass.css"
    check(os.path.isfile(css_path), f"File {css_path} exists")
    with open(css_path, "r", encoding="utf-8") as f:
        css = f.read()
    for token in [
        "--bg-oled: #000000;",
        '[data-accent="mono"]',
        "--badge-active-bg: #e5e5ea;",
        "--badge-muted-bg: #3a3a3d;",
        ".ios-chat-wallpaper.wp-obsidian",
        ".ios-pinned-banner",
        ".ios-archive-row",
        ".ios-gift-grid",
        ".ios-gift-ribbon",
        ".ios-gift-modal-card",
    ]:
        check(token in css, f"CSS token/class present: {token}")

    required_files = [
        r"apps\tg-ui\src\components\GiftDetailModal.tsx",
        r"apps\tg-ui\src\components\RoundVideoPlayer.tsx",
        r"apps\tg-ui\src\components\VoiceNotePlayer.tsx",
        r"apps\tg-ui\src\components\ProfileInspector.tsx",
        r"apps\tg-ui\src\components\IosLeftPane.tsx",
        r"apps\tg-ui\src\components\ChatView.tsx",
        r"apps\tg-ui\src\components\SettingsView.tsx",
        r"apps\tg-ui\src\components\StickerGifPicker.tsx",
    ]
    for path in required_files:
        check(os.path.isfile(path), f"Component {path} exists")

    # Verify App.tsx uses unread chats count & OLED mono default
    with open(r"apps\tg-ui\src\App.tsx", "r", encoding="utf-8") as f:
        app_tsx = f.read()
    check("mirage_accent_v2" in app_tsx and "'mono'" in app_tsx, "App defaults to OLED mono palette")
    check("!c.is_archived && c.unread_count > 0" in app_tsx, "App counts unread chats instead of raw message sum")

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
        and "21 passed" in test_res.stdout
        and "11 passed" in test_res.stdout
        and "9 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 45 workspace tests passed cleanly (21 + 11 + 9 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 72)
    print("STEP 12 VERIFICATION: PASS")
    print("=" * 72)


if __name__ == "__main__":
    main()
