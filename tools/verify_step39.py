import argparse
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def resolve_cmd(cmd: list[str]) -> list[str]:
    exe = shutil.which(cmd[0])
    if not exe and sys.platform == "win32":
        for ext in (".cmd", ".exe", ".bat"):
            cand = shutil.which(f"{cmd[0]}{ext}")
            if cand:
                exe = cand
                break
    return [exe or cmd[0], *cmd[1:]]


def run_cmd(cmd: list[str], cwd: pathlib.Path | None = None) -> tuple[int, str]:
    res = subprocess.run(
        resolve_cmd(cmd),
        cwd=str(cwd or ROOT),
        shell=False,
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

    root_cargo = read_text("Cargo.toml")
    tauri_cargo = read_text("apps/tg-ui/src-tauri/Cargo.toml")
    mtproto = read_text("crates/tg-daemon/src/mtproto.rs")
    ipc_rs = read_text("crates/tg-daemon/src/ipc.rs")
    tray_rs = read_text("crates/tg-daemon/src/tray.rs")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    avatar_tsx = read_text("apps/tg-ui/src/components/Avatar.tsx")
    presence = read_text("apps/tg-ui/src/utils/presenceStatus.ts")
    sticker_player = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    gift_bg = read_text("apps/tg-ui/src/components/GiftBackdropPattern.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    profile_insp = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")

    # 1. Crash root cause fixed (no panic=abort, megagroup safe classification)
    check('panic = "abort"' not in root_cargo, "Cargo.toml must not set panic = \"abort\"")
    check('panic = "abort"' not in tauri_cargo, "src-tauri/Cargo.toml must not set panic = \"abort\"")
    check("classify_tl_channel" in mtproto and "CachedChannelClass::Group" in mtproto,
          "mtproto.rs must classify megagroup channels safely before Group::from_raw / Channel::from_raw")

    # 2. Avatars, gifts, music album art, and Saved Messages fixes
    check("extractApiPathWithSafeQuery" in media_cache and "album-art:" in media_cache,
          "mediaCache.ts must preserve ?size=big / album-art query params and cache keys")
    check(".ios-avatar-thumb-blur" in css and "opacity: 1;" in css.split(".ios-avatar-thumb-blur")[1][:220],
          "iosLiquidGlass.css must set opacity: 1 on .ios-avatar-thumb-blur")
    check("imgError" in avatar_tsx and "onError={() => setImgError(true)}" in avatar_tsx,
          "Avatar.tsx must handle image error fallback cleanly")
    check("serve_album_art_handler" in ipc_rs and "/api/music/album-art" in ipc_rs and "validate_mzstatic_art_url" in ipc_rs,
          "ipc.rs missing /api/music/album-art proxied disk-cached endpoint")
    check("/api/music/album-art" in presence and "itunes.apple.com" not in presence,
          "presenceStatus.ts must query local daemon /api/music/album-art without direct iTunes URL")
    check("dpr: 1" in sticker_player and "getImageData" in sticker_player and "container: document.createElement('div')" not in sticker_player,
          "StickerPlayer.tsx must omit 0x0 detached container when rendering CanvasRenderer offscreen snapshot")
    check("dpr: 1" in gift_bg and "container: document.createElement('div')" not in gift_bg,
          "GiftBackdropPattern.tsx must omit 0x0 detached container when rendering CanvasRenderer offscreen mask")
    check("!isSavedMessages && (peerInfo?.verified || chat.is_verified)" in chat_view,
          "ChatView.tsx must hide badges/emoji status in Saved Messages header")
    check("!isSaved && (emojiStatusThumbUrl || emojiStatusUrl)" in left_pane and "isSavedChatRow" in left_pane,
          "IosLeftPane.tsx must hide emoji status and badges on Saved Messages row")
    check("!isSavedChat &&" in profile_insp and "!isSavedChat && targetIsPremium" in profile_insp,
          "ProfileInspector.tsx must hide emoji status and premium/verified badges for Saved Messages")
    check("mirage://prepare-sleep" in app_tsx and "mirage://resumed" in app_tsx and "set_audio_playing" in app_tsx,
          "App.tsx missing sleep/resume/audio-playing Tauri integration")

    # 3. WebView2 RAM budget, TrySuspend/Resume, and 0 MB in tray
    check("--max-old-space-size=512" in tauri_lib and "--disk-cache-size=33554432" in tauri_lib,
          "lib.rs must cap WebView2 heap at 512MB and disk/media cache at 32MB")
    check("TrySuspend" in tauri_lib and "Resume()" in tauri_lib and "SetIsVisible(false)" in tauri_lib and "SetIsVisible(true)" in tauri_lib,
          "lib.rs missing WebView2 TrySuspend / Resume / SetIsVisible lifecycle")
    check("should_exit_ui_process_on_tray_hide" in tauri_lib and "exit_app_cleanly(app)" in tauri_lib,
          "lib.rs hide_main_window_to_tray must exit UI cleanly for 0 MB tray usage when no call is active")
    check("open_or_launch_mirage_ui(Some(&data_dir))" in tray_rs,
          "tray.rs must pass data_dir when relaunching Mirage.exe from tray")

    # 4. CSS invariants preserved
    check(css.count("backdrop-filter:") == 0, "CSS invariant failed: backdrop-filter found")
    check(css.count("content-visibility:") == 0, "CSS invariant failed: content-visibility found")
    check(css.count("transition: all") == 0, "CSS invariant failed: transition: all found")

    # 5. Clean portable release package check
    zip_path = ROOT / "dist_release" / "Mirage_Portable.zip"
    if zip_path.exists():
        with zipfile.ZipFile(zip_path, "r") as zf:
            names = [n.replace("\\", "/") for n in zf.namelist()]
            for required in (
                "Mirage/Mirage.exe",
                "Mirage/tg-daemon.exe",
                "Mirage/.env.example",
                "Mirage/README.md",
                "Mirage/LICENSE",
            ):
                check(required in names, f"Mirage_Portable.zip missing {required}")
            for n in names:
                low = n.lower()
                if (
                    low.endswith("/.env")
                    or "/data/" in low
                    or low.endswith(".db")
                    or low.endswith(".session")
                    or low.endswith(".log")
                ):
                    errors.append(f"Dirty private file found in Mirage_Portable.zip: {n}")

    return errors


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    errors = static_checks()

    if not args.skip_build:
        checks = [
            ("npm run build", ["npm", "--prefix", "apps/tg-ui", "run", "build"]),
            (
                "cargo clippy workspace",
                ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
            ),
            (
                "cargo clippy src-tauri",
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
            ("cargo test workspace", ["cargo", "test", "--workspace"]),
            (
                "cargo test src-tauri",
                [
                    "cargo",
                    "test",
                    "--manifest-path",
                    "apps/tg-ui/src-tauri/Cargo.toml",
                    "--lib",
                ],
            ),
        ]
        for label, cmd in checks:
            print(f"[VERIFY] Running {label}...")
            rc, out = run_cmd(cmd)
            if rc != 0:
                errors.append(f"{label} failed (exit {rc}):\n{out[-2000:]}")
            else:
                print(f"[VERIFY] {label}: OK")

    if errors:
        print("\nSTEP 39 VERIFICATION: FAIL")
        for err in errors:
            print(" -", err)
        sys.exit(1)

    print("\nSTEP 39 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
