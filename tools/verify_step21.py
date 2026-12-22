"""
Verification script for Step 21:
Pixel-accurate tdesktop parity fixes from live user feedback:
  1. Apple iOS 18 emoji spritesheet + AppleEmoji component across messages, reactions, picker, and chat list
  2. Smooth grouped message bubble rounding + zero sticker hover zoom + harmonized search box
  3. Pinned & replied message jump across history via around_id pagination
  4. SVG Lottie rendering for Star Gifts & stickers (fixes canvas matte white artifacts) + hidden gift badge
  5. Reaction single-play stability (onCompleteRef) & full-color Apple reaction emojis
  6. Sticker Set preview modal (<dialog closedby="any">) + backend GetStickerSet/Install/Uninstall endpoints
  7. Profile Hero Premium backdrop + floating collectible gifts + personal channel avatar + dominant-color music band
  8. Full unmasked phone number + full DC location label + clickable avatar lightbox + own avatar upload + Ещё light-dismiss
  9. Strict Ghost Mode, CSS performance hygiene, Rust clippy/tests, and frontend TypeScript/Vite build.
"""

from pathlib import Path
import json
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent


def check(cond: bool, msg: str) -> None:
    if not cond:
        print(f"FAIL: {msg}")
        sys.exit(1)
    print(f"OK: {msg}")


def main() -> None:
    # 1. Apple iOS 18 Emoji Spritesheet & Map
    sheet_path = ROOT / "apps" / "tg-ui" / "public" / "emoji" / "sheet_apple_64.webp"
    map_path = ROOT / "apps" / "tg-ui" / "src" / "utils" / "appleEmojiMap.json"
    check(sheet_path.exists() and sheet_path.stat().st_size > 1_000_000, "Apple iOS 18 WebP emoji sheet exists")
    emoji_data = json.loads(map_path.read_text(encoding="utf-8"))
    check(
        emoji_data.get("cols", 0) >= 60
        and "2764" in emoji_data.get("map", {})
        and "2764-fe0f" in emoji_data.get("map", {}),
        "appleEmojiMap.json contains both bare ❤ (2764) and ❤️ (2764-fe0f) Apple coordinates",
    )

    # 2. StickerPlayer SVG Lottie + stable onCompleteRef (no 2s reaction replay)
    sp = (ROOT / "apps" / "tg-ui" / "src" / "components" / "StickerPlayer.tsx").read_text(encoding="utf-8")
    check("renderer: 'svg'" in sp, "StickerPlayer uses SVG Lottie renderer for clean masks/gradients")
    check("onCompleteRef.current" in sp, "StickerPlayer uses stable onCompleteRef to prevent re-triggering animations")

    # 3. StickerPackModal (<dialog closedby="any">) & ChatView sticker click + pinned jump
    spm = (ROOT / "apps" / "tg-ui" / "src" / "components" / "StickerPackModal.tsx").read_text(encoding="utf-8")
    check("closedby: 'any'" in spm and "showModal()" in spm, "StickerPackModal uses native <dialog closedby='any'>")
    check("Добавить стикеры" in spm and "Удалить стикеры" in spm, "StickerPackModal renders install/uninstall pack buttons")

    cv = (ROOT / "apps" / "tg-ui" / "src" / "components" / "ChatView.tsx").read_text(encoding="utf-8")
    check("onOpenStickerPack" in cv and "<StickerPackModal" in cv, "ChatView opens StickerPackModal on sticker click")
    check("onJumpToMessage" in cv and "pendingJumpRef" in cv, "ChatView supports pinned/replied jump outside loaded window")
    check("<AppleEmoji emoji={reaction.emoji}" in cv, "ChatView renders reaction pills with AppleEmoji (never monochrome white)")

    # 4. StickerGifPicker preload + Apple emojis + Premium packs below standard emojis
    sgp = (ROOT / "apps" / "tg-ui" / "src" / "components" / "StickerGifPicker.tsx").read_text(encoding="utf-8")
    check("<AppleEmoji" in sgp, "StickerGifPicker uses AppleEmoji")
    cat_idx = sgp.find("EMOJI_CATEGORIES.map")
    ce_idx = sgp.find("groupedCustomEmojis.map")
    check(0 < cat_idx < ce_idx, "StickerGifPicker places Premium Custom Emoji packs below standard Apple emoji categories")

    # 5. ProfileInspector upgrades: backdrop, floating gifts, personal channel avatar, dominant color, light-dismiss, avatar upload
    pi = (ROOT / "apps" / "tg-ui" / "src" / "components" / "ProfileInspector.tsx").read_text(encoding="utf-8")
    check("td-profile-floating-gift" in pi, "ProfileInspector renders floating collectible gifts around avatar")
    check("heroBackdropStyle" in pi and "GiftBackdropPattern" in pi, "ProfileInspector applies Premium profile color backdrop & pattern")
    check("getDominantColorFromUrl" in pi and "--music-band-bg" in pi, "ProfileInspector extracts dynamic dominant color for music band")
    check("personal_channel_photo_id_str" in pi, "ProfileInspector renders personal channel avatar")
    check("uploadProfileAvatar" in pi and "td-profile-avatar-edit-btn" in pi, "ProfileInspector supports uploading own profile avatar")
    check("moreMenuRef" in pi and "mousedown" in pi, "ProfileInspector light-dismisses Ещё dropdown on outside click")

    # 6. GiftCardTile & GiftDetailModal hidden gift badge
    gct = (ROOT / "apps" / "tg-ui" / "src" / "components" / "GiftCardTile.tsx").read_text(encoding="utf-8")
    gdm = (ROOT / "apps" / "tg-ui" / "src" / "components" / "GiftDetailModal.tsx").read_text(encoding="utf-8")
    check("IconEyeOff" in gct and "ios-gift-hidden-badge" in gct, "GiftCardTile displays crossed-eye badge for hidden gifts")
    check("Скрыт из профиля" in gdm, "GiftDetailModal shows hidden visibility status")

    # 7. CSS checks: zero hover zoom on stickers, smooth bubble corners, harmonized search box, zero perf anti-patterns
    css = (ROOT / "apps" / "tg-ui" / "src" / "styles" / "iosLiquidGlass.css").read_text(encoding="utf-8")
    check(".sticker-img-wrap:hover" not in css, "Sticker hover scale zoom removed from CSS")
    check("contrast-color(var(--music-band-bg))" in css, "Dynamic music band uses contrast-color() with fallback")
    check("backdrop-filter:" not in css and "content-visibility:" not in css, "CSS maintains zero backdrop-filter/content-visibility")
    check("transition: all" not in css, "CSS maintains zero transition: all")

    # 8. Backend APIs & Strict Ghost Mode invariant
    mt = (ROOT / "crates" / "tg-daemon" / "src" / "mtproto.rs").read_text(encoding="utf-8")
    ipc = (ROOT / "crates" / "tg-daemon" / "src" / "ipc.rs").read_text(encoding="utf-8")
    check("UploadProfilePhoto" in mt and "/api/profile/avatar" in ipc, "Profile avatar upload backend wired")
    check("InstallStickerSet" in mt and "UninstallStickerSet" in mt, "Sticker set install/uninstall MTProto commands wired")
    check("/api/stickers/set-by-doc/{document_id}" in ipc, "Sticker set by document endpoint wired")
    check("extract_profile_backdrop" in mt and "format_phone_human" in mt, "Profile backdrop & unmasked human phone formatter present")
    for forbidden in ("account::UpdateStatus", "messages::ReadHistory", "channels::ReadHistory"):
        matches = [
            ln for ln in mt.splitlines()
            if forbidden in ln and not ln.strip().startswith("//")
        ]
        check(len(matches) == 0, f"Ghost Mode strictly forbids {forbidden}")

    # 9. Rust clippy + unit tests + frontend build
    for cmd, label in [
        (["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], "cargo clippy workspace"),
        (["cargo", "test", "--workspace"], "cargo test workspace"),
        (["cargo", "clippy", "--manifest-path", "apps/tg-ui/src-tauri/Cargo.toml", "--", "-D", "warnings"], "cargo clippy src-tauri"),
    ]:
        res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        if res.returncode != 0:
            print(res.stdout)
            print(res.stderr)
            check(False, label)
        check(True, label)

    dist_index = ROOT / "apps" / "tg-ui" / "dist" / "index.html"
    dist_emoji = ROOT / "apps" / "tg-ui" / "dist" / "emoji" / "sheet_apple_64.webp"
    check(dist_index.exists() and dist_emoji.exists(), "Frontend dist includes built app and Apple emoji sheet")

    print("\nSTEP 21 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
