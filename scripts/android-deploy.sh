#!/usr/bin/env bash
# Builds Verso's optimized Android app and installs it on your phone.
#
#   scripts/android-deploy.sh [--release-key] [--full] [--no-build] [--no-launch]
#                             [--check-app] [--serial <serial>]
#
# The app is the `optimized` build type: release code, not debuggable, signed
# with the debug key, so it installs over the debug app and keeps its data.
# By default it builds that APK, installs it and launches it. The native code
# is built only for the device's ABI and with the quick mobile-dev profile.
#
# Options:
#   --release-key      sign with the release key instead (asks for its password),
#                      so the app installs over a published Verso and keeps its
#                      data. Not for publishing: use scripts/package-android.sh
#   --full             build the native code exactly as a release does (slow);
#                      use it to measure speed
#   --no-build         install the last built APK instead of building it
#   --no-launch        install only; don't start the app
#   --check-app        deploy "Verso check" (app.versoreader.check), the second
#                      app with its own data, instead of Verso
#   --serial <serial>  install on this device (default: the one phone
#                      attached; same as setting ANDROID_SERIAL)
#
# VERSO_ANDROID_KEY is the release keystore, ~/.android-keys/verso-release.jks by
# default, with the key under the alias "verso".
#
# Needs adb; a build also needs the Android SDK, the NDK and cargo-ndk.
# The build itself is scripts/android-dev.sh build --optimized --fast.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEV="$ROOT/scripts/android-dev.sh"

BUILD=1
FULL=0
RELEASE_KEY=0
LAUNCH=1
CHECK_APP=0
SERIAL="${ANDROID_SERIAL:-}"

usage() {
    sed -n '2,/^set /p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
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
        --release-key) RELEASE_KEY=1; shift ;;
        --full) FULL=1; shift ;;
        --no-build) BUILD=0; shift ;;
        --no-launch) LAUNCH=0; shift ;;
        --check-app) CHECK_APP=1; shift ;;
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
if [ "$RELEASE_KEY" -eq 1 ]; then
    [ "$CHECK_APP" -eq 0 ] || die "--release-key is for Verso itself, not with --check-app"
    KEY="${VERSO_ANDROID_KEY:-$HOME/.android-keys/verso-release.jks}"
    [ -f "$KEY" ] || die "no signing key at $KEY"
    TOOLS="$(printf '%s\n' "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/ | sort -V | tail -1)"
    [ -x "$TOOLS/apksigner" ] || die "no Android build-tools (set ANDROID_HOME)"
fi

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

if [ "$RELEASE_KEY" -eq 1 ]; then
    # Asked and checked before the build, so that nobody has to wait for the prompt.
    IFS= read -r -s -p "Password of $KEY: " password || die "no password"
    echo
    # keytool lists a keystore without checking an empty password.
    [ -n "$password" ] || die "no password"
    # printf is the shell's own, so the password is on no command line.
    printf '%s\n' "$password" | keytool -list -keystore "$KEY" -alias verso >/dev/null 2>&1 ||
        die "can't open the key \"verso\" in $KEY (wrong password?)"
fi

if [ "$BUILD" -eq 1 ]; then
    abi="$(adb -s "$SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r')"
    [ -n "$abi" ] || die "could not read the ABI of $SERIAL (check: adb devices)"
    build_args=(--optimized --abi "$abi")
    [ "$FULL" -eq 1 ] || build_args+=(--fast)
    [ "$CHECK_APP" -eq 0 ] || build_args+=(--check-app)
    [ "$RELEASE_KEY" -eq 0 ] || build_args+=(--release-version)
    echo "==> Building the optimized APK for $abi"
    "$DEV" build "${build_args[@]}"
fi

if [ "$RELEASE_KEY" -eq 1 ]; then
    built="$ROOT/mobile/androidApp/build/outputs/apk/optimized"
    [ -f "$built/androidApp-optimized.apk" ] || die "no APK in $built; run without --no-build"
    # With --no-build, the last build may have been another kind.
    grep -q '"applicationId": "app.versoreader"' "$built/output-metadata.json" &&
        grep -Eq '"versionCode": *[1-9]' "$built/output-metadata.json" ||
        die "the last build wasn't made for --release-key; run without --no-build"
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT
    echo "==> Signing with $KEY"
    printf '%s\n' "$password" | "$TOOLS/apksigner" sign --ks "$KEY" --ks-key-alias verso --ks-pass stdin \
        --v4-signing-enabled false --out "$TMP/verso.apk" "$built/androidApp-optimized.apk" || die "signing failed"
    unset password
    echo "==> Installing on $SERIAL"
    adb -s "$SERIAL" install -r "$TMP/verso.apk"
else
    echo "==> Installing on $SERIAL"
    install_args=(--optimized)
    [ "$CHECK_APP" -eq 0 ] || install_args+=(--check-app)
    "$DEV" install "${install_args[@]}"
fi

if [ "$LAUNCH" -eq 1 ]; then
    echo "==> Launching Verso"
    if [ "$CHECK_APP" -eq 1 ]; then
        "$DEV" run --check-app
    else
        "$DEV" run
    fi
fi

echo "==> Done."
