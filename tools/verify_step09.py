#!/usr/bin/env python3
"""
Step 9 Verification Script for Mirage:
Official Telegram Desktop Night (AyuGram) Design, Real Avatars,
Lazy Media Download, Media Lightbox Viewer, and Message Previews.
"""

import os
import re
import subprocess
import sys

def check(condition: bool, desc: str):
    if condition:
        print(f"  [PASS] {desc}")
    else:
        print(f"  [FAIL] {desc}")
        sys.exit(1)

def run_cmd(cmd: list[str], cwd: str = ".") -> str:
    res = subprocess.run(cmd, cwd=cwd, shell=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    out = res.stdout + res.stderr
    if res.returncode != 0:
        print(f"[ERROR] Command failed: {' '.join(cmd)}")
        print(out)
        sys.exit(1)
    return out

def main():
    print("====================================================================")
    print("VERIFYING STEP 09: TELEGRAM DESKTOP NIGHT UI, AVATARS & MEDIA LIGHTBOX")
    print("====================================================================")

    # 1. Models & Storage checks
    print("\n--- 1. Models & Storage Schema Migrations ---")
    with open("crates/tg-core/src/models.rs", "r", encoding="utf-8") as f:
        core_models = f.read()
    check("last_message_preview: Option<String>" in core_models, "ChatRecord has last_message_preview")
    check("last_message_date: Option<i64>" in core_models, "ChatRecord has last_message_date")
    check("last_message_outgoing: bool" in core_models, "ChatRecord has last_message_outgoing")
    check("pub type ChatSummary = ChatRecord;" in core_models, "ChatSummary type alias defined")
    check("media_kind: Option<MediaKind>" in core_models, "MessageRecord has media_kind")
    check("media_file_name: Option<String>" in core_models, "MessageRecord has media_file_name")

    with open("crates/tg-storage/src/schema.rs", "r", encoding="utf-8") as f:
        storage_schema = f.read()
    check("media_kind TEXT" in storage_schema, "Storage schema includes media_kind column")
    check("media_file_name TEXT" in storage_schema, "Storage schema includes media_file_name column")
    check("ALTER TABLE messages ADD COLUMN media_kind" in storage_schema, "Storage has dynamic migration for media_kind")

    with open("crates/tg-storage/src/vault.rs", "r", encoding="utf-8") as f:
        vault_code = f.read()
    check("format_last_message_preview" in vault_code, "Vault formats last_message_preview")
    check("Фотография" in vault_code, "Vault handles photo preview text")
    check("Голосовое сообщение" in vault_code, "Vault handles voice message preview text")

    # 2. Daemon lazy avatar and media download
    print("\n--- 2. Daemon Lazy Avatars & Media Endpoints ---")
    with open("crates/tg-daemon/src/outbound.rs", "r", encoding="utf-8") as f:
        outbound_code = f.read()
    check("DownloadAvatar" in outbound_code, "OutboundCommand::DownloadAvatar defined")
    check("DownloadMessageMedia" in outbound_code, "OutboundCommand::DownloadMessageMedia defined")

    with open("crates/tg-daemon/src/mtproto.rs", "r", encoding="utf-8") as f:
        mtproto_code = f.read()
    check("no_avatar_cache" in mtproto_code, "Negative cache no_avatar_cache implemented")
    check("DownloadAvatar" in mtproto_code, "OutboundCommand::DownloadAvatar handler implemented")
    check("DownloadMessageMedia" in mtproto_code, "OutboundCommand::DownloadMessageMedia handler implemented")

    with open("crates/tg-daemon/src/ipc.rs", "r", encoding="utf-8") as f:
        ipc_code = f.read()
    check("get_chat_avatar_handler" in ipc_code, "GET /api/chats/{chat_id}/avatar handler registered")
    check("get_profile_avatar_handler" in ipc_code, "GET /api/profile/avatar handler registered")
    check("get_message_media_bytes_handler" in ipc_code, "GET /api/chats/{chat_id}/messages/{message_id}/media handler registered")

    # 3. Frontend Components & CSS checks
    print("\n--- 3. Official Telegram Desktop UI Components ---")
    check(os.path.exists("apps/tg-ui/src/styles/telegramDesktop.css"), "telegramDesktop.css exists")
    with open("apps/tg-ui/src/styles/telegramDesktop.css", "r", encoding="utf-8") as f:
        tg_css = f.read()
    check("--tg-bg-window: #17212b" in tg_css, "Telegram Desktop Night window background defined")
    check(".tg-switch" in tg_css, "Telegram custom switch defined")
    check(".tg-slider" in tg_css, "Telegram custom range slider defined")
    check(".tg-bubble-in" in tg_css, "Telegram incoming message bubble defined")
    check(".tg-bubble-out" in tg_css, "Telegram outgoing message bubble defined")

    check(os.path.exists("apps/tg-ui/src/components/MediaLightbox.tsx"), "MediaLightbox.tsx exists")
    with open("apps/tg-ui/src/components/MediaLightbox.tsx", "r", encoding="utf-8") as f:
        lightbox_code = f.read()
    check("tg-lightbox-overlay" in lightbox_code, "Lightbox overlay class used")
    check("handleZoomIn" in lightbox_code, "Lightbox has zoom controls")
    check("handleDownload" in lightbox_code, "Lightbox has download button")
    check("Escape" in lightbox_code, "Lightbox listens for Escape key")

    with open("apps/tg-ui/src/components/TitleBar.tsx", "r", encoding="utf-8") as f:
        titlebar_code = f.read()
    check("height: 32" in titlebar_code, "TitleBar height is 32px")
    check("handleTrimClick" in titlebar_code, "TitleBar RAM badge is clickable for trim")
    check("#E81123" in titlebar_code, "Close button has red Windows hover color")

    with open("apps/tg-ui/src/components/NavRail.tsx", "r", encoding="utf-8") as f:
        navrail_code = f.read()
    check("width: 68" in navrail_code, "NavRail width is 68px")
    check("tg-drawer" in navrail_code, "NavRail implements sliding Telegram Drawer")
    check("getProfileAvatarUrl" in navrail_code, "NavRail loads real profile avatar")
    check("Режим невидимки" in navrail_code, "NavRail Drawer includes Ghost Mode switch")

    with open("apps/tg-ui/src/components/Sidebar.tsx", "r", encoding="utf-8") as f:
        sidebar_code = f.read()
    check("width: 320" in sidebar_code, "Sidebar width is 320px")
    check("getChatAvatarUrl" in sidebar_code, "Sidebar loads real chat avatars")
    check("getAvatarBg" in sidebar_code, "Sidebar has deterministic initials fallback")
    check("last_message_preview" in sidebar_code, "Sidebar renders last message previews")
    check("FTS5" not in sidebar_code, "Sidebar has zero FTS5 technical jargon in UI")

    with open("apps/tg-ui/src/components/ChatView.tsx", "r", encoding="utf-8") as f:
        chatview_code = f.read()
    check("height: 54" in chatview_code, "ChatView header is 54px")
    check("getMessageMediaUrl" in chatview_code, "ChatView loads lazy message media")
    check("MediaLightbox" in chatview_code, "ChatView integrates MediaLightbox on click")
    check("Голосовое сообщение" in chatview_code, "ChatView has voice player")

    with open("apps/tg-ui/src/components/SettingsView.tsx", "r", encoding="utf-8") as f:
        settings_code = f.read()
    cb_count = len(re.findall(r'<input\b(?:(?!\/>).)*?type="checkbox"', settings_code, re.DOTALL))
    check(cb_count == 0, f"SettingsView has zero native checkboxes (found {cb_count})")
    check("TgSwitch" in settings_code, "SettingsView uses custom TgSwitch")
    check("tg-slider" in settings_code, "SettingsView uses custom tg-slider")

    # 4. Workspace Tests & Clippy
    print("\n--- 4. Rust Workspace Tests & Clippy ---")
    test_out = run_cmd(["cargo", "test", "--workspace"])
    check("test result: ok." in test_out, "cargo test --workspace passes")
    clippy_out = run_cmd(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
    check("Finished" in clippy_out, "Rust workspace clippy passes with 0 warnings")

    # 5. Frontend Build
    print("\n--- 5. Frontend Build (tsc & vite) ---")
    vite_out = run_cmd(["npm", "run", "build"], cwd="apps/tg-ui")
    check("built in" in vite_out, "Vite build passes successfully")

    # 6. Portable Release Bundle
    print("\n--- 6. Portable Release Bundle ---")
    check(os.path.exists("dist_release/Mirage/Mirage.exe"), "dist_release/Mirage/Mirage.exe exists")
    check(os.path.exists("dist_release/Mirage/tg-daemon.exe"), "dist_release/Mirage/tg-daemon.exe exists")
    check(os.path.exists("dist_release/Mirage/my_icons"), "dist_release/Mirage/my_icons folder exists")

    print("\n====================================================================")
    print("STEP 09 VERIFICATION: PASS")
    print("====================================================================")

if __name__ == "__main__":
    main()
