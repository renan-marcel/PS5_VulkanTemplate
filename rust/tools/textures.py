#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Make the patterns of the texturecompression sample: textures.py FOLDER.

Every pattern is drawn here, with its levels of detail. Each one is saved as it is,
in block formats, and as an independent decoder reads those blocks. The files are in
the repository, so only a change needs this program and its packages:

    pip install numpy==2.* pillow ispc-texcomp==1.0.1 imagecodecs==2026.11.11

ispc-texcomp is Intel's ISPC Texture Compressor (MIT). imagecodecs decodes with
bcdec (BSD-3-Clause and MIT), which shares no code with it.
"""
import struct
import sys
from pathlib import Path

import imagecodecs
import ispc_texcomp as ispc
import numpy as np
from PIL import Image

# The numbers that KTX files have for each format, and the bytes of a pixel or block.
R8, RG8, RGBA8, RGBA16F = (0x8229, 1), (0x822B, 2), (0x8058, 4), (0x881A, 8)
BC = {"bc1": (0x83F1, 8), "bc3": (0x83F3, 16), "bc4": (0x8DBB, 8), "bc5": (0x8DBD, 16),
      "bc6h": (0x8E8F, 16), "bc7": (0x8E8C, 16)}


def save(path, size, form, levels):
    """Write a KTX 1 file."""
    data = b"\xabKTX 11\xbb\r\n\x1a\n" + struct.pack(
        "<13I", 0x04030201, 0, 1, 0, form[0], 0, *size, 0, 0, 1, len(levels), 0)
    for level in levels:
        data += struct.pack("<I", len(level)) + level
        assert len(level) % 4 == 0
    path.write_bytes(data)


def rows(picture):
    """The bytes of a picture, with rows of four bytes each."""
    height = picture.shape[0]
    flat = np.frombuffer(picture.tobytes(), np.uint8).reshape(height, -1)
    return np.pad(flat, ((0, 0), (0, -flat.shape[1] % 4))).tobytes()


def noise(size, cells, seed):
    """Smooth random numbers from 0 to 1."""
    small = np.random.default_rng(seed).random((cells + 3, cells + 3)).astype(np.float32)
    return np.clip(np.asarray(Image.fromarray(small).resize(size, Image.BICUBIC)), 0, 1)


def grid(size):
    x, y = np.meshgrid(np.arange(size[0]) + 0.5, np.arange(size[1]) + 0.5)
    return x / size[0], y / size[1]


def step(edge, value, soft):
    return np.clip((value - edge) / soft + 0.5, 0, 1)


def mix(a, b, part):
    return a + (np.asarray(b) - a) * part[..., None]


def color(size):
    """Slow changes, hard edges between strong colors, thin lines and grain."""
    x, y = grid(size)
    phase = np.stack([x + shift for shift in (0, 1 / 3, 2 / 3)], -1) * 2 * np.pi
    out = 0.5 + 0.42 * np.cos(phase) * (1 - 0.7 * y[..., None])
    for at, (cx, tone) in enumerate([(0.18, (0.95, 0.1, 0.08)), (0.4, (0.05, 0.65, 0.2)),
                                     (0.62, (0.08, 0.2, 0.9)), (0.84, (0.98, 0.85, 0.1))]):
        away = np.hypot((x - cx) * size[0] / size[1], y - 0.3)
        out = mix(out, tone, step(0, 0.14 - away, 0.01))
        lines = step(0, np.sin((x * (0.6 + at * 0.3) + y * 0.4) * 260), 0.6)
        out = mix(out, (0.96, 0.96, 0.92), lines * step(0, 0.07 - np.abs(y - 0.62), 0.01) *
                  (np.abs(x - cx) < 0.1))
    grain = noise(size, 90, 1)[..., None] - 0.5
    bark = np.array([0.42, 0.27, 0.16]) * (0.6 + 0.9 * noise(size, 24, 2)[..., None]) + 0.25 * grain
    return mix(out, bark, step(0.8, y, 0.02))


def alpha(size):
    """Leaves with soft edges, and a slow change to nothing."""
    x, y = grid(size)
    out = np.zeros((*x.shape, 4)) + np.array([0.2, 0.4, 0.12, 0])
    spots = np.random.default_rng(7)
    for _ in range(26):
        cx, cy, turn, long = spots.uniform((0.05, 0.05, 0, 0.07), (0.95, 0.68, 6.3, 0.16))
        u = (x - cx) * np.cos(turn) + (y - cy) * np.sin(turn)
        v = (y - cy) * np.cos(turn) - (x - cx) * np.sin(turn)
        inside = long * 0.36 * np.sqrt(np.clip(1 - (u / long) ** 2, 0, 1)) - np.abs(v)
        cover = step(0, inside, 0.008)
        vein = step(0, 0.004 - np.abs(v), 0.004)[..., None]
        tone = np.array([0.2, 0.5, 0.12]) * spots.uniform(0.6, 1.5) + 0.12 * vein
        out[..., :3] = mix(out[..., :3], tone, cover)
        out[..., 3] = np.maximum(out[..., 3], cover)
    band = y > 0.75
    out[band] = np.stack([0.9 + 0 * x, 0.35 + 0.4 * x, 0.1 + 0 * x, x], -1)[band]
    return out


def mask(size):
    """Wear on metal: soft spots, thin scratches and hard shapes."""
    x, y = grid(size)
    out = 0.65 * noise(size, 9, 3) + 0.35 * noise(size, 50, 4)
    out = np.maximum(out, 0.9 * step(0, np.sin((x * 3 + y) * 55) - 0.985, 0.01))
    out = np.where(np.hypot(x - 0.75, y - 0.25) < 0.14, 1, out)
    out = np.where((np.abs(x - 0.25) < 0.12) & (np.abs(y - 0.75) < 0.12), 0, out)
    return out[..., None]


def normals(size):
    """Bumps, steep steps and a rough part. Only x and y: z follows from them."""
    x, y = grid(size)
    high = 0.004 * noise(size, 70, 5) * (y > 0.6)
    for cx in (0.2, 0.5, 0.8):
        away = np.hypot(x - cx, y - 0.3)
        high = high + 0.09 * np.sqrt(np.clip(1 - (away / 0.12) ** 2, 0, 1)) * (away < 0.12)
    high = high + 0.012 * step(0, np.sin(x * 60) * (np.abs(y - 0.55) < 0.05), 0.4)
    slope = np.stack([-np.gradient(high, axis=1) * size[0], -np.gradient(high, axis=0) * size[1]], -1)
    return slope / np.sqrt(1 + (slope ** 2).sum(-1, keepdims=True)) * 0.5 + 0.5


def hdr(size):
    """A dusk with a sun, lamps far above 1, and shade far below."""
    x, y = grid(size)
    sky = mix(np.zeros((*x.shape, 3)) + (1.6, 0.6, 0.2), (0.04, 0.09, 0.3), step(0.35, 1 - y, 0.9))
    away = np.hypot(x - 0.7, y - 0.45)
    sky = sky + np.array([60, 38, 16]) * np.exp(-(away / 0.035) ** 2)[..., None]
    sky = sky + np.array([2.4, 1.1, 0.4]) * np.exp(-away * 9)[..., None]
    ground = np.array([0.02, 0.018, 0.015]) * (0.3 + noise(size, 40, 6)[..., None])
    out = mix(sky, ground, step(0, y - 0.66 + 0.05 * np.sin(x * 9), 0.01))
    for at, tone in enumerate([(24, 3, 1), (2, 18, 4), (3, 6, 30), (22, 20, 17)]):
        spot = np.hypot(x - 0.14 - at * 0.24, y - 0.85)
        light = step(0, 0.028 - spot, 0.006) + 0.03 * np.exp(-spot * 14)
        out = out + np.array(tone) * light[..., None]
    return np.concatenate([out, np.ones((*x.shape, 1))], -1)


def smaller(picture, unit):
    """The next level: means of the area below each pixel."""
    size = [max(side // 2, 1) for side in picture.shape[1::-1]]
    parts = [Image.fromarray(picture[..., c].astype(np.float32)).resize(size, Image.BOX)
             for c in range(picture.shape[2])]
    out = np.stack([np.asarray(part) for part in parts], -1).astype(np.float64)
    if unit:
        way = out * 2 - 1
        z = np.sqrt(np.clip(1 - (way ** 2).sum(-1, keepdims=True), 0.01, 1))
        out = way / np.sqrt((way ** 2).sum(-1, keepdims=True) + z * z) * 0.5 + 0.5
    return out


def whole(picture, channels):
    """Whole blocks: the last pixels repeat. Missing channels are 0, 0 and 1."""
    height, width = picture.shape[:2]
    full = np.zeros((height, width, 4), picture.dtype)
    full[..., 3] = 15360 if picture.dtype == np.uint16 else 255
    full[..., :picture.shape[2]] = picture
    full = np.pad(full, ((0, -height % 4), (0, -width % 4), (0, 0)), "edge")
    return np.ascontiguousarray(full[..., :channels])


def compress(name, level):
    """The blocks, without the memory that the package adds after BC1 and never fills."""
    size = (level.shape[0] + 3) // 4 * ((level.shape[1] + 3) // 4) * BC[name][1]
    data = encode(name, level)
    assert len(data) in (size, size * 2)
    return data[:size]


def encode(name, level):
    channels = {"bc4": 1, "bc5": 2}.get(name, 4)
    blocks = whole(level, channels)
    height, width = blocks.shape[:2]
    stride = width * channels * blocks.itemsize
    surface = ispc.RGBASurface(blocks.tobytes(), width, height, stride)
    if name == "bc7":
        has_alpha = level.shape[2] == 4 and (level[..., 3] < 255).any()
        settings = ispc.BC7EncSettings.from_profile("alpha_slow" if has_alpha else "slow")
        return ispc.compress_blocks_bc7(surface, settings)
    if name == "bc6h":
        return ispc.compress_blocks_bc6h(surface, ispc.BC6HEncSettings.from_profile("veryslow"))
    return getattr(ispc, f"compress_blocks_{name}")(surface)


def decode(name, data, level):
    """What the blocks say, in the picture's own size."""
    height, width = level.shape[:2]
    shape = [(height + 3) // 4 * 4, (width + 3) // 4 * 4]
    channels = {"bc4": 1, "bc5": 2, "bc6h": 3}.get(name, 4)
    kind = np.float16 if name == "bc6h" else np.uint8
    number = {"bc1": 1, "bc3": 3, "bc4": 4, "bc5": 5, "bc6h": 6, "bc7": 7}[name]
    out = np.zeros((*shape, channels) if channels > 1 else shape, kind)
    imagecodecs.bcn_decode(data, number, shape=out.shape, out=out)
    out = out.reshape(*shape, channels)[:height, :width]
    if name == "bc6h":
        out = np.concatenate([out, np.ones((height, width, 1), kind)], -1).view(np.uint16)
    return out


PATTERNS = [
    # An odd size, whose levels end inside of blocks.
    ("color", color, (253, 187), RGBA8, ("bc1", "bc3", "bc7")),
    ("alpha", alpha, (256, 256), RGBA8, ("bc3", "bc7")),
    ("mask", mask, (256, 256), R8, ("bc4",)),
    ("normals", normals, (256, 256), RG8, ("bc5", "bc7")),
    ("hdr", hdr, (256, 256), RGBA16F, ("bc6h",)),
]


def main(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, draw, size, form, kinds in PATTERNS:
        level, levels = draw(size), []
        while True:
            if form == RGBA16F:
                stored = np.ascontiguousarray(level, np.float16).view(np.uint16)
            else:
                stored = np.round(np.clip(level, 0, 1) * 255).astype(np.uint8)
                if name == "color":
                    solid = np.full((*stored.shape[:2], 1), 255, np.uint8)
                    stored = np.concatenate([stored, solid], -1)
            levels.append(stored)
            if max(level.shape[:2]) == 1:
                break
            level = smaller(level, name == "normals")
        save(folder / f"{name}.ktx", size, form, [rows(level) for level in levels])
        for kind in kinds:
            blocks = [compress(kind, level) for level in levels]
            save(folder / f"{name}.{kind}.ktx", size, BC[kind], blocks)
            plain = [decode(kind, *pair) for pair in zip(blocks, levels)]
            deep = RGBA16F if kind == "bc6h" else RGBA8
            own = {1: R8, 2: RG8}.get(plain[0].shape[2], deep)
            save(folder / f"{name}.{kind}.plain.ktx", size, own, [rows(level) for level in plain])
            true, found = levels[0], plain[0]
            if form == RGBA16F:
                true, found = (np.log2(1 + p.view(np.float16)[..., :3].astype(float))
                               for p in (true, found))
            count = true.shape[2]
            means = np.abs(true.astype(float) - found[..., :count]).mean((0, 1))
            print(f"{name}.{kind}: mean error {np.round(means, 3)}")
    print(f"{sum(f.stat().st_size for f in folder.glob('*.ktx')) / 1e6:.2f} MB")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
