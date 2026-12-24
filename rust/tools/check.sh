#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Check the Rust samples without a console.
#
#   check.sh lint              formatting and Clippy, for the PC and the console
#   check.sh test              unit and fault tests
#   check.sh host OUT          draw every sample with the PC's Vulkan driver, under
#                              the validation layers, and save the pictures in OUT
#   check.sh release OUT       build the title's library for the console in OUT
#
# The parts are independent and may run at the same time with different
# CARGO_TARGET_DIR folders.
set -euo pipefail
part=${1:?lint, test, host or release}
out=${2:+$(mkdir -p "$2" && realpath "$2")}
cd "$(dirname "$0")/.."
target=x86_64-unknown-freebsd
title=samples-ps5
case $part in
    lint)
        cargo fmt --all -- --check
        cargo clippy --workspace --exclude "$title" --all-targets --locked -- -D warnings
        # The title has its own panic handler, so only its library is checked.
        cargo clippy -p "$title" --target "$target" --locked -- -D warnings
        ;;
    test)
        # The PC program has no tests, and needs the Vulkan loader to link.
        cargo test --workspace --exclude "$title" --exclude host --locked
        ;;
    host)
        : "${out:?output folder}"
        cargo build --release -p host --locked
        bin=$(cargo metadata --format-version 1 --no-deps --locked |
            sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/host
        export VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation VK_KHRONOS_VALIDATION_VALIDATE_SYNC=true
        export VK_LOADER_DEBUG=layer
        grep -ho 'name: "[a-z_]*"' crates/app/src/samples/*.rs | cut -d'"' -f2 | while read -r sample; do
            log=$out/$sample.log
            "$bin" "$sample" "${FRAMES:-300}" "$out" >"$log" 2>&1 || { cat "$log"; exit 1; }
            grep -E '^(sample|GPU|screen)' "$log"
            # A missing layer would be as silent as a correct program.
            grep -q 'Insert instance layer "VK_LAYER_KHRONOS_validation"' "$log" ||
                { echo "$sample: the validation layers were not loaded" >&2; exit 1; }
            if grep -E 'VUID|SYNC-HAZARD|Validation (Error|Warning)' "$log"; then
                echo "$sample: the validation layers complained" >&2
                exit 1
            fi
        done
        ;;
    release)
        : "${out:?output folder}"
        cargo build --release --target "$target" -p "$title" --locked
        cp "${CARGO_TARGET_DIR:-target}/$target/release/libsamples_ps5.a" "$out/"
        ;;
    *) exit 2 ;;
esac
