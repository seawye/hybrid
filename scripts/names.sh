#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Name check: the C names of the plugin ABI have the prefix `Soul` (types) and `SOUL_`
# (constants), in the header, the examples and the docs alike; no tracked text file uses a
# two-letter prefix for them. Recorded goldens are left out: their base64 data may contain
# such a sequence by chance.
set -euo pipefail
cd "$(dirname "$0")/.."
if git grep -nIE '\bSs[A-Z][A-Za-z]|\bSS_[A-Z]' -- . ':!**/goldens/**'; then
    echo "names: the plugin ABI's prefix is Soul (types) and SOUL_ (constants)" >&2
    exit 1
fi
