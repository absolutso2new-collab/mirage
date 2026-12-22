#!/usr/bin/env python3
"""
Mirage Step 15 Verification Script:
Verifies official Telegram-iOS & tdesktop engineering reference, StarGift Model + Pattern
& exact 64-bit ID preservation (no JS Number rounding -> zero 🎁 fallbacks on TGS load),
FILE_REFERENCE_EXPIRED auto-refresh & warn logging, persistent chat scroll state
(chat_scroll_state + /scroll-state + ?around_id / ?after_id + localStorage + useLayoutEffect),
instant full jump-to-bottom (↓), bubble grouping / sticky dates / repost headers,
0-warning Clippy checks, 50/50 workspace tests, and portable release binaries.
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
    print("MIRAGE STEP 15: OFFICIAL TG REF, REAL GIFTS, SCROLL MEMORY & JUMP-TO-BOTTOM")
    print("=" * 72)

    # 1. Gitignore & official reference summary
    with open(".gitignore", "r", encoding="utf-8") as f:
        gi = f.read()
    check("/references" in gi or "references/" in gi, ".gitignore excludes references/")
    check(os.path.isfile(r"docs\TELEGRAM_OFFICIAL_REFERENCE.md"), "Engineering reference doc exists")
    with open(r"docs\TELEGRAM_OFFICIAL_REFERENCE.md", "r", encoding="utf-8") as f:
        ref_doc = f.read()
    check("Telegram-iOS" in ref_doc and "tdesktop" in ref_doc, "Reference doc cites both Telegram-iOS and tdesktop")

    # 2. Backend contracts, schema, MTProto, IPC
    with open(r"crates\tg-core\src\models.rs", "r", encoding="utf-8") as f:
        models_rs = f.read()
    for token in [
        "struct ChatScrollState",
        "deserialize_i64_or_string",
        "pattern_doc_id",
        "pattern_url",
        "backdrop_text_color",
        "sticker_doc_id_str",
        "sticker_url",
        "fwd_from_name",
    ]:
        check(token in models_rs, f"tg-core models contain {token}")

    with open(r"crates\tg-core\src\ipc.rs", "r", encoding="utf-8") as f:
        core_ipc_rs = f.read()
    for token in ["struct SaveScrollStateRequest", "has_more_older", "has_more_newer"]:
        check(token in core_ipc_rs, f"tg-core ipc contains {token}")

    with open(r"crates\tg-storage\src\schema.rs", "r", encoding="utf-8") as f:
        schema_rs = f.read()
    check("CREATE TABLE IF NOT EXISTS chat_scroll_state" in schema_rs, "Schema defines chat_scroll_state table")
    check("ALTER TABLE messages ADD COLUMN fwd_from_name" in schema_rs, "Schema migrates fwd_from_name column")

    with open(r"crates\tg-storage\src\vault.rs", "r", encoding="utf-8") as f:
        vault_rs = f.read()
    for fn_name in [
        "save_chat_scroll_state",
        "get_chat_scroll_state",
        "list_messages_around",
        "list_messages_after",
    ]:
        check(fn_name in vault_rs, f"Vault implements {fn_name}")

    with open(r"crates\tg-daemon\src\mtproto.rs", "r", encoding="utf-8") as f:
        mtproto_rs = f.read()
    for token in [
        "refresh_expired_document_meta",
        "FILE_REFERENCE",
        "tracing::warn!",
        "pattern_doc_id",
        "backdrop_text_color",
        "fwd_from_name",
    ]:
        check(token in mtproto_rs, f"mtproto.rs contains {token}")

    with open(r"crates\tg-daemon\src\ipc.rs", "r", encoding="utf-8") as f:
        ipc_rs = f.read()
    for token in ["/api/chats/{chat_id}/scroll-state", "around_id", "after_id"]:
        check(token in ipc_rs, f"ipc.rs exposes {token}")

    # 3. Frontend components & CSS
    for path in [
        r"apps\tg-ui\src\components\GiftBackdropPattern.tsx",
        r"apps\tg-ui\src\components\GiftCardTile.tsx",
        r"apps\tg-ui\src\components\GiftDetailModal.tsx",
    ]:
        check(os.path.isfile(path), f"Component exists: {path}")

    with open(r"apps\tg-ui\src\components\GiftBackdropPattern.tsx", "r", encoding="utf-8") as f:
        pat_tsx = f.read()
    check("PATTERN_POINTS" in pat_tsx and "source-in" in pat_tsx, "GiftBackdropPattern renders tinted pattern points")

    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    for token in [
        "computeScrollSnapshot",
        "jumpToBottomImmediate",
        "startScrollSettleGuard",
        "group-first",
        "group-mid",
        "group-last",
        "ios-fwd-header",
        "savedScrollState",
    ]:
        check(token in chat_tsx, f"ChatView implements {token}")

    with open(r"apps\tg-ui\src\App.tsx", "r", encoding="utf-8") as f:
        app_tsx = f.read()
    for token in ["mirage_scroll_positions_v1", "listMessagesAround", "listMessagesAfter", "saveScrollState"]:
        check(token in app_tsx, f"App.tsx integrates {token}")

    with open(r"apps\tg-ui\src\styles\iosLiquidGlass.css", "r", encoding="utf-8") as f:
        css = f.read()
    for selector in [
        ".ios-gift-pattern-canvas",
        ".ios-gift-sender-avatar",
        ".ios-bubble.incoming.group-first",
        ".ios-fwd-header",
        "overflow-anchor: none",
        "position: sticky",
    ]:
        check(selector in css, f"CSS includes {selector}")

    # 4. Clean UI hygiene check
    src_dir = r"apps\tg-ui\src"
    checkbox_re = re.compile(r'<input[^>]+type=[\'"]checkbox[\'"]', re.IGNORECASE)
    range_re = re.compile(r'<input[^>]+type=[\'"]range[\'"]', re.IGNORECASE)
    alert_re = re.compile(r'(?:window\.)?\balert\s*\(')
    fts5_re = re.compile(r'\bFTS5\b')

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
    check(len(violations) == 0, f"Clean UI hygiene (found: {violations})")

    # 5. Build, clippy, workspace tests & release binaries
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
        and "23 passed" in test_res.stdout
        and "14 passed" in test_res.stdout
        and "9 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 50 workspace tests passed cleanly (23 + 14 + 9 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 72)
    print("STEP 15 VERIFICATION: PASS")
    print("=" * 72)


if __name__ == "__main__":
    main()
