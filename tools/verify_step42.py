#!/usr/bin/env python3
"""Step 42 verification: Ghost Mode read receipts, SoundPreviewManager, global MTProto search, scroll perf."""

import argparse
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verify_step41 as v41  # noqa: E402

ROOT = v41.ROOT


def has_all(rel: str, toks: tuple, errors: list) -> None:
    txt = v41.read_text(rel)
    for t in toks:
        v41.check(t in txt, f"{rel} missing {t}", errors)


def static_checks() -> list:
    errors: list = []
    has_all("crates/tg-core/src/settings.rs", ("ghost_mode_enabled", "dont_listen_voice", "send_read_after_reply", "is_ghost_active"), errors)
    has_all("crates/tg-daemon/src/ipc.rs", ("/api/search/global", "/api/chats/{chat_id}/read-contents", "/api/chats/{chat_id}/join", "blocked_by_ghost"), errors)
    has_all("crates/tg-daemon/src/mtproto.rs", ("route_read_history", "route_read_contents", "parse_contacts_found", "ChannelReadMessagesContents"), errors)
    has_all("crates/tg-storage/src/schema.rs", ("peer_directory", "media_unread", "read_inbox_max_id"), errors)
    has_all("apps/tg-ui/src-tauri/src/lib.rs", ("MciCommand", "preview_sound_file", "stop_sound_preview"), errors)
    has_all("apps/tg-ui/src/utils/soundPreviewManager.ts", ("soundPreviewManager", "generation"), errors)
    has_all("apps/tg-ui/src/components/SettingsView.tsx", ("soundPreviewManager", "ghost_mode_enabled", "dont_listen_voice"), errors)
    has_all("apps/tg-ui/src/components/IosLeftPane.tsx", ("SearchResultItem", "AbortController", "globalSearch", "VirtualizedChatList", "markScrollActivity"), errors)
    has_all("apps/tg-ui/src/components/ChatView.tsx", ("passive: true", "onJoinChannel", "onWheelPassive"), errors)
    v41.check((ROOT / "apps/tg-ui/src/utils/scrollActivity.ts").exists(), "scrollActivity.ts missing", errors)
    tauri_lib = v41.read_text("apps/tg-ui/src-tauri/src/lib.rs")
    wv_args_line = tauri_lib.split("WEBVIEW2_BROWSER_ARGS")[1].split(";")[0]
    v41.check("--lite-mode" not in wv_args_line and "--max-old-space-size=512" in wv_args_line, "lib.rs V8 JIT invariant failed", errors)
    css = v41.read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    v41.check("backdrop-filter:" not in css and "content-visibility:" not in css and "transition: all" not in css, "CSS forbidden rules", errors)
    sp = v41.read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    v41.check("MAX_ACTIVE_LOTTIE = 8" in sp and "MAX_CACHE_ENTRIES = 10" in sp and "teardownAnim" in sp, "StickerPlayer invariants", errors)
    return errors


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--skip-build", action="store_true")
    args = ap.parse_args()
    errors = static_checks()
    errors += v41.static_checks()
    if not args.skip_build:
        for label, cmd in (
            ("npm run lint", ["npm", "--prefix", "apps/tg-ui", "run", "lint"]),
            ("npm run build", ["npm", "--prefix", "apps/tg-ui", "run", "build"]),
        ):
            rc, out = v41.run_cmd(cmd)
            if rc != 0:
                errors.append(f"{label} failed:\n{out[-1500:]}")
    if errors:
        print("\nSTEP 42 VERIFICATION: FAIL")
        for e in errors:
            print(" -", e)
        sys.exit(1)
    print("\nSTEP 42 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
