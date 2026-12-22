#!/usr/bin/env python3
"""Step 28 Verification Script: Two-Way tgcalls v2, Real-Time RNNoise WASM, Stubs/Perf & Settings Redesign."""

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel_path: str) -> str:
    p = ROOT / rel_path
    if not p.exists():
        return ""
    return p.read_text(encoding="utf-8", errors="replace")


def main() -> int:
    settings_rs = read_text("crates/tg-core/src/settings.rs")
    core_lib_rs = read_text("crates/tg-core/src/lib.rs")
    calls_rs = read_text("crates/tg-daemon/src/calls.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    main_rs = read_text("crates/tg-daemon/src/main.rs")
    tray_rs = read_text("crates/tg-daemon/src/tray.rs")

    rnnoise_ts = read_text("apps/tg-ui/src/audio/rnnoisePipeline.ts")
    wav_ts = read_text("apps/tg-ui/src/audio/wavRecorder.ts")
    webrtc_ts = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    presence_ts = read_text("apps/tg-ui/src/utils/presenceStatus.ts")
    call_modal_tsx = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    left_pane_tsx = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    confirm_tsx = read_text("apps/tg-ui/src/components/ConfirmDialog.tsx")
    settings_tsx = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    checks = [
        (
            "core_rnnoise_serde_lowercase_and_compat",
            '#[serde(rename_all = "lowercase")]' in settings_rs
            and '#[serde(alias = "Soft")]' in settings_rs
            and "test_step28_noise_suppression_serde_compat" in core_lib_rs,
        ),
        (
            "daemon_call_diag_mutex_and_signaling_tx_lock",
            "CALL_DIAG_LOCK" in calls_rs
            and "call_signaling_tx_lock" in mtproto_rs
            and "c.call_signaling_tx_lock.lock().await" in mtproto_rs,
        ),
        (
            "daemon_proxy_url_and_show_tray_icon_wired",
            "settings_proxy" in main_rs
            and ".proxy_url" in main_rs
            and "settings().advanced.show_tray_icon" in tray_rs
            and "set_visible(" in tray_rs,
        ),
        (
            "frontend_realtime_rnnoise_audioworklet_wasm",
            "RnnoiseWorkletNode" in rnnoise_ts
            and "loadRnnoise" in rnnoise_ts
            and "RnnoiseCallPipeline" in rnnoise_ts
            and "mirage-pcm-capture" in wav_ts
            and "audioCtx.audioWorklet.addModule" in wav_ts,
        ),
        (
            "webrtc_tgcalls_v2_unidirectional_two_way",
            "pendingLocalOfferExchangeId" in webrtc_ts
            and "remoteChannels" in webrtc_ts
            and "urn:ietf:params:rtp-hdrext:sdes:mid" in webrtc_ts
            and "direction: 'sendonly'" in webrtc_ts
            and "createDataChannel('data')" in webrtc_ts
            and "setRnnoiseLevel" in webrtc_ts
            and "RnnoiseCallPipeline.create" in webrtc_ts,
        ),
        (
            "call_audio_persistent_and_protected_from_pause",
            'data-call-media="true"' in call_modal_tsx
            and "el.dataset.callMedia === 'true'" in presence_ts
            and "setRnnoiseLevel" in app_tsx,
        ),
        (
            "perf_virtualized_chat_list_and_native_confirm_dialog",
            "useVirtualizer" in left_pane_tsx
            and "folderTagsByChatId" in left_pane_tsx
            and "showModal()" in confirm_tsx
            and "window.confirm(" not in app_tsx,
        ),
        (
            "settings_redesign_devices_rnnoise_ab_and_folder_edit",
            "SECTION_META" in settings_tsx
            and "listCallMediaDevices" in settings_tsx
            and "Слушать с RNNoise" in settings_tsx
            and "beginEditFolder" in settings_tsx
            and ".stg-header" in css,
        ),
        (
            "ghost_mode_preserved",
            "account::UpdateStatus" not in mtproto_rs
            and "messages::ReadHistory" not in mtproto_rs
            and "channels::ReadHistory" not in mtproto_rs,
        ),
        (
            "css_hygiene_preserved",
            "backdrop-filter:" not in css
            and "content-visibility:" not in css
            and "transition: all" not in css,
        ),
    ]

    passed = 0
    for name, ok in checks:
        status = "PASS" if ok else "FAIL"
        print(f"  [{status}] {name}")
        if ok:
            passed += 1

    print(f"\nSummary: {passed}/{len(checks)} checks passed.")
    if passed == len(checks):
        print("STEP 28 VERIFICATION: PASS")
        return 0
    print("STEP 28 VERIFICATION: FAIL")
    return 1


if __name__ == "__main__":
    sys.exit(main())
