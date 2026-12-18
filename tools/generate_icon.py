"""Generate the StreamDeck v2 master app icon (1024x1024 RGBA PNG).

Run with any Python 3 + Pillow:
    python tools/generate_icon.py
Then regenerate the Tauri/Android icon sets:
    cd apps/client && npm run tauri icon ../../assets/icon.png
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

SIZE = 1024
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets" / "icon.png"


def rounded_rect(draw: ImageDraw.ImageDraw, box: tuple[int, int, int, int], radius: int, fill):
    draw.rounded_rectangle(box, radius=radius, fill=fill)


def main() -> None:
    img = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # Outer rounded square with a deep navy vertical gradient.
    margin = 44
    radius = 208
    rounded_rect(draw, (margin, margin, SIZE - margin, SIZE - margin), radius, (9, 14, 30, 255))

    # Subtle inner border.
    border = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    border_draw = ImageDraw.Draw(border)
    border_draw.rounded_rectangle(
        (margin + 12, margin + 12, SIZE - margin - 12, SIZE - margin - 12),
        radius=radius - 10,
        outline=(56, 189, 248, 110),
        width=6,
    )
    img.alpha_composite(border)

    # Soft radial glow in the upper-right.
    glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    glow_draw = ImageDraw.Draw(glow)
    for step in range(18, 0, -1):
        alpha = int(3 + (18 - step) * 1.6)
        r = 250 + step * 22
        glow_draw.ellipse(
            (SIZE - 350 - r, 260 - r, SIZE - 350 + r, 260 + r),
            fill=(56, 189, 248, alpha),
        )
    glow = glow.filter(ImageFilter.GaussianBlur(60))
    img.alpha_composite(glow)

    # 3x4 key grid: 4 columns x 3 rows, with one illuminated "active" key.
    cols, rows = 4, 3
    grid_left, grid_right = 176, SIZE - 176
    grid_top, grid_bottom = 236, SIZE - 236
    gap = 34
    key_w = (grid_right - grid_left - gap * (cols - 1)) // cols
    key_h = (grid_bottom - grid_top - gap * (rows - 1)) // rows
    key_radius = 42

    active = (2, 1)  # column, row (zero-based)
    for row in range(rows):
        for col in range(cols):
            x0 = grid_left + col * (key_w + gap)
            y0 = grid_top + row * (key_h + gap)
            x1 = x0 + key_w
            y1 = y0 + key_h

            if (col, row) == active:
                # Glow behind the active key.
                halo = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
                halo_draw = ImageDraw.Draw(halo)
                for spread, alpha in ((26, 60), (16, 90), (8, 130)):
                    halo_draw.rounded_rectangle(
                        (x0 - spread, y0 - spread, x1 + spread, y1 + spread),
                        radius=key_radius + spread,
                        fill=(56, 189, 248, alpha),
                    )
                halo = halo.filter(ImageFilter.GaussianBlur(18))
                img.alpha_composite(halo)
                rounded_rect(draw, (x0, y0, x1, y1), key_radius, (56, 189, 248, 255))
                # Inner highlight.
                rounded_rect(
                    draw,
                    (x0 + 10, y0 + 10, x1 - 10, y1 - 10),
                    key_radius - 10,
                    (125, 211, 252, 255),
                )
                # Small dot to suggest an icon/indicator.
                cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
                draw.ellipse((cx - 34, cy - 34, cx + 34, cy + 34), fill=(8, 47, 73, 255))
                draw.ellipse((cx - 14, cy - 14, cx + 14, cy + 14), fill=(224, 242, 254, 255))
            else:
                rounded_rect(draw, (x0, y0, x1, y1), key_radius, (22, 32, 56, 255))
                rounded_rect(
                    draw,
                    (x0 + 8, y0 + 8, x1 - 8, y1 - 8),
                    key_radius - 8,
                    (29, 42, 72, 255),
                )
                # Muted key glyph (two bars) for texture.
                bar_w = int(key_w * 0.42)
                bar_h = 14
                cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
                draw.rounded_rectangle(
                    (cx - bar_w // 2, cy - 34, cx + bar_w // 2, cy - 34 + bar_h),
                    radius=7,
                    fill=(71, 94, 135, 255),
                )
                draw.rounded_rectangle(
                    (cx - bar_w // 3, cy + 20, cx + bar_w // 3, cy + 20 + bar_h),
                    radius=7,
                    fill=(50, 68, 102, 255),
                )

    # Clamp any rounding overflow with a crisp outer mask.
    mask = Image.new("L", (SIZE, SIZE), 0)
    mask_draw = ImageDraw.Draw(mask)
    mask_draw.rounded_rectangle(
        (margin, margin, SIZE - margin, SIZE - margin), radius=radius, fill=255
    )
    img.putalpha(
        Image.composite(img.getchannel("A"), Image.new("L", (SIZE, SIZE), 0), mask)
    )

    OUT.parent.mkdir(parents=True, exist_ok=True)
    img.save(OUT, "PNG")
    print(f"wrote {OUT} ({img.size[0]}x{img.size[1]})")


if __name__ == "__main__":
    main()
