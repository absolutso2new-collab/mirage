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
    print("=== STARTING STEP 3 VERIFICATION ===")

    # 1. Required files
    required_files = [
        "crates/tg-core/src/ipc.rs",
        "crates/tg-daemon/src/memory.rs",
        "crates/tg-daemon/src/ipc.rs",
        "crates/tg-daemon/src/tray.rs",
    ]
    print("\n--- 1. Checking required files ---")
    for rf in required_files:
        p = root / rf
        if p.is_file():
            print(f"[OK] File exists: {rf}")
        else:
            print(f"[FAIL] Missing file: {rf}")
            failed = True

    # 2. Check clean Cargo.toml files (no references/)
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
        "test_ipc_auth_rejects_missing_or_wrong_token",
        "test_ipc_full_rest_flow_chats_messages_edits_media_search_settings",
        "test_memory_trim_working_set",
        "test_tray_icon_rgba_dimensions",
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
        cwd=root,
    )
    if code == 0:
        print("[OK] cargo clippy passed with 0 warnings")
    else:
        print(f"[FAIL] cargo clippy exited with code {code}")
        print("STDOUT:\n", stdout)
        print("STDERR:\n", stderr)
        failed = True

    # 5. cargo build --release -p tg-daemon
    print("\n--- 5. Building release binary (cargo build --release -p tg-daemon) ---")
    code, stdout, stderr = run_cmd(
        ["cargo", "build", "--release", "-p", "tg-daemon"],
        cwd=root,
    )
    if code == 0:
        print("[OK] Release build succeeded")
    else:
        print(f"[FAIL] Release build failed with code {code}")
        print("STDOUT:\n", stdout)
        print("STDERR:\n", stderr)
        failed = True

    # 6. Run release ram-bench
    print("\n--- 6. Running tg-daemon ram-bench ---")
    exe_name = "tg-daemon.exe" if os.name == "nt" else "tg-daemon"
    exe_path = root / "target" / "release" / exe_name
    if exe_path.is_file():
        code, stdout, stderr = run_cmd([str(exe_path), "ram-bench"], cwd=root)
        print("ram-bench output:\n" + stdout.strip())
        if code == 0 and "RAM_TRIMMED=true" in stdout:
            print("[OK] ram-bench succeeded and RAM_TRIMMED=true")
        else:
            print(f"[FAIL] ram-bench failed or RAM_TRIMMED=true missing (code={code})")
            if stderr:
                print("STDERR:\n", stderr)
            failed = True
    else:
        print(f"[FAIL] Release executable not found at {exe_path}")
        failed = True

    # 7. snapshot.py and verifying contracts
    print("\n--- 7. Running snapshot.py and verifying contracts ---")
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
            "pub struct DaemonStatus",
            "pub enum DaemonPushEvent",
            "pub fn trim_working_set",
            "pub fn build_router",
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
        print("STEP 3 VERIFICATION: FAIL")
        sys.exit(1)
    else:
        print("STEP 3 VERIFICATION: PASS")
        sys.exit(0)

if __name__ == "__main__":
    main()
