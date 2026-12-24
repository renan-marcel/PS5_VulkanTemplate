#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check how bright parts of pictures are: areas.py LIST FOLDER. Needs Pillow.

Each line of the list has a picture, an area in thousandths of it (left, top, width,
height), and the limits of its mean from 0 to 255. What follows # is a comment.
"""
import sys
from pathlib import Path

from PIL import Image, ImageStat

failed = False
for line in Path(sys.argv[1]).read_text().splitlines():
    words = line.partition("#")[0].split()
    if not words:
        continue
    name, (x, y, w, h, low, high) = words[0], map(float, words[1:])
    picture = Image.open(Path(sys.argv[2]) / f"{name}.ppm").convert("L")
    corners = (x * picture.width, y * picture.height, (x + w) * picture.width, (y + h) * picture.height)
    mean = ImageStat.Stat(picture.crop([round(c / 1000) for c in corners])).mean[0]
    good = low <= mean <= high
    failed |= not good
    print(f"{name}: {mean:.1f}, from {low:g} to {high:g}{'' if good else ' WRONG'}{line.partition('#')[1:][1]}")
sys.exit(failed)
