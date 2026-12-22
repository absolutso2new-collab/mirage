#!/usr/bin/env python3
"""
tools/verify_step6.py - Verification script for Step 6 of Mirage.
Checks:
1. Presence of required files and generated icons:
   - tools/process_icons.py
   - crates/tg-core/src/premium.rs
   - apps/tg-ui/src/components/TopMusicPlayer.tsx
   - apps/tg-ui/src/components/StickerGifPicker.tsx
   - apps/tg-ui/src/components/ProfileShowcaseModal.tsx
   - All 5 icons in apps/tg-ui/src-tauri/icons/ (32x32.png, 128x128.png, 128x128@2x.png, icon.png, icon.ico)
   - All 10 extracted glass icons in my_icons/ (send, ghost, trash, search, settings, edit, media, ram, shield, close)
2. Runs cargo test --workspace -- --nocapture and validates 3 key tests:
   - test_ayugram_local_premium_emoji_roundtrip
   - test_ipc_send_message_and_local_premium_emoji_fallback
   - test_ipc_stickers_catalog_and_profile_showcase
3. Runs cargo clippy --workspace --all-targets -- -D warnings (0 warnings)
4. Runs npm run build in apps/tg-ui
5. Runs cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings
6. Runs python tools/snapshot.py and checks presence of StarGiftRecord and extract_local_premium_emojis in docs/PROJECT_SNAPSHOT.md
7. Prints STEP 6 VERIFICATION: PASS (exit code 0)
"""

import os
import sys
import subprocess
from pathlib import Path

def run_cmd(cmd, cwd=None):
    print(f"[RUN] {cmd} (cwd={cwd or '.'})")
    res = subprocess.run(
        cmd,
        cwd=cwd,
        shell=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace"
    )
    return res.returncode, res.stdout

def main():
    root = Path(__file__).resolve().parent.parent
    os.chdir(root)
    print("=== MIRAGE STEP 6 VERIFICATION ===")

    # 1. Required source files
    required_src_files = [
        root / "tools" / "process_icons.py",
        root / "crates" / "tg-core" / "src" / "premium.rs",
        root / "apps" / "tg-ui" / "src" / "components" / "TopMusicPlayer.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "StickerGifPicker.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "ProfileShowcaseModal.tsx",
    ]

    for rf in required_src_files:
        if not rf.is_file():
            print(f"[FAIL] Missing required source file: {rf.relative_to(root)}")
            print("STEP 6 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found source: {rf.relative_to(root)}")

    # 2. Check 5 Tauri app icons
    tauri_icons = ["32x32.png", "128x128.png", "128x128@2x.png", "icon.png", "icon.ico"]
    for icon_name in tauri_icons:
        p = root / "apps" / "tg-ui" / "src-tauri" / "icons" / icon_name
        if not p.is_file():
            print(f"[FAIL] Missing Tauri icon: {p.relative_to(root)}")
            print("STEP 6 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found Tauri icon: {icon_name}")

    # 3. Check 10 extracted glass UI icons in my_icons/
    ui_icons = [
        "send.png", "ghost.png", "trash.png", "search.png", "settings.png",
        "edit.png", "media.png", "ram.png", "shield.png", "close.png"
    ]
    for icon_name in ui_icons:
        p = root / "my_icons" / icon_name
        if not p.is_file():
            print(f"[FAIL] Missing extracted UI icon: {p.relative_to(root)}")
            print("STEP 6 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found UI icon: {icon_name}")

    # 4. Workspace unit tests
    rc, out = run_cmd("cargo test --workspace -- --nocapture")
    if rc != 0:
        print("[FAIL] 'cargo test --workspace -- --nocapture' failed:")
        print(out)
        print("STEP 6 VERIFICATION: FAIL")
        return 1

    key_tests = [
        "test_ayugram_local_premium_emoji_roundtrip",
        "test_ipc_send_message_and_local_premium_emoji_fallback",
        "test_ipc_stickers_catalog_and_profile_showcase",
    ]

    for t in key_tests:
        if t not in out:
            print(f"[FAIL] Key test '{t}' not found in test output:")
            print(out)
            print("STEP 6 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Verified test: {t}")

    print("[OK] All workspace tests passed successfully.")

    # 5. Workspace clippy
    rc, out = run_cmd("cargo clippy --workspace --all-targets -- -D warnings")
    if rc != 0:
        print("[FAIL] 'cargo clippy --workspace --all-targets -- -D warnings' failed:")
        print(out)
        print("STEP 6 VERIFICATION: FAIL")
        return 1
    print("[OK] Workspace clippy passed with 0 warnings.")

    # 6. npm run build in apps/tg-ui
    rc, out = run_cmd("npm run build", cwd=str(root / "apps" / "tg-ui"))
    if rc != 0:
        print("[FAIL] 'npm run build' in apps/tg-ui failed:")
        print(out)
        print("STEP 6 VERIFICATION: FAIL")
        return 1
    print("[OK] Frontend npm run build passed.")

    # 7. Tauri clippy
    rc, out = run_cmd(
        "cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings"
    )
    if rc != 0:
        print("[FAIL] Tauri clippy failed:")
        print(out)
        print("STEP 6 VERIFICATION: FAIL")
        return 1
    print("[OK] Tauri clippy passed with 0 warnings.")

    # 8. Snapshot generation & check
    rc, out = run_cmd("python tools/snapshot.py")
    if rc != 0:
        print("[FAIL] 'python tools/snapshot.py' failed:")
        print(out)
        print("STEP 6 VERIFICATION: FAIL")
        return 1

    snapshot_file = root / "docs" / "PROJECT_SNAPSHOT.md"
    if not snapshot_file.is_file():
        print("[FAIL] docs/PROJECT_SNAPSHOT.md not found!")
        print("STEP 6 VERIFICATION: FAIL")
        return 1

    snap_text = snapshot_file.read_text(encoding="utf-8")
    for keyword in ["StarGiftRecord", "extract_local_premium_emojis"]:
        if keyword not in snap_text:
            print(f"[FAIL] Keyword '{keyword}' not found in docs/PROJECT_SNAPSHOT.md!")
            print("STEP 6 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found '{keyword}' in PROJECT_SNAPSHOT.md")

    print("\nSTEP 6 VERIFICATION: PASS")
    return 0

if __name__ == "__main__":
    sys.exit(main())
