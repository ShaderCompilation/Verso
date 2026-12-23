#!/usr/bin/env bash
# Builds Verso's optimized Android app and installs it on your phone.
#
#   scripts/android-deploy.sh [--full] [--no-build] [--no-launch] [--serial <serial>]
#
# The app is the `optimized` build type: release code, not debuggable, signed
# with the debug key, so it installs over the debug app and keeps its data.
# By default it builds that APK, installs it and launches it. The native code
# is built only for the device's ABI and with the quick mobile-dev profile.
#
# Options:
#   --full             build the native code exactly as a release does (slow);
#                      use it to measure speed
#   --no-build         install the last built APK instead of building it
#   --no-launch        install only; don't start the app
#   --serial <serial>  install on this device (default: the one phone
#                      attached; same as setting ANDROID_SERIAL)
#
# Needs adb; a build also needs the Android SDK, the NDK and cargo-ndk.
# The build itself is scripts/android-dev.sh build --optimized --fast.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEV="$ROOT/scripts/android-dev.sh"

BUILD=1
FULL=0
LAUNCH=1
SERIAL="${ANDROID_SERIAL:-}"

usage() {
    sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
    echo "$0: $*" >&2
    exit 2
}

count_lines() {
    printf '%s\n' "$1" | sed '/^$/d' | wc -l
}

while [ $# -gt 0 ]; do
    case "$1" in
        --full) FULL=1; shift ;;
        --no-build) BUILD=0; shift ;;
        --no-launch) LAUNCH=0; shift ;;
        --serial)
            [ $# -ge 2 ] || die "--serial requires a value"
            SERIAL="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            usage >&2
            exit 2
            ;;
    esac
done

[ -x "$DEV" ] || die "missing $DEV"

# Prefer the phone when emulators are attached too, so this works while a debug
# session leaves an emulator running.
if [ -z "$SERIAL" ]; then
    command -v adb >/dev/null 2>&1 || die "adb not found (set ANDROID_HOME or add platform-tools to PATH)"
    all="$(adb devices | awk 'NR > 1 && NF >= 2 && $2 == "device" { print $1 }')"
    phones="$(printf '%s\n' "$all" | grep -v '^emulator-' || true)"
    if [ "$(count_lines "$phones")" -eq 1 ]; then
        SERIAL="$(printf '%s\n' "$phones" | sed '/^$/d')"
    elif [ "$(count_lines "$all")" -eq 1 ]; then
        SERIAL="$(printf '%s\n' "$all" | sed '/^$/d')"
    elif [ "$(count_lines "$all")" -eq 0 ]; then
        die "no Android device or emulator attached (connect the phone over USB)"
    else
        die "more than one Android device attached; choose one with --serial (see: adb devices)"
    fi
fi
export ANDROID_SERIAL="$SERIAL"

if [ "$BUILD" -eq 1 ]; then
    abi="$(adb -s "$SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r')"
    [ -n "$abi" ] || die "could not read the ABI of $SERIAL (check: adb devices)"
    build_args=(--optimized --abi "$abi")
    [ "$FULL" -eq 1 ] || build_args+=(--fast)
    echo "==> Building the optimized APK for $abi"
    "$DEV" build "${build_args[@]}"
fi

echo "==> Installing on $SERIAL"
"$DEV" install --optimized

if [ "$LAUNCH" -eq 1 ]; then
    echo "==> Launching Verso"
    "$DEV" run
fi

echo "==> Done."
