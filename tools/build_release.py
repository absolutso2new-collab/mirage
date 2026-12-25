#!/usr/bin/env python3
"""
Mirage Portable Release Builder (v1.0.1)
Compiles release binaries for tg-daemon and tg-ui (Mirage.exe),
assembles isolated staging directory, updates dist_release/Mirage/ (preserving data/.env),
and produces clean dist_release/Mirage_Portable.zip.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path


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


def run_cmd(cmd: list[str], cwd: Path | None = None, env: dict[str, str] | None = None) -> None:
    resolved_cmd = [resolve_executable(cmd[0]), *cmd[1:]]
    cmd_str = " ".join(resolved_cmd)
    print(f"[BUILD] Running: {cmd_str} (in {cwd or '.'})")
    res = subprocess.run(resolved_cmd, cwd=str(cwd) if cwd else None, env=env, shell=False)
    if res.returncode != 0:
        print(f"[ERROR] Command failed with exit code {res.returncode}: {cmd_str}")
        sys.exit(res.returncode)


def build_sanitized_cargo_env(root_dir: Path) -> dict[str, str]:
    env = os.environ.copy()
    existing_encoded = env.pop("CARGO_ENCODED_RUSTFLAGS", "")
    existing_rustflags = env.pop("RUSTFLAGS", "")

    flags: list[str] = []
    if existing_encoded:
        flags.extend(f for f in existing_encoded.split("\x1f") if f)
    elif existing_rustflags:
        flags.extend(f for f in existing_rustflags.split() if f)

    def add_remap_variants(path_val: Path, target: str) -> None:
        raw_variants: list[str] = []
        for candidate in (path_val, path_val.resolve()):
            s_win = str(candidate).rstrip("\\/")
            s_posix = candidate.as_posix().rstrip("/")
            for base in (s_win, s_posix):
                raw_variants.append(base)
                if len(base) >= 2 and base[1] == ":":
                    raw_variants.append(base[0].lower() + base[1:])
                    raw_variants.append(base[0].upper() + base[1:])
        seen_local: set[str] = set()
        for v in raw_variants:
            if v and v not in seen_local:
                seen_local.add(v)
                flags.append(f"--remap-path-prefix={v}={target}")

    cargo_home = Path(env.get("CARGO_HOME") or (Path.home() / ".cargo"))
    rustup_home = Path(env.get("RUSTUP_HOME") or (Path.home() / ".rustup"))
    add_remap_variants(Path.home(), "/user")
    add_remap_variants(cargo_home, "/cargo")
    add_remap_variants(rustup_home, "/rustup")
    add_remap_variants(root_dir, "/src")

    # Deduplicate while preserving order
    deduped: list[str] = []
    seen: set[str] = set()
    for f in flags:
        if f not in seen:
            seen.add(f)
            deduped.append(f)

    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(deduped)
    return env


def populate_bundle_dir(
    target_dir: Path,
    daemon_release_exe: Path,
    tauri_release_exe: Path | None,
    icons_src: Path,
    env_example_src: Path,
    root_dir: Path,
) -> None:
    target_dir.mkdir(parents=True, exist_ok=True)

    dest_daemon = target_dir / "tg-daemon.exe"
    shutil.copy2(daemon_release_exe, dest_daemon)
    daemon_size_mb = dest_daemon.stat().st_size / (1024 * 1024)
    print(f" -> Installed tg-daemon.exe in {target_dir.name}: {daemon_size_mb:.2f} MB")

    if tauri_release_exe and tauri_release_exe.exists():
        dest_ui = target_dir / "Mirage.exe"
        shutil.copy2(tauri_release_exe, dest_ui)
        ui_size_mb = dest_ui.stat().st_size / (1024 * 1024)
        print(f" -> Installed Mirage.exe in {target_dir.name}: {ui_size_mb:.2f} MB")
    else:
        print(f" -> Mirage.exe skipped in {target_dir.name} (--skip-tauri-build)")

    if icons_src.exists() and icons_src.is_dir():
        icons_dest = target_dir / "my_icons"
        icons_dest.mkdir(parents=True, exist_ok=True)
        count = 0
        for png in sorted(icons_src.glob("*.png")):
            shutil.copy2(png, icons_dest / png.name)
            count += 1
        print(f" -> Installed my_icons/ in {target_dir.name}: {count} icons copied")

    env_dest = target_dir / ".env.example"
    if env_example_src.exists():
        shutil.copy2(env_example_src, env_dest)
    else:
        env_dest.write_text(
            "# Obtain TG_API_ID and TG_API_HASH at https://my.telegram.org\n"
            "TG_API_ID=your_api_id\n"
            "TG_API_HASH=your_api_hash\n"
            "TG_PROXY_URL=\n"
            "MIRAGE_DATA_DIR=data/\n",
            encoding="utf-8",
        )

    for doc_name in ("README.md", "LICENSE"):
        doc_src = root_dir / doc_name
        if doc_src.exists():
            shutil.copy2(doc_src, target_dir / doc_name)

    readme_dest = target_dir / "README_LAUNCH.txt"
    readme_content = (
        "=====================================================\n"
        "  MIRAGE v1.0.1 — Telegram Desktop & Background Daemon\n"
        "  Native Rust MTProto | Ghost Mode | Offline RNNoise\n"
        "=====================================================\n\n"
        "HOW TO LAUNCH:\n\n"
        "1. First launch (GUI Sign-In built in):\n"
        "   - Double-click Mirage.exe.\n"
        "   - Open Settings inside the Sign-In card to enter your TG_API_ID / TG_API_HASH\n"
        "     (from https://my.telegram.org) and optional TG_PROXY_URL, OR scan the QR code\n"
        "     / enter your phone number + 2FA cloud password directly in Mirage.\n"
        "   - (Optional CLI setup: copy .env.example to data/.env and run 'tg-daemon.exe auth')\n\n"
        "2. Regular launch:\n"
        "   - Double-click Mirage.exe to open the Mirage Desktop UI.\n"
        "   - Mirage automatically starts tg-daemon.exe in the background tray and saves\n"
        "     sessions/media locally inside the ./data folder.\n\n"
        "FEATURES:\n"
        " - Ghost Mode & Spy Mode: read without receipts, keep deleted messages and edit history.\n"
        " - Full Telegram Privacy, Security, Language & Translation, Send Gifts, Triple Name Colors.\n"
        " - Pure Rust RNNoise offline neural noise suppression for microphone and voice messages.\n"
    )
    readme_dest.write_text(readme_content, encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="Mirage Portable Release Builder")
    parser.add_argument(
        "--skip-tauri-build",
        action="store_true",
        help="Skip tauri frontend/app build (for testing packaging)",
    )
    args = parser.parse_args()

    root_dir = Path(__file__).resolve().parent.parent
    dist_dir = root_dir / "dist_release" / "Mirage"
    staging_dir = root_dir / "dist_release" / "staging" / "Mirage"

    build_env = build_sanitized_cargo_env(root_dir)

    print("[BUILD] Step 1: Building tg-daemon in release mode...")
    run_cmd(["cargo", "build", "--release", "-p", "tg-daemon"], cwd=root_dir, env=build_env)

    daemon_release_exe = root_dir / "target" / "release" / "tg-daemon.exe"
    if not daemon_release_exe.exists():
        print(f"[ERROR] tg-daemon.exe not found at {daemon_release_exe}")
        sys.exit(1)

    tauri_app_dir = root_dir / "apps" / "tg-ui"
    tauri_exe_candidates = [
        tauri_app_dir / "src-tauri" / "target" / "release" / "tg-ui.exe",
        tauri_app_dir / "src-tauri" / "target" / "release" / "Mirage.exe",
        root_dir / "target" / "release" / "tg-ui.exe",
        root_dir / "target" / "release" / "Mirage.exe",
    ]

    if not args.skip_tauri_build:
        # tauri.conf.json already runs `npm run build` via build.beforeBuildCommand,
        # avoiding a redundant double Vite compilation.
        print("[BUILD] Step 2: Building frontend + Tauri release executable (--no-bundle)...")
        run_cmd(["npx", "--no-install", "tauri", "build", "--no-bundle"], cwd=tauri_app_dir, env=build_env)
    else:
        print("[BUILD] Skipping Tauri build as requested by --skip-tauri-build")

    tauri_release_exe = None
    for cand in tauri_exe_candidates:
        if cand.exists():
            tauri_release_exe = cand
            break

    if not tauri_release_exe and not args.skip_tauri_build:
        print("[ERROR] Built Tauri UI executable not found in release directories.")
        sys.exit(1)

    print(f"[BUILD] Step 3: Assembling portable release in {dist_dir} and clean staging...")
    for proc_name in ("tg-daemon.exe", "Mirage.exe", "tg-ui.exe"):
        try:
            subprocess.run(
                [resolve_executable("taskkill"), "/F", "/IM", proc_name],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                shell=False,
            )
        except Exception:
            pass

    icons_src = root_dir / "my_icons"
    env_example_src = root_dir / ".env.example"

    # Update live dist_release/Mirage without deleting user's existing .env or data/
    populate_bundle_dir(
        dist_dir,
        daemon_release_exe,
        tauri_release_exe,
        icons_src,
        env_example_src,
        root_dir,
    )

    # Assemble completely clean isolated staging directory for Mirage_Portable.zip
    if staging_dir.parent.exists():
        shutil.rmtree(staging_dir.parent)
    populate_bundle_dir(
        staging_dir,
        daemon_release_exe,
        tauri_release_exe,
        icons_src,
        env_example_src,
        root_dir,
    )

    zip_path = root_dir / "dist_release" / "Mirage_Portable.zip"
    if zip_path.exists():
        zip_path.unlink()

    forbidden_names = {
        ".env",
        "accounts.json",
        "accounts.json.corrupt",
        "credentials.dpapi",
        "mirage_ipc.json",
        "mirage.lock",
        "crash.log",
        "mirage_ui_diag.log",
    }
    forbidden_dirs = {"data", "cache", "media_vault", "wallpapers", "sounds", "accounts"}
    forbidden_exts = {
        ".db",
        ".db-wal",
        ".db-shm",
        ".session",
        ".log",
        ".dpapi",
        ".tmp",
        ".bak",
    }

    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for item in sorted(staging_dir.rglob("*")):
            if item.is_dir():
                continue
            rel = item.relative_to(staging_dir)
            rel_parts_lower = {p.lower() for p in rel.parts[:-1]}
            name_lower = item.name.lower()
            suffix_lower = item.suffix.lower()
            if (
                bool(rel_parts_lower & forbidden_dirs)
                or name_lower in forbidden_names
                or suffix_lower in forbidden_exts
                or ".session" in name_lower
                or name_lower.endswith(".db-wal")
                or name_lower.endswith(".db-shm")
            ):
                continue
            zf.write(item, arcname=str(Path("Mirage") / rel))

    verify_portable_zip(zip_path, args.skip_tauri_build, forbidden_names, forbidden_exts)

    # Optional Step 4: Build clean Windows Installer (Mirage_Setup_1.0.1.exe) via Inno Setup 6
    iss_script = root_dir / "tools" / "mirage_installer.iss"
    iscc_candidates = [
        shutil.which("iscc"),
        r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        r"C:\Program Files\Inno Setup 6\ISCC.exe",
        str(Path.home() / "AppData" / "Local" / "Programs" / "Inno Setup 6" / "ISCC.exe"),
    ]
    iscc_exe = next((p for p in iscc_candidates if p and Path(p).is_file()), None)
    if not args.skip_tauri_build and iss_script.is_file() and iscc_exe:
        print("\n[BUILD] Step 4: Building Windows installer via Inno Setup 6...")
        run_cmd(
            [
                iscc_exe,
                f"/DStagingDir={staging_dir}",
                f"/DOutputDir={root_dir / 'dist_release'}",
                str(iss_script),
            ],
            cwd=root_dir,
        )
        setup_exe = root_dir / "dist_release" / "Mirage_Setup_1.0.1.exe"
        if setup_exe.is_file():
            setup_mb = setup_exe.stat().st_size / (1024 * 1024)
            print(f" -> Built clean Windows installer: {setup_exe.name} ({setup_mb:.2f} MB)")

    shutil.rmtree(staging_dir.parent, ignore_errors=True)
    zip_mb = zip_path.stat().st_size / (1024 * 1024)
    print(f" -> Packaged clean portable archive: {zip_path.name} ({zip_mb:.2f} MB)")
    print("\n[SUCCESS] Release artifacts assembled cleanly in dist_release/!")


def verify_portable_zip(
    zip_path: Path,
    skip_tauri_build: bool,
    forbidden_names: set[str],
    forbidden_exts: set[str],
) -> None:
    if not zip_path.exists():
        print(f"[ERROR] Portable ZIP missing at {zip_path}")
        sys.exit(1)

    leak_markers = ("c:\\users\\", "c:/users/", "app.mirage.dev")
    secret_rxs = (
        ("api_hash_literal", re.compile(r"(?:api_hash|TG_API_HASH)\s*[:=]\s*['\"]?[0-9a-fA-F]{32}['\"]?")),
        ("bot_token", re.compile(r"\b\d{8,10}:[A-Za-z0-9_-]{35}\b")),
    )
    binary_leak_needles: list[tuple[str, bytes]] = [
        ("c:\\users\\", b"c:\\users\\"),
        ("c:/users/", b"c:/users/"),
    ]
    current_username = (os.environ.get("USERNAME") or "").strip()
    if len(current_username) >= 4:
        binary_leak_needles.append((f"USERNAME({len(current_username)} chars)", current_username.lower().encode("utf-8")))
    repo_name = zip_path.resolve().parent.parent.name.strip().lower()
    if len(repo_name) >= 5 and repo_name != "mirage":
        binary_leak_needles.append((f"REPO_DIR({repo_name})", repo_name.encode("utf-8")))

    env_secret_values: list[tuple[str, bytes]] = []
    for env_path in (
        zip_path.resolve().parent.parent / ".env",
        zip_path.resolve().parent.parent / "data" / ".env",
    ):
        if env_path.is_file():
            for line in env_path.read_text(encoding="utf-8", errors="ignore").splitlines():
                line = line.strip()
                if "=" in line and not line.startswith("#"):
                    k, v = line.split("=", 1)
                    v = v.strip().strip('"').strip("'")
                    if len(v) >= 6:
                        env_secret_values.append((f"ENV_{k.strip()}", v.encode("utf-8")))

    text_exts = {".txt", ".md", ".json", ".toml", ".yml", ".yaml", ".example", ""}
    found_daemon = False
    found_ui = False

    with zipfile.ZipFile(zip_path, "r") as zf:
        for info in zf.infolist():
            norm = info.filename.replace("\\", "/")
            parts = [p.lower() for p in norm.split("/") if p]
            fname = parts[-1] if parts else ""
            forbidden_dirs = {"data", "cache", "media_vault", "wallpapers", "sounds", "accounts"}
            if bool(set(parts[:-1]) & forbidden_dirs) or fname in forbidden_names or ".session" in fname or any(fname.endswith(ext) for ext in forbidden_exts):
                print(f"[ERROR] Forbidden artifact inside Portable ZIP: {norm}")
                sys.exit(1)
            if norm == "Mirage/tg-daemon.exe":
                found_daemon = True
            if norm == "Mirage/Mirage.exe":
                found_ui = True
            if info.is_dir():
                continue

            raw = zf.read(info)
            raw_lower = raw.lower()
            for label, needle in binary_leak_needles:
                if needle in raw_lower:
                    print(f"[ERROR] Personal path/user leak ({label}) found inside ZIP entry {norm}")
                    sys.exit(1)
            for label, sec in env_secret_values:
                if sec in raw:
                    print(f"[ERROR] Local .env secret ({label}) found inside ZIP entry {norm}")
                    sys.exit(1)

            suffix = Path(fname).suffix.lower()
            if (suffix in text_exts or fname == ".env.example") and len(raw) <= 2 * 1024 * 1024:
                txt_orig = raw.decode("utf-8", errors="ignore")
                txt = txt_orig.lower()
                for marker in leak_markers:
                    if marker in txt:
                        print(f"[ERROR] Personal leak marker '{marker}' found inside ZIP entry {norm}")
                        sys.exit(1)
                for label, rx in secret_rxs:
                    m = rx.search(txt_orig)
                    if m and "0123456789abcdef" not in m.group(0).lower():
                        print(f"[ERROR] Secret pattern '{label}' found inside ZIP entry {norm}")
                        sys.exit(1)

    if not found_daemon:
        print("[ERROR] Mirage/tg-daemon.exe missing from Portable ZIP")
        sys.exit(1)
    if not skip_tauri_build and not found_ui:
        print("[ERROR] Mirage/Mirage.exe missing from Portable ZIP")
        sys.exit(1)
    print(" -> Verified Portable ZIP integrity & privacy (0 leaks, clean bundle)")


if __name__ == "__main__":
    main()
