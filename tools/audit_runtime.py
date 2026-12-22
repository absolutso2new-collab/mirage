#!/usr/bin/env python3
"""Runtime telemetry & leak benchmark for Mirage vs official Telegram Desktop."""
from __future__ import annotations

import json
import subprocess
import sys
import time
from pathlib import Path


PS_QUERY = r"""
$targets = @('Telegram', 'tg-daemon', 'tg-ui', 'Mirage', 'msedgewebview2')
$procs = Get-Process | Where-Object { $targets -contains $_.ProcessName }
$out = foreach ($p in $procs) {
    $parentId = $null
    try {
        $cim = Get-CimInstance Win32_Process -Filter "ProcessId = $($p.Id)" -ErrorAction SilentlyContinue
        $parentId = $cim.ParentProcessId
    } catch {}
    [PSCustomObject]@{
        name = $p.ProcessName
        pid = $p.Id
        ppid = $parentId
        ws_mb = [math]::Round($p.WorkingSet64 / 1MB, 2)
        priv_mb = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        handles = $p.HandleCount
        threads = $p.Threads.Count
        cpu_s = [math]::Round(($p.CPU -as [double]), 2)
    }
}
$out | ConvertTo-Json -Compress
"""


def sample_processes() -> list[dict]:
    res = subprocess.run(
        ["powershell", "-NoProfile", "-Command", PS_QUERY],
        capture_output=True,
        text=True,
        timeout=20,
    )
    raw = res.stdout.strip()
    if not raw:
        return []
    data = json.loads(raw)
    return data if isinstance(data, list) else [data]


def summarize(rows: list[dict]) -> dict:
    tg = [r for r in rows if r["name"] == "Telegram"]
    daemon = [r for r in rows if r["name"] == "tg-daemon"]
    ui = [r for r in rows if r["name"] in ("tg-ui", "Mirage")]
    ui_pids = {r["pid"] for r in ui}
    # Collect WebView2 processes descended from tg-ui (direct or nested)
    by_pid = {r["pid"]: r for r in rows}
    wv = []
    for r in rows:
        if r["name"] != "msedgewebview2":
            continue
        cur = r.get("ppid")
        hops = 0
        while cur and hops < 5:
            if cur in ui_pids:
                wv.append(r)
                break
            parent = by_pid.get(cur)
            cur = parent.get("ppid") if parent else None
            hops += 1

    def agg(items: list[dict]) -> dict:
        return {
            "count": len(items),
            "ws_mb": round(sum(i["ws_mb"] for i in items), 2),
            "priv_mb": round(sum(i["priv_mb"] for i in items), 2),
            "handles": sum(i["handles"] for i in items),
            "threads": sum(i["threads"] for i in items),
        }

    mirage_all = daemon + ui + wv
    return {
        "timestamp": time.strftime("%Y-%m-%d %H:%M:%S"),
        "telegram_official": agg(tg),
        "mirage_total": agg(mirage_all),
        "mirage_breakdown": {
            "tg_daemon": agg(daemon),
            "tg_ui": agg(ui),
            "webview2": agg(wv),
        },
    }


def main() -> int:
    label = sys.argv[1] if len(sys.argv) > 1 else "snapshot"
    out_path = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    summary = {"label": label, **summarize(sample_processes())}
    text = json.dumps(summary, indent=2, ensure_ascii=False)
    print(text)
    if out_path:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
