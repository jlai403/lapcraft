#!/usr/bin/env python3
"""Overlay a variant banner on the launcher foreground.

    tools/generate-preview-icon.py            # preview: mint banner, LapCraft Preview
    tools/generate-preview-icon.py debug      # debug: amber banner, LapCraft Debug

Writes app/src/<variant>/res/mipmap-*/ic_launcher_foreground.png from the
main foregrounds. The adaptive icon XML is inherited, so only the
foregrounds need regenerating.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "android/app/src/main/res"
FONT = ROOT / "android/app/src/main/res/font/geist_mono_bold.ttf"

VARIANTS = {
    "preview": {"out": ROOT / "android/app/src/preview/res", "label": "PREVIEW", "band": (0, 224, 198, 255), "text": (13, 17, 20, 255)},
    "debug": {"out": ROOT / "android/app/src/debug/res", "label": "DEBUG", "band": (13, 17, 20, 255), "text": (255, 179, 0, 255)},
}

DENSITIES = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}

variant = sys.argv[1] if len(sys.argv) > 1 else "preview"
if variant not in VARIANTS:
    sys.exit(f"unknown variant {variant!r}; use one of {', '.join(VARIANTS)}")

config = VARIANTS[variant]
out_dir = config["out"]
label = config["label"]
band = config["band"]
text = config["text"]

for density, scale in DENSITIES.items():
    canvas = int(108 * scale)
    src = RES / f"mipmap-{density}" / "ic_launcher_foreground.png"
    im = Image.open(src).convert("RGBA")
    draw = ImageDraw.Draw(im)

    band_h = int(canvas * 0.13)
    band_y = int(canvas * 0.70)
    draw.rectangle((0, band_y, canvas, band_y + band_h), fill=band)

    font_size = int(canvas * 0.10)
    font = ImageFont.truetype(str(FONT), font_size)
    bbox = draw.textbbox((0, 0), label, font=font)
    tw = bbox[2] - bbox[0]
    th = bbox[3] - bbox[1]
    x = (canvas - tw) // 2 - bbox[0]
    y = band_y + (band_h - th) // 2 - bbox[1]
    draw.text((x, y), label, font=font, fill=text)

    dst = out_dir / f"mipmap-{density}" / "ic_launcher_foreground.png"
    dst.parent.mkdir(parents=True, exist_ok=True)
    im.save(dst)
    print(f"wrote {dst} ({canvas}x{canvas})")
