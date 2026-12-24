#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare two pictures of a sample.

    compare.py A B [--box X Y WIDTH HEIGHT] [--tolerance MEAN] [--png FOLDER]

Reads PPM files of the samples, or 8-bit PNG files. The larger one is reduced to
the size of the other by averaging blocks. Prints the mean difference from 0 to
255, and fails above the tolerance. --box keeps only a part, in percent of the
picture: an empty background would hide a difference in the middle. --png saves both and their difference.
"""
import argparse
import struct
import sys
import zlib
from pathlib import Path


def read(path):
    data = Path(path).read_bytes()
    if data[:2] == b"P6":
        _, size, _, pixels = data.split(b"\n", 3)
        width, height = map(int, size.split())
        return width, height, pixels
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        sys.exit(f"{path}: not PPM or PNG")
    at, body = 8, b""
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        chunk = data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color, _, _, interlaced = struct.unpack(">IIBBBBB", chunk)
        elif kind == b"IDAT":
            body += chunk
        at += length + 12
    if depth != 8 or color not in (2, 6) or interlaced:
        sys.exit(f"{path}: only plain 8-bit RGB and RGBA are supported")
    step = 3 if color == 2 else 4
    raw, stride = zlib.decompress(body), width * step
    last, out = bytearray(stride), bytearray()
    for y in range(height):
        kind = raw[y * (stride + 1)]
        row = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for x in range(stride):
            left = row[x - step] if x >= step else 0
            up = last[x]
            corner = last[x - step] if x >= step else 0
            if kind == 1:
                row[x] = (row[x] + left) & 255
            elif kind == 2:
                row[x] = (row[x] + up) & 255
            elif kind == 3:
                row[x] = (row[x] + (left + up) // 2) & 255
            elif kind == 4:
                p = left + up - corner
                near = min((abs(p - left), 0, left), (abs(p - up), 1, up), (abs(p - corner), 2, corner))
                row[x] = (row[x] + near[2]) & 255
        last = row
        if step == 4:
            del row[3::4]
        out += row
    return width, height, bytes(out)


def shrink(picture, width, height):
    w, h, pixels = picture
    if (w, h) == (width, height):
        return picture
    n = w // width
    if w != width * n or h != height * n:
        sys.exit(f"cannot reduce {w}x{h} to {width}x{height}")
    out = bytearray(width * height * 3)
    for y in range(height):
        rows = [pixels[(y * n + i) * w * 3:(y * n + i + 1) * w * 3] for i in range(n)]
        for channel in range(3):
            total = [0] * width
            for row in rows:
                for i in range(n):
                    total = list(map(int.__add__, total, row[channel + 3 * i::3 * n]))
            out[y * width * 3 + channel:(y + 1) * width * 3:3] = bytes(t // (n * n) for t in total)
    return width, height, bytes(out)


def cut(picture, box):
    width, height, pixels = picture
    x, y, w, h = (n * size // 100 for n, size in zip(box, (width, height) * 2))
    rows = (pixels[(row * width + x) * 3:(row * width + x + w) * 3] for row in range(y, y + h))
    return w, h, b"".join(rows)


def save(path, picture):
    width, height, pixels = picture
    rows = b"".join(b"\0" + pixels[y * width * 3:(y + 1) * width * 3] for y in range(height))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("a")
    parser.add_argument("b")
    parser.add_argument("--tolerance", type=float, default=12.0)
    parser.add_argument("--box", type=int, nargs=4, default=(0, 0, 100, 100))
    parser.add_argument("--png", type=Path)
    args = parser.parse_args()
    a, b = read(args.a), read(args.b)
    width, height = min(a[0], b[0]), min(a[1], b[1])
    a, b = (cut(shrink(p, width, height), args.box) for p in (a, b))
    width, height, _ = a
    difference = bytes(abs(x - y) for x, y in zip(a[2], b[2]))
    if args.png:
        args.png.mkdir(parents=True, exist_ok=True)
        for name, pixels in ("a", a[2]), ("b", b[2]), ("difference", difference):
            save(args.png / f"{name}.png", (width, height, pixels))
    mean = sum(difference) / len(difference)
    print(f"{width}x{height}, mean difference {mean:.2f}, largest {max(difference)}")
    if len(set(a[2])) < 3:
        sys.exit("the first picture is flat")
    return mean > args.tolerance


if __name__ == "__main__":
    sys.exit(main())
