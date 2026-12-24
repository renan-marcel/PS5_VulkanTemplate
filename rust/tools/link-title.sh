#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Link the Rust samples with RADV and make the title's folder.
#
#   link-title.sh LIBRARY PS5_VULKAN RADV_ARCHIVE OUT
#
# LIBRARY       libsamples_ps5.a, from `check.sh release`
# PS5_VULKAN    a PS5_Vulkan checkout after `make deps` and `make`
# RADV_ARCHIVE  libvulkan_radeon.ps5.a, from its tools/build-radv.sh
# OUT           gets the title's folder and the link's reports
set -euo pipefail
library=$(realpath "${1:?library}") vulkan=$(realpath "${2:?PS5_Vulkan}")
archive=$(realpath "${3:?RADV archive}")
mkdir -p "${4:?output folder}"
out=$(realpath "$4")
rust=$(realpath "$(dirname "$0")/..")
sdk=$vulkan/.deps/native/ps5-payload-sdk
tool=$vulkan/build/host/ps5-native-tool
title=$(sed -n 's/.*"titleId": "\(PPSA[0-9]*\)".*/\1/p' "$rust/sce_sys/param.json")
nm=$sdk/bin/llvm-nm
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT

for file in "$tool" "$sdk/bin/prospero-lld" "$vulkan/tools/radv-link.sh" "$vulkan/runtime/libc.prx"; do
    [[ -e $file ]] || { echo "missing $file" >&2; exit 2; }
done
cc() { PS5_PAYLOAD_SDK=$sdk sh "$vulkan/tooling/prospero-clang18" "$@"; }
cc -std=c++20 -O2 -fno-exceptions -fno-rtti -c "$vulkan/tooling/native/app_crt.cpp" -o "$work/crt.o"
# RADV calls two system libraries that the SDK does not have. These name them.
stub() {
    cc -std=c11 -O2 -fPIC -c "$vulkan/vendor/ps5/sdk/stubs/$2_canary_link_stub.c" -o "$work/$1.o"
    "$sdk/bin/prospero-lld" --shared -soname "$1.prx" -o "$work/$1.so" "$work/$1.o"
}
stub libSceAgc agc
stub libSceAgcDriver agc_driver

# The recipe writes a small file to the root that it receives.
mkdir "$work/recipe"
ln -s "$vulkan/tooling" "$work/recipe/tooling"
# shellcheck source=/dev/null
source "$vulkan/tools/radv-link.sh"
radv_link_recipe "$work/recipe" "$sdk" "$archive"
"$sdk/bin/prospero-lld" "${radv_linker_script[@]}" --eh-frame-hdr "${radv_link_flags[@]}" \
    --version-script "$vulkan/tooling/native/app-symbols.map" --exclude-libs=ALL \
    -Map="$out/link.map" -e _start -o "$work/title.elf" \
    "$work/crt.o" "$library" "$work/libSceAgc.so" "$work/libSceAgcDriver.so" \
    "${radv_link_inputs[@]}" --as-needed "$sdk"/target/lib/*.so

# These libraries define names for the linker that a title cannot load. Such an
# import is null, and its first call jumps to address zero.
"$nm" -D --undefined-only "$work/title.elf" |
    awk '$1 == "U" {sub(/@.*/, "", $2); print $2}' | sort -u >"$out/imports.txt"
for lib in "$sdk"/target/lib/*.so "$work"/*.so; do
    case ${lib##*/} in libkernel_sys.so | libScePosixForWebKit.so) continue ;; esac
    "$nm" -D --defined-only "$lib" | awk '{print $NF}'
done | sort -u >"$work/exports.txt"
missing=$(comm -23 "$out/imports.txt" "$work/exports.txt")
[[ -z $missing ]] || { echo "imports without a module: $missing" >&2; exit 1; }

"$tool" link --in "$work/title.elf" --out "$work/eboot.elf" --stub-dir "$sdk/target/lib" \
    --stub "$work/libSceAgc.so" --stub "$work/libSceAgcDriver.so" \
    --module-sdk 0x02000009 --companion-sdk 0x08050001 --file-name eboot.elf
folder=$out/$title
mkdir -p "$folder/sce_sys" "$folder/sce_module"
"$tool" self --sign --in "$work/eboot.elf" --out "$folder/eboot.bin" --magic 0x1D3D154F
"$tool" self --inspect --file "$folder/eboot.bin" >"$out/inspect.txt"
cp "$rust/sce_sys/param.json" "$rust/../ps5/sce_sys/icon0.png" "$folder/sce_sys/"
(cd "$vulkan/runtime" && sha256sum --check --strict --quiet libc.prx.sha256)
cp "$vulkan/runtime/libc.prx" "$folder/sce_module/"
cp "$vulkan/LICENSE" "$folder/LICENSE.txt"
cp "$rust/NOTICE.md" "$folder/"
[[ -f $rust/assets/NOTICES.txt ]] || { echo "run tools/assets.py first" >&2; exit 2; }
# Nothing of an older build may stay.
[[ ! -d $folder/assets ]] || rm -r "$folder/assets"
mkdir -p "$folder/assets"
cp -r "$rust/assets/." "$folder/assets/"
(cd "$folder" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum >"$out/SHA256SUMS")
echo "$title: $folder, eboot.bin $(stat -c %s "$folder/eboot.bin") bytes"
