import os
import subprocess
import sys
from pathlib import Path

def run_cmd(cmd, cwd):
    res = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    return res.returncode, res.stdout, res.stderr

def main():
    root = Path(__file__).resolve().parent.parent
    failed = False
    print("=== STARTING STEP 1 VERIFICATION ===")

    # 1. Required files
    required_files = [
        "crates/tg-core/src/models.rs",
        "crates/tg-core/src/settings.rs",
        "crates/tg-storage/src/error.rs",
        "crates/tg-storage/src/schema.rs",
        "crates/tg-storage/src/vault.rs",
    ]
    print("\n--- 1. Checking required files ---")
    for rf in required_files:
        p = root / rf
        if p.is_file():
            print(f"[OK] File exists: {rf}")
        else:
            print(f"[FAIL] Missing file: {rf}")
            failed = True

    # 2. cargo test --workspace -- --nocapture
    print("\n--- 2. Running cargo test --workspace -- --nocapture ---")
    code, stdout, stderr = run_cmd(["cargo", "test", "--workspace", "--", "--nocapture"], cwd=root)
    full_output = stdout + "\n" + stderr
    required_tests = [
        "test_wal_and_low_ram_cache_pragma",
        "test_full_lifecycle_edit_delete_and_russian_fts5",
        "test_media_vault_and_ttl_and_path_sanitization",
        "test_settings_roundtrip",
    ]

    if code == 0:
        print("[OK] cargo test passed")
        for t in required_tests:
            if t in full_output:
                print(f"[OK] Test found in output: {t}")
            else:
                print(f"[FAIL] Missing test in output: {t}")
                failed = True
    else:
        print(f"[FAIL] cargo test exited with code {code}")
        print("STDOUT:\n", stdout)
        print("STDERR:\n", stderr)
        failed = True

    # 3. cargo clippy
    print("\n--- 3. Running cargo clippy ---")
    code, stdout, stderr = run_cmd(
        ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        cwd=root
    )
    if code == 0:
        print("[OK] cargo clippy passed with 0 warnings")
    else:
        print(f"[FAIL] cargo clippy exited with code {code}")
        print("STDOUT:\n", stdout)
        print("STDERR:\n", stderr)
        failed = True

    # 4. python tools/snapshot.py and verify snapshot contents
    print("\n--- 4. Running snapshot.py and verifying contracts ---")
    code, stdout, stderr = run_cmd([sys.executable, str(root / "tools" / "snapshot.py")], cwd=root)
    if code == 0:
        print("[OK] snapshot.py executed")
    else:
        print(f"[FAIL] snapshot.py failed with code {code}")
        failed = True

    snap_path = root / "docs" / "PROJECT_SNAPSHOT.md"
    if snap_path.is_file():
        snap_text = snap_path.read_text(encoding="utf-8")
        required_symbols = [
            "pub struct Vault",
            "pub struct MirageSettings",
            "pub struct LiquidGlassConfig",
        ]
        for sym in required_symbols:
            if sym in snap_text:
                print(f"[OK] Symbol found in snapshot: {sym}")
            else:
                print(f"[FAIL] Missing symbol in snapshot: {sym}")
                failed = True
    else:
        print("[FAIL] docs/PROJECT_SNAPSHOT.md not found")
        failed = True

    print("\n====================================")
    if failed:
        print("STEP 1 VERIFICATION: FAIL")
        sys.exit(1)
    else:
        print("STEP 1 VERIFICATION: PASS")
        sys.exit(0)

if __name__ == "__main__":
    main()
