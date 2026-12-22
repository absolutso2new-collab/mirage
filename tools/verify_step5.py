#!/usr/bin/env python3
"""
tools/verify_step5.py - Verification script for Step 5 of Mirage.
Checks:
1. Presence of required files:
   - crates/tg-core/src/metadata.rs
   - crates/tg-daemon/src/accounts.rs
   - apps/tg-ui/src/components/LockScreen.tsx
   - apps/tg-ui/src/components/AccountMenuPopover.tsx
2. Runs cargo test --workspace and validates passing of all 5 key tests:
   - test_unlimited_multiaccount_add_5_and_switch
   - test_chat_folders_crud_and_mark_all_read
   - test_metadata_zalgo_and_passcode_hashing
   - test_settings_backward_compatible_deserialization
   - test_ipc_folders_profile_metadata_and_passcode_lock
3. Runs cargo clippy --workspace --all-targets -- -D warnings (0 warnings)
4. Runs npm run build in apps/tg-ui
5. Runs cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings
6. Runs python tools/snapshot.py and checks presence of AccountManager, ChatFolderRecord, PrivacySecurityConfig
7. Prints STEP 5 VERIFICATION: PASS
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
    print("=== MIRAGE STEP 5 VERIFICATION ===")

    # 1. Required files
    required_files = [
        root / "crates" / "tg-core" / "src" / "metadata.rs",
        root / "crates" / "tg-daemon" / "src" / "accounts.rs",
        root / "apps" / "tg-ui" / "src" / "components" / "LockScreen.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "AccountMenuPopover.tsx",
    ]

    for rf in required_files:
        if not rf.is_file():
            print(f"[FAIL] Missing required file: {rf.relative_to(root)}")
            print("STEP 5 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found: {rf.relative_to(root)}")

    # 2. Workspace unit tests
    rc, out = run_cmd("cargo test --workspace")
    if rc != 0:
        print("[FAIL] 'cargo test --workspace' failed:")
        print(out)
        print("STEP 5 VERIFICATION: FAIL")
        return 1

    key_tests = [
        "test_unlimited_multiaccount_add_5_and_switch",
        "test_chat_folders_crud_and_mark_all_read",
        "test_metadata_zalgo_and_passcode_hashing",
        "test_settings_backward_compatible_deserialization",
        "test_ipc_folders_profile_metadata_and_passcode_lock",
    ]

    for t in key_tests:
        if t not in out:
            print(f"[FAIL] Key test '{t}' not found in test output:")
            print(out)
            print("STEP 5 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Verified test: {t}")

    print("[OK] All workspace tests passed successfully.")

    # 3. Workspace clippy
    rc, out = run_cmd("cargo clippy --workspace --all-targets -- -D warnings")
    if rc != 0:
        print("[FAIL] 'cargo clippy --workspace --all-targets -- -D warnings' failed:")
        print(out)
        print("STEP 5 VERIFICATION: FAIL")
        return 1
    print("[OK] Workspace clippy passed with 0 warnings.")

    # 4. npm run build in apps/tg-ui
    rc, out = run_cmd("npm run build", cwd=str(root / "apps" / "tg-ui"))
    if rc != 0:
        print("[FAIL] 'npm run build' in apps/tg-ui failed:")
        print(out)
        print("STEP 5 VERIFICATION: FAIL")
        return 1
    print("[OK] Frontend npm build (TypeScript + Vite) succeeded.")

    # 5. cargo clippy in apps/tg-ui/src-tauri
    rc, out = run_cmd("cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings")
    if rc != 0:
        print("[FAIL] 'cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings' failed:")
        print(out)
        print("STEP 5 VERIFICATION: FAIL")
        return 1
    print("[OK] Tauri src-tauri clippy passed with 0 warnings.")

    # 6. python tools/snapshot.py & verify snapshot tokens
    rc, out = run_cmd("python tools/snapshot.py")
    if rc != 0:
        print("[FAIL] 'python tools/snapshot.py' failed:")
        print(out)
        print("STEP 5 VERIFICATION: FAIL")
        return 1
    print("[OK] tools/snapshot.py executed successfully.")

    snapshot_path = root / "docs" / "PROJECT_SNAPSHOT.md"
    if not snapshot_path.is_file():
        print("[FAIL] docs/PROJECT_SNAPSHOT.md not found.")
        print("STEP 5 VERIFICATION: FAIL")
        return 1

    snapshot_content = snapshot_path.read_text(encoding="utf-8", errors="replace")
    for keyword in ["AccountManager", "ChatFolderRecord", "PrivacySecurityConfig"]:
        if keyword not in snapshot_content:
            print(f"[FAIL] Keyword '{keyword}' not found in docs/PROJECT_SNAPSHOT.md")
            print("STEP 5 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found '{keyword}' in docs/PROJECT_SNAPSHOT.md")

    print("\n==============================")
    print("STEP 5 VERIFICATION: PASS")
    print("==============================")
    return 0

if __name__ == "__main__":
    sys.exit(main())
