#!/usr/bin/env python3
"""Regenerates the macOS artwork (app/uninstaller icons, DMG window backgrounds).

    python3 scripts/dev/make_macos_art.py      (needs Pillow and the Inter font family)

Outputs (committed, so building never needs this script):
    installers/macos/art/AppIcon.icns, UninstallIcon.icns, AppIcon-512.png (preview)
    installers/macos/dmg/background-{limited,full}.png and @2x.png

The DMG icon labels are drawn by Finder, which may use dark text (light mode) or light text
(dark mode). They sit on a panel whose luminance gives >= 4.5:1 contrast with both.
"""
import os
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ART = os.path.join(ROOT, "installers", "macos", "art")
DMG = os.path.join(ROOT, "installers", "macos", "dmg")
FONTS = "/usr/share/fonts/opentype/inter"

GREEN = (124, 194, 66)
WHITE = (242, 245, 243)
DARK = (27, 33, 38)


def font(name, size):
    return ImageFont.truetype(os.path.join(FONTS, name), size)


def lin(c):
    c /= 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def luminance(rgb):
    r, g, b = (lin(v) for v in rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def gradient(size, top, bottom, diagonal=False):
    w, h = size
    img = Image.new("RGB", size)
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = ((x / w + y / h) / 2) if diagonal else y / h
            px[x, y] = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
    return img


def glow(size, center, radius, color, alpha):
    layer = Image.new("RGBA", size, color + (0,))
    mask = Image.new("L", size, 0)
    d = ImageDraw.Draw(mask)
    cx, cy = center
    d.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=int(255 * alpha))
    mask = mask.filter(ImageFilter.GaussianBlur(radius * 0.45))
    layer.putalpha(mask)
    return layer


def icon(badge=False, s=2048):
    """macOS-style icon at s×s (drawn large, downscaled for smooth edges)."""
    k = s / 1024
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    # Squircle-ish body with soft shadow (Big Sur grid: 824 px body inside 1024).
    box = (100 * k, 100 * k, 924 * k, 924 * k)
    shadow = Image.new("L", (s, s), 0)
    ImageDraw.Draw(shadow).rounded_rectangle((box[0], box[1] + 14 * k, box[2], box[3] + 14 * k), 185 * k, fill=110)
    shadow = shadow.filter(ImageFilter.GaussianBlur(18 * k))
    img.paste((0, 0, 0, 255), (0, 0), shadow)
    body = gradient((s, s), (46, 54, 61), (16, 20, 23), diagonal=True).convert("RGBA")
    body.alpha_composite(glow((s, s), (330 * k, 280 * k), 430 * k, (98, 170, 60), 0.55))
    mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(mask).rounded_rectangle(box, 185 * k, fill=255)
    img.paste(body, (0, 0), mask)
    # Hairline highlight around the edge (blended, inside the body).
    rim = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ImageDraw.Draw(rim).rounded_rectangle(box, 185 * k, outline=(255, 255, 255, 40), width=int(4 * k))
    img.alpha_composite(rim)
    d = ImageDraw.Draw(img)

    # Generic game pad silhouette (no brand shapes).
    pad = Image.new("L", (s, s), 0)
    p = ImageDraw.Draw(pad)
    p.rounded_rectangle((226 * k, 368 * k, 798 * k, 610 * k), 121 * k, fill=255)
    for cx in (300, 724):
        p.ellipse(((cx - 106) * k, 500 * k, (cx + 106) * k, 736 * k), fill=255)
    padimg = Image.new("RGBA", (s, s), WHITE + (255,))
    shadow2 = pad.filter(ImageFilter.GaussianBlur(10 * k)).point(lambda v: v * 0.45)
    img.paste((0, 0, 0, 255), (0, int(10 * k)), shadow2)
    img.paste(padimg, (0, 0), pad)
    # D-pad.
    cx, cy = 356 * k, 484 * k
    arm, th, r = 62 * k, 22 * k, 9 * k
    d.rounded_rectangle((cx - arm, cy - th, cx + arm, cy + th), r, fill=DARK)
    d.rounded_rectangle((cx - th, cy - arm, cx + th, cy + arm), r, fill=DARK)
    # Face buttons (single accent colour).
    fx, fy, off, br = 668 * k, 484 * k, 50 * k, 25 * k
    for dx, dy in ((0, -1), (1, 0), (0, 1), (-1, 0)):
        x, y = fx + dx * off, fy + dy * off
        d.ellipse((x - br, y - br, x + br, y + br), fill=GREEN)
    # Sticks.
    for sx in (438, 586):
        x, y = sx * k, 580 * k
        d.ellipse((x - 48 * k, y - 48 * k, x + 48 * k, y + 48 * k), fill=DARK)
        d.ellipse((x - 31 * k, y - 31 * k, x + 31 * k, y + 31 * k), fill=(62, 72, 80))
    if badge:
        bx, by, rr = 792 * k, 792 * k, 150 * k
        d.ellipse((bx - rr - 16 * k, by - rr - 16 * k, bx + rr + 16 * k, by + rr + 16 * k), fill=(255, 255, 255))
        d.ellipse((bx - rr, by - rr, bx + rr, by + rr), fill=(214, 54, 48))
        d.rounded_rectangle((bx - 82 * k, by - 22 * k, bx + 82 * k, by + 22 * k), 12 * k, fill=(255, 255, 255))
    return img.resize((1024, 1024), Image.LANCZOS)


def save_icns(img, path):
    sizes = [16, 32, 64, 128, 256, 512, 1024]
    imgs = [img.resize((n, n), Image.LANCZOS) for n in sizes]
    imgs[-1].save(path, format="ICNS", append_images=imgs[:-1])


PANEL = (102, 122, 112)  # mid-tone: Finder labels readable in light and dark mode


def background(kind, scale):
    W, H = 660 * scale, 400 * scale
    k = scale
    img = gradient((W, H), (31, 37, 41), (17, 21, 24)).convert("RGBA")
    img.alpha_composite(glow((W, H), (110 * k, 10 * k), 330 * k, (95, 168, 58), 0.42))
    d = ImageDraw.Draw(img)
    # Header: icon + title + subtitle.
    ic = icon().resize((60 * k, 60 * k), Image.LANCZOS)
    img.alpha_composite(ic, (30 * k, 22 * k))
    d.text((98 * k, 26 * k), "NvidiaShieldControllerRemap", font=font("InterDisplay-SemiBold.otf", 30 * k), fill=(246, 248, 247))
    d.text((99 * k, 64 * k), "NVIDIA SHIELD controller  →  Xbox controller", font=font("Inter-Regular.otf", 14 * k), fill=(174, 186, 179))
    # Panel behind the three icons and their Finder labels.
    d.rounded_rectangle((24 * k, 106 * k, 636 * k, 292 * k), 16 * k, fill=PANEL)
    edge = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    ImageDraw.Draw(edge).rounded_rectangle((24 * k, 106 * k, 636 * k, 292 * k), 16 * k, outline=(255, 255, 255, 46), width=max(1, k))
    img.alpha_composite(edge)
    d = ImageDraw.Draw(img)
    # Footer text.
    if kind == "limited":
        lines = [
            ("This build can't show an Xbox controller to games yet.", "Inter-SemiBold.otf", (240, 198, 116)),
            ("macOS only allows virtual controllers for apps Apple has approved.", "Inter-Regular.otf", (196, 205, 200)),
            ("Open Read Me to see what works today and how to enable it.", "Inter-Regular.otf", (196, 205, 200)),
        ]
    else:
        lines = [
            ("Double-click Install, then connect your SHIELD controller.", "Inter-SemiBold.otf", (232, 238, 234)),
            ("Open NvidiaShieldControllerRemap in your Applications folder any time to check it.", "Inter-Regular.otf", (196, 205, 200)),
        ]
    y = (292 + (108 - (20 * len(lines) - 6)) // 2) * k  # centred between panel and window bottom
    for text, face, colour in lines:
        f = font(face, 13 * k)
        w = d.textlength(text, font=f)
        assert w <= 600 * k, (text, w)
        d.text(((660 * k - w) / 2, y), text, font=f, fill=colour)
        y += 20 * k
    return img.convert("RGB")


def main():
    assert contrast(PANEL, (0, 0, 0)) >= 4.5 and contrast(PANEL, (255, 255, 255)) >= 4.5, (
        contrast(PANEL, (0, 0, 0)),
        contrast(PANEL, (255, 255, 255)),
    )
    os.makedirs(ART, exist_ok=True)
    os.makedirs(DMG, exist_ok=True)
    app = icon()
    save_icns(app, os.path.join(ART, "AppIcon.icns"))
    app.resize((512, 512), Image.LANCZOS).save(os.path.join(ART, "AppIcon-512.png"))
    save_icns(icon(badge=True), os.path.join(ART, "UninstallIcon.icns"))
    for kind in ("limited", "full"):
        background(kind, 1).save(os.path.join(DMG, f"background-{kind}.png"), dpi=(72, 72))
        background(kind, 2).save(os.path.join(DMG, f"background-{kind}@2x.png"), dpi=(144, 144))
    print("panel contrast: black %.2f, white %.2f" % (contrast(PANEL, (0, 0, 0)), contrast(PANEL, (255, 255, 255))))


if __name__ == "__main__":
    main()
