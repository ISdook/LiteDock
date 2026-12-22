"""Builds LiteDock's icon set from the 1024 px artwork.

    python3 tools/icons/make-icons.py <artwork.png>

- Cuts the rounded square out of the artwork (transparent outside it) -> src-tauri/icons/source.png.
- Large sizes (48 px and up) are scaled from that picture.
- Small sizes (16-32 px: title bar, taskbar small icons, tray) are drawn as a simplified version of the
  same picture (dark glass square, 2 x 3 keys with the top-left one lit, knobs as dots at 24-32 px),
  because the full artwork turns to mush that small.
Writes icon.ico (16, 20, 24, 32, 40, 48, 64, 128, 256), the PNGs Tauri uses, and ui/assets/icon-64.png
for the tray menu's header. Needs Pillow. Nothing here ships with the app; its outputs do.
"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
ICONS = ROOT / "src-tauri" / "icons"
ASSETS = ROOT / "ui" / "assets"

# Where the rounded square sits in the 1024 px artwork, and its corner radius (measured from the picture).
BOX = (200, 200, 824, 824)
RADIUS = 140
MARGIN = 0.02  # transparent border around the square, as a share of the square's size


def rounded_mask(size, box, radius, scale=4):
    big = Image.new("L", (size[0] * scale, size[1] * scale), 0)
    d = ImageDraw.Draw(big)
    d.rounded_rectangle([v * scale for v in box], radius=radius * scale, fill=255)
    return big.resize(size, Image.LANCZOS)


def cut_out(art: Image.Image) -> Image.Image:
    art = art.convert("RGBA")
    mask = rounded_mask(art.size, (BOX[0] - 0.5, BOX[1] - 0.5, BOX[2] - 0.5, BOX[3] - 0.5), RADIUS)
    art.putalpha(mask)
    side = BOX[2] - BOX[0]
    pad = round(side * MARGIN)
    crop = art.crop((BOX[0] - pad, BOX[1] - pad, BOX[2] + pad, BOX[3] + pad))
    return crop.resize((1024, 1024), Image.LANCZOS)


def small_icon(px: int) -> Image.Image:
    """The simplified small-size icon, drawn at 16x and scaled down."""
    s = 16
    W = px * s
    im = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    m = round(W * 0.03)
    r = W * 0.22
    # body: dark glass with a lighter rim
    d.rounded_rectangle([m, m, W - m - 1, W - m - 1], radius=r, fill=(24, 27, 35, 255), outline=(120, 130, 150, 255), width=max(s, round(W * 0.035)))
    # soft top sheen
    sheen = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    ImageDraw.Draw(sheen).rounded_rectangle([m, m, W - m - 1, W * 0.5], radius=r, fill=(255, 255, 255, 18))
    im = Image.alpha_composite(im, sheen)
    d = ImageDraw.Draw(im)
    knobs = px >= 24
    top = W * (0.36 if knobs else 0.22)
    if knobs:  # three knobs as dots
        for i in range(3):
            cx = W * (0.30 + 0.20 * i)
            rr = W * 0.065
            d.ellipse([cx - rr, W * 0.20 - rr, cx + rr, W * 0.20 + rr], fill=(150, 158, 172, 255))
    # 2 x 3 keys
    gx, gy = W * 0.17, top
    kw = W * 0.19
    gap = (W - 2 * gx - 3 * kw) / 2
    kh = (W * 0.84 - top - gap) / 2 if knobs else (W * 0.78 - top - gap) / 2
    for row in range(2):
        for col in range(3):
            x0 = gx + col * (kw + gap)
            y0 = gy + row * (kh + gap)
            lit = row == 0 and col == 0
            fill = (169, 196, 236, 255) if lit else (52, 58, 72, 255)
            outline = (215, 228, 250, 255) if lit else (92, 100, 118, 255)
            d.rounded_rectangle([x0, y0, x0 + kw, y0 + kh], radius=kw * 0.22, fill=fill, outline=outline, width=max(s // 2, round(W * 0.018)))
            if lit and px >= 32:
                rr = W * 0.03
                cx, cy = x0 + kw * 0.72, y0 + kh * 0.72
                d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], fill=(60, 220, 110, 255))
    return im.resize((px, px), Image.LANCZOS)


def main():
    src = Path(sys.argv[1] if len(sys.argv) > 1 else ICONS / "artwork-1024.png")
    big = cut_out(Image.open(src))
    big.save(ICONS / "source.png")
    full = lambda n: big.resize((n, n), Image.LANCZOS)
    pick = lambda n: small_icon(n) if n <= 32 else full(n)
    full(512).save(ICONS / "icon.png")
    full(256).save(ICONS / "128x128@2x.png")
    full(128).save(ICONS / "128x128.png")
    full(64).save(ICONS / "64x64.png")
    pick(32).save(ICONS / "32x32.png")
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [pick(n) for n in sizes]
    frames[-1].save(ICONS / "icon.ico", sizes=[(n, n) for n in sizes], append_images=frames[:-1])
    ASSETS.mkdir(parents=True, exist_ok=True)
    full(64).save(ASSETS / "icon-64.png")
    # contact sheet for checking by eye
    sheet = Image.new("RGBA", (sum(sizes) + 20 * len(sizes) + 20, 300), (0, 0, 0, 255))
    x = 20
    for n, f in zip(sizes, frames):
        sheet.paste(f, (x, 20), f)
        y2 = 20 + 260
        x += n + 20
    sheet.save(ROOT / "tools" / "icons" / "sizes-preview.png")
    print("icons written:", ", ".join(str(n) for n in sizes))


if __name__ == "__main__":
    main()
