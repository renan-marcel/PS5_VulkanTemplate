#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Build the published title from nothing: the SDK, RADV, the samples and the zip.
#
#   build-title.sh WORK OUT
#
# WORK  keeps the downloaded sources and the built driver for the next time
# OUT   gets the title's folder, its zip and SHA256SUMS
#
# Runs on Debian 13 with the packages of title-packages.txt, LLVM 19 first in the
# PATH and rustup. The release workflow does the same.
set -euo pipefail
work=$(mkdir -p "${1:?work folder}" && realpath "$1")
out=$(mkdir -p "${2:?output folder}" && realpath "$2")
rust=$(realpath "$(dirname "$0")/..")
owner=https://github.com/renan-marcel

# NOTICE.md names these for the people who receive the title.
vulkan_revision=cb669a2b682895bac7cf967c71ea1f2ca52da416
mesa_revision=1ba9874f478657ccf6da72ce55f0260164cc0bd0
sdk_revision=6283b8bdb73b3c3ba10a923955ea14b83b93235e
crate_revision=$(sed -n 's/^ps5-vulkan = .*rev = "\([0-9a-f]*\)".*/\1/p' "$rust/Cargo.toml")
version=$(sed -n '/^\[workspace.package\]/,/^$/s/^version = "\(.*\)"/\1/p' "$rust/Cargo.toml")

fail() { echo "$*" >&2; exit 2; }
[[ $version =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || fail "version $version"
content=$(printf '%02d.%03d.%03d' "${BASH_REMATCH[@]:1}")
grep -q "\"contentVersion\": \"$content\"" "$rust/sce_sys/param.json" ||
    fail "param.json's contentVersion is not $content"
grep -q "version $version" "$rust/NOTICE.md" || fail "NOTICE.md is not of version $version"
for revision in "$vulkan_revision" "$mesa_revision" "$sdk_revision" "$crate_revision"; do
    grep -q "$revision" "$rust/NOTICE.md" || fail "NOTICE.md does not name $revision"
done

# One revision of a repository, without its history.
fetch() {
    local folder=$work/$1 revision=$2
    [[ -d $folder/.git ]] || git init --quiet "$folder"
    git -C "$folder" cat-file -e "$revision^{commit}" 2>/dev/null ||
        git -C "$folder" fetch --quiet --depth 1 "$owner/$1" "$revision"
}
fetch PS5_Vulkan "$vulkan_revision" &
fetch PS5_Mesa "$mesa_revision" &
fetch PS5_PayloadSDK "$sdk_revision" &
for _ in 1 2 3; do wait -n; done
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
sha256 = hashlib.sha256(package.read_bytes()).hexdigest()
(out / "SHA256SUMS").write_text(f"{sha256}  {package.name}\n", encoding="utf-8")
print(f"{package.name}: {len(sums)} files, {package.stat().st_size / 1e6:.0f} MB, {sha256}")
PY
