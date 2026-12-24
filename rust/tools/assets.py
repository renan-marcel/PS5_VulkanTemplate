#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Put the samples' models and textures into rust/assets. Needs no arguments.

Uses the original demo's list (ps5/assets.json), which pins every download by
its SHA-256 and names each license. Some files are generated, and that needs
numpy and Pillow. NOTICES.txt beside the assets lists what is there.
"""
import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
ASSETS = ROOT / "rust" / "assets"
SAMPLES = {"gltfloading", "shadowmapping", "deferred", "bloom", "instancing", "indirectdraw",
           "multisampling", "texturemipmapgen", "dynamicrendering", "computeparticles",
           "pbrtexture", "rayquery"}
# These samples read only the base colors of a model.
UNUSED = ("ormal", "occlusion", "screenshot", "README")
# The original demo generates a changed copy of this one.
LANTERN = {
    "path": "models/lantern", "from": "download", "title": "Lantern",
    "author": "Microsoft (sbtron)", "licence": "CC0-1.0",
    "url": "https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/Lantern",
}

spec = importlib.util.spec_from_file_location("builder", ROOT / "ps5" / "tools" / "build-assets.py")
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)
manifest = builder.load_manifest()
sys.path.insert(0, str(Path(__file__).resolve().parent))
import font  # noqa: E402


def lantern_files():
    base = ("https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/"
            "f36bfdabd1031c3cf6689a50570b8cdf3678b49c/Models/Lantern/glTF/")
    return {name: (base + name, sha256) for name, sha256 in (
        ("Lantern.gltf", "2106fea76c458caf43078c34ae7da7016cedd1f22e6f4badf94590be590f53d6"),
        ("Lantern.bin", "ef0e2e89e4b14ff9035b43867a16dc3218569b29363ccb16b283b86f1dc50eb0"),
        ("Lantern_baseColor.png", "a2d6aa660f0b9ce46b3863e955248454e73be96063218b799af9f750e0f7be71"))}


wanted = [dict(LANTERN, files=lantern_files())]
for asset in manifest["assets"]:
    if SAMPLES.intersection(asset["used_by"]):
        if asset["path"] == "models/FlightHelmet":
            asset["files"] = {name: source for name, source in asset["files"].items()
                              if not any(word in name for word in UNUSED)}
        wanted.append(asset)
for asset in wanted:
    if asset["from"] == "download" and list(asset["files"]) != [""]:
        for name, source in asset["files"].items():
            builder.copy_asset(builder.download(*source), ASSETS / asset["path"] / name)
    else:
        builder.copy_asset(builder.source_path(asset, manifest), ASSETS / asset["path"])
letters = next(asset for asset in manifest["assets"] if asset["path"] == "Roboto-Medium.ttf")
font.bake(builder.source_path(letters, manifest), ASSETS / "menu")
wanted.append(dict(letters, path="menu/font.ktx", changes="its letters drawn into a picture"))
builder.copy_asset(ROOT / "ps5" / letters["licence_file"], ASSETS / "LICENSES" / "Apache-2.0.txt")
(ASSETS / "NOTICES.txt").write_text(builder.notices_text(wanted), encoding="utf-8")
size = sum(f.stat().st_size for f in ASSETS.rglob("*") if f.is_file())
print(f"{len(wanted)} assets, {size / 1e6:.1f} MB in {ASSETS}")
