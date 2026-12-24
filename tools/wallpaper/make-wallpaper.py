#!/usr/bin/env python3
"""Draws the wallpaper of the Liquid Glass theme (ui/assets/glass-wall.webp): soft folds of blue, violet, teal
and rose light for the clear glass panes to bend.

    pip install numpy pillow && python3 tools/wallpaper/make-wallpaper.py

Text sits straight on it in places (Settings headings), so no pixel is brighter than PEAK: a WCAG luminance that
keeps the theme's secondary text at 4.5:1. ui/check-contrast.mjs reads the same limit from --wall-peak in
ui/style.css. The top edge fades to TOP, the colour of the title bar (core/src/frame.rs).
"""
from pathlib import Path

import numpy as np
from PIL import Image

W, H = 2240, 1400
PEAK = 0.10
TOP = np.array([15, 19, 46]) / 255

y, x = np.mgrid[0:H, 0:W].astype(np.float32)
u, v = x / W, y / H


def smooth(a, b, t):
    t = np.clip((t - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def sheet(img, edge, width, near, far, power):
    """One fold of cloth: starts at the curve `edge` (in v), lit along it, and fades over `width` below."""
    d = v - edge
    cover = smooth(-0.012, 0.012, d)  # a soft edge, so blurring behind a pane changes little
    t = np.clip(d / width, 0, 1)
    lit = np.exp(-(t * 5.5)) * 0.75 + np.exp(-(t * 1.7)) * 0.45
    color = near * (1 - t)[..., None] + far * t[..., None]
    a = (cover * power)[..., None]
    return img * (1 - a) + color * lit[..., None] * a + img * a * 0.35


rgb = lambda *c: np.array(c, np.float32) / 255
img = np.ones((H, W, 3), np.float32) * rgb(12, 15, 38)
img += rgb(30, 40, 120) * np.exp(-(((u - 0.15) / 0.5) ** 2 + ((v - 0.2) / 0.5) ** 2))[..., None] * 0.6
wave = lambda a, f, p, s, o: o + s * (u - 0.5) + a * np.sin(f * u * np.pi + p) + a * 0.35 * np.sin(2.3 * f * u * np.pi + p * 1.7)
img = sheet(img, wave(0.13, 1.5, 0.4, -0.55, 0.20), 0.62, rgb(66, 110, 255), rgb(38, 30, 130), 0.95)
img = sheet(img, wave(0.10, 1.9, 2.1, -0.40, 0.42), 0.50, rgb(150, 80, 250), rgb(40, 40, 160), 0.92)
img = sheet(img, wave(0.09, 1.6, 3.6, -0.62, 0.66), 0.42, rgb(240, 90, 150), rgb(90, 36, 150), 0.85)
img = sheet(img, wave(0.08, 2.1, 5.0, -0.30, 0.86), 0.45, rgb(30, 190, 200), rgb(20, 60, 140), 0.90)
img = sheet(img, wave(0.07, 1.4, 0.9, -0.50, 1.10), 0.40, rgb(70, 110, 255), rgb(30, 30, 110), 0.90)

# the title bar's colour along the top edge
k = smooth(0, 0.16, v)[..., None]
img = TOP * (1 - k) + img * k
img = np.clip(img, 0, 1)

# hold back anything brighter than PEAK, softly (in linear light, so hues stay)
lin = np.where(img <= 0.03928, img / 12.92, ((img + 0.055) / 1.055) ** 2.4)
lum = lin @ np.array([0.2126, 0.7152, 0.0722], np.float32)
knee = PEAK * 0.5
out = np.where(lum > knee, knee + (PEAK * 0.94 - knee) * (1 - np.exp(-(lum - knee) / (PEAK - knee))), lum)
lin *= (out / np.maximum(lum, 1e-6))[..., None]
img = np.where(lin <= 0.0031308, lin * 12.92, 1.055 * np.clip(lin, 0, 1) ** (1 / 2.4) - 0.055)
img = img * 255 + np.random.default_rng(7).uniform(-0.8, 0.8, (H, W, 1))  # a little noise against banding

dest = Path(__file__).resolve().parents[2] / "ui/assets/glass-wall.webp"
Image.fromarray(np.clip(img + 0.5, 0, 255).astype(np.uint8)).save(dest, quality=86, method=6)
check = np.asarray(Image.open(dest).convert("RGB")).astype(np.float32) / 255
lin = np.where(check <= 0.03928, check / 12.92, ((check + 0.055) / 1.055) ** 2.4)
lum = lin @ np.array([0.2126, 0.7152, 0.0722], np.float32)
i = np.unravel_index(lum.argmax(), lum.shape)
print(f"{dest.name}: {dest.stat().st_size // 1024} KB, brightest {lum.max():.3f} at #{''.join(f'{round(c * 255):02x}' for c in check[i])}")
