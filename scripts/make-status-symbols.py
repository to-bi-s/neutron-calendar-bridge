#!/usr/bin/env python3
"""
The connection symbol at the top of the menu-bar menu (resources/icons/menu/status-*.png): a dot and two arcs above
it, three elements, in the colour of the state: green (connected), blue (connecting), yellow (Proton asked to slow
down), red (no connection). Drawn large and scaled to 16 px and 32 px (@2x). Up to 2.0.0's first builds the symbol had
three arcs. Run once when the symbol changes (needs Pillow): python3 scripts/make-status-symbols.py
"""
import math
import os

from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'resources', 'icons', 'menu')
COLOURS = {
    'connected': (46, 178, 67, 255),
    'connecting': (14, 165, 233, 255),
    'warning': (248, 181, 0, 255),
    'error': (239, 68, 57, 255),
}
# In units of a 32-px picture: the dot, the stroke of an arc, the gap between two elements (all gaps the same), and
# how far an arc reaches to either side of straight up.
DOT = 3.4
STROKE = 4.4
GAP = 4.4
REACH = 47
TOP = 3.8
BIG = 32 * 32


def symbol(colour):
    scale = BIG / 32
    im = Image.new('RGBA', (BIG, BIG), (0, 0, 0, 0))
    draw = ImageDraw.Draw(im)
    inner = DOT + GAP + STROKE / 2
    outer = inner + STROKE + GAP
    cx, cy = 16, TOP + STROKE / 2 + outer
    dot = lambda x, y, r: draw.ellipse([(x - r) * scale, (y - r) * scale, (x + r) * scale, (y + r) * scale], fill=colour)
    dot(cx, cy, DOT)
    for radius in (inner, outer):
        box = [(cx - radius - STROKE / 2) * scale, (cy - radius - STROKE / 2) * scale, (cx + radius + STROKE / 2) * scale, (cy + radius + STROKE / 2) * scale]
        draw.arc(box, 270 - REACH, 270 + REACH, fill=colour, width=round(STROKE * scale))
        for angle in (270 - REACH, 270 + REACH):  # round ends
            dot(cx + radius * math.cos(math.radians(angle)), cy + radius * math.sin(math.radians(angle)), STROKE / 2)
    return im


for name, colour in COLOURS.items():
    big = symbol(colour)
    for size, suffix in ((16, ''), (32, '@2x')):
        big.resize((size, size), Image.LANCZOS).save(os.path.join(OUT, f'status-{name}{suffix}.png'))
    print(f'status-{name}.png, status-{name}@2x.png')
