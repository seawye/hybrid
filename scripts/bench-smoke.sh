#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Usage: scripts/bench-smoke.sh [<base rev>]
#        scripts/bench-smoke.sh --list [<base rev>]   prints the bench files it would run
#        scripts/bench-smoke.sh --file <bench file>   runs one of them
#
# The smoke run of every micro benchmark (`[[bench]]` target, see docs/development.md, "Micro
# benchmarks") whose file the change since <base rev> touches: each routine once, as ci.yml's
# "Micro benchmarks (smoke run)" steps and the train check run all of them. Clippy in the quick
# check only compiles a bench; a routine that panics (an index past the end of its input, a
# file read beyond its end) shows only when it runs. Without a base, or when no bench file
# changed, nothing runs.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2

# The changed bench files of a package since $1, one per line; why there are none on stderr.
list() {
    local file found=0
    [ -n "$1" ] || { echo "bench smoke: no base revision, nothing to run" >&2; return 0; }
    while IFS= read -r file; do
        if [ ! -f "$file" ] || [[ $file == */benches/*/* ]] || [ -z "$(package "$file")" ]; then continue; fi
        echo "$file"
        found=1
    done < <(git diff --name-only --diff-filter=d "$1" -- '*/benches/*.rs' | sort -u)
    [ $found = 1 ] || echo "bench smoke: no bench file changed" >&2
}
# The package the bench file $1 belongs to.
package() {
    sed -n '/^\[package\]/,/^\[/s/^name *= *"\([^"]*\)".*/\1/p' "${1%/benches/*}/Cargo.toml" 2>/dev/null | head -n 1
}
run() {
    local pkg name extra=()
    pkg=$(package "$1")
    name=$(basename "$1" .rs)
    # The flags of ci.yml's smoke runs: the parity harness's benches with the world crate at
    # opt-level 1.
    [ "$pkg" = hybrid-test ] && extra=(--config 'profile.dev.package.hybrid-world.opt-level=1')
    echo "bench smoke: cargo test --locked --all-features -p $pkg --bench $name ${extra[*]}"
    cargo test --locked --all-features -p "$pkg" --bench "$name" "${extra[@]}"
}
case ${1:-} in
--list) list "${2:-}" ;;
--file) run "${2:?a bench file}" ;;
*)
    status=0
    while IFS= read -r file; do
        run "$file" </dev/null || status=1
    done < <(list "${1:-}")
    exit $status
    ;;
esac
