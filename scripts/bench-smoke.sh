#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Usage: scripts/bench-smoke.sh [<base rev>]
#
# The smoke run of every micro benchmark (`[[bench]]` target, see docs/development.md, "Micro
# benchmarks") whose file the change since <base rev> touches: each routine once, as ci.yml's
# "Micro benchmarks (smoke run)" steps and the train check run all of them. Clippy in the quick
# check only compiles a bench; a routine that panics (an index past the end of its input, a
# file read beyond its end) shows only when it runs. Without a base, or when no bench file
# changed, nothing runs.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
base=${1:-}
[ -n "$base" ] || { echo "bench smoke: no base revision, nothing to run"; exit 0; }
benches=()
while IFS= read -r file; do
    if [ ! -f "$file" ] || [[ $file == */benches/*/* ]]; then continue; fi
    dir=${file%/benches/*}
    pkg=$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\([^"]*\)".*/\1/p' "$dir/Cargo.toml" 2>/dev/null | head -n 1)
    [ -n "$pkg" ] || continue
    name=$(basename "$file" .rs)
    benches+=("-p $pkg --bench $name")
done < <(git diff --name-only --diff-filter=d "$base" -- '*/benches/*.rs' | sort -u)
[ ${#benches[@]} -gt 0 ] || { echo "bench smoke: no bench file changed"; exit 0; }
status=0
for bench in "${benches[@]}"; do
    # The flags of ci.yml's smoke runs: the parity harness's benches with the world crate at
    # opt-level 1.
    extra=()
    [[ $bench == "-p hybrid-test "* ]] && extra=(--config 'profile.dev.package.hybrid-world.opt-level=1')
    echo "bench smoke: cargo test --locked --all-features $bench ${extra[*]}"
    # shellcheck disable=SC2086
    cargo test --locked --all-features $bench "${extra[@]}" || status=1
done
exit $status
