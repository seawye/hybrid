#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Name check: the C names of the plugin ABI have the prefix `Hybrid` (types) and `HYBRID_`
# (constants), in the header, the examples and the docs alike; no tracked text file uses a
# two-letter prefix for them.
set -euo pipefail
cd "$(dirname "$0")/.."
if git grep -nIE '\bSs[A-Z][A-Za-z]|\bSS_[A-Z]' -- .; then
    echo "names: the plugin ABI's prefix is Hybrid (types) and HYBRID_ (constants)" >&2
    exit 1
fi
