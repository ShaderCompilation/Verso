#!/usr/bin/env bash
# Checks that the native libraries (crengine, MuPDF, Hunspell) build and link
# for Android, for phones (arm64), the emulator (x86_64) and 32-bit devices
# (armv7), and that verso-core builds there:
#
#   scripts/check-core-android.sh [cargo build options, e.g. --release]
#
# Builds each native crate with its tests and examples, and verso-core with
# its library and tests, as Android programs, then all the C and C++ archives,
# whole, into one shared library like the app's, so a symbol Android lacks
# fails here even where no test reaches it. Nothing runs.
#
# Needs the Rust targets and an NDK: ANDROID_NDK_HOME, or the newest one in
# ANDROID_HOME (default ~/Android/Sdk).
set -euo pipefail

cd "$(dirname "$0")/.."
# shellcheck source=../mobile/toolchain.env
source mobile/toolchain.env
API=26 # the app's minSdk
TARGETS=(aarch64-linux-android x86_64-linux-android armv7-linux-androideabi)
PACKAGES=(crengine-sys mupdf-sys hunspell-sys)

die() { echo "error: $*" >&2; exit 1; }

NDK="${ANDROID_NDK_HOME:-}"
if [ -z "$NDK" ]; then
    SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
    NDK="$(find "$SDK/ndk" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort -V | tail -1 || true)"
    [ -n "$NDK" ] || die "no Android NDK in $SDK/ndk; install one (sdkmanager 'ndk;$ANDROID_NDK_VERSION') or set ANDROID_NDK_HOME"
fi
BIN="$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin)"
[ -x "$BIN/llvm-ar" ] || die "no NDK toolchain in $NDK"
echo "==> NDK $NDK, API $API"

for target in "${TARGETS[@]}"; do
    rustc --print target-libdir --target "$target" | xargs test -d || die "run: rustup target add $target"
    # The NDK names its 32-bit ARM compiler armv7a, Rust the target armv7.
    clang="$BIN/${target/#armv7-/armv7a-}$API-clang"
    [ -x "$clang" ] || die "the NDK has no $clang"
    var="${target//-/_}"
    export "CC_$var=$clang" "CXX_$var=$clang++" "AR_$var=$BIN/llvm-ar" "CARGO_TARGET_${var^^}_LINKER=$clang"

    echo "==> $target: tests and examples"
    messages="$(cargo build --target "$target" "${PACKAGES[@]/#/--package=}" --lib --tests --examples \
        --message-format=json-render-diagnostics "$@")"

    echo "==> $target: verso-core"
    cargo build --target "$target" --package=verso-core --lib --tests "$@"

    echo "==> $target: one shared library"
    archives=()
    for package in "${PACKAGES[@]}"; do
        out="$(grep '"reason":"build-script-executed"' <<<"$messages" | grep "/$package[#@/]" |
            sed -n 's/.*"out_dir":"\([^"]*\)".*/\1/p' | sort -u)"
        [ -d "$out" ] || die "no single build output for $package: $out"
        archives+=("$out"/lib*.a)
    done
    lib="target/$target/libverso-native-check.so"
    "$clang++" -shared -static-libstdc++ -Wl,-z,defs -Wl,--whole-archive "${archives[@]}" \
        -Wl,--no-whole-archive -lm -llog -o "$lib"
    if "$BIN/llvm-readelf" -d "$lib" | grep -q 'NEEDED.*c++'; then
        die "$lib needs a shared C++ library"
    fi
    echo "    ${#archives[@]} archives linked"
done
echo "==> OK"
