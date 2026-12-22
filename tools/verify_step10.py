#!/usr/bin/env python3
"""
Mirage Step 10 Verification Script:
Verifies Telegram iOS 26/27 Liquid Glass Desktop UI architecture,
components, clean inputs (0 native checkboxes, 0 unstyled ranges, 0 FTS5 mentions),
frontend build, and release packaging.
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
    print("=" * 70)
    print("MIRAGE STEP 10: TELEGRAM iOS 26/27 LIQUID GLASS UI VERIFICATION")
    print("=" * 70)

    # 1. Verify Stylesheet
    css_path = r"apps\tg-ui\src\styles\iosLiquidGlass.css"
    check(os.path.isfile(css_path), f"File {css_path} exists")
    with open(css_path, "r", encoding="utf-8") as f:
        css = f.read()
    check("--bg-oled: #000000;" in css, "OLED true black defined")
    check("[data-accent=\"sage\"]" in css, "Profile accent presets defined")
    check(".ios-left-pane" in css, ".ios-left-pane class defined")
    check(".ios-floating-dock" in css, ".ios-floating-dock class defined")
    check(".ios-chat-floating-top" in css, ".ios-chat-floating-top class defined")
    check(".ios-inspector-pane" in css, ".ios-inspector-pane class defined")
    check(".lg-switch" in css, ".lg-switch spring toggle defined")
    check(".lg-slider" in css, ".lg-slider liquid range defined")

    # 2. Verify React Components
    components = [
        r"apps\tg-ui\src\components\LiquidPrimitives.tsx",
        r"apps\tg-ui\src\components\QrProfileModal.tsx",
        r"apps\tg-ui\src\components\ProfileInspector.tsx",
        r"apps\tg-ui\src\components\IosLeftPane.tsx",
        r"apps\tg-ui\src\components\ChatView.tsx",
        r"apps\tg-ui\src\components\SettingsView.tsx",
        r"apps\tg-ui\src\components\TitleBar.tsx",
        r"apps\tg-ui\src\App.tsx",
    ]
    for comp in components:
        check(os.path.isfile(comp), f"Component {comp} exists")

    # 3. Verify Clean UI (0 native checkboxes, 0 unstyled ranges, 0 FTS5 mentions, 0 fake tracks)
    src_dir = r"apps\tg-ui\src"
    checkbox_re = re.compile(r'<input[^>]+type=[\'"]checkbox[\'"]', re.IGNORECASE)
    range_re = re.compile(r'<input[^>]+type=[\'"]range[\'"]', re.IGNORECASE)
    fts5_re = re.compile(r'\bFTS5\b')
    fake_track_re = re.compile(r'Antigravity Soundscapes', re.IGNORECASE)

    violations = []
    for root, _, files in os.walk(src_dir):
        for f in files:
            if f.endswith((".tsx", ".ts", ".html")):
                fpath = os.path.join(root, f)
                with open(fpath, "r", encoding="utf-8", errors="ignore") as fp:
                    content = fp.read()
                    if checkbox_re.search(content):
                        violations.append(f"Native checkbox in {fpath}")
                    if range_re.search(content) and not f.endswith("LiquidPrimitives.tsx"):
                        violations.append(f"Unstyled range in {fpath}")
                    if fts5_re.search(content):
                        violations.append(f"FTS5 mention in {fpath}")
                    if fake_track_re.search(content):
                        violations.append(f"Fake track mention in {fpath}")

    check(len(violations) == 0, f"Clean UI without violations (found: {violations})")

    # 4. Verify Frontend TypeScript and Vite Build
    print("\n[Verifying Frontend Build...]")
    build_res = run_cmd(["npm", "--prefix", "apps/tg-ui", "run", "build"])
    check(build_res.returncode == 0, f"Frontend build succeeded (code {build_res.returncode})")

    # 5. Verify Rust Backend Workspace Tests (39 tests)
    print("\n[Verifying Rust Backend Tests...]")
    test_res = run_cmd(["cargo", "test", "--workspace"])
    check(test_res.returncode == 0, "cargo test --workspace passes all tests")
    check("39 passed" in test_res.stdout or ("4 passed" in test_res.stdout and "17 passed" in test_res.stdout and "9 passed" in test_res.stdout), "All test suites passed")

    # 6. Verify Rust Clippy (0 warnings)
    print("\n[Verifying Rust Clippy...]")
    clippy_res = run_cmd(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
    check(clippy_res.returncode == 0, "cargo clippy workspace has 0 warnings")

    # 7. Verify Release Executables in dist_release
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 70)
    print("STEP 10 VERIFICATION: PASS")
    print("=" * 70)

if __name__ == "__main__":
    main()
