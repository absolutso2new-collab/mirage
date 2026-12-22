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
    print("=== STARTING STEP 2 VERIFICATION ===")

    # 1. Required files
    required_files = [
        "crates/tg-daemon/src/config.rs",
        "crates/tg-daemon/src/interceptor.rs",
        "crates/tg-daemon/src/mtproto.rs",
    ]
    print("\n--- 1. Checking required files ---")
    for rf in required_files:
        p = root / rf
        if p.is_file():
            print(f"[OK] File exists: {rf}")
        else:
            print(f"[FAIL] Missing file: {rf}")
            failed = True

    # 2. Check no Cargo.toml contains "references/"
    print("\n--- 2. Checking Cargo.toml files for references/ ---")
    for c_toml in root.rglob("Cargo.toml"):
        p_str = c_toml.as_posix()
        if "/references/" in p_str or "/target/" in p_str:
            continue
        text = c_toml.read_text(encoding="utf-8")
        if "references/" in text or "references\\" in text:
            print(f"[FAIL] {c_toml.relative_to(root)} contains references/ path!")
            failed = True
        else:
            print(f"[OK] Clean Cargo.toml: {c_toml.relative_to(root)}")

    # 3. cargo test --workspace -- --nocapture
    print("\n--- 3. Running cargo test --workspace -- --nocapture ---")
    code, stdout, stderr = run_cmd(["cargo", "test", "--workspace", "--", "--nocapture"], cwd=root)
    full_output = stdout + "\n" + stderr
    required_tests = [
        "test_global_delete_private_chat_without_chat_id",
        "test_ghost_policy_defaults_and_ttl_override",
        "test_event_processor_full_anti_delete_and_edit_pipeline",
        "test_daemon_config_paths",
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

    # 4. cargo clippy
    print("\n--- 4. Running cargo clippy ---")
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

    # 5. cargo run -p tg-daemon -- check
    print("\n--- 5. Running cargo run -p tg-daemon -- check ---")
    code, stdout, stderr = run_cmd(["cargo", "run", "-p", "tg-daemon", "--", "check"], cwd=root)
    if code == 0 and "Mirage Daemon" in stdout and "storage-ok" in stdout:
        print(f"[OK] cargo run passed: {stdout.strip()}")
    else:
        print(f"[FAIL] cargo run failed or output mismatched (code={code})")
        print("STDOUT:\n", stdout)
        print("STDERR:\n", stderr)
        failed = True

    # 6. snapshot.py and verification
    print("\n--- 6. Running snapshot.py and verifying contracts ---")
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
            "pub struct EventProcessor",
            "pub struct GhostPolicy",
            "pub struct DaemonConfig",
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
        print("STEP 2 VERIFICATION: FAIL")
        sys.exit(1)
    else:
        print("STEP 2 VERIFICATION: PASS")
        sys.exit(0)

if __name__ == "__main__":
    main()
