#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Put the samples' models and textures into rust/assets. Needs no arguments.

Uses the original demo's list (ps5/assets.json), which pins every download by
its SHA-256 and names each license. Some files are generated, and that needs
numpy and Pillow. NOTICES.txt beside the assets lists what is there.
"""
import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
ASSETS = ROOT / "rust" / "assets"
SAMPLES = {"gltfloading", "shadowmapping", "deferred", "bloom", "instancing", "indirectdraw",
           "multisampling", "texturemipmapgen", "dynamicrendering", "computeparticles",
           "pbrtexture"}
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
(ASSETS / "NOTICES.txt").write_text(builder.notices_text(wanted), encoding="utf-8")
size = sum(f.stat().st_size for f in ASSETS.rglob("*") if f.is_file())
print(f"{len(wanted)} assets, {size / 1e6:.1f} MB in {ASSETS}")
