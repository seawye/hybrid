#!/usr/bin/env bash
# The fast checks of .github/workflows/ci.yml: formatting, the provenance scan, the package
# check, the check for commits that silently undo landed ones (scripts/revert-guard.py), the
# generated-file checks (codegen, egg with the configuration reference, parity
# goldens, the ABI snapshots with the C header and the plugin SDK's event views) and clippy with
# the clean-code rules over the packages the change can affect (`cargo xtask lints --since`,
# see `cargo xtask affected`): what the change since its merge base with origin/dev touches and
# every package depending on it (linted as part of the workspace, so the features match the
# pre-warmed slots and cargo re-checks only those packages), the CI configuration lint
# (scripts/ci-lint.py: actionlint, rustup installs that skip components, keys Cargo ignores)
# and the smoke run of every micro
# benchmark whose file the change touches (scripts/bench-smoke.sh). Keep in sync with ci.yml,
# which lints the whole workspace and smoke-runs every benchmark.
# The tests run only where a change touches the pinned Minecraft version, the data fixes or data
# recorded from Vanilla (`cargo xtask version guard`: exactly the tests that depend on it).
# Not here, only in the full check (the train's test suite and ci.yml): the other tests, among
# them the parity scenarios (`cargo xtask parity quick` runs their quick tier by hand), and the
# binary size check (`cargo xtask size`). QUICK_CHECK_BASE=<rev> sets the base; when no base
# is found, the whole workspace is linted.
#
# The check runs on the branch as it will land: HEAD merged onto the newest dev (fetched from
# origin, else the checkout's origin/dev), so a branch that uses an API a newer dev removed or
# renamed fails here, not on dev after landing; the base is then that dev commit, and a merge
# conflict fails the check at once. In a slot (below) the merge is checked out and compiled; run
# in place (without QUICK_CHECK_SLOTS), the author's checkout is never changed, so only the
# conflict is checked there and the code of HEAD itself.
#
# Every run ends with the time of each step. A run over QUICK_CHECK_SLOW seconds (default 180)
# says which step was slow and what it waited on (a busy slot, a cold target directory, the
# machine's load). QUICK_CHECK_DEADLINE=<unix time> time-boxes the run: a step still running then
# is stopped, the steps after it do not run, and the check ends as an infrastructure failure
# (exit 75) that names the step, instead of being killed without a word by its caller. Only the
# benchmarks' smoke run does not hold a change back that way: when the time runs out in it and
# everything else passed, the check passes and says that ci.yml, which smoke-runs every benchmark
# after landing, does the rest. A benchmark that fails on its own fails the check.
set -uo pipefail
cd "$(dirname "$0")/.."
QUICK_CHECK_T0=${QUICK_CHECK_T0:-$(date +%s)}
export QUICK_CHECK_T0

# Seconds left until QUICK_CHECK_DEADLINE (a large number without one).
time_left() {
    if [ "${QUICK_CHECK_DEADLINE:-0}" -gt 0 ]; then
        echo $((QUICK_CHECK_DEADLINE - $(date +%s)))
    else
        echo 999999
    fi
}

# On a shared build machine, set QUICK_CHECK_SLOTS to a directory: the checks of the committed
# HEAD then run in one of QUICK_CHECK_SLOT_COUNT (default 4) persistent worktrees below it, each
# with its own target directory (#519). Checks from different checkouts never wait for each
# other's cargo lock, and since a slot only rewrites the files that differ from its last run,
# its build stays warm: a fresh worktree or a target directory shared across checkouts rebuilds
# every workspace crate. A check takes the free slot used last (its target directory is the
# warmest: the least to rebuild), and waits for whichever slot gets free first when all are busy.
#
# A check never fails because a folder it needs was deleted under it (a disk cleanup, #7485):
# every step runs through scripts/infra-retry.sh, which repeats a step once that failed because
# its target directory or the data cache vanished, and reports such failures as infrastructure
# failures (exit 75), never as check failures. A slot deleted before or during a check is made
# anew, and a check whose slot vanished under it (exit 76) runs once more in a fresh one.
#
# QUICK_CHECK_WARM=1 pre-warms the slots instead (started by the train check after each landing
# on dev, at low priority in its own session): every free slot, one after another, builds HEAD
# with the whole workspace linted, so the next checks only build their own change. A slot being
# warmed never delays a check: a check that finds no free slot stops the warming (its session id
# is in slot<n>.warm) and takes that slot with what it built so far. Busy slots are left alone.
#
# Takes the lock of slot $1 on fd 9 (with -n in $2: only if free). A lock file deleted and made
# anew while it was waited for is taken again: else two checks would share the slot.
take_slot() {
    local lock=$QUICK_CHECK_SLOTS/slot$1.lock
    while :; do
        exec 9>"$lock" || return 76
        # shellcheck disable=SC2086
        flock ${2:-} 9 || return 1
        [ "$(stat -L -c %d:%i /dev/fd/9)" = "$(stat -c %d:%i "$lock" 2>/dev/null)" ] && return 0
    done
}
# Stops the pre-warming builds in the slots below $1 (QUICK_CHECK_WARM): a check comes first.
stop_warming() {
    local f sid
    for f in "$1"/slot*.warm; do
        [ -f "$f" ] || continue
        sid=$(cat "$f" 2>/dev/null)
        if ! [[ $sid =~ ^[0-9]+$ ]] || ! grep -qa quick-check "/proc/$sid/cmdline" 2>/dev/null; then
            continue
        fi
        echo "(stopping the pre-warming build in ${f##*/}: a check comes first)"
        pkill -TERM -s "$sid" 2>/dev/null
    done
}
# The slots, the one used last first; a slot without a built target directory counts as unused.
slot_order() {
    local i
    for ((i = 0; i < $2; i++)); do
        if [ -d "$1/target$i/debug" ]; then
            echo "$(stat -c %Y "$1/slot$i.used" 2>/dev/null || echo 1) $i"
        else
            echo "0 $i"
        fi
    done | sort -k1,1nr -k2,2n | cut -d' ' -f2
}
# Merges HEAD onto the newest dev in the bare repository $1 (source checkout $2, slot $3): sets
# dev (the dev commit, empty when none is known) and sha (the commit to check: the merge, or HEAD
# when it already contains dev); with an automatic base, the base becomes dev. Returns 1 on a
# merge conflict, with the conflicting files.
merge_onto_dev() {
    local repo=$1 src=$2 ref=refs/slots/dev$3 url tree out
    dev=''
    git -C "$repo" update-ref -d "$ref" 2>/dev/null
    git -C "$src" rev-parse -q --verify refs/remotes/origin/dev >/dev/null \
        && git -C "$repo" fetch -q --no-tags "$src" "+refs/remotes/origin/dev:$ref"
    url=$(git -C "$src" remote get-url origin 2>/dev/null)
    if [ -n "$url" ]; then
        GIT_TERMINAL_PROMPT=0 timeout 30 git -C "$repo" fetch -q --no-tags "$url" "+refs/heads/dev:$ref" 2>/dev/null \
            || echo "(quick check: cannot fetch dev from origin, merging onto the checkout's origin/dev)"
    fi
    dev=$(git -C "$repo" rev-parse -q --verify "$ref^{commit}") || { dev=''; echo "(quick check: no dev known, checking HEAD alone)"; return 0; }
    [ "$base_auto" = 1 ] && export QUICK_CHECK_BASE=$dev
    git -C "$repo" merge-base --is-ancestor "$dev" "$sha" && return 0
    out=$(git -C "$repo" merge-tree --write-tree --name-only "$dev" "$sha" 2>&1)
    case $? in
    0)
        tree=$(head -n 1 <<<"$out")
        sha=$(git -C "$repo" -c user.name='quick check' -c user.email=quick-check@localhost \
            commit-tree "$tree" -p "$dev" -p "$sha" -m "HEAD merged onto dev for the quick check") || return 76
        echo "(quick check: HEAD ${head:0:9} merged onto current dev ${dev:0:9}, checked as it will land)"
        ;;
    1)
        echo "!! HEAD ${head:0:9} does not merge onto current dev ${dev:0:9}: rebase onto origin/dev. Conflicts:"
        sed -n '2,/^$/p' <<<"$out" | sed '/^$/d; s/^/!!   /'
        return 1
        ;;
    *)
        echo "(quick check: this git cannot merge without a worktree (git merge-tree --write-tree), checking HEAD alone)"
        ;;
    esac
}
slot_check() {
    local root=$QUICK_CHECK_SLOTS count=${QUICK_CHECK_SLOT_COUNT:-4}
    local sha head src n i='' slot rc order waited=$SECONDS target cold=0 said=0 dev
    sha=$(git rev-parse HEAD) || return 97
    head=$sha
    src=$(pwd -P)
    mkdir -p "$root" || return 76
    (
        flock 8
        # Also made anew when a cleanup deleted it only in part (a folder that is no repository).
        if ! git --git-dir="$root/repo.git" rev-parse --git-dir >/dev/null 2>&1; then
            rm -rf "$root/repo.git"
            git init -q --bare "$root/repo.git"
        fi
    ) 8>"$root/init.lock" || return 76
    order=$(slot_order "$root" "$count")
    [ -n "${warm_slot:-}" ] && order=$warm_slot
    while :; do
        for n in $order; do
            if take_slot "$n" -n; then
                i=$n
                break 2
            fi
        done
        # Pre-warming takes a free slot or none.
        [ -n "${warm_slot:-}" ] && { echo "(slot $warm_slot busy, not warmed)"; return 0; }
        stop_warming "$root"
        if [ "$(time_left)" -le 0 ]; then
            echo "!! QUICK CHECK TIME BOX: all $count quick-check slots stayed busy for $((SECONDS - waited)) s, until the deadline"
            return 75
        fi
        [ $said = 1 ] || echo "(all $count quick-check slots busy: waiting for the first to get free)"
        said=1
        sleep 2
    done
    waited=$((SECONDS - waited))
    [ -n "${warm_slot:-}" ] && echo $$ >"$root/slot$i.warm"
    slot=$root/slot$i
    target=$root/target$i
    [ -d "$target/debug" ] || cold=1
    # A process working in the target directory while the check runs: a disk cleanup counts a
    # folder with one as busy and leaves it alone (it deleted the slots' target directories
    # under running checks, which then failed on missing dep-info files or rebuilt cold). It
    # ends at the latest 5 s after this script, also when this script is left a zombie (here no
    # process reaps orphans, and `kill -0` counts a zombie as alive), and holds neither the
    # slot's lock (fd 9) nor the init lock (fd 8): it kept a dead check's slot busy for hours.
    mkdir -p "$target" || return 76
    # shellcheck disable=SC2016
    (cd "$target" && exec -a hybrid-check-busy bash -c \
        'while ps -o stat= -p "$1" | grep -qv "^Z"; do sleep 5; done' hold $$) \
        </dev/null >/dev/null 2>&1 8>&- 9>&- &
    git -C "$root/repo.git" fetch -q --no-tags "$src" "+HEAD:refs/slots/$i" || return 76
    merge_onto_dev "$root/repo.git" "$src" "$i" || return $?
    # A slot whose worktree entry in repo.git is gone (pruned, cleaned up) is made anew.
    if git -C "$slot" rev-parse --git-dir >/dev/null 2>&1 \
        && git -C "$slot" checkout -q -f --detach "$sha" && git -C "$slot" clean -q -fd; then
        :
    else
        rm -rf "$slot"
        git -C "$root/repo.git" worktree prune
        git -C "$root/repo.git" worktree add -q --detach "$slot" "$sha" || return 76
    fi
    echo "(quick-check slot $i: $slot, waited $waited s for it, target directory $([ $cold = 1 ] && echo "new (cold)" || echo kept))"
    # The lock on fd 9 stays held by the checks until they end.
    (cd "$slot" && QUICK_CHECK_SLOTS='' QUICK_CHECK_IN_SLOT=1 CARGO_TARGET_DIR="$target" QUICK_CHECK_SLOT_WAIT=$waited \
        QUICK_CHECK_COLD=$cold exec bash scripts/quick-check.sh)
    rc=$?
    if [ "$sha" != "$head" ] && [ $rc != 0 ] && [ $rc != 75 ] && [ $rc != 76 ]; then
        echo "!! The quick check ran on HEAD ${head:0:9} merged onto current dev ${dev:0:9}, as it will land."
        echo "!! A failure in code this branch did not touch means it does not compile on current dev"
        echo "!! (an API dev removed or renamed meanwhile): rebase onto origin/dev and adapt the branch."
    fi
    touch "$root/slot$i.used" 2>/dev/null
    rm -f "$root/slot$i.warm"
    exec 9>&-
    return $rc
}
# Pre-warming lints the whole workspace (an empty base) in every free slot.
if [ "${QUICK_CHECK_WARM:-0}" = 1 ] && [ -n "${QUICK_CHECK_SLOTS:-}" ]; then
    # In a session of its own: a check stops the whole session, and only it.
    [ "$(ps -o sid= -p $$ | tr -d ' ')" = $$ ] || exec setsid -w bash scripts/quick-check.sh
    export QUICK_CHECK_BASE=''
    base_auto=0
    for ((warm_slot = 0; warm_slot < ${QUICK_CHECK_SLOT_COUNT:-4}; warm_slot++)); do
        slot_check
    done
    exit 0
fi
# The base of the change, found in the checkout itself (a slot has no origin/dev).
base_auto=0
if [ -z "${QUICK_CHECK_BASE+set}" ]; then
    base_auto=1
    QUICK_CHECK_BASE=$(git merge-base HEAD origin/dev 2>/dev/null || git merge-base HEAD origin/main 2>/dev/null)
    export QUICK_CHECK_BASE
fi
if [ -n "${QUICK_CHECK_SLOTS:-}" ]; then
    slot_check
    rc=$?
    if [ $rc = 76 ] && [ "$(time_left)" -gt 0 ]; then
        echo "!! INFRASTRUCTURE FAILURE, not a check failure: the quick-check slot vanished or could not be prepared"
        echo "!! running the whole check once more in a fresh slot"
        slot_check
        rc=$?
    fi
    if [ $rc = 75 ] || [ $rc = 76 ]; then
        echo "!! INFRASTRUCTURE FAILURE: the quick check could not run through, this says nothing about the code"
        exit 75
    fi
    exit $rc
fi
# In place: whether HEAD merges onto the checkout's origin/dev (the objects merge-tree writes are
# unreferenced; nothing else changes).
if [ "${QUICK_CHECK_IN_SLOT:-0}" != 1 ] && git rev-parse -q --verify origin/dev >/dev/null \
    && ! git merge-base --is-ancestor origin/dev HEAD; then
    conflicts=$(git merge-tree --write-tree --name-only origin/dev HEAD 2>&1)
    if [ $? = 1 ]; then
        echo "!! HEAD does not merge onto origin/dev: rebase onto origin/dev. Conflicts:"
        sed -n '2,/^$/p' <<<"$conflicts" | sed '/^$/d; s/^/!!   /'
        exit 1
    fi
fi

# Fewer parallel jobs when memory is short, and a compile killed by the OOM killer is repeated
# once instead of failing the check (#519).
. scripts/mem-guard.sh

status=0 infra=0 late=0 left_to_ci=0 step_secs=0
# One line per step: seconds, outcome, command. Read by report() at the end.
times=$(mktemp)
# Runs a step within the time left: 0 when it ran through, 124 when the deadline stopped it or
# came before it.
timed() {
    local left start=$SECONDS rc
    step_secs=-1
    left=$(time_left)
    if [ "$left" -le 0 ]; then
        printf '%s\t%s\t%s\n' 0 "not run (deadline)" "$*" >>"$times"
        return 124
    fi
    # In the background and waited for, so that a stop from outside is handled at once (stopped).
    step_now=$* step_t0=$SECONDS
    if [ "$left" -lt 999999 ]; then
        timeout -k 15 "$left" "$@" &
    else
        "$@" &
    fi
    step_pid=$!
    wait "$step_pid"
    rc=$?
    step_pid=''
    step_secs=$((SECONDS - start))
    # 124 and 137 are timeout's own: a step that failed by itself at the last moment did fail.
    if { [ "$rc" = 124 ] || [ "$rc" = 137 ]; } && [ "$(time_left)" -le 0 ]; then
        echo "!! QUICK CHECK TIME BOX: stopped after $((SECONDS - start)) s at the deadline: $*"
        printf '%s\t%s\t%s\n' $((SECONDS - start)) "stopped (deadline)" "$*" >>"$times"
        return 124
    fi
    printf '%s\t%s\t%s\n' $((SECONDS - start)) "exit $rc" "$*" >>"$times"
    return $rc
}
# The time of every step, and for a slow run (or one the deadline stopped) its slowest step and
# what it waited on.
report() {
    local total=$(($(date +%s) - QUICK_CHECK_T0)) slow=${QUICK_CHECK_SLOW:-180} top
    echo "== quick check: $total s in all$([ -n "${QUICK_CHECK_SLOT_WAIT:-}" ] && echo ", $QUICK_CHECK_SLOT_WAIT s of them waiting for a slot")"
    sed -i 's|\tbash scripts/infra-retry.sh |\t|' "$times"
    sort -t$'\t' -k1,1nr "$times" | awk -F'\t' '{ printf "   %5d s  %-18s %s\n", $1, $2, $3 }'
    if [ "$total" -gt "$slow" ] || [ $late = 1 ]; then
        top=$(sort -t$'\t' -k1,1nr "$times" | head -1 | awk -F'\t' '{ print $3 " (" $1 " s)" }')
        echo "!! SLOW QUICK CHECK: $total s ($([ $late = 1 ] && echo "stopped at its deadline" || echo "over $slow s")); slowest step: $top;" \
            "slot wait ${QUICK_CHECK_SLOT_WAIT:-0} s; target directory $([ "${QUICK_CHECK_COLD:-0}" = 1 ] && echo "new (cold)" || echo kept);" \
            "load $(cut -d' ' -f1-3 /proc/loadavg) on $(nproc) CPUs; ${CARGO_BUILD_JOBS:-all} rustc jobs"
    fi
    rm -f "$times"
}
# Stopped from outside (a signal: hybrid-check's time box, PlainBoard's limit of 10 minutes):
# the step it stopped in, the output of the checks beside the build and the time of every step
# still show, instead of a log that ends without a word.
stopped() {
    trap '' TERM INT HUP
    [ -n "${step_pid:-}" ] && kill -TERM "$step_pid" 2>/dev/null
    echo "!! QUICK CHECK STOPPED from outside after $(($(date +%s) - QUICK_CHECK_T0)) s, during: ${step_now:-the start}"
    [ -n "${step_pid:-}" ] && printf '%s\t%s\t%s\n' $((SECONDS - step_t0)) "stopped (signal)" "$step_now" >>"$times"
    if [ -n "${fmt:-}" ]; then
        pkill -TERM -P "$fmt" 2>/dev/null
        kill -TERM "$fmt" 2>/dev/null
        cat "$fmt_log"
        rm -f "$fmt_log"
    fi
    report
    echo "!! INFRASTRUCTURE FAILURE: the quick check was stopped before it ended, this says nothing about the code"
    exit 75
}
trap stopped TERM INT HUP
# Prune this checkout's stale build data first (#391); cheap when nothing is due.
timed cargo xtask clean-stale --auto || true
# Runs a step and notes its outcome. With ci_covers=1, a step the deadline stopped or left out is
# only noted as left to ci.yml.
step() {
    local rc
    echo "== $*"
    if [ -f scripts/infra-retry.sh ]; then
        timed bash scripts/infra-retry.sh "$@"
        rc=$?
    else
        echo "!! INFRASTRUCTURE FAILURE, not a check failure: the checkout was deleted"
        rc=76
    fi
    case $rc in
    0) ;;
    75) infra=1 ;;
    124) if [ "${ci_covers:-0}" = 1 ]; then left_to_ci=1; else infra=1 late=1; fi ;;
    76)
        # The checkout lost files: nothing more can run in it.
        [ -n "${fmt:-}" ] && { kill "$fmt" 2>/dev/null; rm -f "$fmt_log"; }
        exit 76
        ;;
    *) status=1 ;;
    esac
    if [ "$step_secs" -ge 0 ]; then
        echo "   ($step_secs s)"
    else
        echo "   (not run: the deadline has passed)"
    fi
}
# The unsafe-code ratchet and the platform check first: seconds, and a check failure even when
# a later step is stopped at the deadline (both also run inside `lints`, which comes last).
step cargo xtask unsafe-count
step cargo xtask platform-check
# The checks that need no build run beside the others, their output comes last (#400).
fmt_log=$(mktemp)
{
    step cargo fmt --all --check
    step cargo fmt --check --manifest-path fuzz/Cargo.toml
    step python3 scripts/provenance.py headers
    step bash scripts/names.sh
    step bash scripts/release-guard.sh
    step python3 scripts/ci-lint.py
    # shellcheck disable=SC2086
    step python3 scripts/revert-guard.py ${QUICK_CHECK_BASE:-}
    [ $late = 1 ] && exit 124
    [ $status = 0 ] && [ $infra = 1 ] && exit 75
    exit $status
} >"$fmt_log" 2>&1 &
fmt=$!
# Every publishable crate packages against crates.io (no unpublished dependency); seconds.
step bash scripts/package-check.sh
step cargo xtask codegen --check
step cargo xtask egg --check
step cargo xtask golden check
# The tests of ci.yml that compare committed generated files with their source (#7526): the ABI
# snapshots and include/hybrid.h, and the SDK's event views. Two small crates, a few seconds.
step cargo test --locked -q -p hybrid-abi --lib
step cargo test --locked -q -p hybrid-plugin --test generated
# Clippy with the clean-code rules (#502), over the packages the change can affect.
if [ -n "${QUICK_CHECK_BASE:-}" ]; then
    step cargo xtask lints --since "$QUICK_CHECK_BASE"
    # The tests that depend on the Minecraft version, the data fixes and the data recorded from
    # Vanilla, when the change touches any of them (a version switch, goldens); else no build.
    step cargo xtask version guard --since "$QUICK_CHECK_BASE"
else
    step cargo xtask lints
fi
# The micro benchmarks the change touches, each routine once; nothing when no bench file changed.
# A step each, so that the failure of one counts also when the deadline stops the next.
benches=$(bash scripts/bench-smoke.sh --list "${QUICK_CHECK_BASE:-}") \
    || step bash scripts/bench-smoke.sh --list "${QUICK_CHECK_BASE:-}"
for bench in $benches; do
    ci_covers=1 step bash scripts/bench-smoke.sh --file "$bench"
done
wait "$fmt"
case $? in
0) ;;
75) infra=1 ;;
124) infra=1 late=1 ;;
76) exit 76 ;;
*) status=1 ;;
esac
cat "$fmt_log"
rm -f "$fmt_log"
report
if [ $late = 1 ]; then
    echo "!! QUICK CHECK TIME BOX: the check did not finish before its deadline (see the steps stopped or not run above):"
    echo "!! an infrastructure failure (a busy machine or a cold build), not a check failure"
fi
if [ $left_to_ci = 1 ] && [ $status = 0 ] && [ $infra = 0 ]; then
    echo "!! quick check: no time left for the benchmark smoke run, left to ci.yml (it runs every benchmark after landing); this does not fail the check"
fi
# Check failures come first; a run that failed only through the infrastructure exits with 75.
if [ $infra = 1 ]; then
    echo "!! quick check: some steps failed through the infrastructure (see the !! lines above), not through the code"
    [ $status = 0 ] && exit 75
fi
exit $status
