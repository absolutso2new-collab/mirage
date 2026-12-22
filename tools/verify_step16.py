#!/usr/bin/env python3
"""
Mirage Step 16 Verification Script:
Verifies official Telegram channel/chat design parity:
- Backend contracts & SQLite migrations for grouped_id_str, views, forwards,
  post_author, media_width/height, entities (MessageEntityRecord), participants_count,
  can_send_messages, peer_info_cache, MuteChat endpoint & channel around_id backfill
- Frontend MediaAlbumGrid (tdesktop LayoutMediaGroup), FormattedText (UTF-16 entities),
  channel subscribers/views/reactions/fast-share/mute bottom bar, outgoing bubble alignment,
  single-per-day .ios-day-section date pills
- ProfileInspector strict peer/gift reset & isolation (no foreign gift leaks)
- StickerPlayer canvas renderer + one-shot playback for gifts + 60fps CSS/memo optimizations
- Clean UI hygiene, Vite build, 0-warning Clippy (workspace & Tauri), 52/52 tests & portable binaries.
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
    print("MIRAGE STEP 16: TELEGRAM CHANNEL PARITY, ALBUMS, ENTITIES & 60FPS PERF")
    print("=" * 72)

    # 1. Backend contracts, schema, vault, MTProto & IPC
    with open(r"crates\tg-core\src\models.rs", "r", encoding="utf-8") as f:
        models_rs = f.read()
    for token in [
        "struct MessageEntityRecord",
        "grouped_id_str",
        "participants_count",
        "can_send_messages",
        "post_author",
        "media_width",
        "media_height",
    ]:
        check(token in models_rs, f"tg-core models contain {token}")

    with open(r"crates\tg-core\src\ipc.rs", "r", encoding="utf-8") as f:
        core_ipc_rs = f.read()
    for token in ["struct MuteChatRequest", "struct MuteChatResponse"]:
        check(token in core_ipc_rs, f"tg-core ipc contains {token}")

    with open(r"crates\tg-storage\src\schema.rs", "r", encoding="utf-8") as f:
        schema_rs = f.read()
    for token in [
        "CREATE TABLE IF NOT EXISTS peer_info_cache",
        "ALTER TABLE chats ADD COLUMN participants_count",
        "ALTER TABLE chats ADD COLUMN can_send_messages",
        "ALTER TABLE messages ADD COLUMN grouped_id_str",
    ]:
        check(token in schema_rs, f"Schema contains {token}")

    with open(r"crates\tg-storage\src\vault.rs", "r", encoding="utf-8") as f:
        vault_rs = f.read()
    for fn_name in [
        "update_chat_mute",
        "update_chat_peer_meta",
        "upsert_peer_info_cache",
        "get_peer_info_cache",
    ]:
        check(fn_name in vault_rs, f"Vault implements {fn_name}")

    with open(r"crates\tg-storage\src\lib.rs", "r", encoding="utf-8") as f:
        storage_lib_rs = f.read()
    check(
        "test_channel_parity_and_album_entities_migration" in storage_lib_rs,
        "tg-storage tests include test_channel_parity_and_album_entities_migration",
    )

    with open(r"crates\tg-daemon\src\mtproto.rs", "r", encoding="utf-8") as f:
        mtproto_rs = f.read()
    for token in [
        "parse_tl_entities",
        "raw_channel_can_send",
        "raw_chat_can_send",
        "test_message_entities_and_gift_from_id_strictness",
    ]:
        check(token in mtproto_rs, f"mtproto.rs implements {token}")

    with open(r"crates\tg-daemon\src\ipc.rs", "r", encoding="utf-8") as f:
        ipc_rs = f.read()
    for token in [
        "/api/chats/{chat_id}/mute",
        "missing_channel_meta",
        "MuteChatRequest",
    ]:
        check(token in ipc_rs, f"ipc.rs exposes {token}")

    # 2. Frontend components & performance optimizations
    for path in [
        r"apps\tg-ui\src\components\MediaAlbumGrid.tsx",
        r"apps\tg-ui\src\components\FormattedText.tsx",
    ]:
        check(os.path.isfile(path), f"Component exists: {path}")

    with open(r"apps\tg-ui\src\components\MediaAlbumGrid.tsx", "r", encoding="utf-8") as f:
        album_tsx = f.read()
    check("LayoutMediaGroup" in album_tsx and "computeGroupedLayout" in album_tsx, "MediaAlbumGrid implements LayoutMediaGroup")

    with open(r"apps\tg-ui\src\components\FormattedText.tsx", "r", encoding="utf-8") as f:
        fmt_tsx = f.read()
    check("text_url" in fmt_tsx and "spoiler" in fmt_tsx and "custom_emoji" in fmt_tsx, "FormattedText handles rich entities")

    with open(r"apps\tg-ui\src\components\StickerPlayer.tsx", "r", encoding="utf-8") as f:
        sticker_tsx = f.read()
    for token in ["renderer: 'canvas'", "playMode", "once", "React.memo"]:
        check(token in sticker_tsx, f"StickerPlayer implements {token}")

    with open(r"apps\tg-ui\src\components\GiftCardTile.tsx", "r", encoding="utf-8") as f:
        tile_tsx = f.read()
    check('playMode="once"' in tile_tsx, "GiftCardTile sets playMode='once'")

    with open(r"apps\tg-ui\src\components\GiftDetailModal.tsx", "r", encoding="utf-8") as f:
        modal_tsx = f.read()
    check('playMode="once"' in modal_tsx, "GiftDetailModal sets playMode='once'")

    with open(r"apps\tg-ui\src\components\ProfileInspector.tsx", "r", encoding="utf-8") as f:
        prof_tsx = f.read()
    for token in ["setPeerGifts([])", "AbortController", "activePeerIdRef", "isSelfProfile"]:
        check(token in prof_tsx, f"ProfileInspector guards gifts isolation with {token}")

    with open(r"apps\tg-ui\src\components\IosLeftPane.tsx", "r", encoding="utf-8") as f:
        left_tsx = f.read()
    check("ChatListRow = React.memo" in left_tsx, "IosLeftPane memoizes ChatListRow")

    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    for token in [
        "MediaAlbumGrid",
        "FormattedText",
        "MessagesStream = React.memo",
        "ios-day-section",
        "last.dayId !== dayId",
        "ios-views-meta",
        "ios-fast-share-btn",
        "ios-channel-mute-btn",
    ]:
        check(token in chat_tsx, f"ChatView implements {token}")

    with open(r"apps\tg-ui\src\styles\iosLiquidGlass.css", "r", encoding="utf-8") as f:
        css = f.read()
    for selector in [
        ".ios-day-section",
        ".ios-album-grid",
        ".ios-views-meta",
        ".ios-fast-share-btn",
        ".ios-channel-mute-btn",
        "contain: layout style",
    ]:
        check(selector in css, f"CSS includes {selector}")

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

    # 4. Build, clippy, workspace tests & release binaries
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
        and "24 passed" in test_res.stdout
        and "15 passed" in test_res.stdout
        and "9 passed" in test_res.stdout
        and "4 passed" in test_res.stdout,
        "All 52 workspace tests passed cleanly (24 + 15 + 9 + 4)",
    )

    print("\n[Verifying Portable Release Binaries...]")
    mirage_exe = r"dist_release\Mirage\Mirage.exe"
    daemon_exe = r"dist_release\Mirage\tg-daemon.exe"
    check(os.path.isfile(mirage_exe), f"Release executable {mirage_exe} exists")
    check(os.path.isfile(daemon_exe), f"Release executable {daemon_exe} exists")

    print("\n" + "=" * 72)
    print("STEP 16 VERIFICATION: PASS")
    print("=" * 72)


if __name__ == "__main__":
    main()
