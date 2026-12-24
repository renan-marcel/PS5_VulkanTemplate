# SPDX-License-Identifier: GPL-3.0-or-later
"""Draw the letters of a font into one picture, for the menu.

font.ktx has the letters from space to ~, in every channel. font.bin tells
where they are, in little-endian 16-bit numbers: width, height and line height
of the picture, empty space around each letter, then x, y, width and advance of
each letter. The last entry is a filled square.
"""
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SIZE, SPACE = 64, 4
WIDTH, HEIGHT = 1024, 512


def bake(source, folder):
    font = ImageFont.truetype(str(source), SIZE, layout_engine=ImageFont.Layout.BASIC)
    line = sum(font.getmetrics())
    picture = Image.new("L", (WIDTH, HEIGHT))
    draw = ImageDraw.Draw(picture)
    x = y = 0
    letters = []
    for letter in map(chr, range(32, 127)):
        advance = round(font.getlength(letter))
        width = advance + 2 * SPACE
        if x + width > WIDTH:
            x, y = 0, y + line + 2 * SPACE
        draw.text((x + SPACE, y + SPACE), letter, 255, font)
        letters.append((x, y, width, advance))
        x += width
    if x + 16 > WIDTH:
        x, y = 0, y + line + 2 * SPACE
    draw.rectangle((x, y, x + 15, y + 15), 255)
    letters.append((x, y, 16, 0))
    if y + line + 2 * SPACE > HEIGHT:
        sys.exit("the letters do not fit")
    pixels = Image.merge("RGBA", [picture] * 4).tobytes()
    folder.mkdir(parents=True, exist_ok=True)
    header = struct.pack("<13I", 0x04030201, 0x1401, 1, 0x1908, 0x8058, 0x1908, WIDTH, HEIGHT, 0, 0, 1, 1, 0)
    (folder / "font.ktx").write_bytes(
        b"\xabKTX 11\xbb\r\n\x1a\n" + header + struct.pack("<I", len(pixels)) + pixels)
    numbers = [WIDTH, HEIGHT, line, SPACE] + [n for entry in letters for n in entry]
    (folder / "font.bin").write_bytes(struct.pack(f"<{len(numbers)}H", *numbers))


if __name__ == "__main__":
    bake(Path(sys.argv[1]), Path(sys.argv[2]))
