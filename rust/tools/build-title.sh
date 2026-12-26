#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Build the two published titles, in Rust and in C++, from nothing: the SDK, RADV,
# the samples and the zips.
#
#   build-title.sh WORK OUT
#
# WORK  keeps the downloaded sources and the built driver for the next time
# OUT   gets the Rust title's folder, both zips and SHA256SUMS
#
# The C++ title is built from the last commit, because it names its source.
#
# Runs on Debian 13 with the packages of title-packages.txt, LLVM 19 first in the
# PATH and rustup. The release workflow does the same.
set -euo pipefail
work=$(mkdir -p "${1:?work folder}" && realpath "$1")
out=$(mkdir -p "${2:?output folder}" && realpath "$2")
rust=$(realpath "$(dirname "$0")/..")
root=$(dirname "$rust")
owner=https://github.com/renan-marcel

# NOTICE.md names these for the people who receive the title.
vulkan_revision=c7c9f500ccef8c1cfb9511827efe41e118b98fa6
mesa_revision=1ba9874f478657ccf6da72ce55f0260164cc0bd0
sdk_revision=fc91ce9d47caa3c80de6a2d09633ea865b774138
crate_revision=$(sed -n 's/^ps5-vulkan = .*rev = "\([0-9a-f]*\)".*/\1/p' "$rust/Cargo.toml")
version=$(sed -n '/^\[workspace.package\]/,/^$/s/^version = "\(.*\)"/\1/p' "$rust/Cargo.toml")

fail() { echo "$*" >&2; exit 2; }
[[ $version =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || fail "version $version"
content=$(printf '%02d.%03d.%03d' "${BASH_REMATCH[@]:1}")
for param in "$rust/sce_sys/param.json" "$root/ps5/sce_sys/param.json"; do
    grep -q "\"contentVersion\": \"$content\"" "$param" || fail "$param is not of version $content"
done
grep -q "version $version" "$rust/NOTICE.md" || fail "NOTICE.md is not of version $version"
for revision in "$vulkan_revision" "$mesa_revision" "$sdk_revision" "$crate_revision"; do
    grep -q "$revision" "$rust/NOTICE.md" || fail "NOTICE.md does not name $revision"
done

# The C++ title pins its own SDK and UI kit.
cpp_sdk_revision=$(sed -n 's/^sdk_revision=//p' "$root/ps5/tools/setup-sdk.sh")
kit_revision=$(sed -n 's/^revision=//p' "$root/ps5/ui/setup-kit.sh")

# fetch NAME REPOSITORY REVISION...  without their history
fetch() {
    local folder=$work/$1 from=$2 revision
    shift 2
    [[ -d $folder/.git ]] || git init --quiet "$folder"
    git -C "$folder" config remote.origin.url "$from"
    for revision in "$@"; do
        git -C "$folder" cat-file -e "$revision^{commit}" 2>/dev/null ||
            git -C "$folder" fetch --quiet --depth 1 "$from" "$revision"
    done
}
fetch PS5_Vulkan "$owner/PS5_Vulkan" "$vulkan_revision" &
fetch PS5_Mesa "$owner/PS5_Mesa" "$mesa_revision" &
fetch PS5_PayloadSDK "$owner/PS5_PayloadSDK" "$sdk_revision" "$cpp_sdk_revision" &
fetch PS5_VKHomebrewUI https://github.com/mihawk-99/PS5_VKHomebrewUI "$kit_revision" &
for _ in 1 2 3 4; do wait -n; done
vulkan=$work/PS5_Vulkan
git -C "$vulkan" -c advice.detachedHead=false checkout --quiet "$vulkan_revision"

# PS5_Vulkan finds the other two beside it.
bash "$vulkan/tools/setup-native-dependencies.sh"
grep -qx "$sdk_revision" "$vulkan/.deps/native/ps5-payload-sdk/.ps5-sdk-revision" ||
    fail "PS5_Vulkan pins another SDK"
bash "$vulkan/tools/rebuild-libc.sh"
mkdir -p "$vulkan/build/host"
cp "$vulkan/build/runtime-shim/ps5-native-tool" "$vulkan/build/host/"
# The driver takes the longest, so the rest runs beside it.
PS5_MESA_REVISION=$mesa_revision bash "$vulkan/tools/build-radv.sh" release &
driver=$!
python3 "$rust/tools/assets.py"
bash "$rust/tools/check.sh" release "$work/library"
wait "$driver"
radv=$vulkan/.deps/native/radv-release
for line in "revision: $mesa_revision" "assertions: off" "sdk: $sdk_revision"; do
    grep -qx "$line" "$radv/PROVENANCE.txt" || fail "the driver is not of $line"
done

bash "$rust/tools/link-title.sh" "$work/library/libsamples_ps5.a" "$vulkan" \
    "$radv/lib/libvulkan_radeon.ps5.a" "$work/title"
python3 - "$work/title" "$out" "$version" <<'PY'
import hashlib
import shutil
import sys
import zipfile
from pathlib import Path

title, out, version = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
sums = {}
for line in (title / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
    sha256, name = line.split(maxsplit=1)
    sums[name.removeprefix("./")] = sha256
folder = next(title.glob("PPSA*/"))
shutil.copytree(folder, out / folder.name, dirs_exist_ok=True)
package = out / f"{folder.name}-rust-v{version}.zip"
with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for name in sorted(sums):
        # A fixed date, so that equal files make an equal zip.
        entry = zipfile.ZipInfo(f"{folder.name}/{name}", (2026, 1, 1, 0, 0, 0))
        entry.compress_type, entry.external_attr = zipfile.ZIP_DEFLATED, 0o644 << 16
        archive.writestr(entry, (folder / name).read_bytes())
with zipfile.ZipFile(package) as archive:
    for name, sha256 in sums.items():
        if hashlib.sha256(archive.read(f"{folder.name}/{name}")).hexdigest() != sha256:
            sys.exit(f"{name} changed in the zip")
print(f"{package.name}: {len(sums)} files, {package.stat().st_size / 1e6:.0f} MB")
PY

# The C++ title looks for the other repositories beside its own, so it gets a
# checkout there. Its tools refuse to package anything that is not committed.
cpp=$work/PS5_VulkanTemplate
commit=$(git -C "$root" rev-parse HEAD)
[[ -d $cpp/.git ]] || git init --quiet "$cpp"
git -C "$cpp" fetch --quiet --depth 1 "$root" "$commit"
git -C "$cpp" config remote.origin.url "$owner/PS5_VulkanTemplate"
git -C "$cpp" -c advice.detachedHead=false checkout --quiet "$commit"
git -C "$cpp" submodule --quiet update --init --depth 1 external/glm
# One folder of downloads for both titles.
mkdir -p "$root/build/ps5/downloads" "$cpp/build/ps5"
ln -sfn "$root/build/ps5/downloads" "$cpp/build/ps5/downloads"
# The notices carry LLVM's licence when they find it here.
licence=$work/PS5_LLVM/llvm/LICENSE.TXT
mkdir -p "$(dirname "$licence")"
curl -fsSL https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-19.1.7/llvm/LICENSE.TXT -o "$licence"
echo "8d85c1057d742e597985c7d4e6320b015a9139385cff4cbae06ffc0ebe89afee  $licence" | sha256sum --check --quiet
PS5_VULKAN_DIR=$vulkan bash "$cpp/ps5/tools/build.sh"
python3 "$cpp/ps5/tools/package-release.py" "v$version" --date "$(git -C "$cpp" log -1 --format=%cs)"
title=$(sed -n 's/.*"titleId": "\(PPSA[0-9]*\)".*/\1/p' "$root/ps5/sce_sys/param.json")
cp "$cpp/dist/release-v$version/PS5_VulkanTemplate-v$version.zip" "$out/$title-cpp-v$version.zip"

(cd "$out" && sha256sum ./*-"v$version.zip" | sed 's|\./||' | tee SHA256SUMS)
