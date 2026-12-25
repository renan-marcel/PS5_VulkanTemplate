#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare two pictures of a sample. Needs Pillow.

    compare.py A B [--box X Y WIDTH HEIGHT] [--tolerance MEAN] [--png FOLDER]

The larger one is reduced to the size of the other with the filter that made the
original demo's pictures (Lanczos): another one changes fine grain more than any
mistake would. Prints the mean difference from 0 to 255, and fails above the
tolerance. --box keeps only a part, in percent of the picture: an empty background
would hide a difference in the middle. --png saves both and their difference.
"""
import argparse
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageStat


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("a")
    parser.add_argument("b")
    parser.add_argument("--box", nargs=4, type=int, default=(0, 0, 100, 100))
    parser.add_argument("--tolerance", type=float)
    parser.add_argument("--png", type=Path)
    args = parser.parse_args()
    pictures = [Image.open(path).convert("RGB") for path in (args.a, args.b)]
    size = min(picture.size for picture in pictures)
    if any(p.width * size[1] != p.height * size[0] for p in pictures):
        sys.exit("the pictures have different shapes")
    x, y, width, height = args.box
    part = (size[0] * x // 100, size[1] * y // 100,
            size[0] * (x + width) // 100, size[1] * (y + height) // 100)
    a, b = (p.resize(size, Image.Resampling.LANCZOS).crop(part) for p in pictures)
    difference = ImageChops.difference(a, b)
    mean = sum(ImageStat.Stat(difference).mean) / 3
    largest = max(high for _, high in difference.getextrema())
    # Several of these may run at once.
    print(f"{Path(args.a).stem}: {a.width}x{a.height}, mean difference {mean:.2f}, largest {largest}")
    if args.png:
        args.png.mkdir(parents=True, exist_ok=True)
        for name, picture in (("a", a), ("b", b), ("difference", difference)):
            picture.save(args.png / f"{name}.png")
    return args.tolerance is not None and mean > args.tolerance


if __name__ == "__main__":
    sys.exit(main())
