#!/usr/bin/env python3
"""Step 41 verification script: Pre-Release Audit & Remediation (Blocks A-D)."""

import argparse
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def resolve_executable(name: str) -> str:
    resolved = shutil.which(name)
    if resolved:
        return resolved
    if sys.platform == "win32":
        for ext in (".cmd", ".exe", ".bat"):
            cand = shutil.which(f"{name}{ext}")
            if cand:
                return cand
    return name


def run_cmd(cmd: list[str]) -> tuple[int, str]:
    resolved = [resolve_executable(cmd[0]), *cmd[1:]]
    proc = subprocess.run(
        resolved,
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        shell=False,
    )
    return proc.returncode, proc.stdout


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def check(cond: bool, msg: str, errors: list[str]) -> None:
    if not cond:
        errors.append(msg)


def static_checks() -> list[str]:
    errors: list[str] = []

    # Block A: DPAPI, validation, standby start, logout, AuthScreen UX
    cargo_toml = read_text("Cargo.toml")
    check("Win32_Security_Cryptography" in cargo_toml, "Cargo.toml missing Win32_Security_Cryptography", errors)

    config_rs = read_text("crates/tg-daemon/src/config.rs")
    for tok in ("dpapi_protect", "dpapi_unprotect", "credentials.dpapi", "validate_api_credentials"):
        check(tok in config_rs, f"config.rs missing {tok}", errors)

    ipc_rs = read_text("crates/tg-daemon/src/ipc.rs")
    for tok in (
        "/api/auth/logout",
        "/api/storage/stats",
        "/api/storage/clear",
        "/api/security/sessions/others",
        "/api/privacy/web-sessions",
        "/api/security/2fa",
        "/api/security/email/send-code",
        "/api/security/email/verify",
        "/api/privacy/account-ttl",
        "/api/chats/create-group",
        "/api/chats/create-channel",
        "StatusCode::NOT_MODIFIED",
        "header::ETAG",
    ):
        check(tok in ipc_rs, f"ipc.rs missing {tok}", errors)

    srp_rs = read_text("crates/tg-daemon/src/srp.rs")
    check("build_new_password_settings" in srp_rs and "calculate_srp_m1_ga" in srp_rs, "srp.rs incomplete", errors)

    auth_tsx = read_text("apps/tg-ui/src/components/AuthScreen.tsx")
    for tok in ("my.telegram.org", "expires_in_sec", "QRCode.create", "Сменить API-ключи"):
        check(tok in auth_tsx, f"AuthScreen.tsx missing {tok}", errors)

    # Block B: Settings TL parity & removal of dead toggles/passkeys
    settings_tsx = read_text("apps/tg-ui/src/components/SettingsView.tsx")
    check("getStorageStats" in settings_tsx and "clearStorage" in settings_tsx, "SettingsView missing storage API", errors)
    check("apiClient.logout(" in settings_tsx and "handleLogoutAccount" in settings_tsx, "SettingsView missing logout", errors)
    check("update2FaPassword" in settings_tsx and "sendLoginEmailCode" in settings_tsx, "SettingsView missing 2FA/email", errors)
    check("'passkeys'" not in settings_tsx, "SettingsView still contains dead 'passkeys' tab", errors)

    left_pane = read_text("apps/tg-ui/src/components/IosLeftPane.tsx")
    check("createGroup" in left_pane and "createChannel" in left_pane, "IosLeftPane missing real group/channel creation", errors)

    # Block C: ESLint, ErrorBoundary, Lottie pool, Virtualization, Media cache grace
    pkg_json = read_text("apps/tg-ui/package.json")
    check('"lint": "eslint src"' in pkg_json, "package.json missing lint script", errors)
    check((ROOT / "apps/tg-ui/eslint.config.mjs").exists(), "eslint.config.mjs missing", errors)
    check((ROOT / "apps/tg-ui/src/components/PanelErrorBoundary.tsx").exists(), "PanelErrorBoundary.tsx missing", errors)

    app_tsx = read_text("apps/tg-ui/src/App.tsx")
    check("PanelErrorBoundary" in app_tsx, "App.tsx missing PanelErrorBoundary", errors)

    profile_tsx = read_text("apps/tg-ui/src/components/ProfileInspector.tsx")
    check("useVirtualizer" in profile_tsx and "sharedTabItemsRef" in profile_tsx, "ProfileInspector missing useVirtualizer/ref fix", errors)

    sticker_tsx = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    check("MAX_ACTIVE_LOTTIE = 8" in sticker_tsx and "MAX_CACHE_ENTRIES = 10" in sticker_tsx, "StickerPlayer invariants broken", errors)

    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    check("scheduleRevokeObjectUrl" in media_cache and "MAX_OBJECT_URLS = 48" in media_cache, "mediaCache invariants broken", errors)

    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")
    check("backdrop-filter:" not in css and "content-visibility:" not in css and "transition: all" not in css, "CSS forbidden rules found", errors)

    # Block D: Tauri cache containment, ETag, external URL hardening, RAM args, scrubbing personal data
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    for tok in (
        "resolve_cached_file_target_in",
        "validate_external_url",
        "--max-old-space-size=512",
        "if-none-match",
        "ETag",
        "DAEMON_SPAWN_LOCK",
    ):
        check(tok in tauri_lib, f"src-tauri/src/lib.rs missing {tok}", errors)
    check("--lite-mode" not in (tauri_lib.split("WEBVIEW2_BROWSER_ARGS")[1].split(";")[0]), "WEBVIEW2_BROWSER_ARGS must not disable V8 JIT via --lite-mode", errors)

    tauri_conf = read_text("apps/tg-ui/src-tauri/tauri.conf.json")
    check('"identifier": "app.mirage.client"' in tauri_conf, "tauri.conf.json identifier not updated to app.mirage.client", errors)

    # Personal leak check across tracked source/config directories
    for scan_dir in ("crates", "apps/tg-ui/src", "apps/tg-ui/src-tauri/src", "apps/tg-ui/src-tauri/tauri.conf.json"):
        p = ROOT / scan_dir
        files = [p] if p.is_file() else list(p.rglob("*"))
        for f in files:
            if not f.is_file() or f.suffix.lower() in {".png", ".ico", ".jpg", ".webp", ".woff2", ".bin", ".pdb"}:
                continue
            txt = f.read_text(encoding="utf-8", errors="ignore")
            check("c:\\users\\" not in txt.lower(), f"Local Windows user path found in {f.relative_to(ROOT)}", errors)
            api_hash_m = re.search(r"(?:api_hash|TG_API_HASH)\s*[:=]\s*['\"]?[0-9a-fA-F]{32}['\"]?", txt)
            if api_hash_m and "0123456789abcdef" not in api_hash_m.group(0).lower():
                errors.append(f"Hardcoded api_hash found in {f.relative_to(ROOT)}")

    # Portable ZIP check (if built)
    zip_path = ROOT / "dist_release" / "Mirage_Portable.zip"
    if zip_path.exists():
        with zipfile.ZipFile(zip_path, "r") as zf:
            names = [n.replace("\\", "/") for n in zf.namelist()]
            check("Mirage/tg-daemon.exe" in names, "Mirage/tg-daemon.exe missing in ZIP", errors)
            check("Mirage/Mirage.exe" in names, "Mirage/Mirage.exe missing in ZIP", errors)
            for n in names:
                low = n.lower()
                parts = [p for p in low.split("/") if p]
                if "data" in parts or low.endswith((".env", ".db", ".db-wal", ".db-shm", ".session", ".log", ".dpapi", ".tmp", ".bak")):
                    errors.append(f"Forbidden entry inside Mirage_Portable.zip: {n}")

    return errors


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    errors = static_checks()

    if not args.skip_build:
        checks = [
            ("npm run lint", ["npm", "--prefix", "apps/tg-ui", "run", "lint"]),
            ("npm run build", ["npm", "--prefix", "apps/tg-ui", "run", "build"]),
            ("cargo clippy workspace", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
            ("cargo clippy src-tauri", ["cargo", "clippy", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--all-targets", "--", "-D", "warnings"]),
            ("cargo test workspace", ["cargo", "test", "--workspace"]),
            ("cargo test src-tauri", ["cargo", "test", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--lib"]),
        ]
        for label, cmd in checks:
            print(f"[VERIFY] Running {label}...")
            rc, out = run_cmd(cmd)
            if rc != 0:
                errors.append(f"{label} failed (exit {rc}):\n{out[-2000:]}")
            else:
                print(f"[VERIFY] {label}: OK")

    if errors:
        print("\nSTEP 41 VERIFICATION: FAIL")
        for err in errors:
            print(" -", err)
        sys.exit(1)

    print("\nSTEP 41 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
