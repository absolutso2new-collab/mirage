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
    print("=== STARTING STEP 0 VERIFICATION ===")

    # 1. Required files
    required_files = [
        ".gitignore",
        ".env.example",
        "AGENT_PROTOCOL.md",
        "PROJECT_STATE.md",
        "Cargo.toml",
        "crates/tg-core/src/lib.rs",
        "crates/tg-storage/src/lib.rs",
        "crates/tg-daemon/src/main.rs",
        "tools/fetch_refs.ps1",
        "tools/snapshot.py",
        "docs/PROJECT_SNAPSHOT.md",
    ]
    print("\n--- 1. Checking required files ---")
    for rf in required_files:
        p = root / rf
        if p.is_file():
            print(f"[OK] File exists: {rf}")
        else:
            print(f"[FAIL] Missing file: {rf}")
            failed = True

    # 2. Check .gitignore patterns
    print("\n--- 2. Checking .gitignore contents ---")
    gi_path = root / ".gitignore"
    if gi_path.is_file():
        gi_text = gi_path.read_text(encoding="utf-8")
        required_patterns = [".env", "/references", "/target", "*.db", "*.session"]
        for pat in required_patterns:
            if pat in gi_text:
                print(f"[OK] Pattern found in .gitignore: {pat}")
            else:
                print(f"[FAIL] Missing pattern in .gitignore: {pat}")
                failed = True
    else:
        print("[FAIL] .gitignore not found")
        failed = True

    # 3. cargo test --workspace
    print("\n--- 3. Running cargo test --workspace ---")
    code, stdout, stderr = run_cmd(["cargo", "test", "--workspace"], cwd=root)
    if code == 0:
        print("[OK] cargo test passed")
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

    # 5. cargo run -p tg-daemon
    print("\n--- 5. Running cargo run -p tg-daemon ---")
    code, stdout, stderr = run_cmd(["cargo", "run", "-p", "tg-daemon"], cwd=root)
    if code == 0 and "Mirage Daemon" in stdout and "storage-ok" in stdout:
        print(f"[OK] cargo run passed: {stdout.strip()}")
    else:
        print(f"[FAIL] cargo run failed or output mismatched (code={code})")
        print("STDOUT:\n", stdout)
        print("STDERR:\n", stderr)
        failed = True

    # 6. Check reference repos
    print("\n--- 6. Checking reference repositories ---")
    ref_dir = root / "references"
    expected_repos = ["AyuGramDesktop", "materialgram", "grammers", "tgcli"]
    for r in expected_repos:
        rp = ref_dir / r
        if rp.is_dir() and any(rp.iterdir()):
            print(f"[OK] Reference repository present: {r}")
        else:
            print(f"[WARNING] Reference repository not present yet: {r}")

    print("\n====================================")
    if failed:
        print("STEP 0 VERIFICATION: FAIL")
        sys.exit(1)
    else:
        print("STEP 0 VERIFICATION: PASS")
        sys.exit(0)

if __name__ == "__main__":
    main()
