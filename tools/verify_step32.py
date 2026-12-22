import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def main() -> int:
    errors: list[str] = []

    def check(cond: bool, msg: str) -> None:
        if not cond:
            errors.append(msg)

    presence_ts = read_text("apps/tg-ui/src/utils/presenceStatus.ts")
    top_player = read_text("apps/tg-ui/src/components/TopMusicPlayer.tsx")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    cached_img = read_text("apps/tg-ui/src/components/CachedImg.tsx")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    daemon_main = read_text("crates/tg-daemon/src/main.rs")
    daemon_tray = read_text("crates/tg-daemon/src/tray.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    # 1. Audio self-pause fix
    check(
        "exceptSrc" in presence_ts and "detail: exceptSrc" in presence_ts,
        "Expected pauseOtherMediaElements to pass exceptSrc instead of hardcoded __pause_all__",
    )
    check(
        "pausingOthersRef" in top_player
        and "detail !== el?.src" in top_player
        and "applySpeedToEl(speedRef.current)" in top_player,
        "Expected TopMusicPlayer self-pause guard and speed/volume re-application",
    )

    # 2. Zero-copy mirage-cache HEAD probe & no CacheStorage bloat
    check(
        "tryResolveTauriDirectUrl" in media_cache and "method: 'HEAD'" in media_cache,
        "Expected HEAD direct-URL resolution in mediaCache.ts",
    )
    check(
        "readFromCacheStorage" not in media_cache and "writeToCacheStorage" not in media_cache,
        "Expected CacheStorage duplication removed from mediaCache.ts",
    )
    obj_m = re.search(r"MAX_OBJECT_URLS\s*=\s*(\d+)", media_cache)
    check(
        obj_m is not None and int(obj_m.group(1)) <= 40,
        "Expected MAX_OBJECT_URLS <= 40 in mediaCache.ts",
    )
    check("decoding=" in cached_img, "Expected async image decoding in CachedImg.tsx")
    check(
        "resolve_cached_file_exists" in tauri_lib and "Method::HEAD" in tauri_lib,
        "Expected HEAD protocol handler and resolve_cached_file_exists in lib.rs",
    )

    # 3. WebView2 RAM <200MB optimizations & dynamic memory level + single-instance
    check(
        "--in-process-gpu" in tauri_lib
        and re.search(r"--max-old-space-size=(72|128|160|192|256)\b", tauri_lib) is not None,
        "Expected --in-process-gpu and bounded --max-old-space-size in lib.rs",
    )
    check(
        "WEBVIEW2_BROWSER_PID" in tauri_lib
        and "BrowserProcessId" in tauri_lib
        and "set_webview_memory_level" in tauri_lib
        and "COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW" in tauri_lib
        and "COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL" in tauri_lib,
        "Expected dynamic WebView2 memory target level & BrowserProcessId tree tracking in lib.rs",
    )
    check("TrySuspend" not in tauri_lib, "TrySuspend must not be used")
    check(
        "EnumWindows" in tauri_lib
        and "SendMessageTimeoutW" in tauri_lib
        and "TerminateProcess" in tauri_lib
        and "MirageUiSingleInstanceMutex_v1" in tauri_lib,
        "Expected responsive window focus + stale zombie takeover in lib.rs",
    )

    # 4. Daemon single-instance mutex & tray focus
    check(
        "acquire_daemon_single_instance_mutex" in daemon_main
        and "MirageDaemonSingleInstanceMutex_v1" in daemon_main
        and "test_step32_daemon_single_instance_mutex" in daemon_main,
        "Expected daemon single-instance mutex guard and test in main.rs",
    )
    check("IsIconic" in daemon_tray, "Expected IsIconic check in tray.rs open_ui")

    # 5. Anti-stutter frontend
    trim_block = app_tsx.split("const runFullUiRamTrim", 1)[1].split("const pollStatusOnce", 1)[0]
    trim_idx = trim_block.find("invoke('trim_ui_working_set')")
    agg_idx = trim_block.find("if (aggressive)")
    check(
        agg_idx != -1 and trim_idx > agg_idx,
        "Expected trim_ui_working_set invoke to run only when aggressive === true in App.tsx",
    )
    check(
        "pollStatusOnce, 15000" in app_tsx and "4 * 1024 * 1024" in app_tsx,
        "Expected reduced status polling frequency & 4MB delta threshold in App.tsx",
    )
    check(
        "--wp-filter" in css and "--wp-filter" in app_tsx,
        "Expected conditional --wp-filter (blur only when >0px)",
    )

    # 6. Ghost Mode & CSS hygiene invariants
    mtproto_code = "\n".join(line for line in mtproto_rs.splitlines() if not line.lstrip().startswith("//"))
    for forbidden in ("account::UpdateStatus", "messages::ReadHistory", "channels::ReadHistory"):
        check(forbidden not in mtproto_code, f"Ghost Mode violation: `{forbidden}`")
    check("backdrop-filter:" not in css, "Forbidden backdrop-filter:")
    check("content-visibility:" not in css, "Forbidden content-visibility:")
    check("transition: all" not in css, "Forbidden transition: all")

    if not errors:
        cmds = [
            ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
            ["cargo", "clippy", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--all-targets", "--", "-D", "warnings"],
            ["cargo", "test", "--workspace"],
        ]
        for cmd in cmds:
            proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
            if proc.returncode != 0:
                errors.append(f"Command failed ({' '.join(cmd)}):\n{proc.stdout}\n{proc.stderr}")

    if errors:
        print("STEP 32 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 32 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
