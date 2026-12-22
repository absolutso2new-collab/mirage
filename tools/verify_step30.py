import pathlib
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

    # 1. RNNoise + LPF + mirage-speech-gate + WebRTC NS2 + Telemetry
    rnnoise_ts = read_text("apps/tg-ui/src/audio/rnnoisePipeline.ts")
    check("mirage-speech-gate" in rnnoise_ts, "Expected mirage-speech-gate AudioWorklet in rnnoisePipeline.ts")
    check("gateParamsForLevel" in rnnoise_ts, "Expected gateParamsForLevel in rnnoisePipeline.ts")
    check("createBiquadFilter" in rnnoise_ts and "'lowpass'" in rnnoise_ts, "Expected voice-band lowpass filter in rnnoisePipeline.ts")
    check("measureNoiseReduction" in rnnoise_ts, "Expected measureNoiseReduction telemetry in rnnoisePipeline.ts")
    check("dry: 0.06" in rnnoise_ts and "wet: 0.94" in rnnoise_ts and "992" in rnnoise_ts, "Expected aligned 992-sample 0.06/0.94 mix")

    webrtc_ts = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    check("setAudioLevelListener" in webrtc_ts and "setMeterActive" in webrtc_ts, "Expected direct audio level listener without root state storm")
    check("noiseSuppression: this.rnnoiseLevel !== 'off'" in webrtc_ts or "noiseSuppression: useNs" in webrtc_ts, "Expected WebRTC NS2 enabled alongside RNNoise")
    check("RNNoise(level=" in webrtc_ts, "Expected RNNoise attenuation logging inside RTP diagnostics")
    check("pendingIce.length >= 64" in webrtc_ts and "pendingSignals.length >= 64" in webrtc_ts, "Expected bounded long-call queues in webrtcCallEngine.ts")

    # 2. Long-call leak & CPU prevention
    call_modal_tsx = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    calls_rs = read_text("crates/tg-daemon/src/calls.rs")
    check("callAudioLevel" not in app_tsx, "App.tsx must not hold 15Hz callAudioLevel state")
    check("outerRingRef" in call_modal_tsx and "subscribeAudioLevel" in call_modal_tsx, "Expected direct DOM ring scaling in CallOverlayModal.tsx")
    check("test_step30_prune_stale_preserves_long_established_call" in calls_rs, "Expected long-call prune preservation test in calls.rs")

    # 3. Floating Telegram Desktop-style Notifications
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    notif_app = read_text("apps/tg-ui/src/components/NotificationOverlayApp.tsx")
    main_tsx = read_text("apps/tg-ui/src/main.tsx")
    index_html = read_text("apps/tg-ui/index.html")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    for fn in (
        "show_desktop_notification",
        "get_desktop_notifications",
        "dismiss_desktop_notification",
        "dismiss_all_desktop_notifications",
        "open_chat_from_notification",
        "mirage-notif",
    ):
        check(fn in tauri_lib, f"Expected `{fn}` in src-tauri/src/lib.rs")

    check("window.label() == \"main\"" in tauri_lib, "Expected main-window guard on CloseRequested")
    check("Скрыть все" in notif_app and "NotificationOverlayApp" in notif_app, "Expected stacked notification UI with Скрыть все")
    check("mode=notifications" in index_html and "notifications" in main_tsx and "NotificationOverlayApp" in main_tsx and "mirage-notif-window" in index_html, "Expected notification overlay bootstrap route")
    check("show_desktop_notification" in app_tsx and "mirage://open-chat" in app_tsx, "Expected SSE NewMessage -> desktop notification wiring in App.tsx")
    check(".tg-notif-card" in css and ".tg-notif-hide-all" in css, "Expected .tg-notif-* styles in iosLiquidGlass.css")

    # 4. Invariants preserved: Ghost Mode + CSS hygiene
    mtproto = read_text("crates/tg-daemon/src/mtproto.rs")
    mtproto_code = "\n".join(line for line in mtproto.splitlines() if not line.lstrip().startswith("//"))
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
        print("STEP 30 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 30 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
