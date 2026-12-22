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
    pkg_json = read_text("apps/tg-ui/package.json")
    tauri_cargo = read_text("apps/tg-ui/src-tauri/Cargo.toml")
    tauri_conf = read_text("apps/tg-ui/src-tauri/tauri.conf.json")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    main_tsx = read_text("apps/tg-ui/src/main.tsx")
    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    auth_screen = read_text("apps/tg-ui/src/components/AuthScreen.tsx")
    title_bar = read_text("apps/tg-ui/src/components/TitleBar.tsx")
    presence = read_text("apps/tg-ui/src/utils/presenceStatus.ts")
    sticker_player = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    gift_bg = read_text("apps/tg-ui/src/components/GiftBackdropPattern.tsx")
    voice_player = read_text("apps/tg-ui/src/components/VoiceNotePlayer.tsx")
    chat_view = read_text("apps/tg-ui/src/components/ChatView.tsx")
    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    profile_insp = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    settings_view = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    story_archive = read_text("apps/tg-ui/src/components/StoryArchiveModal.tsx")
    lightbox = read_text("apps/tg-ui/src/components/MediaLightbox.tsx")
    confirm_dlg = read_text("apps/tg-ui/src/components/ConfirmDialog.tsx")
    notif_app = read_text("apps/tg-ui/src/components/NotificationOverlayApp.tsx")
    build_release = read_text("tools/build_release.py")

    # 1. Release v1.0.0 & documentation files
    check('version = "1.0.0"' in root_cargo, "Cargo.toml workspace version must be 1.0.0")
    check("[profile.release]" in root_cargo, "Cargo.toml missing [profile.release]")
    check('"version": "1.0.0"' in pkg_json, "apps/tg-ui/package.json version must be 1.0.0")
    check('version = "1.0.0"' in tauri_cargo, "src-tauri/Cargo.toml version must be 1.0.0")
    check('"version": "1.0.0"' in tauri_conf, "tauri.conf.json version must be 1.0.0")
    check((ROOT / "README.md").exists(), "README.md is missing")
    check((ROOT / "LICENSE").exists(), "LICENSE is missing")

    # 2. Dead code removed
    check(
        not (ROOT / "apps/tg-ui/src/components/DeletedVaultView.tsx").exists(),
        "Dead file DeletedVaultView.tsx must be removed",
    )
    check(
        not (ROOT / "apps/tg-ui/src/components/MirageIcon.tsx").exists(),
        "Dead file MirageIcon.tsx must be removed",
    )
    check("customIcons" not in title_bar, "TitleBar.tsx must not retain unused customIcons prop")
    check(
        "setSecurityDrawer('passkeys')" not in settings_view and "securityDrawer === 'passkeys'" not in settings_view,
        "SettingsView.tsx must not contain fake passkeys stub",
    )

    # 3. Security hardening & lock-screen isolation
    check('"csp"' in tauri_conf and "object-src 'none'" in tauri_conf and "frame-ancestors 'none'" in tauri_conf,
          "tauri.conf.json missing hardened CSP")
    check("SVG" not in tauri_lib.split("allowed_extensions")[1][:120] if "allowed_extensions" in tauri_lib else True,
          "src-tauri/lib.rs should not allow SVG custom icons")
    check("itunes.apple.com" not in presence, "presenceStatus.ts must not leak playing tracks to iTunes API")
    check("AppErrorBoundary" in main_tsx and "unhandledrejection" in main_tsx,
          "main.tsx missing global unhandledrejection handler or ErrorBoundary on NotificationOverlayApp")
    check("auto_lock_minutes" in app_tsx and "javascript|data|vbscript" in app_tsx and "setChatsSnapshot" in app_tsx,
          "App.tsx missing auto_lock_minutes, javascript/data/vbscript click guard, or setChatsSnapshot")
    check("TG_PROXY_URL" in auth_screen and "openExternalUrl" in auth_screen,
          "AuthScreen.tsx missing TG_PROXY_URL or sanitized openExternalUrl")
    check("tg-notif-card-main" in notif_app,
          "NotificationOverlayApp.tsx missing split .tg-notif-card-main button (no nested interactive buttons)")

    # 4. 240 FPS performance, CSS invariants & bug fixes
    check(css.count("backdrop-filter:") == 0, "CSS invariant failed: backdrop-filter found")
    check(css.count("content-visibility:") == 0, "CSS invariant failed: content-visibility found")
    check(css.count("transition: all") == 0, "CSS invariant failed: transition: all found")
    check("contain: layout style paint" in css and "max-width: 960px" in css and "@media (max-width: 1160px)" in css,
          "iosLiquidGlass.css missing containment, 960px message cap, or 1160px responsive drawer")
    check('[data-color-scheme="light"] .tg-notif-card' in css,
          "iosLiquidGlass.css missing light-theme notification card overrides")
    check("document.createElement('canvas')" in sticker_player and "hideOnTransparent" not in sticker_player,
          "StickerPlayer.tsx must use offscreen <canvas> without invalid hideOnTransparent option")
    check("document.createElement('canvas')" in gift_bg,
          "GiftBackdropPattern.tsx must use offscreen <canvas>")
    check("React.memo(VoiceNotePlayerInner)" in voice_player,
          "VoiceNotePlayer.tsx must wrap VoiceNotePlayerInner in React.memo")
    check("ChatHeaderInfoBlock" in chat_view and "ChatComposerBar" in chat_view and "shadow_ban_blocked_users" in chat_view,
          "ChatView.tsx missing isolated subcomponents or shadow_ban_blocked_users")
    check("photoPeerId !== 0" in profile_insp and "React.memo" in profile_insp,
          "ProfileInspector.tsx missing photoPeerId !== 0 fix or React.memo")
    check("usePresenceClock" in left_pane and "1.0.0" in left_pane,
          "IosLeftPane.tsx missing isolated RowAvatarWithPresence or 1.0.0 fallback")
    check("totalCountRef" in story_archive, "StoryArchiveModal.tsx missing totalCountRef stale closure fix")
    check("setTimeout(" in lightbox and "revokeObjectURL" in lightbox,
          "MediaLightbox.tsx missing delayed revokeObjectURL")
    check("useId" in confirm_dlg, "ConfirmDialog.tsx missing unique useId()")

    # 5. Clean staging build script & clean portable zip check
    check("staging" in build_release and "shell=False" in build_release and "TG_API_ID" in build_release,
          "tools/build_release.py must use clean staging dir, shell=False, and TG_API_ID")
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
        print("\nSTEP 38 VERIFICATION: FAIL")
        for err in errors:
            print(" -", err)
        sys.exit(1)

    print("\nSTEP 38 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
