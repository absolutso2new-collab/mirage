import argparse
import concurrent.futures
import ctypes
from ctypes import wintypes
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def static_checks() -> list[str]:
    errors: list[str] = []

    def check(cond: bool, msg: str) -> None:
        if not cond:
            errors.append(msg)

    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    titlebar = read_text("apps/tg-ui/src/components/TitleBar.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    call_modal = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    mirage_client = read_text("apps/tg-ui/src/api/mirageClient.ts")
    rnnoise_ts = read_text("apps/tg-ui/src/audio/rnnoisePipeline.ts")
    webrtc_ts = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")

    daemon_main = read_text("crates/tg-daemon/src/main.rs")
    daemon_mem = read_text("crates/tg-daemon/src/memory.rs")
    daemon_ipc = read_text("crates/tg-daemon/src/ipc.rs")
    daemon_calls = read_text("crates/tg-daemon/src/calls.rs")
    daemon_tray = read_text("crates/tg-daemon/src/tray.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    # 1. WebView2 browser args: no unstable single-GPU / single-renderer / timer-throttling flags
    args_m = re.search(r'pub const WEBVIEW2_BROWSER_ARGS:\s*&str\s*=\s*"([^"]+)";', tauri_lib)
    check(args_m is not None, "Missing WEBVIEW2_BROWSER_ARGS constant in lib.rs")
    if args_m:
        wv_args = args_m.group(1)
        check("--in-process-gpu" not in wv_args, "Forbidden --in-process-gpu in WEBVIEW2_BROWSER_ARGS")
        check("--renderer-process-limit=1" not in wv_args, "Forbidden --renderer-process-limit=1 in WEBVIEW2_BROWSER_ARGS")
        check("IntensiveWakeUpThrottling" not in wv_args, "Forbidden IntensiveWakeUpThrottling in WEBVIEW2_BROWSER_ARGS")
        check("--max-old-space-size=256" in wv_args, "Expected --max-old-space-size=256 in WEBVIEW2_BROWSER_ARGS")

    # 2. Safe non-blocking window drag + call-aware QoS & trim guard in lib.rs
    check("set_call_active" in tauri_lib and "UI_CALL_ACTIVE" in tauri_lib, "Missing set_call_active / UI_CALL_ACTIVE in lib.rs")
    check("run_on_main_thread" in tauri_lib and "PostMessageW" in tauri_lib, "Expected run_on_main_thread PostMessageW drag in lib.rs")
    check("should_allow_background_throttle" in tauri_lib, "Missing should_allow_background_throttle in lib.rs")
    check("EmptyWorkingSet" not in tauri_lib, "EmptyWorkingSet must not be called on WebView2 child processes in lib.rs")
    check("test_step34_webview2_args_no_unstable_flags" in tauri_lib, "Missing test_step34_webview2_args_no_unstable_flags")
    check("test_step34_background_throttle_guard" in tauri_lib, "Missing test_step34_background_throttle_guard")

    # 3. TitleBar: no competing data-tauri-drag-region + onMouseDown, debounced resize
    check("data-tauri-drag-region" not in titlebar, "Forbidden competing data-tauri-drag-region in TitleBar.tsx")
    check("dragInFlightRef" in titlebar and "start_window_drag" in titlebar, "Expected guarded invoke('start_window_drag') in TitleBar.tsx")

    # 4. App.tsx: call-active bridge & no automatic EmptyWorkingSet/trim_ui_working_set on blur/hide
    check("invoke('set_call_active'" in app_tsx, "Missing invoke('set_call_active') in App.tsx")
    check("manual = false" in app_tsx and "if (inCall)" in app_tsx, "Expected manual trim flag and inCall guard in App.tsx")
    check("pollInFlight" in app_tsx, "Expected pollInFlight guard in App.tsx")

    # 5. CallOverlayModal / WebRTC / RNNoise / MirageClient stability
    check("if (aEl.srcObject !== remoteStream)" in call_modal, "Expected isolated remoteAudioRef effect in CallOverlayModal.tsx")
    check("ensureRunning()" in rnnoise_ts and "statsInFlight" in webrtc_ts, "Expected AudioContext watchdog & statsInFlight guard")
    check("lastIceRestartMs" in webrtc_ts, "Expected ICE restart cooldown in webrtcCallEngine.ts")
    check("AbortController" in mirage_client and "Request timeout" in mirage_client, "Expected fetch timeout AbortController in mirageClient.ts")
    check("mirage_call_diag" in mirage_client, "Expected opt-in gate for logCallDiag in mirageClient.ts")
    check("keepLimit = aggressive ? 12 : 32" in media_cache, "Expected gentler keepLimit in mediaCache.ts")

    # 6. Daemon: 4 Tokio workers, QoS toggle on calls, trim blocked during calls, opt-in call_diag.log
    check(".worker_threads(4)" in daemon_main, "Expected .worker_threads(4) in tg-daemon main.rs")
    check("apply_daemon_qos" in daemon_mem, "Expected bidirectional apply_daemon_qos in memory.rs")
    check("set_has_active_calls" in daemon_ipc and "set_has_active_calls" in mtproto_rs, "Expected set_has_active_calls usage")
    check("ResetCallFlagOnDrop" in mtproto_rs, "Expected ResetCallFlagOnDrop RAII guard in mtproto.rs")
    check("has_active_calls.load(Ordering::Acquire)" in daemon_ipc and "trimmed: false" in daemon_ipc, "Expected trim_ram blocked during active calls")
    check("MIRAGE_CALL_DIAG" in daemon_calls, "Expected MIRAGE_CALL_DIAG opt-in gate in calls.rs")
    check("has_active_calls.load" in daemon_tray, "Expected active-call guard in tray.rs trim_ram")
    check("test_step34_trim_ram_blocked_during_active_call" in daemon_main, "Missing test_step34_trim_ram_blocked_during_active_call")
    check("test_step34_concurrent_ipc_no_starvation" in daemon_main, "Missing test_step34_concurrent_ipc_no_starvation")
    check("test_step34_call_qos_toggle_safe" in daemon_main, "Missing test_step34_call_qos_toggle_safe")

    # 7. Ghost Mode & CSS invariants
    mtproto_code = "\n".join(line for line in mtproto_rs.splitlines() if not line.lstrip().startswith("//"))
    for forbidden in ("account::UpdateStatus", "messages::ReadHistory", "channels::ReadHistory"):
        check(forbidden not in mtproto_code, f"Ghost Mode violation: `{forbidden}`")
    check("backdrop-filter:" not in css, "Forbidden backdrop-filter:")
    check("content-visibility:" not in css, "Forbidden content-visibility:")
    check("transition: all" not in css, "Forbidden transition: all")

    return errors


def run_build_and_unit_tests() -> list[str]:
    errors: list[str] = []
    cmds = [
        ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        ["cargo", "clippy", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--all-targets", "--", "-D", "warnings"],
        ["cargo", "test", "--workspace"],
        ["cargo", "test", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--lib"],
        ["npm", "--prefix", "apps/tg-ui", "run", "build"],
    ]
    for cmd in cmds:
        proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, shell=(cmd[0] == "npm"))
        if proc.returncode != 0:
            errors.append(f"Command failed ({' '.join(cmd)}):\n{proc.stdout}\n{proc.stderr}")
    return errors


def find_window_by_pid(target_pid: int, title_prefix: str = "Mirage") -> int | None:
    user32 = ctypes.windll.user32
    WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    found: list[int] = []

    def enum_cb(hwnd: int, _lparam: int) -> bool:
        pid = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if pid.value != target_pid:
            return True
        buf = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, buf, 256)
        if buf.value.startswith(title_prefix) and buf.value != "Mirage Notification":
            found.append(int(hwnd))
            return False
        return True

    cb = WNDENUMPROC(enum_cb)
    user32.EnumWindows(cb, 0)
    return found[0] if found else None


def probe_window_responsive(hwnd: int, timeout_ms: int = 500) -> bool:
    user32 = ctypes.windll.user32
    SMTO_ABORTIFHUNG = 0x0002
    WM_NULL = 0x0000
    res = ctypes.c_size_t(0)
    ok = user32.SendMessageTimeoutW(
        wintypes.HWND(hwnd),
        WM_NULL,
        0,
        0,
        SMTO_ABORTIFHUNG,
        timeout_ms,
        ctypes.byref(res),
    )
    return bool(ok)


def http_req(url: str, token: str, method: str = "GET", payload: dict | None = None) -> tuple[int, float]:
    t0 = time.perf_counter()
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {"X-Mirage-Token": token}
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=5.0) as resp:
        _ = resp.read()
        return resp.status, (time.perf_counter() - t0) * 1000.0


def run_live_stress(diag_mode: bool) -> list[str]:
    errors: list[str] = []
    dist_dir = ROOT / "dist_release" / "Mirage"
    daemon_exe = dist_dir / "tg-daemon.exe"
    ui_exe = dist_dir / "Mirage.exe"
    if not daemon_exe.exists() or not ui_exe.exists():
        return [f"Release binaries missing in {dist_dir}; run tools/build_release.py first."]

    tmp_dir = pathlib.Path(tempfile.mkdtemp(prefix="mirage_step34_test_"))
    test_port = 17499
    daemon_proc = None
    ui_proc = None
    try:
        env = os.environ.copy()
        env["MIRAGE_DATA_DIR"] = str(tmp_dir)
        env["MIRAGE_IPC_PORT"] = str(test_port)
        if diag_mode:
            env["MIRAGE_DIAG"] = "1"
            env["MIRAGE_CALL_DIAG"] = "1"
        else:
            env.pop("MIRAGE_DIAG", None)
            env.pop("MIRAGE_CALL_DIAG", None)
            env.pop("RUST_LOG", None)

        # Clean any stray logs in dist_dir before test
        for stray in ("tauri_diag.log", "call_diag.log", "scroll_diag.log"):
            p = dist_dir / stray
            if p.exists():
                p.unlink()

        daemon_proc = subprocess.Popen(
            [str(daemon_exe), "ipc-only"],
            cwd=str(tmp_dir),
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

        ipc_file = tmp_dir / "mirage_ipc.json"
        deadline = time.monotonic() + 12.0
        ipc_info = None
        while time.monotonic() < deadline:
            if ipc_file.exists():
                try:
                    ipc_info = json.loads(ipc_file.read_text(encoding="utf-8"))
                    break
                except Exception:
                    pass
            time.sleep(0.1)
        if not ipc_info:
            errors.append("Timed out waiting for isolated tg-daemon mirage_ipc.json")
            return errors

        base_url = f"http://{ipc_info['host']}:{ipc_info['port']}"
        token = ipc_info["token"]

        ui_proc = subprocess.Popen(
            [str(ui_exe)],
            cwd=str(tmp_dir),
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

        hwnd = None
        win_deadline = time.monotonic() + 15.0
        while time.monotonic() < win_deadline:
            if ui_proc.poll() is not None:
                errors.append(f"Mirage.exe exited unexpectedly with code {ui_proc.returncode}")
                return errors
            hwnd = find_window_by_pid(ui_proc.pid)
            if hwnd:
                break
            time.sleep(0.2)

        if not hwnd:
            errors.append("Timed out waiting for Mirage main window HWND")
            return errors

        # Give WebView2 ~1.5s to finish initial hydration
        time.sleep(1.5)

        user32 = ctypes.windll.user32
        SWP_NOSIZE = 0x0001
        SWP_NOZORDER = 0x0004
        SWP_NOACTIVATE = 0x0010

        hung_probes = 0
        total_probes = 0
        max_ipc_ms = 0.0

        def ipc_burst() -> tuple[int, float]:
            bad = 0
            peak = 0.0
            with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
                futs = []
                for i in range(48):
                    mod = i % 4
                    if mod == 0:
                        futs.append(pool.submit(http_req, f"{base_url}/api/status", token, "GET", None))
                    elif mod == 1:
                        futs.append(pool.submit(http_req, f"{base_url}/api/chats", token, "GET", None))
                    elif mod == 2:
                        futs.append(pool.submit(http_req, f"{base_url}/api/system/trim-ram", token, "POST", None))
                    else:
                        futs.append(
                            pool.submit(
                                http_req,
                                f"{base_url}/api/calls/diag",
                                token,
                                "POST",
                                {"line": f"stress_probe_{i}"},
                            )
                        )
                for f in futs:
                    try:
                        status, ms = f.result()
                        if status != 200:
                            bad += 1
                        peak = max(peak, ms)
                    except Exception:
                        bad += 1
            return bad, peak

        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as bg_pool:
            ipc_fut = bg_pool.submit(ipc_burst)
            for step in range(25):
                if ui_proc.poll() is not None or daemon_proc.poll() is not None:
                    errors.append("Process crashed during window drag/move stress loop")
                    break
                x = 120 + (step % 5) * 35
                y = 80 + (step % 4) * 25
                user32.SetWindowPos(
                    wintypes.HWND(hwnd),
                    None,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
                total_probes += 1
                if not probe_window_responsive(hwnd, timeout_ms=500):
                    hung_probes += 1
                time.sleep(0.12)
            ipc_bad, max_ipc_ms = ipc_fut.result()
            if ipc_bad > 0:
                errors.append(f"IPC stress burst had {ipc_bad} failed requests")

        if hung_probes > 0:
            errors.append(f"Window hung {hung_probes}/{total_probes} times during move stress")
        if max_ipc_ms > 2000.0:
            errors.append(f"Peak IPC latency too high: {max_ipc_ms:.1f}ms")

        if diag_mode:
            diag_log = dist_dir / "tauri_diag.log"
            if not diag_log.exists():
                diag_log = tmp_dir / "tauri_diag.log"
            if diag_log.exists():
                txt = diag_log.read_text(encoding="utf-8", errors="ignore")
                print(f"[DIAG] tauri_diag.log ({len(txt.splitlines())} lines):\n" + "\n".join(txt.splitlines()[:15]))
            else:
                errors.append("Expected tauri_diag.log in --diag-stress mode")
        else:
            for stray in ("tauri_diag.log", "call_diag.log", "scroll_diag.log"):
                if (dist_dir / stray).exists() or (tmp_dir / stray).exists():
                    errors.append(f"Release build must NOT emit {stray} without MIRAGE_DIAG/MIRAGE_CALL_DIAG")

        print(
            f"[STRESS] Window probes={total_probes} hung={hung_probes} peak_ipc={max_ipc_ms:.1f}ms diag={diag_mode}"
        )
    finally:
        for p in (ui_proc, daemon_proc):
            if p is not None and p.poll() is None:
                try:
                    subprocess.run(
                        ["taskkill", "/F", "/T", "/PID", str(p.pid)],
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                    )
                except Exception:
                    p.kill()
        time.sleep(0.4)
        shutil.rmtree(tmp_dir, ignore_errors=True)
        for stray in ("tauri_diag.log", "call_diag.log", "scroll_diag.log"):
            p = dist_dir / stray
            if p.exists():
                try:
                    p.unlink()
                except Exception:
                    pass

    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--diag-stress", action="store_true", help="Run live stress with MIRAGE_DIAG=1")
    parser.add_argument("--skip-build-checks", action="store_true", help="Skip cargo/npm checks")
    args = parser.parse_args()

    errors = static_checks()
    if not errors and not args.skip_build_checks:
        errors.extend(run_build_and_unit_tests())
    if not errors:
        errors.extend(run_live_stress(diag_mode=args.diag_stress))

    if errors:
        print("STEP 34 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 34 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
