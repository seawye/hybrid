#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Usage: scripts/portability-check.sh <wasm32-wasip1-threads | windows>...
#
# The core builds for other targets than the Linux it is tested on (CONTRIBUTING.md, Platform
# layer), compiled only, nothing linked or run: every library crate of the server for
# WebAssembly with WASI threads, linted with clippy (`cargo xtask lints --target`) (with the WASI SDK's clang for libdeflate, zstd and ring), and
# the workspace for Windows (MSVC) with the Windows CRT and SDK headers cargo-xwin fetches. The
# one definition for ci.yml's job "Portability" and the train check (scripts/train-check.sh).
#
# Needs the targets and llvm-tools (llvm-ar, the Windows archiver of cargo-xwin) of the pinned
# toolchain, cargo-xwin, and the WASI SDK in ~/.cache/wasi-sdk/$WASI_SDK (default
# wasi-sdk-34.0-x86_64-linux). PORTABILITY_FETCH=1 installs what is missing first (the train
# check; ci.yml installs and caches them in steps of its own).
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
[ $# -gt 0 ] || { sed -n '3,14s/^# \{0,1\}//p' "$0" >&2; exit 2; }
WASI_SDK=${WASI_SDK:-wasi-sdk-34.0-x86_64-linux}
sdk=$HOME/.cache/wasi-sdk/$WASI_SDK
export XWIN_ACCEPT_LICENSE=1

if [ "${PORTABILITY_FETCH:-0}" = 1 ]; then
    rustup component add llvm-tools >/dev/null 2>&1 || exit 75
    rustup target add wasm32-wasip1-threads x86_64-pc-windows-msvc >/dev/null 2>&1 || exit 75
    if ! cargo xwin --version >/dev/null 2>&1; then
        cargo install --locked --quiet cargo-xwin || exit 75
    fi
    if [ ! -x "$sdk/bin/clang" ]; then
        mkdir -p "$HOME/.cache/wasi-sdk" || exit 75
        tmp=$(mktemp -d "$HOME/.cache/wasi-sdk/.fetch.XXXXXX") || exit 75
        curl -fsSL --retry 5 "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-34/$WASI_SDK.tar.gz" \
            | tar -xz -C "$tmp" && mv -T "$tmp/$WASI_SDK" "$sdk" 2>/dev/null
        rm -rf "$tmp"
        [ -x "$sdk/bin/clang" ] || { echo "!! INFRASTRUCTURE FAILURE: cannot fetch $WASI_SDK"; exit 75; }
    fi
fi
# rustup keeps llvm-tools off PATH.
PATH="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin:$PATH"
bash scripts/ci-tools.sh llvm-ar cargo-xwin "$sdk/bin/clang" "$sdk/bin/llvm-ar" >/dev/null || {
    bash scripts/ci-tools.sh llvm-ar cargo-xwin "$sdk/bin/clang" "$sdk/bin/llvm-ar"
    exit 1
}

status=0
for target in "$@"; do
    case $target in
        wasm32-wasip1-threads)
            echo "== portability: wasm32-wasip1-threads"
            CC_wasm32_wasip1_threads=$sdk/bin/clang AR_wasm32_wasip1_threads=$sdk/bin/llvm-ar \
                CFLAGS_wasm32_wasip1_threads="--sysroot=$sdk/share/wasi-sysroot -pthread" \
                bash -c '
                # Clippy with the clean-code rules (it compiles them too): the WASI code is linted
                # only here. Once with the web shell (the browser feature of the platform), once
                # the platform alone (WASI without a browser, as under wasmtime).
                s=0
                cargo xtask lints --target wasm32-wasip1-threads \
                    -p hybrid-platform -p hybrid-base -p hybrid-nbt -p hybrid-data \
                    -p hybrid-chunk -p hybrid-protocol -p hybrid-config -p hybrid-datapack \
                    -p hybrid-command -p hybrid-light -p hybrid-world -p hybrid-multiversion \
                    -p hybrid-storage -p hybrid-worldgen -p hybrid-game -p hybrid-datafix \
                    -p hybrid-abi -p hybrid-plugin -p hybrid-plugin-host -p hybrid-net \
                    -p hybrid-bedrock -p hybrid-server -p hybrid-web || s=1
                cargo xtask lints --target wasm32-wasip1-threads -p hybrid-platform || s=1
                exit $s' || status=1
            ;;
        windows)
            # clang-cl takes an MSVC version older than the one libdeflate requires unless told;
            # the proxy's library does not build for Windows yet (its player handover is
            # Unix-only).
            echo "== portability: x86_64-pc-windows-msvc"
            (
                eval "$(cargo xwin env --target x86_64-pc-windows-msvc)" || exit 75
                export CFLAGS_x86_64_pc_windows_msvc="${CFLAGS_x86_64_pc_windows_msvc:-} -fms-compatibility-version=19.40"
                cargo check --locked --target x86_64-pc-windows-msvc --workspace --exclude xtask --exclude hybrid-proxy
            )
            rc=$?
            if [ $rc = 75 ] && [ $status = 0 ]; then status=75; elif [ $rc != 0 ]; then status=1; fi
            ;;
        *)
            echo "portability-check: unknown target $target" >&2
            exit 2
            ;;
    esac
done
exit $status
