#!/usr/bin/env bash
# Builds and signs the Android app for publishing and keeps the symbols that
# its crash reports need.
#
#   scripts/package-android.sh
#
# Builds and checks two release APKs (verifyReleaseHygiene) from a clean
# checkout, one for 64-bit devices and one for 32-bit ARM, signs them (asks for
# the key's password once), then writes:
#   target/package-android/<version>/verso-<version>.apk, verso-<version>-armv7.apk
#       and COMMIT beside them
#   $VERSO_SYMBOLS_DIR/<versionCode>-<commit>-<start of the unsigned APK's SHA-256>/
#       for each APK, the native libraries with symbols, R8's mapping.txt and
#       that SHA-256
# Both have the same app ID, versionCode and key: a device installs the one that fits.
# The version is crates/verso-mobile's. scripts/release-android.sh publishes it.
#
# VERSO_ANDROID_KEY is the keystore, ~/.android-keys/verso-release.jks by
# default, with the key under the alias "verso". Every release must be signed
# with the same key: Android refuses an update signed with another.
#
# VERSO_SYMBOLS_DIR is ~/.local/share/verso/android-symbols by default: outside
# the checkout, so no clean or rebuild removes it. Nothing there is ever
# replaced. Back it up: without it, reports from that build can't be read.
# Read one with:
#   scripts/symbolicate-android.sh <report-dir> "$VERSO_SYMBOLS_DIR"
#
# It doesn't publish. Publish only APKs this script made.
set -euo pipefail

cd "$(dirname "$0")/.."

die() {
    echo "package-android.sh: $*" >&2
    exit 1
}
usage() {
    sed -n '2,/^set /p' scripts/package-android.sh | sed '$d' | sed 's/^# \{0,1\}//'
}

case "${1:-}" in
    "") ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
esac

[ -z "$(git status --porcelain --ignore-submodules=none)" ] ||
    die "the checkout has uncommitted changes, and the build is named after its commit"
KEY="${VERSO_ANDROID_KEY:-$HOME/.android-keys/verso-release.jks}"
[ -f "$KEY" ] || die "no signing key at $KEY"
TOOLS="$(printf '%s\n' "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/ | sort -V | tail -1)"
[ -x "$TOOLS/apksigner" ] || die "no Android build-tools (set ANDROID_HOME)"
NDK="$(sed -n 's/^ANDROID_NDK_VERSION=//p' mobile/toolchain.env)"
READELF="$(echo "${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/$NDK"/toolchains/llvm/prebuilt/*/bin/llvm-readelf)"
[ -x "$READELF" ] || die "no NDK $NDK (set ANDROID_HOME)"
VERSION="$(cargo pkgid -p verso-mobile | sed 's/.*[#@]//')"
KEEP="${VERSO_SYMBOLS_DIR:-$HOME/.local/share/verso/android-symbols}"
BUILT=mobile/androidApp/build/outputs

mkdir -p "$KEEP"
TMP="$(mktemp -d "$KEEP/.new.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
build_id() { "$READELF" --notes "$1" | sed -n 's/.*Build ID: //p'; }

# Builds the APK with exactly the ABIs in $2 (comma-separated), leaves it
# unsigned as $TMP/$1.apk and keeps its symbols. Every build writes to the same
# folders in $BUILT, so nothing of one may be read after the next starts.
build() {
    local name="$1" abis="$2" apk code build symbols sum to abi id packaged
    # Explicit values, so that nothing in a gradle.properties changes a release.
    mobile/gradlew -p mobile :androidApp:verifyReleaseHygiene -Pverso.rustProfile=mobile \
        -Pverso.abis="$abis" -Pverso.minify=true -Pverso.checkApp=false

    apk="$BUILT/apk/release/androidApp-release-unsigned.apk"
    [ -f "$apk" ] || die "Gradle left no $apk"
    code="$(sed -n 's/.*"versionCode": *\([0-9]*\).*/\1/p' "$BUILT/apk/release/output-metadata.json" | head -1)"
    [ "${code:-0}" -gt 0 ] || die "the APK has no versionCode"
    build="$code-$(git rev-parse --short=12 HEAD)"
    symbols="$BUILT/symbols/$build/release"
    [ -f "$symbols/mapping.txt" ] || die "Gradle left no symbols in $symbols"
    sum="$(sha256sum "$apk" | cut -d' ' -f1)"
    to="$KEEP/$build-${sum:0:12}"

    packaged="$(unzip -Z1 "$apk" 'lib/*' | cut -d/ -f2 | sort -u | paste -sd,)" || true
    [ "$packaged" = "$(tr , '\n' <<<"$abis" | sort | paste -sd,)" ] ||
        die "the APK for $abis has native code for ${packaged:-nothing}"
    for abi in ${abis//,/ }; do
        unzip -p "$apk" "lib/$abi/libverso_mobile.so" >"$TMP/packaged.so"
        id="$(build_id "$TMP/packaged.so")"
        [ -n "$id" ] && [ "$id" = "$(build_id "$symbols/$abi/libverso_mobile.so")" ] ||
            die "the symbols in $symbols/$abi aren't those of the APK"
    done
    rm "$TMP/packaged.so"

    if [ ! -d "$to" ]; then
        mkdir "$TMP/symbols"
        cp -R "$symbols/." "$TMP/symbols/"
        echo "$sum  androidApp-release-unsigned.apk" >"$TMP/symbols/SHA256SUMS"
        mv -T "$TMP/symbols" "$to"
    fi
    cp "$apk" "$TMP/$name.apk"
    CODE="$code"
    KEPT+=("$to")
}
CODE=""
KEPT=()
MAIN="verso-$VERSION"
ARMV7="verso-$VERSION-armv7"
build "$MAIN" arm64-v8a,x86_64
build "$ARMV7" armeabi-v7a

# Not in target/package/: an e-reader release may have the same version.
OUT="target/package-android/$VERSION"
rm -rf "$OUT" && mkdir -p "$OUT"
echo "==> signing with $KEY"
printf '\a' # so that the prompt is noticed
IFS= read -r -s -p "Password of the key: " password || die "no password"
echo
for name in "$MAIN" "$ARMV7"; do
    # printf is the shell's own, so the password is on no command line.
    printf '%s\n' "$password" | "$TOOLS/apksigner" sign --ks "$KEY" --ks-key-alias verso --ks-pass stdin \
        --v4-signing-enabled false --out "$TMP/signed.apk" "$TMP/$name.apk" || die "signing failed"
    "$TOOLS/apksigner" verify --print-certs "$TMP/signed.apk" | grep 'certificate SHA-256' ||
        die "the signed $name.apk doesn't verify"
    "$TOOLS/zipalign" -c -P 16 4 "$TMP/signed.apk" || die "the signed $name.apk isn't aligned"
    mv "$TMP/signed.apk" "$OUT/$name.apk"
    echo "==> $OUT/$name.apk (versionCode $CODE)"
done
unset password
# Last: release-android.sh takes the files only with this.
git rev-parse HEAD >"$OUT/COMMIT"

printf '==> symbols kept in %s (back this up)\n' "${KEPT[@]}"
