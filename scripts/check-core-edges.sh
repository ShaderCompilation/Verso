#!/usr/bin/env bash
# Checks that verso-core has no edges back into an app (its own Store in
# app_store and its sleep module included), calls none of the Kindle
# Store's own services (updates, Wi-Fi), and keeps no Kindle message
# lookups:
#
#   scripts/check-core-edges.sh [SOURCE_ROOT]
#
# SOURCE_ROOT defaults to crates/verso-core/src. Module paths are relative
# to SOURCE_ROOT.
#
# Also fails when cargo tree -e features,no-dev shows verso-core's
# test-support feature in a normal build (default, Kindle or Kobo, on any
# target): only an app's [dev-dependencies] may turn it on.
#
# Reports every edge as file:line: text and the count at the end; exits 1
# when there is one, 0 when none. Test code is included: it moves with the
# code.
set -euo pipefail

cd "$(dirname "$0")/.."

SOURCE_ROOT="${1:-crates/verso-core/src}"
# Every module of verso-core.
mapfile -t MODULES < <(find "$SOURCE_ROOT" -maxdepth 1 \( -name '*.rs' -o -type d \) ! -path "$SOURCE_ROOT" -printf '%f\n' | sed 's/\.rs$//' | sort -u)

files=()
for module in "${MODULES[@]}"; do
    if [ -f "$SOURCE_ROOT/$module.rs" ]; then
        files+=("$SOURCE_ROOT/$module.rs")
    fi
    [ -d "$SOURCE_ROOT/$module" ] || continue
    while IFS= read -r file; do
        files+=("$file")
    done < <(find "$SOURCE_ROOT/$module" -type f -name '*.rs' | sort)
done

if [ "${#files[@]}" -eq 0 ]; then
    echo "0 edges"
    exit 0
fi

awk '
# Whether line has an app module as a crate:: path.
function app_edges(line) {
    return line ~ /crate::[[:space:]]*(platform|screens|ui|app|app_store|update|transfer|calibre)([^A-Za-z0-9_]|$)/
}
# The app side of the library worker: library/sleep.rs. (thread::sleep( is
# not a path into it.)
function sleep_edge(line) {
    return line ~ /(^|[^A-Za-z0-9_])sleep[[:space:]]*::/ || line ~ /crate::library::sleep([^A-Za-z0-9_]|$)/
}
# Services only the Kindle Store has: its updater and Wi-Fi keeper.
function service_call(line) {
    return line ~ /\.(updates|wifi)[[:space:]]*\(/
}
# Whether line, inside a grouped use crate::{...}, names an app module.
function grouped_edges(line,    pos, start, prev, prev2, after, rest) {
    rest = line
    pos = 1
    while (match(rest, /(platform|screens|ui|app|app_store|update|transfer|calibre)/)) {
        start = pos + RSTART - 1
        prev = start > 1 ? substr(line, start - 1, 1) : ""
        prev2 = start > 2 ? substr(line, start - 2, 2) : ""
        after = start + RLENGTH <= length(line) ? substr(line, start + RLENGTH, 1) : ""
        if (prev !~ /[A-Za-z0-9_]/ && after !~ /[A-Za-z0-9_]/ && prev2 != "::") {
            return 1
        }
        pos = start + RLENGTH
        rest = substr(line, pos)
    }
    return 0
}
# Kindle message lookups: .t(...), .fmt(...), .count(id, ...),
# .keywords(...), and .get(...) on an l10n/L10n receiver.
function l10n_call(line,    s) {
    if (line ~ /\.(t|fmt)[[:space:]]*\(/) {
        return 1
    }
    if (line ~ /\.keywords[[:space:]]*\(/) {
        return 1
    }
    if (line ~ /\.count[[:space:]]*\(/) {
        s = line
        sub(/^.*\.count[[:space:]]*\(/, "", s)
        sub(/^[[:space:]]+/, "", s)
        if (s == "" || substr(s, 1, 1) != ")") {
            return 1
        }
    }
    if (line ~ /\.get[[:space:]]*\(/ && line ~ /(^|[^A-Za-z0-9_])(l10n|L10n)([^A-Za-z0-9_]|$)/) {
        return 1
    }
    return 0
}
function brace_delta(line,    opens, closes, copy) {
    copy = line
    opens = gsub(/\{/, "{", copy)
    copy = line
    closes = gsub(/\}/, "}", copy)
    return opens - closes
}
BEGIN {
    total = 0
    in_group = 0
    depth = 0
}
FNR == 1 {
    in_group = 0
    depth = 0
    tests = 0
}
{
    if ($0 ~ /^mod tests *\{/) tests = 1
    hit = 0
    # Display paths of linked books do not name real files. Book content
    # and stamps go through library::source, even on desktop.
    if (!tests && FILENAME !~ /tests/ && ($0 ~ /(File::open|fs::(metadata|read|read_to_string))\([&]?(book|b)\.path/ || $0 ~ /(book|b)\.path\.(exists|is_file|metadata)\(/)) {
        hit = 1
    }
    if (app_edges($0)) {
        hit = 1
    }
    if (service_call($0)) {
        hit = 1
    }
    if (sleep_edge($0)) {
        hit = 1
    }
    if (l10n_call($0)) {
        hit = 1
    }
    if (!in_group && $0 ~ /^[[:space:]]*(pub([[:space:]]*\([^)]*\))?[[:space:]]+)?use[[:space:]]+crate[[:space:]]*::[[:space:]]*\{/) {
        in_group = 1
        depth = 0
    }
    if (in_group) {
        if (grouped_edges($0)) {
            hit = 1
        }
        depth += brace_delta($0)
        if (depth <= 0 && $0 ~ /;/) {
            in_group = 0
            depth = 0
        }
    }
    if (hit) {
        print FILENAME ":" FNR ": " $0
        total++
    }
}
END {
    print total " edges"
    exit (total > 0 ? 1 : 0)
}
' "${files[@]}"

# only an app's dev-dependencies may turn test-support on: every target,
# and the Kindle and Kobo builds as well as the default one
for features in "" verso/kindle verso/kobo; do
    if ! tree="$(cargo tree -e features,no-dev -i verso-core --target all ${features:+--features "$features"} 2>&1)"; then
        printf '%s\n' "$tree" >&2
        exit 1
    fi
    if grep -q 'verso-core feature "test-support"' <<<"$tree"; then
        echo "verso-core feature \"test-support\" is enabled in a normal build${features:+ ($features)}" >&2
        exit 1
    fi
done
