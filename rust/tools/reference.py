#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Keep pictures of the PC as references: reference.py PICTURE.ppm... Needs Pillow."""
import sys
from pathlib import Path

from PIL import Image

FOLDER = Path(__file__).resolve().parent.parent / "reference"
for name in sys.argv[1:]:
    # As large as those of the original demo.
    picture = Image.open(name).convert("RGB")
    picture = picture.resize((480, 270), Image.Resampling.LANCZOS)
    picture.save(FOLDER / f"{Path(name).stem}.png", optimize=True)
