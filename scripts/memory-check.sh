#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Runs the tests of the crates that hold the plugin ABI's unsafe code under a checker that sees
# what a normal test run does not: reads of freed or foreign memory, wrong lifetimes, data races.
# Leaks are not reported: the host keeps every plugin's record until the process ends, on purpose.
# Usage: scripts/memory-check.sh [miri|address]...   (default: both; the nightly runs each)
#   miri     The interpreter: every rule of the language's memory model, but no loaded library, so
#            only the unit tests of hybrid-abi, hybrid-plugin and hybrid-plugin-host.
#   address  The address sanitizer: also the tests that load real plugin libraries through the
#            C ABI (the examples and the conformance plugins, built with the sanitizer too).
# Needs the nightly toolchain with the components miri and rust-src, and cargo-nextest for miri.
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTUP_TOOLCHAIN="${MEMORY_CHECK_TOOLCHAIN:-nightly}"
target_dir="${CARGO_TARGET_DIR:-$PWD/target}/memory-check"

miri() {
  # The ABI's tests of generated text and tables (the C header, the layout snapshots) hold no
  # unsafe code and take the interpreter many minutes; the normal test run has them. nextest
  # runs every test in a process of its own, so the interpreter uses all CPUs.
  CARGO_TARGET_DIR="$target_dir/miri" MIRIFLAGS="-Zmiri-disable-isolation -Zmiri-ignore-leaks" \
    cargo miri nextest run --profile nightly --lib -p hybrid-abi -p hybrid-plugin -p hybrid-plugin-host \
    -E 'not (package(hybrid-abi) and test(/^(cheader|conformance|layout|meta)::/))'
}

address() {
  # A named target keeps the sanitizer out of build scripts and macros. The tests that build
  # plugins start cargo themselves and take the target and the flags from the environment; the
  # plugins find the sanitizer's functions in the test program, which exports them (-rdynamic).
  local triple
  triple="$(rustc -vV | sed -n 's/^host: //p')"
  ASAN_OPTIONS="detect_leaks=0" CARGO_TARGET_DIR="$target_dir/address" CARGO_BUILD_TARGET="$triple" RUSTFLAGS="-Zsanitizer=address -Clink-arg=-rdynamic" \
    cargo test --no-fail-fast -p hybrid-abi -p hybrid-plugin -p hybrid-plugin-host
}

for check in "${@:-miri address}"; do
  for name in $check; do
    case $name in
      miri | address) echo "== $name"; "$name" ;;
      *) echo "usage: scripts/memory-check.sh [miri|address]..." >&2; exit 2 ;;
    esac
  done
done
