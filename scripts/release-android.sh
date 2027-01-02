#!/usr/bin/env bash
# Publishes the Android app's version in crates/verso-mobile/Cargo.toml as its
# own GitHub release, android-v<version>, apart from the e-readers' releases.
#
#   scripts/release-android.sh
#
# Run it on master with everything committed, the notes included
# (mobile/release-notes/<version>.md). It builds and signs the two APKs (64-bit,
# and -armv7 for 32-bit devices) with scripts/package-android.sh unless that
# commit's are both there already, then pushes
# master and the tag, and publishes.
#
# The release is never marked "latest": that one is where the update mirror and
# the website find the Kindle's and Kobo's files.
#
# Safe to rerun after a failure, as long as nothing was committed since.
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "release-android.sh: $*" >&2; exit 1; }

[ $# -eq 0 ] || { echo "usage: $0" >&2; exit 2; }
command -v gh >/dev/null || die "gh CLI is required (https://cli.github.com/)"
gh auth status >/dev/null 2>&1 || die "gh is not logged in; run 'gh auth login'"

version="$(cargo pkgid -p verso-mobile | sed 's/.*[#@]//')"
tag="android-v$version"
notes="mobile/release-notes/$version.md"
branch="$(git rev-parse --abbrev-ref HEAD)"
[ "$branch" = master ] || die "switch to 'master' before publishing (on '$branch')"
[ -z "$(git status --porcelain --ignore-submodules=none)" ] || die "uncommitted changes; commit first"
[ -s "$notes" ] || die "write $notes first"
case "$(gh release view "$tag" --json isDraft -q .isDraft 2>/dev/null || true)" in
"") ;;
true) die "$tag is a draft from a failed upload; delete it (gh release delete $tag) and rerun" ;;
*) die "$tag is already published; bump the version in crates/verso-mobile/Cargo.toml first" ;;
esac

head="$(git rev-parse HEAD)"
# The commit the (annotated) tag on origin points at; empty if there is none.
pushed="$(git ls-remote origin "refs/tags/$tag^{}" | cut -f1)"
[ -z "$pushed" ] || [ "$pushed" = "$head" ] || die "$tag on origin is ${pushed:0:12}, not this commit"
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    [ "$(git rev-parse "$tag^{commit}")" = "$head" ] || die "the local tag $tag is another commit"
fi

# Before tagging, so that a failed build or a wrong password leaves nothing to undo.
out="target/package-android/$version"
apks=("$out/verso-$version.apk" "$out/verso-$version-armv7.apk")
if [ ! -f "${apks[0]}" ] || [ ! -f "${apks[1]}" ] || [ ! -f "$out/COMMIT" ] || [ "$(cat "$out/COMMIT")" != "$head" ]; then
    scripts/package-android.sh
fi

git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git tag -a "$tag" -m "Verso for Android $version"
git push origin master
git push origin "$tag"
channel=()
case "$version" in *-*) channel=(--prerelease) ;; esac
echo "==> publishing $tag"
gh release create "$tag" "${apks[@]}" --verify-tag --latest=false "${channel[@]}" \
    --title "Verso for Android $version" --notes-file "$notes"
