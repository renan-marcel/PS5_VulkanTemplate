#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Download the models into rust/assets and check them. Needs no arguments.

Only files with a clear license belong here. NOTICE.md names each one.
"""
import hashlib
import sys
import urllib.request
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "assets"
KHRONOS = ("https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/"
           "f36bfdabd1031c3cf6689a50570b8cdf3678b49c/Models/")
FILES = {
    "lantern/Lantern.gltf": ("Lantern/glTF/Lantern.gltf",
                             "2106fea76c458caf43078c34ae7da7016cedd1f22e6f4badf94590be590f53d6"),
    "lantern/Lantern.bin": ("Lantern/glTF/Lantern.bin",
                            "ef0e2e89e4b14ff9035b43867a16dc3218569b29363ccb16b283b86f1dc50eb0"),
    "lantern/Lantern_baseColor.png": ("Lantern/glTF/Lantern_baseColor.png",
                                      "a2d6aa660f0b9ce46b3863e955248454e73be96063218b799af9f750e0f7be71"),
}

for name, (url, expected) in FILES.items():
    path = ASSETS / name
    if path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == expected:
        continue
    with urllib.request.urlopen(KHRONOS + url, timeout=120) as response:
        data = response.read()
    actual = hashlib.sha256(data).hexdigest()
    if actual != expected:
        sys.exit(f"{name}: sha256 {actual}, expected {expected}")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    print(f"{name}: {len(data)} bytes")
