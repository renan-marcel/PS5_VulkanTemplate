#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Put the samples' models, textures and sounds into rust/assets. Needs no arguments.

Uses the original demo's list (ps5/assets.json), which pins every download by
its SHA-256 and names each license. Some files are generated, and that needs
numpy and Pillow. NOTICES.txt beside the assets lists what is there.
"""
import hashlib
import importlib.util
import sys
import tarfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ASSETS = ROOT / "rust" / "assets"
SAMPLES = {"gltfloading", "shadowmapping", "deferred", "bloom", "instancing", "indirectdraw",
           "imgui", "multisampling", "texturemipmapgen", "dynamicrendering", "computeparticles",
           "pbrtexture", "rayquery", "gltfskinning"}
# These samples read only the base colors of a model.
UNUSED = ("ormal", "occlusion", "screenshot", "README")
# The interface kit's files, of the revision that ps5/ui/setup-kit.sh pins.
KIT_REVISION = "2188642afbcc8d84d36149124f3d9e39dc1b1a05"
KIT = f"https://raw.githubusercontent.com/mihawk-99/PS5_VKHomebrewUI/{KIT_REVISION}/"
KIT_FILES = {
    "DejaVu-LICENSE.txt": "63d3ba759d12804c5b31a9d5940d855c1820d1f5999e6b0872eb1c7ff045fbc9",
    "Inter-LICENSE.txt": "262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a",
    "Montserrat-LICENSE.txt": "41f82bb4d24b304f30f7136bc47abdd083782e4265c984160f5649d1e78ea49c",
    "PatrickHand-LICENSE.txt": "377f4f9c19e935228552478eb68cc2ed82910988a60ba60e2ac73b09f32d02d1",
    "PressStart2P-LICENSE.txt": "705960c3281a5765ecc0b59bd4ed7ca59eed165748076bc2fc3e8fdbfeb944b0",
    "dejavu-sans-mono.huifont": "84d8db8c0650faace68a31286953d5a2f5681f920c51290ee5c385b398acba43",
    "inter-regular.huifont": "e8a7f447a5182ab466a7cc39cb99b58eda2b2717b9a0e05c5dbabe23d18051cf",
    "inter-semibold.huifont": "affcc3bda4e07bdc2b71aba3bd701b88a5ea728b33640671dd604ae1e64c948a",
    "montserrat-medium.huifont": "29332ab3fa2a07b67978fa8a9f5411a1a5b042309f8996cb7cd6785a3e13bbf9",
    "patrick-hand.huifont": "5e1f423eb8d330fb71d7c5a95fa59d400d6942a835a4fdd26522f69abce2fc92",
    "press-start-2p.huifont": "e9ddf4dd2ab7207c996ede28620f4205594d3f99206fb7edea5af28212dd74a5",
}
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
sys.path.insert(0, str(HERE))
import font  # noqa: E402


def lantern_files():
    base = ("https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/"
            "f36bfdabd1031c3cf6689a50570b8cdf3678b49c/Models/Lantern/glTF/")
    return {name: (base + name, sha256) for name, sha256 in (
        ("Lantern.gltf", "2106fea76c458caf43078c34ae7da7016cedd1f22e6f4badf94590be590f53d6"),
        ("Lantern.bin", "ef0e2e89e4b14ff9035b43867a16dc3218569b29363ccb16b283b86f1dc50eb0"),
        ("Lantern_baseColor.png", "a2d6aa660f0b9ce46b3863e955248454e73be96063218b799af9f750e0f7be71"))}


def fetch_kit(hashes):
    """Get the kit's files at once: the server refuses that many downloads."""
    if all((builder.DOWNLOADS / sha256).is_file() for sha256 in hashes):
        return
    url = f"https://codeload.github.com/mihawk-99/PS5_VKHomebrewUI/tar.gz/{KIT_REVISION}"
    print(f"download {url}")
    builder.DOWNLOADS.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(url, timeout=120) as response:
        with tarfile.open(fileobj=response, mode="r|gz") as archive:
            for member in archive:
                if member.isfile():
                    data = archive.extractfile(member).read()
                    sha256 = hashlib.sha256(data).hexdigest()
                    if sha256 in hashes:
                        (builder.DOWNLOADS / sha256).write_bytes(data)


sounds = [line.split() for line in (HERE / "sounds.sha256").read_text().splitlines()]
fetch_kit({*KIT_FILES.values(), *(sha256 for sha256, _ in sounds)})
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
for asset in manifest["assets"]:
    if asset["path"].endswith(".huifont"):
        for source, target in ((asset["source"], asset["path"]),
                               (asset["licence_file"].removeprefix("kit:"), None)):
            name = Path(source).name
            file = builder.download(KIT + source, KIT_FILES[name])
            builder.copy_asset(file, ASSETS / (target or f"LICENSES/{name}"))
        wanted.append(asset)
# The kit's sounds, and their names for a program that cannot list a folder.
for sha256, name in sounds:
    file = builder.download(f"{KIT}assets/audio/{name}", sha256)
    builder.copy_asset(file, ASSETS / "hui" / "audio" / name)
names = "".join(f"{name}\n" for _, name in sounds)
(ASSETS / "hui" / "audio" / "index.txt").write_text(names, encoding="utf-8", newline="\n")
wanted += [asset for asset in manifest["assets"] if asset["path"].startswith("hui/audio/")]
letters = next(asset for asset in manifest["assets"] if asset["path"] == "Roboto-Medium.ttf")
font.bake(builder.source_path(letters, manifest), ASSETS / "menu")
wanted.append(dict(letters, path="menu/font.ktx", changes="its letters drawn into a picture"))
# Made by tools/textures.py, and kept in the repository.
for file in sorted((ROOT / "rust" / "textures").glob("*.ktx")):
    builder.copy_asset(file, ASSETS / "textures" / "blocks" / file.name)
wanted.append({
    "path": "textures/blocks", "title": "Patterns in block formats", "author": "PS5 Vulkan Template",
    "licence": "GPL-3.0-or-later", "licence_file": "licenses/GPL-3.0.txt",
    "url": "https://github.com/renan-marcel/PS5_VulkanTemplate/blob/develop/rust/tools/textures.py",
    "changes": "compressed with Intel's ISPC Texture Compressor (MIT)"})
for licence in ("Apache-2.0.txt", "GPL-3.0.txt"):
    builder.copy_asset(ROOT / "ps5" / "licenses" / licence, ASSETS / "LICENSES" / licence)
(ASSETS / "NOTICES.txt").write_text(builder.notices_text(wanted), encoding="utf-8")
size = sum(f.stat().st_size for f in ASSETS.rglob("*") if f.is_file())
print(f"{len(wanted)} assets, {size / 1e6:.1f} MB in {ASSETS}")
