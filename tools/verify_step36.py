import argparse
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def run_cmd(cmd: list[str], cwd: pathlib.Path | None = None) -> tuple[int, str]:
    res = subprocess.run(
        cmd,
        cwd=str(cwd or ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return res.returncode, res.stdout


def static_checks() -> list[str]:
    errors: list[str] = []

    def check(cond: bool, msg: str) -> None:
        if not cond:
            errors.append(msg)

    call_modal = read_text("apps/tg-ui/src/components/CallOverlayModal.tsx")
    round_player = read_text("apps/tg-ui/src/components/RoundVideoPlayer.tsx")
    presence_ts = read_text("apps/tg-ui/src/utils/presenceStatus.ts")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    ctx_menu = read_text("apps/tg-ui/src/components/MessageContextMenu.tsx")
    title_bar = read_text("apps/tg-ui/src/components/TitleBar.tsx")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    tray_rs = read_text("crates/tg-daemon/src/tray.rs")
    daemon_main = read_text("crates/tg-daemon/src/main.rs")
    daemon_cargo = read_text("crates/tg-daemon/Cargo.toml")

    # 1. CallOverlayModal hooks order & close-to-tray
    hooks_idx = call_modal.find("useEffect(() => {\n    if (!callIdForTimer")
    guard_idx = call_modal.find("if (!call) return null;")
    check(
        hooks_idx != -1 and guard_idx != -1 and hooks_idx < guard_idx,
        "CallOverlayModal: all hooks must run before 'if (!call) return null;'",
    )
    check(
        "handleCloseToTray" in call_modal and "window_hide_to_tray" in call_modal,
        "CallOverlayModal: close button should hide Mirage & call to tray",
    )

    # 2. RoundVideoPlayer playback lifecycle + circular geometry + transcription timestamp fix
    check(
        "vid.removeAttribute('src')" in round_player
        and "data-round-active" in round_player
        and "round-video-root" in round_player
        and "!playbackSnap.isBuffering" in round_player,
        "RoundVideoPlayer missing unmount-only cleanup, round-video-root, or buffering guard",
    )
    check(
        "playback_effect_count" not in round_player
        and round_player.count("vid.removeAttribute('src')") == 1,
        "RoundVideoPlayer must only clear video src on component unmount (not on isActiveAudio toggle)",
    )
    check(
        "dataset.roundActive === 'true'" in presence_ts,
        "presenceStatus.ts pauseOtherMediaElements must preserve data-round-active round video",
    )
    check(
        "(isRoundVideo && !voiceTranscriptionState?.expanded)" in chat_view,
        "ChatView must move round video timestamp out of overlay when transcription is expanded",
    )

    # 3. MessageContextMenu portal & flip clamping
    check(
        "createPortal" in ctx_menu and "document.body" in ctx_menu and "offsetHeight" in ctx_menu,
        "MessageContextMenu must render via createPortal(document.body) and flip using offsetHeight",
    )
    check(
        "max-height: calc(100vh - 20px)" in css and "z-index: 950" in css,
        "iosLiquidGlass.css .lg-context-menu missing viewport max-height or z-index",
    )

    # 4. Close-to-tray + tray click open + full process tree kill on tray Quit
    check(
        "window_hide_to_tray" in title_bar,
        "TitleBar.tsx must invoke window_hide_to_tray on close",
    )
    check(
        "should_hide_to_tray_on_close" in tauri_lib
        and "hide_main_window_to_tray" in tauri_lib
        and "window_hide_to_tray" in tauri_lib
        and "api.prevent_close()" in tauri_lib
        and "test_step36_close_hides_to_tray_policy" in tauri_lib,
        "Tauri lib.rs missing close-to-tray behavior or unit test",
    )
    check(
        "TrayIconEvent" in tray_rs
        and "open_or_launch_mirage_ui" in tray_rs
        and "terminate_all_mirage_ui_processes" in tray_rs
        and "collect_descendant_pids" in tray_rs
        and "test_step36_process_tree_collector_includes_children" in tray_rs,
        "tray.rs missing tray click open, full process tree kill on quit, or unit test",
    )
    check(
        "tokio::time::timeout" in daemon_main and "std::process::exit(0)" in daemon_main,
        "daemon main.rs tray mode must exit cleanly after timeout on shutdown",
    )

    # 5. Settings notification picker alignment
    check(
        ".stg-notif-picker" in css and "padding: 12px 18px 16px;" in css,
        "iosLiquidGlass.css .stg-notif-picker must align with 18px card row padding",
    )

    # 6. tempfile & CSS invariants
    if "[dev-dependencies]" in daemon_cargo:
        main_deps = daemon_cargo.split("[dev-dependencies]")[0]
        check("tempfile" not in main_deps, "tempfile MUST only be in [dev-dependencies]")

    check("backdrop-filter:" not in css, "Forbidden backdrop-filter: in iosLiquidGlass.css")
    check("content-visibility:" not in css, "Forbidden content-visibility: in iosLiquidGlass.css")
    check("transition: all" not in css, "Forbidden transition: all in iosLiquidGlass.css")

    return errors


def run_build_and_unit_tests() -> list[str]:
    errors: list[str] = []
    checks = [
        ("npm run build", ["npm.cmd", "--prefix", "apps/tg-ui", "run", "build"]),
        (
            "cargo clippy --workspace",
            ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        ),
        (
            "cargo clippy tg-ui",
            [
                "cargo",
                "clippy",
                "--manifest-path",
                "apps/tg-ui/src-tauri/Cargo.toml",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("cargo test --workspace", ["cargo", "test", "--workspace"]),
        (
            "cargo test tg-ui",
            ["cargo", "test", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--lib"],
        ),
    ]
    for label, cmd in checks:
        rc, out = run_cmd(cmd)
        if rc != 0:
            errors.append(f"{label} failed (exit {rc}):\n{out[-1800:]}")
        else:
            print(f"[PASS] {label}")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build-checks", action="store_true")
    args = parser.parse_args()

    errors = static_checks()
    if not args.skip_build_checks:
        errors.extend(run_build_and_unit_tests())

    if errors:
        print("STEP 36 VERIFICATION: FAIL")
        for idx, err in enumerate(errors, 1):
            print(f"  [{idx}] {err}")
        return 1

    print("STEP 36 VERIFICATION: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
