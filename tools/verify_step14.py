#!/usr/bin/env python3
"""
Mirage Step 14 Verification Script:
Verifies reactions persistence & schema migration, edit/forward/pin/reaction & before_id
MTProto/IPC endpoints + 423 Locked guard, Ctrl+V & Drag&Drop MediaSendModal with
URL.revokeObjectURL cleanup, MessageContextMenu + ForwardModal + reaction pills,
upward infinite scroll anchor preservation, clippy (0 warnings), all 49 workspace tests,
and release binaries.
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
    print("MIRAGE STEP 14: CTRL+V MEDIA MODAL, CONTEXT MENU, REACTIONS & SCROLL AUDIT")
    print("=" * 72)

    # 1. Backend models, schema migration, outbound MTProto, IPC endpoints
    with open(r"crates\tg-core\src\models.rs", "r", encoding="utf-8") as f:
        models_rs = f.read()
    check("struct MessageReactionRecord" in models_rs and "pub reactions: Vec<MessageReactionRecord>" in models_rs,
          "tg-core models define MessageReactionRecord and MessageRecord.reactions")

    with open(r"crates\tg-core\src\ipc.rs", "r", encoding="utf-8") as f:
        core_ipc_rs = f.read()
    for dto in [
        "struct EditMessageRequest",
        "struct ForwardMessagesRequest",
        "struct PinMessageRequest",
        "struct SendReactionRequest",
        "struct SendMediaRequest",
        "struct MessagesPageResponse",
    ]:
        check(dto in core_ipc_rs, f"tg-core ipc DTO present: {dto}")

    with open(r"crates\tg-storage\src\schema.rs", "r", encoding="utf-8") as f:
        schema_rs = f.read()
    check("ALTER TABLE messages ADD COLUMN reactions_json" in schema_rs,
          "Storage has safe ALTER TABLE migration for reactions_json")

    with open(r"crates\tg-daemon\src\outbound.rs", "r", encoding="utf-8") as f:
        out_rs = f.read()
    for variant in ["EditMessage {", "ForwardMessages {", "PinMessage {", "SendReaction {", "FetchOlderHistory {"]:
        check(variant in out_rs, f"OutboundCommand variant present: {variant}")

    with open(r"crates\tg-daemon\src\ipc.rs", "r", encoding="utf-8") as f:
        ipc_rs = f.read()
    for route in [
        "/api/chats/{chat_id}/messages/{message_id}",
        "/api/chats/{chat_id}/messages/forward",
        "/api/chats/{chat_id}/messages/{message_id}/pin",
        "/api/chats/{chat_id}/messages/{message_id}/reaction",
        "before_id",
        "has_more",
    ]:
        check(route in ipc_rs, f"ipc.rs supports {route}")

    # 2. Frontend components & CSS
    css_path = r"apps\tg-ui\src\styles\iosLiquidGlass.css"
    with open(css_path, "r", encoding="utf-8") as f:
        css = f.read()
    for selector in [
        ".lg-context-menu",
        ".ios-reaction-bar",
        ".ios-reaction-quick-btn",
        ".ios-reactions-row",
        ".ios-reaction-pill",
        ".ios-media-preview-grid",
        ".ios-older-spinner",
        ".ios-drop-glass-overlay",
    ]:
        check(selector in css, f"CSS class present: {selector}")

    z_ctx = re.search(r"\.lg-context-menu\s*\{[^}]*z-index:\s*(\d+)", css, re.S)
    check(z_ctx is not None and int(z_ctx.group(1)) == 75, ".lg-context-menu z-index is 75")

    for path in [
        r"apps\tg-ui\src\components\MediaSendModal.tsx",
        r"apps\tg-ui\src\components\MessageContextMenu.tsx",
        r"apps\tg-ui\src\components\ForwardModal.tsx",
    ]:
        check(os.path.isfile(path), f"Component exists: {path}")

    with open(r"apps\tg-ui\src\components\MediaSendModal.tsx", "r", encoding="utf-8") as f:
        msm = f.read()
    check("URL.createObjectURL" in msm and "URL.revokeObjectURL" in msm and "GlassSwitch" in msm,
          "MediaSendModal manages Blob URL lifecycle cleanly and uses GlassSwitch")

    with open(r"apps\tg-ui\src\components\MessageContextMenu.tsx", "r", encoding="utf-8") as f:
        mcm = f.read()
    for item in ["❤️", "🔥", "👍", "😂", "👎", "😭", "🎉", "Редактировать", "Переслать", "Закрепить", "Копировать текст", "Выбрать", "Удалить"]:
        check(item in mcm, f"MessageContextMenu includes {item}")

    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    check("window.addEventListener('paste'" in chat_tsx and "scrollTop < 140" in chat_tsx and "el.scrollHeight - prevScrollHeightRef.current" in chat_tsx,
          "ChatView implements global paste listener, scrollTop < 140 upward paging, and scrollHeight anchor preservation")

    # 3. Clean UI hygiene check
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
        and "13 passed" in test_res.stdout
        and "9 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 49 workspace tests passed cleanly (23 + 13 + 9 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 72)
    print("STEP 14 VERIFICATION: PASS")
    print("=" * 72)


if __name__ == "__main__":
    main()
