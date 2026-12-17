#!/usr/bin/env bash
# Runs a check command and tells a failure of the infrastructure from a failure of the check
# (#7485). On a shared build machine a disk cleanup may delete what a check needs while it runs:
# the checkout, the target directory (CARGO_TARGET_DIR, else ./target) or the data cache
# (HYBRID_CACHE_DIR, else ~/.cache/hybrid). When the command fails and one of them was
# deleted or replaced meanwhile, or the output shows a file in the target directory or the data
# cache missing ("No such file or directory"), the failure is reported as an infrastructure
# failure, and once the deletion has ended the command runs once more: only that second result
# counts, so nothing is checked less. The same holds when the machine ran out of memory: a compile
# the kernel kept killing after scripts/rustc-retry.sh repeated it ("rustc-retry: gave up").
#
#   infra-retry.sh <cmd> [args...]
#
# Exit status: the command's when it passed or failed on its own; 75 when it failed through the
# infrastructure; 76 when the checkout itself lost files (then nothing can be repeated in it).
set -uo pipefail
[ $# -gt 0 ] || { sed -n '2,14s/^# \{0,1\}//p' "$0" >&2; exit 2; }

checkout=$(pwd -P)
target=${CARGO_TARGET_DIR:-$checkout/target}
data_cache=${HYBRID_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/hybrid}
names=("checkout: the checkout" "target directory $target" "data cache $data_cache")

ident() { stat -c %d:%i "$1" 2>/dev/null || echo missing; }
# Identity of the watched folders and the number of tracked files missing in the checkout.
state() {
    echo "$(ident "$checkout") $(ident "$target") $(ident "$data_cache") $(git -C "$checkout" ls-files --deleted 2>/dev/null | wc -l)"
}

# Why a failed run failed through the infrastructure (empty: it did not). Prints "checkout: ..."
# when the checkout itself lost files, which no repetition here can fix.
reason() {
    local -a before now
    read -ra before <<<"$1"
    read -ra now <<<"$(state)"
    local i
    for i in 0 1 2; do
        if [ "${before[i]}" != missing ] && [ "${now[i]}" != "${before[i]}" ]; then
            echo "${names[i]} was deleted during the run"
            return
        fi
    done
    if [ "${now[3]}" -gt "${before[3]}" ]; then
        echo "checkout: $((now[3] - before[3])) tracked files of the checkout were deleted during the run"
        return
    fi
    if grep -q 'rustc-retry: gave up' "$log"; then
        echo "the machine ran out of memory: a compile was killed by signal 9 in every attempt"
        return
    fi
    # A file missing below the target directory or the data cache: the folder is being deleted
    # right now (it goes last) or something in it was. Cargo names the file a few lines above
    # the error ("could not parse/generate dep info at: <file>", then "Caused by: No such file
    # or directory"). Only for the first run: a second run that shows nothing more than this is
    # reported as the check failure it then is.
    if [ "${2:-}" = first ] && grep -E -B3 'No such file or directory|os error 2\)' "$log" \
        | grep -qF -e "$target/" -e "$data_cache/"; then
        echo "a file below $target or $data_cache vanished (No such file or directory)"
    fi
}

# Waits until a deletion still going on in the watched folders has ended (their number of
# entries stays the same for 3 s), at most 120 s. In the data cache only the extracted Vanilla
# data: the compile cache beside it changes all the time.
settle() {
    local d n m end=$((SECONDS + 120))
    for d in "$target" "$data_cache/vanilla-data" "$data_cache/vanilla"; do
        n=$(find "$d" 2>/dev/null | wc -l)
        while [ $SECONDS -lt $end ]; do
            sleep 3
            m=$(find "$d" 2>/dev/null | wc -l)
            [ "$m" = "$n" ] && break
            n=$m
        done
    done
}

log=$(mktemp "${TMPDIR:-/tmp}/infra-retry.XXXXXX")
trap 'rm -f "$log"' EXIT
run() {
    snap=$(state)
    "$@" 2>&1 | tee "$log"
    rc=${PIPESTATUS[0]}
}

run "$@"
[ "$rc" = 0 ] && exit 0
why=$(reason "$snap" first)
[ -z "$why" ] && exit "$rc"
case $why in
checkout:*)
    echo "!! INFRASTRUCTURE FAILURE, not a check failure: ${why#checkout: } ($*)"
    exit 76
    ;;
esac
echo "!! INFRASTRUCTURE FAILURE, not a check failure: $why ($*)"
echo "!! waiting for it to end, then running it once more"
settle
run "$@"
[ "$rc" = 0 ] && { echo "!! the repeated run passed"; exit 0; }
why=$(reason "$snap")
[ -z "$why" ] && exit "$rc"
echo "!! INFRASTRUCTURE FAILURE again, not a check failure: ${why#checkout: } ($*)"
case $why in checkout:*) exit 76 ;; esac
exit 75
