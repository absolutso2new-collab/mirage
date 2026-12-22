#!/usr/bin/env python3
"""
Mirage Step 20 Verification Script:
Verifies all 14 live-comparison parity fixes vs official Telegram Desktop 7.4.x / AyuGram:
1. Click "Все чаты" / folder smoothly scrolls chat list back to top.
2. Sticker/Emoji/GIF Picker v2: light-dismiss on outside click, top tabs (Эмодзи|Стикеры|GIF),
   quick filters, 7-col emojis + Premium Custom Emojis, 4-col large stickers (Избранные/Недавние + packs),
   bottom horizontal pack icon bar.
3. Incoming & outgoing stickers render graphics (cache_message_documents + mediaUrl fallback).
4. Premium Custom Emojis: up to 32 packs fetched & displayed prominently.
5. Custom folders (Стримеры,YT, Дизайн, обои, 18+?, боты) match archived & explicitly included peers
   + paginated archived dialogs sync + optional AyuGram folder tag pills.
6. Fast media/sticker startup (no 7-peer star-gift RPC stall on unknown docs, higher concurrency).
7. Music playback: cover art thumbnails, immediate buffering spinner, active playing state & equalizer.
8. QR Code modal z-index >= 350 (in front of ProfileInspector) + peer-specific target (@username/ID).
9. Enlarged Star Gift tiles (76px-84px).
10. Real-time Liquid Glass reactivity (opacity, blur, wallpaper dim, bubble radius, avatar radius, UI scale).
11. Multi-theme engine (6 built-in themes + .tdesktop-theme/.attheme/.json file importer).
12. PC Wallpaper Gallery persisted on disk (/api/wallpapers CRUD + thumbnails + delete).
13. Crisp tdesktop typography (Segoe UI / Open Sans, 400/600 weights, no blocky bold).
14. Strict Ghost Mode, 0 clippy warnings, all Rust tests passing, Vite & portable release builds clean.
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
    print("=" * 76)
    print("MIRAGE STEP 20: FULL 14-POINT TDESKTOP PARITY & LIVE COMPARISON FIXES")
    print("=" * 76)

    # 1. Backend models & settings
    with open(r"crates\tg-core\src\models.rs", "r", encoding="utf-8") as f:
        models_rs = f.read()
    for token in ["pub cover_url: Option<String>", "pub struct WallpaperItem"]:
        check(token in models_rs, f"models.rs defines {token}")

    with open(r"crates\tg-core\src\settings.rs", "r", encoding="utf-8") as f:
        settings_rs = f.read()
    for token in ["show_folder_tags", "wallpaper_blur", "wallpaper_dim"]:
        check(token in settings_rs, f"settings.rs includes {token}")

    # 2. Storage folder parity (explicit included_chat_ids wins over exclude_archived)
    with open(r"crates\tg-storage\src\vault.rs", "r", encoding="utf-8") as f:
        vault_rs = f.read()
    check(
        "archived_chat_explicitly_included_in_folder_always_matches" in vault_rs,
        "vault.rs has unit test for archived chats in custom folders",
    )
    check(
        'cover_url: Some(format!("/api/chats/{chat_id}/messages/{message_id}/thumb"))' in vault_rs,
        "vault.rs populates cover_url on audio tracks",
    )

    # 3. Daemon MTProto & IPC fixes + Strict Ghost Mode
    with open(r"crates\tg-daemon\src\mtproto.rs", "r", encoding="utf-8") as f:
        mtproto_rs = f.read()
    for token in [
        "fn cache_message_documents(",
        "GetFavedStickers",
        "GetRecentStickers",
        "if old_ref.is_none()",
        "allow_full_fallback",
        "for _page in 0..10",
    ]:
        check(token in mtproto_rs, f"mtproto.rs implements {token}")

    check(
        "invoke(&tl::functions::account::UpdateStatus" not in mtproto_rs,
        "Ghost Mode: UpdateStatus is NOT called",
    )
    check(
        "invoke(&tl::functions::messages::ReadHistory" not in mtproto_rs,
        "Ghost Mode: messages::ReadHistory is NOT called",
    )
    check(
        "invoke(&tl::functions::channels::ReadHistory" not in mtproto_rs,
        "Ghost Mode: channels::ReadHistory is NOT called",
    )

    with open(r"crates\tg-daemon\src\ipc.rs", "r", encoding="utf-8") as f:
        ipc_rs = f.read()
    for token in [
        '"/api/wallpapers"',
        '"/api/wallpapers/{filename}"',
        "sanitize_wallpaper_filename",
        "wallpaper_gallery_upload_list_serve_and_delete",
    ]:
        check(token in ipc_rs, f"ipc.rs implements {token}")

    # 4. Frontend theme engine, PC wallpapers, scroll-to-top, folders, picker, QR, music, gifts
    check(
        os.path.isfile(r"apps\tg-ui\src\utils\themeEngine.ts"),
        "themeEngine.ts exists",
    )
    with open(r"apps\tg-ui\src\utils\themeEngine.ts", "r", encoding="utf-8") as f:
        theme_ts = f.read()
    for token in [
        "BUILTIN_THEMES",
        "parseTelegramThemeFile",
        "extractZipEntries",
        "applyCustomThemeTokens",
        "colorScheme: 'light'",
    ]:
        check(token in theme_ts, f"themeEngine.ts implements {token}")

    with open(r"apps\tg-ui\src\components\IosLeftPane.tsx", "r", encoding="utf-8") as f:
        left_tsx = f.read()
    for token in [
        "scrollChatListToTop",
        "td-chat-folder-pill",
        "chats.filter((c) => chatMatchesFolder(c, f)",
    ]:
        check(token in left_tsx, f"IosLeftPane.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\StickerGifPicker.tsx", "r", encoding="utf-8") as f:
        picker_tsx = f.read()
    for token in [
        "td-picker-top-tabs",
        "td-emoji-grid-7",
        "td-sticker-grid-4",
        "td-picker-bottom-strip",
        "window.addEventListener('mousedown'",
        "data-picker-toggle",
    ]:
        check(token in picker_tsx, f"StickerGifPicker.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\ChatView.tsx", "r", encoding="utf-8") as f:
        chat_tsx = f.read()
    for token in [
        'data-picker-toggle="true"',
        "mediaUrl && mediaUrl !== stickerDocUrl ? mediaUrl : stickerThumbUrl",
        "resolveStreamUrl(customWallpaperUrl)",
    ]:
        check(token in chat_tsx, f"ChatView.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\QrProfileModal.tsx", "r", encoding="utf-8") as f:
        qr_tsx = f.read()
    for token in ["QrPeerTarget", "zIndex: 360", "td-qr-modal-backdrop"]:
        check(token in qr_tsx, f"QrProfileModal.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\TopMusicPlayer.tsx", "r", encoding="utf-8") as f:
        player_tsx = f.read()
    for token in ["td-top-media-cover", "td-eq-bars", "td-mini-spinner", "isBuffering"]:
        check(token in player_tsx, f"TopMusicPlayer.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\ProfileInspector.tsx", "r", encoding="utf-8") as f:
        prof_tsx = f.read()
    for token in [
        "currentQrTarget",
        "isProfileMusicPlaying",
        "isProfileMusicBuffering",
        "profileMusicCoverUrl",
        "stickerSize={mode === 'modal' ? 84 : 76}",
    ]:
        check(token in prof_tsx, f"ProfileInspector.tsx implements {token}")

    with open(r"apps\tg-ui\src\components\SettingsView.tsx", "r", encoding="utf-8") as f:
        set_tsx = f.read()
    for token in [
        "parseTelegramThemeFile",
        "listWallpapers",
        "uploadWallpaper",
        "deleteWallpaper",
        "show_folder_tags",
        "ui_scale_percent",
    ]:
        check(token in set_tsx, f"SettingsView.tsx implements {token}")

    with open(r"apps\tg-ui\src\styles\iosLiquidGlass.css", "r", encoding="utf-8") as f:
        css = f.read()
    check("backdrop-filter" not in css, "CSS contains zero backdrop-filter rules")
    check("content-visibility" not in css, "CSS contains zero content-visibility hazards")
    check(not re.search(r"transition:\s*all", css), "CSS contains zero transition: all rules")
    for sel in [
        '[data-glass="on"]',
        '[data-color-scheme="light"]',
        ".td-chat-folder-pill",
        ".td-picker-v2",
        ".td-picker-top-tabs",
        ".td-sticker-grid-4",
        ".td-top-media-cover",
        ".td-eq-bars",
        ".td-qr-modal-backdrop",
    ]:
        check(sel in css, f"CSS defines {sel}")

    # 5. Build, Clippy, Rust Tests & Release Binaries
    print("\n[Verifying Frontend Build...]")
    build_res = run_cmd(["npm", "--prefix", "apps/tg-ui", "run", "build"])
    check(build_res.returncode == 0, f"Frontend build succeeded (code {build_res.returncode})")

    print("\n[Verifying Rust Clippy (workspace + src-tauri)...]")
    clippy_res = run_cmd(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
    check(clippy_res.returncode == 0, "cargo clippy --workspace has 0 warnings")

    tauri_clippy = run_cmd(
        [
            "cargo",
            "clippy",
            "--manifest-path",
            "apps/tg-ui/src-tauri/Cargo.toml",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]
    )
    check(tauri_clippy.returncode == 0, "cargo clippy src-tauri has 0 warnings")

    print("\n[Verifying Rust Workspace Unit Tests...]")
    test_res = run_cmd(["cargo", "test", "--workspace"])
    check(test_res.returncode == 0, "cargo test --workspace passed all tests")

    # Release bundle presence
    check(
        os.path.isfile(r"dist_release\Mirage\tg-daemon.exe")
        and os.path.isfile(r"dist_release\Mirage\Mirage.exe"),
        "Portable release binaries exist in dist_release\\Mirage\\",
    )

    print("\n" + "=" * 76)
    print("STEP 20 VERIFICATION: PASS")
    print("=" * 76)


if __name__ == "__main__":
    main()
