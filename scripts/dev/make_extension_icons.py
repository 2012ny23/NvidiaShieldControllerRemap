#!/usr/bin/env python3
"""Writes browser/chrome/icons/{16,32,48,128}.png from the macOS app icon artwork."""
import importlib.util
import os

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("art", os.path.join(HERE, "make_macos_art.py"))
art = importlib.util.module_from_spec(spec)
spec.loader.exec_module(art)

out = os.path.join(art.ROOT, "browser", "chrome", "icons")
os.makedirs(out, exist_ok=True)
big = art.icon()
for n in (16, 32, 48, 128):
    # Chrome's toolbar icons look best edge to edge: crop the icon grid's 100 px margin.
    img = big.crop((84, 84, 940, 940)) if n <= 32 else big
    img.resize((n, n), art.Image.LANCZOS).save(os.path.join(out, f"{n}.png"))
print("icons written to", out)
