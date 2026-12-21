#!/usr/bin/env python3
"""
1.0.8: the Windows icon (`npm run icon:windows`).

Windows wants the app's icon as one .ico holding every size it draws (16 to 256 px: the task bar, the
title bar, the Start menu, Explorer, the notification area). It is made from the Linux PNG set, which is
the macOS 26 icon as macOS renders it (`npm run icon:linux`, resources/icons/linux/1024x1024.png), so
all three systems show the same icon. electron-builder (package.json → build.win.icon) puts it into the
executable and the installer; the app names it for its window and its notification-area icon.

    python3 scripts/make-windows-icon.py        # → resources/icons/windows/app-icon.ico

Needs Pillow (`pip install pillow`), like scripts/make-spinner-frames.py. The file is committed: the
Windows build runs on GitHub Actions, where nothing of this is needed.
"""
import os
import sys

try:
    from PIL import Image
except ImportError:  # pragma: no cover
    sys.exit("Pillow is needed: pip install pillow")

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
SOURCE = os.path.join(ROOT, "resources", "icons", "linux", "1024x1024.png")
TARGET = os.path.join(ROOT, "resources", "icons", "windows", "app-icon.ico")
# Every size Windows uses; 256 is what electron-builder insists on.
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]

master = Image.open(SOURCE).convert("RGBA")
if master.size != (1024, 1024):
    sys.exit(f"{SOURCE} is {master.size[0]}x{master.size[1]}, expected 1024x1024 (npm run icon:linux makes it)")
os.makedirs(os.path.dirname(TARGET), exist_ok=True)
# Pillow scales each size itself when saving; the frames are given to use a high-quality filter for all of them.
frames = [master.resize((size, size), Image.LANCZOS) for size in SIZES]
frames[-1].save(TARGET, format="ICO", sizes=[(size, size) for size in SIZES], append_images=frames[:-1])
print(f"{os.path.relpath(TARGET, ROOT)}: {', '.join(str(size) for size in SIZES)} px from {os.path.relpath(SOURCE, ROOT)}. Commit it.")
