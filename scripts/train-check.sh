#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Usage: scripts/train-check.sh
#
# The train check: what lands on dev passes everything .github/workflows/ci.yml checks, so dev
# cannot turn red on GitHub while the landing check was green. Four lanes run in parallel, each in
# a target directory of its own beside CARGO_TARGET_DIR (default target), so no cargo waits for
# another's lock and each stays warm from train to train:
# - tests  (CARGO_TARGET_DIR): all tests under cargo-nextest, the doc tests, the micro
#   benchmarks' smoke run (ci.yml's test jobs, "Doc tests"), then the light engine against the
#   Vanilla worlds ("Light against the Vanilla worlds"; the worlds are generated once per
#   version into the train cache, with Java 25);
# - lint   (<dir>-lint): scripts/quick-check.sh over the whole workspace (ci.yml's "Format",
#   "Clippy", the codegen, egg and golden checks), cargo-deny, the package check, the
#   third-party licences ("Dependencies") and the plugin SDK for wasm32-wasip2;
# - port   (<dir>-port): scripts/portability-check.sh ("Portability");
# - size   (<dir>-size): `cargo xtask size` and the load bot ("Binary size"), then, once every
#   other lane has ended so that no build shares the CPUs, `cargo xtask idle-cpu` and
#   `cargo xtask join-stall`.
# The tests build at opt-level 1 (the same tests, faster). Only ci.yml's replay kit is not here: it
# builds an artifact for the test servers and never fails a run (continue-on-error).
#
# Missing tools are installed first (cargo-nextest, cargo-deny, cargo-about, cargo-xwin, the WASI
# SDK, the rustup targets; Java 25 from HYBRID_JAVA_HOME, JAVA_HOME, ~/.local/jdk-25 or PATH).
# Ends with the time and result of every lane. Exit status: 0 when every lane passed, 1 when a
# check failed, 75 when only the infrastructure failed (a tool that cannot be installed).
# Keep in sync with ci.yml.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
[ -f scripts/mem-guard.sh ] && . scripts/mem-guard.sh
base=${CARGO_TARGET_DIR:-target}
case $base in /*) ;; *) base=$PWD/$base ;; esac
cache=${HYBRID_TRAIN_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/hybrid/train}
logs=$(mktemp -d) || exit 75
trap 'rm -rf "$logs"' EXIT
t0=$SECONDS

# --- tools ------------------------------------------------------------------------------------
tools() {
    local tool
    for tool in cargo-nextest cargo-deny cargo-about; do
        cargo "${tool#cargo-}" --version >/dev/null 2>&1 && continue
        echo "train: installing $tool"
        cargo install --locked --quiet "$tool" || return 75
    done
    rustup target add wasm32-wasip2 >/dev/null 2>&1 || return 75
    if [ -z "${HYBRID_JAVA_HOME:-}" ]; then
        local home
        for home in "${JAVA_HOME:-}" "$HOME/.local/jdk-25" "$(dirname "$(dirname "$(readlink -f "$(command -v java)")")" 2>/dev/null)"; do
            [ -x "$home/bin/java" ] || continue
            "$home/bin/java" -version 2>&1 | head -n 1 | grep -qE '"(2[5-9]|[3-9][0-9])[".]' || continue
            export HYBRID_JAVA_HOME=$home
            break
        done
    fi
    [ -n "${HYBRID_JAVA_HOME:-}" ] || { echo "!! INFRASTRUCTURE FAILURE: no Java 25 (set HYBRID_JAVA_HOME)"; return 75; }
}
tools
rc=$?
if [ $rc != 0 ]; then
    echo "!! INFRASTRUCTURE FAILURE: the train check's tools could not be installed"
    exit 75
fi
t_tools=$((SECONDS - t0))

# --- lanes ------------------------------------------------------------------------------------
# lane <name> <function>: runs the function in the background, output into its log.
declare -A pid start
lane() {
    start[$1]=$SECONDS
    ("$2" >"$logs/$1.log" 2>&1; echo $? >"$logs/$1.status"; echo $SECONDS >"$logs/$1.end") </dev/null &
    pid[$1]=$!
}
# step <command>...: runs one command of a lane; the lane fails when any step failed (no step
# stops the lane: every failure shows in one run). 75 stays 75 unless a check failed too.
# A command (not a function of this script) that runs longer than TRAIN_STEP_TIMEOUT seconds
# (default 2400) is stopped with everything it started and fails the lane: a test that hangs
# where no harness times it (cargo test) ends the train with its name in the log instead of
# holding every landing behind it.
step_timeout=${TRAIN_STEP_TIMEOUT:-2400}
step() {
    local rc t=$SECONDS
    echo "== $*"
    if [ "$(type -t "$1")" = function ]; then
        "$@"
    else
        timeout -k 30 "$step_timeout" "$@"
    fi
    rc=$?
    [ $rc = 0 ] && return 0
    [ $((SECONDS - t)) -ge "$step_timeout" ] \
        && echo "!! step stopped after $step_timeout s (TRAIN_STEP_TIMEOUT), a test may hang: $*"
    echo "!! step failed (exit $rc): $*"
    if [ $rc = 75 ]; then
        [ "${lane_status:-0}" = 0 ] && lane_status=75
    else
        lane_status=1
    fi
}
opt=(--workspace --all-features --locked --config profile.dev.opt-level=1 --no-fail-fast)
worlds_ready() {
    # The Vanilla world of the light test: generated once per pinned version and script.
    local key dir
    key=$(cat data/vanilla/version.toml scripts/reference-worlds.sh | sha256sum | cut -c1-16)
    dir=$cache/reference-worlds-$key
    if [ ! -f "$dir.env" ]; then
        mkdir -p "$dir" || return 75
        scripts/reference-worlds.sh "$dir" light >"$dir.env.tmp" || { rm -f "$dir.env.tmp"; return 75; }
        mv "$dir.env.tmp" "$dir.env"
    fi
    cp "$dir.env" "$logs/worlds.env"
}
light() {
    [ -f "$logs/worlds.env" ] || return 75
    (
        set -a
        # shellcheck disable=SC1091
        . "$logs/worlds.env"
        set +a
        cargo nextest run "${opt[@]}" --profile ci --run-ignored only \
            -E 'binary_id(hybrid-light::vanilla_world_light)'
    )
}
tests_lane() {
    lane_status=0
    worlds_ready >"$logs/worlds.log" 2>&1 &
    local worlds=$!
    step cargo nextest run "${opt[@]}" --profile ci --no-tests=warn
    step cargo test "${opt[@]}" --doc
    # Only the [[bench]] targets, as in ci.yml: --benches would run every library's unit tests
    # a second time, in one process and with no time limit.
    step cargo test "${opt[@]}" --bench '*'
    wait $worlds || { cat "$logs/worlds.log"; echo "!! the Vanilla worlds could not be generated"; }
    step light
    return $lane_status
}
lint_lane() {
    lane_status=0
    export CARGO_TARGET_DIR=$base-lint
    step env QUICK_CHECK_BASE='' QUICK_CHECK_SLOTS='' QUICK_CHECK_DEADLINE=0 bash scripts/quick-check.sh
    step cargo deny --log-level warn --all-features check
    step python3 scripts/release/third-party-licenses.py --output "$logs/THIRD-PARTY-LICENSES"
    step cargo check --locked --target wasm32-wasip2 -p hybrid-plugin -p hybrid-conformance
    return $lane_status
}
port_lane() {
    lane_status=0
    export CARGO_TARGET_DIR=$base-port PORTABILITY_FETCH=1
    step bash scripts/portability-check.sh wasm32-wasip1-threads windows
    return $lane_status
}
size_lane() {
    lane_status=0
    export CARGO_TARGET_DIR=$base-size
    step cargo xtask size
    step cargo build --locked --profile release-fast -p loadbot
    return $lane_status
}
guards() {
    lane_status=0
    export CARGO_TARGET_DIR=$base-size
    step cargo xtask idle-cpu --loadbot "$base-size/release-fast/loadbot"
    step cargo xtask join-stall --loadbot "$base-size/release-fast/loadbot"
    return $lane_status
}

# Stopped from outside (a signal: hybrid-check's time limit, PlainBoard): the output of the
# lanes so far still shows instead of a log that ends without a word.
stopped() {
    trap '' TERM INT HUP
    local name state
    for name in lint port size guards tests; do
        [ -f "$logs/$name.log" ] || continue
        state="stopped while running"
        [ -f "$logs/$name.status" ] && state="exit $(cat "$logs/$name.status")"
        echo
        echo "======== lane $name ($state) ========"
        cat "$logs/$name.log"
    done
    echo
    echo "!! TRAIN CHECK STOPPED from outside after $((SECONDS - t0)) s: the lanes' output so far is above"
    exit 75
}
trap stopped TERM INT HUP
lane tests tests_lane
lane lint lint_lane
lane port port_lane
lane size size_lane
for name in lint port size; do
    wait "${pid[$name]}"
done
# The idle-CPU and join stall guards measure CPU time and tick gaps: no build of this check
# runs beside them (the tests may still run; they compile nothing by then).
if [ "$(cat "$logs/size.status")" = 0 ]; then
    lane guards guards
    wait "${pid[guards]}"
else
    echo 1 >"$logs/guards.status"
    echo "not run: the size lane failed" >"$logs/guards.log"
    start[guards]=$SECONDS
fi
wait "${pid[tests]}"
# What the next trains no longer use leaves the four target directories afterwards, in the
# background (`cargo xtask clean-stale`: old units, incremental caches and split debug info);
# the tests lane runs no xtask command, so nothing else sweeps its directory. It removes only
# under cargo's locks: a next train waits at most while files are deleted.
if [ -x "$base-size/debug/xtask" ]; then
    setsid flock -n "$base-size/.clean-stale-lock" nice -n 19 "$base-size/debug/xtask" clean-stale \
        "$base" "$base-lint" "$base-port" "$base-size" </dev/null >/dev/null 2>&1 &
fi

status=0 infra=0
for name in lint port size guards tests; do
    echo
    echo "======== lane $name ========"
    cat "$logs/$name.log"
done
echo
echo "== train check: $((SECONDS - t0)) s in all (tools $t_tools s)"
for name in tests lint port size guards; do
    rc=$(cat "$logs/$name.status" 2>/dev/null || echo 1)
    end=$(cat "$logs/$name.end" 2>/dev/null || echo "${start[$name]}")
    printf '   %-7s %5d s  exit %s\n' "$name" $((end - start[$name])) "$rc"
    case $rc in 0) ;; 75) infra=1 ;; *) status=1 ;; esac
done
[ $status = 0 ] && [ $infra = 1 ] && { echo "!! train check: only the infrastructure failed"; exit 75; }
exit $status
