#!/usr/bin/env bash
# Builds, installs, runs and captures Verso's Android app on a device or emulator.
#
#   scripts/android-dev.sh build [--optimized [--fast] [--release-version]] [--abi <abi>]
#   scripts/android-dev.sh install [--optimized]
#   scripts/android-dev.sh run [options]
#   scripts/android-dev.sh capture [options] [out]
#   scripts/android-dev.sh reset [--dry-run]
#
# Every command takes:
#   --check-app                use "Verso check" (app.versoreader.check), a second app with
#                              its own data, instead of Verso. On a phone with a real library,
#                              check and test with this one. Build, install and run must agree.
#
# Build and install options:
#   --optimized                use the optimized build type (release code, debug key)
#   --fast                     with --optimized: build the native code with the quick
#                              mobile-dev profile; don't measure speed with it
#   --release-version          with --optimized: give the app a release's versionCode, which
#                              it needs to install over a release
#   --abi <abi>                build native code only for this ABI: arm64-v8a, x86_64 or armeabi-v7a
#                              (default: arm64-v8a and x86_64)
#
# Deterministic comparison options (for `run` and `capture`):
#   --scenario <name>          debug scenario: home (default), empty, single, first-launch, last-pages, folders, stats, audio, listening, readaloud, normal
#                              (refused when the installed app isn't a debug build)
#   --no-reset                 keep existing scenario state instead of resetting it
#   --locale <tag>             app locale tag (e.g. en, es, ru, system)
#   --window <WxH[@dpi]>       usable dp size (e.g. 390x844 or 390x844@480, or reset)
#   --font-scale <scale>       system font scale (e.g. 1.0, 1.3, 1.5, 2.0)
#   --theme <mode>             light, dark, or system
#   --reduced-motion <on|off>  disable or restore animations and transitions
#   --wait <seconds>           settle delay before capture (default: 2 when launching)
#   --dry-run                  print adb commands without running them
#
# `build` runs Gradle in mobile/, which builds verso-mobile with cargo-ndk and
# generates the UniFFI Kotlin bindings.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APK_DEBUG="$ROOT/mobile/androidApp/build/outputs/apk/debug/androidApp-debug.apk"
APK_OPTIMIZED="$ROOT/mobile/androidApp/build/outputs/apk/optimized/androidApp-optimized.apk"
PACKAGE=app.versoreader
ACTIVITY="$PACKAGE/app.versoreader.MainActivity"
CHECK_APP=0

DRY_RUN=0
OPTIMIZED=0
SCENARIO=""
RESET_SCENARIO=1
LOCALE=""
WINDOW=""
FONT_SCALE=""
THEME=""
REDUCED_MOTION=""
WAIT_SECS=""
HAS_LAUNCH_OPTS=0

usage() {
    sed -n '2,37p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
    echo "$0: $*" >&2
    exit 2
}

use_check_app() {
    CHECK_APP=1
    PACKAGE=app.versoreader.check
    ACTIVITY="$PACKAGE/app.versoreader.MainActivity"
}

# Both apps build to the same file, so the last build decides which one it is.
need_apk_of_package() {
    grep -q "\"applicationId\": \"$PACKAGE\"" "$(dirname "$1")/output-metadata.json" 2>/dev/null ||
        die "the last build at $1 isn't $PACKAGE; run $2 first"
}

adb_cmd() {
    if [ -n "${ANDROID_SERIAL:-}" ]; then
        if [ "$DRY_RUN" -eq 1 ]; then
            printf 'adb -s %q' "$ANDROID_SERIAL"
            printf ' %q' "$@"
            printf '\n'
            return
        fi
        adb -s "$ANDROID_SERIAL" "$@"
    else
        if [ "$DRY_RUN" -eq 1 ]; then
            printf 'adb'
            printf ' %q' "$@"
            printf '\n'
            return
        fi
        adb "$@"
    fi
}

need_device() {
    [ "$DRY_RUN" -eq 1 ] && return
    command -v adb >/dev/null 2>&1 || die "adb not found (set ANDROID_HOME or add platform-tools to PATH)"
    if [ -n "${ANDROID_SERIAL:-}" ]; then
        adb -s "$ANDROID_SERIAL" get-state >/dev/null 2>&1 ||
            die "Android device $ANDROID_SERIAL is not connected or ready (check: adb devices)"
        return
    fi
    local devices count
    devices="$(adb devices | awk 'NR > 1 && NF >= 2 && $1 != "*" { print $1 }')"
    count="$(printf '%s\n' "$devices" | sed '/^$/d' | wc -l)"
    if [ "$count" -eq 0 ]; then
        die "no Android device or emulator connected (start one with: emulator -avd verso5590)"
    fi
    if [ "$count" -gt 1 ]; then
        die "more than one Android device is attached; set ANDROID_SERIAL to choose one (check: adb devices)"
    fi
    adb get-state >/dev/null 2>&1 || die "Android device is not ready (unauthorized or offline; check: adb devices)"
}

apply_window() {
    local spec="$1"
    if [ "$spec" = "reset" ]; then
        adb_cmd shell wm size reset
        adb_cmd shell wm density reset
        return
    fi
    local dims="${spec%@*}"
    local dpi="480"
    if [[ "$spec" == *@* ]]; then
        dpi="${spec#*@}"
    fi
    [[ "$dims" =~ ^([0-9]+)x([0-9]+)$ ]] || die "invalid --window '$spec' (expected WxH[@dpi] or reset)"
    local w_dp="${BASH_REMATCH[1]}"
    local h_dp="${BASH_REMATCH[2]}"
    [[ "$dpi" =~ ^[0-9]+$ ]] && [ "$dpi" -gt 0 ] || die "invalid --window dpi '$dpi'"
    [ "$w_dp" -gt 0 ] && [ "$h_dp" -gt 0 ] || die "invalid --window dimensions '$dims'"
    local w_px=$(( (w_dp * dpi + 80) / 160 ))
    local h_px=$(( (h_dp * dpi + 80) / 160 ))
    adb_cmd shell wm density "$dpi"
    adb_cmd shell wm size "${w_px}x${h_px}"
}

apply_env_settings() {
    if [ -n "$WINDOW" ]; then
        apply_window "$WINDOW"
    fi
    if [ -n "$FONT_SCALE" ]; then
        [[ "$FONT_SCALE" =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "invalid --font-scale '$FONT_SCALE'"
        adb_cmd shell settings put system font_scale "$FONT_SCALE"
    fi
    if [ -n "$THEME" ]; then
        case "$THEME" in
            light) adb_cmd shell cmd uimode night no ;;
            dark) adb_cmd shell cmd uimode night yes ;;
            system) adb_cmd shell cmd uimode night auto ;;
            *) die "invalid --theme '$THEME' (expected light, dark, or system)" ;;
        esac
    fi
    if [ -n "$REDUCED_MOTION" ]; then
        local scale
        case "$REDUCED_MOTION" in
            on|true|1) scale="0" ;;
            off|false|0) scale="1" ;;
            *) die "invalid --reduced-motion '$REDUCED_MOTION' (expected on or off)" ;;
        esac
        adb_cmd shell settings put global window_animation_scale "$scale"
        adb_cmd shell settings put global transition_animation_scale "$scale"
        adb_cmd shell settings put global animator_duration_scale "$scale"
    fi
    if [ -n "$LOCALE" ]; then
        if [ "$LOCALE" = "system" ]; then
            adb_cmd shell cmd locale set-app-locales "$PACKAGE" --locales "" || true
        else
            adb_cmd shell cmd locale set-app-locales "$PACKAGE" --locales "$LOCALE" || true
        fi
    fi
}

# Only debug builds have scenarios; others would open the real library instead.
need_debug_app() {
    [ "$DRY_RUN" -eq 1 ] && return
    local package
    package="$(adb_cmd shell dumpsys package "$PACKAGE")"
    [[ "$package" == *DEBUGGABLE* ]] || die "--scenario needs the debug build of $PACKAGE; install it first"
}

launch_app() {
    local args=(shell am start -W -S -n "$ACTIVITY")
    if [ -n "$SCENARIO" ]; then
        args+=(--es verso.debug.scenario "$SCENARIO")
        if [ "$SCENARIO" != "normal" ] && [ "$SCENARIO" != "none" ] && [ "$SCENARIO" != "off" ]; then
            need_debug_app
            if [ "$RESET_SCENARIO" -eq 1 ]; then
                args+=(--ez verso.debug.reset true)
            else
                args+=(--ez verso.debug.reset false)
            fi
        fi
    fi
    if [ -n "$LOCALE" ]; then
        args+=(--es verso.debug.locale "$LOCALE")
    fi
    if [ -n "$THEME" ]; then
        args+=(--es verso.debug.theme "$THEME")
    fi
    if [ -n "$REDUCED_MOTION" ]; then
        case "$REDUCED_MOTION" in
            on|true|1) args+=(--ez verso.debug.reduced_motion true) ;;
            off|false|0) args+=(--ez verso.debug.reduced_motion false) ;;
        esac
    fi
    adb_cmd "${args[@]}"
}

parse_launch_options() {
    POSITIONAL=()
    while [ $# -gt 0 ]; do
        case "$1" in
            --scenario)
                [ $# -ge 2 ] || die "--scenario requires a value"
                SCENARIO="$2"
                HAS_LAUNCH_OPTS=1
                shift 2
                ;;
            --no-reset)
                RESET_SCENARIO=0
                shift
                ;;
            --check-app)
                use_check_app
                shift
                ;;
            --locale)
                [ $# -ge 2 ] || die "--locale requires a value"
                LOCALE="$2"
                HAS_LAUNCH_OPTS=1
                shift 2
                ;;
            --window)
                [ $# -ge 2 ] || die "--window requires a value"
                WINDOW="$2"
                HAS_LAUNCH_OPTS=1
                shift 2
                ;;
            --font-scale)
                [ $# -ge 2 ] || die "--font-scale requires a value"
                FONT_SCALE="$2"
                HAS_LAUNCH_OPTS=1
                shift 2
                ;;
            --theme)
                [ $# -ge 2 ] || die "--theme requires a value"
                THEME="$2"
                HAS_LAUNCH_OPTS=1
                shift 2
                ;;
            --reduced-motion)
                [ $# -ge 2 ] || die "--reduced-motion requires on or off"
                REDUCED_MOTION="$2"
                HAS_LAUNCH_OPTS=1
                shift 2
                ;;
            --wait)
                [ $# -ge 2 ] || die "--wait requires a number of seconds"
                [[ "$2" =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "invalid --wait '$2'"
                WAIT_SECS="$2"
                shift 2
                ;;
            --dry-run)
                DRY_RUN=1
                shift
                ;;
            --)
                shift
                POSITIONAL+=("$@")
                break
                ;;
            -*)
                die "unknown option: $1"
                ;;
            *)
                POSITIONAL+=("$1")
                shift
                ;;
        esac
    done
}

case "${1:-}" in
    build)
        shift
        fast=0
        release_version=0
        gradle_args=()
        while [ $# -gt 0 ]; do
            case "$1" in
                --optimized) OPTIMIZED=1; shift ;;
                --fast) fast=1; shift ;;
                --release-version) release_version=1; shift ;;
                --check-app) gradle_args+=("-Pverso.checkApp=true"); shift ;;
                --abi)
                    [ $# -ge 2 ] || die "--abi requires a value"
                    case "$2" in
                        arm64-v8a|x86_64|armeabi-v7a) gradle_args+=("-Pverso.abis=$2") ;;
                        *) die "unsupported --abi '$2' (expected arm64-v8a, x86_64 or armeabi-v7a)" ;;
                    esac
                    shift 2
                    ;;
                *) die "unknown option for build: $1" ;;
            esac
        done
        if [ "$fast" -eq 1 ]; then
            [ "$OPTIMIZED" -eq 1 ] || die "--fast needs --optimized (debug builds are always fast)"
            gradle_args+=("-Pverso.rustProfile=mobile-dev")
        fi
        if [ "$release_version" -eq 1 ]; then
            [ "$OPTIMIZED" -eq 1 ] || die "--release-version needs --optimized"
            gradle_args+=("-Pverso.releaseVersionCode=true")
        fi
        task=:androidApp:assembleDebug
        [ "$OPTIMIZED" -eq 0 ] || task=:androidApp:assembleOptimized
        exec "$ROOT/mobile/gradlew" -p "$ROOT/mobile" "$task" "${gradle_args[@]}"
        ;;
    install)
        shift
        while [ $# -gt 0 ]; do
            case "$1" in
                --optimized) OPTIMIZED=1; shift ;;
                --check-app) use_check_app; shift ;;
                *) die "unknown option for install: $1" ;;
            esac
        done
        if [ "$OPTIMIZED" -eq 1 ]; then
            apk="$APK_OPTIMIZED"
            build_hint="scripts/android-dev.sh build --optimized"
        else
            apk="$APK_DEBUG"
            build_hint="scripts/android-dev.sh build"
        fi
        [ "$CHECK_APP" -eq 0 ] || build_hint+=" --check-app"
        [ -f "$apk" ] || die "no APK at $apk; run $build_hint first"
        need_apk_of_package "$apk" "$build_hint"
        need_device
        adb_cmd install -r "$apk"
        ;;
    run)
        shift
        parse_launch_options "$@"
        [ "${#POSITIONAL[@]}" -eq 0 ] || die "unexpected argument to run: ${POSITIONAL[0]}"
        need_device
        apply_env_settings
        launch_app
        ;;
    capture)
        shift
        parse_launch_options "$@"
        [ "${#POSITIONAL[@]}" -le 1 ] || die "too many arguments to capture"
        need_device
        if [ "$HAS_LAUNCH_OPTS" -eq 1 ]; then
            apply_env_settings
            launch_app
            delay="${WAIT_SECS:-2}"
            if [ "$DRY_RUN" -eq 1 ]; then
                echo "sleep $delay"
            else
                sleep "$delay"
            fi
        elif [ -n "$WAIT_SECS" ]; then
            if [ "$DRY_RUN" -eq 1 ]; then
                echo "sleep $WAIT_SECS"
            else
                sleep "$WAIT_SECS"
            fi
        fi
        from="$PWD"
        arg="${POSITIONAL[0]:-}"
        if [[ "$arg" == /* ]]; then
            out="$arg"
        elif [ -n "$arg" ]; then
            out="$from/$arg"
        else
            out="$ROOT/screenshots/android/$(date +%Y%m%d-%H%M%S).png"
        fi
        if [ "$DRY_RUN" -eq 1 ]; then
            adb_cmd exec-out screencap -p "> $out"
        else
            mkdir -p "$(dirname "$out")"
            adb_cmd exec-out screencap -p > "$out"
            echo "$out"
        fi
        ;;
    reset)
        shift
        parse_launch_options "$@"
        [ "${#POSITIONAL[@]}" -eq 0 ] || die "unexpected argument to reset: ${POSITIONAL[0]}"
        need_device
        WINDOW="reset"
        FONT_SCALE="1.0"
        THEME="system"
        REDUCED_MOTION="off"
        LOCALE="system"
        SCENARIO="normal"
        apply_env_settings
        launch_app
        ;;
    -h|--help)
        usage
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
