#!/usr/bin/env python3
"""Live end-to-end verification: launches Mirage, checks daemon IPC/stickers/chats,
and benchmarks Mirage RAM/Handles/Threads against official Telegram Desktop."""
from __future__ import annotations

import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IPC_CANDIDATES = [
    ROOT / "dist_release" / "Mirage" / "data" / "mirage_ipc.json",
    ROOT / "data" / "mirage_ipc.json",
]


def load_ipc() -> tuple[str, str] | None:
    for p in IPC_CANDIDATES:
        if p.is_file():
            try:
                data = json.loads(p.read_text(encoding="utf-8"))
                host = data.get("host", "127.0.0.1")
                port = data.get("port")
                token = data.get("token")
                if port and token:
                    return f"http://{host}:{port}", token
            except Exception:
                pass
    return None


def api_get(base: str, token: str, path: str, timeout: int = 45) -> dict | list | None:
    req = urllib.request.Request(
        f"{base}{path}",
        headers={"X-Mirage-Token": token},
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def main() -> int:
    exe = ROOT / "dist_release" / "Mirage" / "Mirage.exe"
    if not exe.is_file():
        print(f"ERROR: {exe} not found")
        return 1

    print(f"[LIVE] Launching {exe} ...")
    subprocess.Popen([str(exe)], cwd=str(exe.parent))

    base_token = None
    for _ in range(30):
        time.sleep(1)
        base_token = load_ipc()
        if base_token:
            try:
                base, tok = base_token
                st = api_get(base, tok, "/api/status", timeout=5)
                if isinstance(st, dict) and st.get("telegram_connected"):
                    print(f"[LIVE] Connected to tg-daemon at {base}")
                    break
            except Exception:
                pass

    if not base_token:
        print("[LIVE] WARNING: mirage_ipc.json not found or daemon not connected within 30s")
    else:
        base, tok = base_token
        try:
            st = api_get(base, tok, "/api/status", timeout=10)
            chats = api_get(base, tok, "/api/chats?limit=500", timeout=15)
            cat = api_get(base, tok, "/api/stickers/catalog", timeout=45)
            sticker_packs = len({s.get("pack_title") for s in (cat.get("stickers") or [])}) if isinstance(cat, dict) else 0
            emoji_packs = len({e.get("pack_title") for e in (cat.get("custom_emojis") or [])}) if isinstance(cat, dict) else 0
            print(json.dumps({
                "telegram_connected": st.get("telegram_connected") if isinstance(st, dict) else None,
                "chats_loaded": len(chats) if isinstance(chats, list) else 0,
                "stickers_total": len(cat.get("stickers") or []) if isinstance(cat, dict) else 0,
                "sticker_packs": sticker_packs,
                "custom_emojis_total": len(cat.get("custom_emojis") or []) if isinstance(cat, dict) else 0,
                "custom_emoji_packs": emoji_packs,
                "gifs_total": len(cat.get("gifs") or []) if isinstance(cat, dict) else 0,
            }, indent=2, ensure_ascii=False))
        except Exception as exc:
            print(f"[LIVE] API probe error: {exc}")

    # Let UI settle for 5 seconds then sample RAM vs official Telegram
    time.sleep(5)
    subprocess.run(
        [sys.executable, str(ROOT / "tools" / "audit_runtime.py"), "post_optimization"],
        check=False,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
