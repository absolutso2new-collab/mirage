#!/usr/bin/env python3
"""
Step 7 Verification Script for Mirage
Verifies:
  1. File existence (crates/tg-audio, wavRecorder.ts, build_release.py)
  2. Cargo workspace tests (including 5 required new tests)
  3. Cargo clippy clean (0 warnings on workspace)
  4. Frontend Vite build (apps/tg-ui)
  5. Tauri crate clippy clean (0 warnings)
  6. Project snapshot includes tg-audio contracts
"""

import os
import subprocess
import sys
from pathlib import Path


def fail(msg: str):
    print(f"[FAIL] {msg}")
    sys.exit(1)


def info(msg: str):
    print(f"[INFO] {msg}")


def run_command(cmd, cwd=None):
    cmd_str = " ".join(cmd) if isinstance(cmd, list) else cmd
    info(f"Running: {cmd_str}")
    res = subprocess.run(cmd, cwd=cwd, shell=True, capture_output=True, text=True)
    return res


def main():
    root = Path(__file__).resolve().parent.parent

    # 1. File existence checks
    required_files = [
        root / "crates" / "tg-audio" / "Cargo.toml",
        root / "crates" / "tg-audio" / "src" / "lib.rs",
        root / "apps" / "tg-ui" / "src" / "audio" / "wavRecorder.ts",
        root / "tools" / "build_release.py",
    ]

    for rf in required_files:
        if not rf.exists():
            fail(f"Required file missing: {rf}")
        info(f"Found file: {rf.relative_to(root)}")

    # 2. Cargo workspace tests
    info("Running cargo test --workspace -- --nocapture...")
    test_res = run_command("cargo test --workspace -- --nocapture", cwd=root)
    if test_res.returncode != 0:
        print(test_res.stdout)
        print(test_res.stderr)
        fail("Cargo tests failed")

    required_tests = [
        "test_wav_encode_decode_roundtrip",
        "test_rnnoise_reduces_stationary_noise",
        "test_rnnoise_off_is_passthrough",
        "test_ipc_batch_delete_over_100_chunks",
        "test_ipc_audio_denoise_and_voice_message",
    ]

    all_output = test_res.stdout + "\n" + test_res.stderr
    for req_t in required_tests:
        if req_t not in all_output:
            fail(f"Required test '{req_t}' was not found in test output")
        info(f"Verified test passed: {req_t}")

    # 3. Cargo workspace clippy
    info("Checking workspace clippy...")
    clippy_res = run_command("cargo clippy --workspace --all-targets -- -D warnings", cwd=root)
    if clippy_res.returncode != 0:
        print(clippy_res.stdout)
        print(clippy_res.stderr)
        fail("Workspace clippy checks failed (warnings or errors present)")
    info("Workspace clippy: 0 warnings")

    # 4. Frontend Vite build
    info("Building frontend in apps/tg-ui...")
    npm_res = run_command("npm run build", cwd=root / "apps" / "tg-ui")
    if npm_res.returncode != 0:
        print(npm_res.stdout)
        print(npm_res.stderr)
        fail("Frontend npm run build failed")
    info("Frontend built successfully")

    # 5. Tauri crate clippy
    info("Checking Tauri crate clippy...")
    tauri_clippy_res = run_command(
        "cargo clippy --manifest-path apps/tg-ui/src-tauri/Cargo.toml --all-targets -- -D warnings",
        cwd=root,
    )
    if tauri_clippy_res.returncode != 0:
        print(tauri_clippy_res.stdout)
        print(tauri_clippy_res.stderr)
        fail("Tauri clippy checks failed")
    info("Tauri clippy: 0 warnings")

    # 6. Run tools/snapshot.py and verify snapshot contains tg-audio
    info("Updating project snapshot...")
    snap_res = run_command("python tools/snapshot.py", cwd=root)
    if snap_res.returncode != 0:
        fail("tools/snapshot.py failed")

    snapshot_file = root / "docs" / "PROJECT_SNAPSHOT.md"
    if not snapshot_file.exists():
        fail("docs/PROJECT_SNAPSHOT.md does not exist")

    snapshot_content = snapshot_file.read_text(encoding="utf-8")
    if "tg-audio" not in snapshot_content:
        fail("tg-audio not mentioned in docs/PROJECT_SNAPSHOT.md")
    if "denoise_pcm_48k_mono" not in snapshot_content:
        fail("denoise_pcm_48k_mono not found in docs/PROJECT_SNAPSHOT.md")
    info("Snapshot validated: tg-audio and denoise_pcm_48k_mono present")

    print("\n=======================================================")
    print("STEP 7 VERIFICATION: PASS")
    print("=======================================================")
    sys.exit(0)


if __name__ == "__main__":
    main()
