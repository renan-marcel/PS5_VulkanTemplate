#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Check the Rust samples without a console.
#
#   check.sh lint              formatting and Clippy, for the PC and the console
#   check.sh test              unit and fault tests
#   check.sh host OUT          draw every sample with the PC's Vulkan driver, under
#                              the validation layers, save the pictures in OUT and
#                              compare them with the original demo's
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
        check() {
            local sample=$1 log=$out/$1.log
            # Measuring must not change the pictures.
            local settings=(brief measure)
            # Fine details depend on the size, and the original drew at 3840x2160.
            case $sample in computeparticles|imgui|indirectdraw) settings+=(large) ;; esac
            [[ ! -f reference/$sample.png ]] || settings+=(large)
            "$bin" "$sample" "$out" "${settings[@]}" >"$log" 2>&1 || { cat "$log"; return 1; }
            grep -E '^(sample|GPU|screen)' "$log"
            # A missing layer would be as silent as a correct program.
            grep -q 'Insert instance layer "VK_LAYER_KHRONOS_validation"' "$log" ||
                { echo "$sample: the validation layers were not loaded" >&2; return 1; }
            if grep -E 'VUID|SYNC-HAZARD|Validation (Error|Warning)' "$log"; then
                echo "$sample: the validation layers complained" >&2
                return 1
            fi
            # The original draws its settings over the left side, except on complete
            # interfaces. Another GPU made its
            # pictures, and fine textures differ a little.
            local reference=../ps5/reference/$sample.png
            local box=(15 0 85 100)
            # The samples that the original does not have were drawn on a PC.
            [[ ! -f reference/$sample.png ]] ||
                { reference=reference/$sample.png box=(0 0 100 100); }
            case $sample in imgui|ui*) box=(0 0 100 100) ;; esac
            [[ ! -f $reference ]] ||
                python3 tools/compare.py "$out/screenshots/$sample.ppm" "$reference" \
                    --box "${box[@]}" --tolerance 1
        }
        samples=$(grep -ho '^    name: "[a-z_]*"' crates/app/src/samples/*.rs | cut -d'"' -f2)
        # The measurements over a picture, which is not compared.
        cover() {
            local log=$out/overlay.log
            mkdir -p "$out/overlay"
            "$bin" bloom "$out/overlay" brief measure overlay >"$log" 2>&1 &&
                grep -q '^GPU: [0-9.]* ms' "$log" &&
                ! grep -E 'VUID|SYNC-HAZARD|Validation (Error|Warning)' "$log"
        }
        cover || { cat "$out/overlay.log"; exit 1; }
        # A busy CPU for longer than the limit is noticed once, and so is its end.
        stop() {
            local log=$out/watch.log
            mkdir -p "$out/overlay"
            "$bin" freezediagnostic "$out/overlay" "frames 20" "watch 2" >"$log" 2>&1 &&
                [[ $(grep -c '^no progress for 2' "$log") == 1 ]] &&
                [[ $(grep -c '^it went on after 2' "$log") == 1 ]]
        }
        stop || { cat "$out/watch.log"; exit 1; }
        # What the GPU does, for the parts without a picture.
        "$bin" check "$out" >"$out/check.log" 2>&1 && grep '^check' "$out/check.log" &&
            grep -q 'Insert instance layer "VK_LAYER_KHRONOS_validation"' "$out/check.log" &&
            ! grep -E 'VUID|SYNC-HAZARD|Validation (Error|Warning)' "$out/check.log" ||
            { cat "$out/check.log"; exit 1; }
        # A short benchmark, whose files must agree with each other.
        "$bin" shadowmapping "$out" "benchmark 3 12 2" >"$out/benchmark.log" 2>&1 ||
            { cat "$out/benchmark.log"; exit 1; }
        python3 tools/bench.py "$out/benchmarks/shadowmapping.json"
        # The report has its numbers, and says what nobody measured.
        python3 tools/report.py "$out/benchmarks" >"$out/report.md"
        grep -q 'llvmpipe' "$out/report.md" && grep -q 'PS5 Pro | não medido' "$out/report.md"
        # Independent processes, so they may share the machine.
        jobs=()
        # What other samples can start with, from the list in each.
        others=$(sed -n '/^    name: "/{s/.*name: "\([a-z_]*\)".*/\1/;h}
            /VARIANTS:/{:a;/;$/!{N;ba};s/\n */ /g;s/.*= &\[//;s/[],;"]/ /g;G;s/\(.*\)\n\(.*\)/\2 \1/p}' \
            crates/app/src/samples/*.rs | while read -r name list; do
                for variant in $list; do echo "$name.$variant"; done
            done)
        # The slowest ones first, so that none is left alone at the end.
        slow='orbitalstation orbitalstation.room orbitalstation.door orbitalstation.corridor orbitalstation.economy orbitalstation.high orbitalstation.plain orbitalstation.alarm orbitalstation.ways orbitalstation.balanced orbitalstation.quality orbitalstation.extreme orbitalstation.switch temporalupscale temporalupscale.720 temporalupscale.1440 instancing computeparticles rayquery indirectdraw'
        rest=$(printf '%s\n' $samples $others | grep -vxF "$(printf '%s\n' $slow)")
        for sample in $slow $rest; do
            while (($(jobs -pr | wc -l) >= ${JOBS:-20})); do sleep 0.1; done
            check "$sample" &
            jobs+=($!)
        done
        failed=0
        for job in "${jobs[@]}"; do wait "$job" || failed=1; done
        # Two ways to the same picture, or to a part of it in percent.
        while read -r one other tolerance box; do
            # Fine details depend on the size.
            for name in "$one" "$other"; do head -n 2 "$out/screenshots/$name.ppm" | tail -n 1; done |
                uniq | wc -l | grep -qx 1 || { echo "$one and $other have two sizes" >&2; failed=1; }
            python3 tools/compare.py "$out/screenshots/$one.ppm" "$out/screenshots/$other.ppm" \
                --tolerance "$tolerance" ${box:+--box $box} || { echo "$one and $other differ" >&2; failed=1; }
        done <tools/equal.txt
        python3 tools/areas.py tools/areas.txt "$out/screenshots" || failed=1
        exit $failed
        ;;
    release)
        : "${out:?output folder}"
        # Benchmarks name the commit that they measured.
        SAMPLES_COMMIT=${SAMPLES_COMMIT:-$(git rev-parse HEAD 2>/dev/null || true)}
        [[ -z $SAMPLES_COMMIT ]] || export SAMPLES_COMMIT
        cargo build --release --target "$target" -p "$title" --locked
        cp "${CARGO_TARGET_DIR:-target}/$target/release/libsamples_ps5.a" "$out/"
        ;;
    *) exit 2 ;;
esac
