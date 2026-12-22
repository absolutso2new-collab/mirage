#!/usr/bin/env python3
"""
tools/verify_step4.py - Verification script for Step 4 of Mirage.
Checks:
1. Presence of required files in apps/tg-ui
2. cargo test --workspace (with test_seed_demo_data_populates_vault)
3. cargo clippy --workspace --all-targets -- -D warnings
4. npm run build in apps/tg-ui (TypeScript + Vite)
5. cargo check --manifest-path apps/tg-ui/src-tauri/Cargo.toml
6. cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings
7. python tools/snapshot.py & verify docs/PROJECT_SNAPSHOT.md contains tg-ui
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
    print("=== MIRAGE STEP 4 VERIFICATION ===")

    # 1. Required files
    required_files = [
        root / "apps" / "tg-ui" / "package.json",
        root / "apps" / "tg-ui" / "src" / "App.tsx",
        root / "apps" / "tg-ui" / "src" / "api" / "mirageClient.ts",
        root / "apps" / "tg-ui" / "src" / "styles" / "liquidGlass.css",
        root / "apps" / "tg-ui" / "src" / "components" / "TitleBar.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "NavRail.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "Sidebar.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "ChatView.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "DeletedVaultView.tsx",
        root / "apps" / "tg-ui" / "src" / "components" / "SettingsView.tsx",
        root / "apps" / "tg-ui" / "src-tauri" / "Cargo.toml",
        root / "apps" / "tg-ui" / "src-tauri" / "tauri.conf.json",
        root / "apps" / "tg-ui" / "src-tauri" / "src" / "lib.rs",
    ]

    for rf in required_files:
        if not rf.is_file():
            print(f"[FAIL] Missing required file: {rf.relative_to(root)}")
            print("STEP 4 VERIFICATION: FAIL")
            return 1
        print(f"[OK] Found: {rf.relative_to(root)}")

    # 2. Workspace unit tests
    rc, out = run_cmd("cargo test --workspace")
    if rc != 0:
        print("[FAIL] 'cargo test --workspace' failed:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    if "test_seed_demo_data_populates_vault" not in out:
        print("[FAIL] 'test_seed_demo_data_populates_vault' not found in test output:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    print("[OK] Workspace tests passed, test_seed_demo_data_populates_vault verified.")

    # 3. Workspace clippy
    rc, out = run_cmd("cargo clippy --workspace --all-targets -- -D warnings")
    if rc != 0:
        print("[FAIL] 'cargo clippy --workspace --all-targets -- -D warnings' failed:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    print("[OK] Workspace clippy passed with 0 warnings.")

    # 4. npm run build in apps/tg-ui
    rc, out = run_cmd("npm run build", cwd=str(root / "apps" / "tg-ui"))
    if rc != 0:
        print("[FAIL] 'npm run build' in apps/tg-ui failed:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    print("[OK] Frontend npm build (TypeScript + Vite) succeeded.")

    # 5. cargo check in apps/tg-ui/src-tauri
    rc, out = run_cmd("cargo check --manifest-path apps/tg-ui/src-tauri/Cargo.toml")
    if rc != 0:
        print("[FAIL] 'cargo check --manifest-path apps/tg-ui/src-tauri/Cargo.toml' failed:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    print("[OK] Tauri src-tauri cargo check succeeded.")

    # 6. cargo clippy in apps/tg-ui/src-tauri
    rc, out = run_cmd("cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings")
    if rc != 0:
        print("[FAIL] 'cargo clippy in apps/tg-ui/src-tauri' failed:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    print("[OK] Tauri src-tauri cargo clippy passed with 0 warnings.")

    # 7. Snapshot update and verification
    rc, out = run_cmd(f'"{sys.executable}" tools/snapshot.py')
    if rc != 0:
        print("[FAIL] 'python tools/snapshot.py' failed:")
        print(out)
        print("STEP 4 VERIFICATION: FAIL")
        return 1

    snapshot_path = root / "docs" / "PROJECT_SNAPSHOT.md"
    if not snapshot_path.is_file():
        print("[FAIL] docs/PROJECT_SNAPSHOT.md does not exist.")
        print("STEP 4 VERIFICATION: FAIL")
        return 1

    snapshot_content = snapshot_path.read_text(encoding="utf-8")
    if "tg-ui" not in snapshot_content:
        print("[FAIL] docs/PROJECT_SNAPSHOT.md does not contain 'tg-ui'.")
        print("STEP 4 VERIFICATION: FAIL")
        return 1
    print("[OK] tools/snapshot.py updated snapshot with tg-ui.")

    print("\n===============================")
    print("STEP 4 VERIFICATION: PASS")
    print("===============================")
    return 0

if __name__ == "__main__":
    sys.exit(main())
