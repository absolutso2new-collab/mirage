#!/usr/bin/env python3
"""
Mirage: Asset Processor
Processes raw assets from assets_raw/ into:
1. Tauri application icons (apps/tg-ui/src-tauri/icons/)
2. Windows daemon system tray icon (crates/tg-daemon/assets/tray_icon_32.rgba)
3. UI glass icons (my_icons/) with transparent background and soft feathering
"""

import os
import sys
from collections import deque
from PIL import Image, ImageFilter
import numpy as np

BASE_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS_RAW_DIR = os.path.join(BASE_DIR, "assets_raw")
TAURI_ICONS_DIR = os.path.join(BASE_DIR, "apps", "tg-ui", "src-tauri", "icons")
DAEMON_ASSETS_DIR = os.path.join(BASE_DIR, "crates", "tg-daemon", "assets")
MY_ICONS_DIR = os.path.join(BASE_DIR, "my_icons")


def find_file_by_pattern(pattern: str) -> str:
    if not os.path.isdir(ASSETS_RAW_DIR):
        raise FileNotFoundError(f"assets_raw directory not found at {ASSETS_RAW_DIR}")
    for fname in os.listdir(ASSETS_RAW_DIR):
        if pattern.lower() in fname.lower():
            return os.path.join(ASSETS_RAW_DIR, fname)
    raise FileNotFoundError(f"Could not find asset matching pattern '{pattern}' in {ASSETS_RAW_DIR}")


def process_main_app_icon():
    print("[1/2] Processing main app icon...")
    icon_path = None
    for pat in ["photoroom", "jthhij"]:
        try:
            icon_path = find_file_by_pattern(pat)
            break
        except FileNotFoundError:
            pass
    if not icon_path:
        raise FileNotFoundError("Could not find main app icon in assets_raw/")

    im = Image.open(icon_path).convert("RGBA")
    arr = np.array(im)
    alpha = arr[:, :, 3]

    # Non-transparent bounding box with threshold 5 to remove stray alpha noise
    y_idx, x_idx = np.where(alpha > 5)
    if len(y_idx) == 0:
        raise ValueError("Main app icon has no non-transparent pixels")

    x1, x2 = int(x_idx.min()), int(x_idx.max())
    y1, y2 = int(y_idx.min()), int(y_idx.max())
    w = x2 - x1 + 1
    h = y2 - y1 + 1

    # Equalize to square aspect ratio centered
    max_dim = max(w, h)
    cx = (x1 + x2) / 2.0
    cy = (y1 + y2) / 2.0

    # 4% uniform padding around bounding box
    pad = max_dim * 0.04
    total_dim = max_dim + 2 * pad

    crop_x1 = int(round(cx - total_dim / 2.0))
    crop_y1 = int(round(cy - total_dim / 2.0))
    crop_x2 = int(round(cx + total_dim / 2.0))
    crop_y2 = int(round(cy + total_dim / 2.0))

    # Crop with canvas boundary check
    cropped = Image.new("RGBA", (crop_x2 - crop_x1, crop_y2 - crop_y1), (0, 0, 0, 0))
    src_x1 = max(0, crop_x1)
    src_y1 = max(0, crop_y1)
    src_x2 = min(im.width, crop_x2)
    src_y2 = min(im.height, crop_y2)

    region = im.crop((src_x1, src_y1, src_x2, src_y2))
    dest_x = src_x1 - crop_x1
    dest_y = src_y1 - crop_y1
    cropped.paste(region, (dest_x, dest_y))

    os.makedirs(TAURI_ICONS_DIR, exist_ok=True)
    os.makedirs(DAEMON_ASSETS_DIR, exist_ok=True)

    # 1. 32x32.png
    im_32 = cropped.resize((32, 32), Image.Resampling.LANCZOS)
    im_32.save(os.path.join(TAURI_ICONS_DIR, "32x32.png"))

    # 2. 128x128.png
    im_128 = cropped.resize((128, 128), Image.Resampling.LANCZOS)
    im_128.save(os.path.join(TAURI_ICONS_DIR, "128x128.png"))

    # 3. 128x128@2x.png (256x256)
    im_256 = cropped.resize((256, 256), Image.Resampling.LANCZOS)
    im_256.save(os.path.join(TAURI_ICONS_DIR, "128x128@2x.png"))

    # 4. icon.png (512x512)
    im_512 = cropped.resize((512, 512), Image.Resampling.LANCZOS)
    im_512.save(os.path.join(TAURI_ICONS_DIR, "icon.png"))

    # 5. multi-size icon.ico
    cropped.save(
        os.path.join(TAURI_ICONS_DIR, "icon.ico"),
        format="ICO",
        sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    # 6. Windows daemon system tray RGBA 32x32
    tray_rgba_path = os.path.join(DAEMON_ASSETS_DIR, "tray_icon_32.rgba")
    with open(tray_rgba_path, "wb") as f:
        f.write(im_32.tobytes("raw", "RGBA"))

    print(f"  Saved Tauri icons to {TAURI_ICONS_DIR}")
    print(f"  Saved daemon tray icon to {tray_rgba_path} ({os.path.getsize(tray_rgba_path)} bytes)")


def remove_dark_background_cell(cell_img: Image.Image) -> Image.Image:
    """
    Removes dark background from a glass icon cell using floodfill from outer borders
    with soft alpha feathering preserving cyan/blue glass glows.
    """
    arr = np.array(cell_img.convert("RGBA"))
    rgb = arr[:, :, :3]
    h, w, _ = arr.shape

    # Estimate border background color
    border_pixels = np.concatenate([rgb[0, :], rgb[-1, :], rgb[:, 0], rgb[:, -1]])
    bg_mean = border_pixels.mean(axis=0)

    # Distance to background
    dist = np.linalg.norm(rgb.astype(float) - bg_mean, axis=2)

    # BFS floodfill from outer borders
    visited = np.zeros((h, w), dtype=bool)
    q = deque()
    # High threshold to guarantee complete outer background capture without leaking inside solid icon core
    flood_thresh = 32.0

    for y in range(h):
        for x in [0, w - 1]:
            if dist[y, x] < flood_thresh and not visited[y, x]:
                visited[y, x] = True
                q.append((y, x))
    for x in range(w):
        for y in [0, h - 1]:
            if dist[y, x] < flood_thresh and not visited[y, x]:
                visited[y, x] = True
                q.append((y, x))

    while q:
        cy, cx = q.popleft()
        for dy, dx in [(-1, 0), (1, 0), (0, -1), (0, 1)]:
            ny, nx = cy + dy, cx + dx
            if 0 <= ny < h and 0 <= nx < w and not visited[ny, nx]:
                if dist[ny, nx] < flood_thresh:
                    visited[ny, nx] = True
                    q.append((ny, nx))

    # Compute soft alpha for visited background pixels
    # For unvisited pixels (the icon core), alpha remains 255.
    # For visited pixels, we allow soft transition near border (dist between 16 and 32)
    alpha_out = np.full((h, w), 255, dtype=np.uint8)
    for y in range(h):
        for x in range(w):
            if visited[y, x]:
                d = dist[y, x]
                if d <= 16.0:
                    alpha_out[y, x] = 0
                else:
                    # Soft feathering ramp between 16 and 32
                    alpha_val = int(((d - 16.0) / 16.0) * 255.0)
                    alpha_out[y, x] = min(255, max(0, alpha_val))

    arr[:, :, 3] = alpha_out
    result = Image.fromarray(arr, mode="RGBA")
    return result


def process_ui_icons():
    print("[2/2] Processing UI icons sheet...")
    sheet_path = find_file_by_pattern("bvka")
    sheet_im = Image.open(sheet_path).convert("RGBA")
    sw, sh = sheet_im.size

    row_h = sh // 3
    col_w = sw / 5.0

    icon_names = [
        ["send", "ghost", "trash", "search", "settings"],
        ["edit", "media", "ram", "shield", "close"],
    ]

    os.makedirs(MY_ICONS_DIR, exist_ok=True)
    created_count = 0

    for r in range(2):
        for c in range(5):
            name = icon_names[r][c]
            x1 = int(round(c * col_w))
            x2 = int(round((c + 1) * col_w))
            y1 = r * row_h
            y2 = (r + 1) * row_h

            cell = sheet_im.crop((x1, y1, x2, y2))
            clean_cell = remove_dark_background_cell(cell)

            # Find bounding box of icon
            clean_arr = np.array(clean_cell)
            alpha = clean_arr[:, :, 3]
            y_idx, x_idx = np.where(alpha > 15)

            if len(y_idx) == 0:
                print(f"  Warning: icon {name} is empty!")
                icon_cropped = clean_cell
            else:
                bx1, bx2 = int(x_idx.min()), int(x_idx.max())
                by1, by2 = int(y_idx.min()), int(y_idx.max())
                icon_cropped = clean_cell.crop((bx1, by1, bx2 + 1, by2 + 1))

            # Target canvas: 128x128 with 10% padding (inner 102x102)
            target_canvas_size = 128
            max_inner_size = int(round(target_canvas_size * 0.80))  # 102px
            iw, ih = icon_cropped.size
            scale = min(max_inner_size / iw, max_inner_size / ih)
            nw = max(1, int(round(iw * scale)))
            nh = max(1, int(round(ih * scale)))

            resized_icon = icon_cropped.resize((nw, nh), Image.Resampling.LANCZOS)

            canvas = Image.new("RGBA", (target_canvas_size, target_canvas_size), (0, 0, 0, 0))
            px = (target_canvas_size - nw) // 2
            py = (target_canvas_size - nh) // 2
            canvas.paste(resized_icon, (px, py), resized_icon)

            out_file = os.path.join(MY_ICONS_DIR, f"{name}.png")
            canvas.save(out_file)
            created_count += 1
            print(f"  Saved {name}.png ({nw}x{nh} centered in 128x128)")

    print(f"  Successfully processed {created_count} UI icons in {MY_ICONS_DIR}")


def main():
    print("=== Mirage Asset Processing ===")
    process_main_app_icon()
    process_ui_icons()
    print("=== All assets processed successfully! ===")


if __name__ == "__main__":
    main()
