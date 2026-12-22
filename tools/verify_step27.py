#!/usr/bin/env python3
"""Step 27 Verification Script: tgcalls v2 (9.0.0/8.0.0/7.0.0) AES-256-CTR + Gzip + SDP Adapter."""

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel_path: str) -> str:
    p = ROOT / rel_path
    if not p.exists():
        return ""
    return p.read_text(encoding="utf-8", errors="replace")


def main() -> int:
    calls_rs = read_text("crates/tg-daemon/src/calls.rs")
    mtproto_rs = read_text("crates/tg-daemon/src/mtproto.rs")
    daemon_toml = read_text("crates/tg-daemon/Cargo.toml")
    webrtc_ts = read_text("apps/tg-ui/src/calls/webrtcCallEngine.ts")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    checks = [
        (
            "cargo_aes_ctr_flate2_deps",
            "aes.workspace = true" in daemon_toml
            and "ctr.workspace = true" in daemon_toml
            and "flate2.workspace = true" in daemon_toml,
        ),
        (
            "calls_aes_256_ctr_16b_iv",
            "Ctr128BE<Aes256>" in calls_rs
            and "derive_signaling_aes_ctr_key_iv" in calls_rs
            and "aes_iv = [0u8; 16]" in calls_rs
            and "ige_encrypt" not in calls_rs,
        ),
        (
            "calls_gzip_compress_and_decompress",
            "GzEncoder" in calls_rs
            and "GzDecoder" in calls_rs
            and "0x1f" in calls_rs
            and "0x8b" in calls_rs,
        ),
        (
            "calls_role_offsets_and_replay_window",
            "if local_is_outgoing { 128 } else { 136 }" in calls_rs
            and "if local_is_outgoing { 136 } else { 128 }" in calls_rs
            and "register_rx_seq" in calls_rs
            and "pending_rx_signaling" in calls_rs,
        ),
        (
            "calls_unit_tests_step27",
            "test_step27_signaling_aes_ctr_gzip_roundtrip" in calls_rs
            and "test_step27_signaling_plain_json_rx_compat" in calls_rs,
        ),
        (
            "mtproto_protocol_v2_versions_and_layers",
            "min_layer: 65" in mtproto_rs
            and "max_layer: 92" in mtproto_rs
            and '"9.0.0"' in mtproto_rs
            and '"8.0.0"' in mtproto_rs
            and '"7.0.0"' in mtproto_rs,
        ),
        (
            "mtproto_pending_signaling_queue_and_strict_tx",
            "flush_pending_call_signaling" in mtproto_rs
            and "pending_rx_signaling.push" in mtproto_rs
            and "ещё не готов" in mtproto_rs,
        ),
        (
            "webrtc_real_local_sdp_parser",
            "parseLocalSdpForTgcalls" in webrtc_ts
            and "parseRemoteTgMediaContents" in webrtc_ts
            and "ssrc: 1001" not in webrtc_ts
            and "ssrc: 1002" not in webrtc_ts,
        ),
        (
            "webrtc_glare_free_tgcalls_v2_signaling",
            "synthesizeRemoteSdpFromTgcalls" in webrtc_ts
            and "tryApplyRemoteDescription" in webrtc_ts
            and "renomination: false" in webrtc_ts
            and "screencastState" in webrtc_ts
            and "muted: this.isMuted" in webrtc_ts,
        ),
        (
            "app_syncs_active_call_ref_before_connect",
            "activeCallRef.current = incomingCall;" in app_tsx
            and "if (activeCallRef.current && !activeCallRef.current.callIdStr)" in app_tsx,
        ),
        (
            "ghost_no_update_status",
            "account::UpdateStatus" not in mtproto_rs,
        ),
        (
            "ghost_no_read_history",
            "messages::ReadHistory" not in mtproto_rs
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
        print("STEP 27 VERIFICATION: PASS")
        return 0
    print("STEP 27 VERIFICATION: FAIL")
    return 1


if __name__ == "__main__":
    sys.exit(main())
