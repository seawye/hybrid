#!/usr/bin/env bash
# Prepares the worlds the ignored comparison tests need and prints their environment:
# - HYBRID_DATAFIX_REFERENCE (hybrid-storage datafix_tests::matches_vanilla_force_upgrade):
#   for every old release in OLD_RELEASES, a world that release generated (`original/`) and the
#   pinned server's `--forceUpgrade` of a copy without its chunk tickets (`run/world/`). Releases
#   before 1.20 move the spawn to 0, 0 and get the fixtures of `scripts/reference-worlds/`
#   (signs, books, banners, beds, containers, items, entities, nether and end from 1.14 on);
#   `<release>-debug` is that release's debug world (every block state);
# - HYBRID_COMPARE_* (hybrid-worldgen vanilla_world_compare): four worlds the pinned server
#   generated from the same seed, with the compared area and one ring around it fully generated and
#   never ticked. Vanilla decorates neighbouring chunks in a run-dependent order, so the test
#   compares only what all four agree on;
# - HYBRID_LIGHT_* (hybrid-light vanilla_world_light): a copy of the first of these worlds
#   whose light the pinned server computed again from the finished blocks (`--eraseCache`). The
#   light of the generation itself depends on the run: a block a neighbour places while the chunk's
#   light is being initialised is missing in it;
# - HYBRID_STORED_LIGHT_* (hybrid-light stored_world_light): a fresh Hybrid world
#   for the full run, built with Cargo and checked against a relight of its stored blocks.
# Usage: scripts/reference-worlds.sh [out dir, default target/reference-worlds] [light] (with
# `light`: only the world of the light test). Existing Vanilla worlds
# are kept (delete the folder to make them again). Needs curl, python3 and Java 25
# (HYBRID_JAVA_HOME, JAVA_HOME or java on PATH).
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p "${1:-target/reference-worlds}"
out=$(cd "${1:-target/reference-worlds}" && pwd -P)

# Old releases: the last of every version from 1.12 to 1.19 (upgraded by the server itself,
# `storage.upgrade-old-worlds`) and from 1.20 on (OLDEST_DATA_VERSION) one before the item
# components (1.20.5), one before text components in NBT (1.21.5), and the last 1.21.
OLD_RELEASES=(1.12.2 1.12.2-debug 1.13.2 1.14.4 1.15.2 1.16.5 1.17.1 1.18.2 1.19.4 1.20.4 1.21.4 1.21.10)
GENERATED=(a b c d)
[ "${2:-}" = light ] && OLD_RELEASES=() && GENERATED=(a)
SEED=20261211
# Chunks compared by the worldgen and light tests; away from the spawn, which ticks before the
# game can be frozen.
AREA=(56 56 71 71)

java=${HYBRID_JAVA_HOME:-${JAVA_HOME:-}}
java=${java:+$java/bin/}java
pinned_url=$(sed -n 's/^server_jar_url = "\(.*\)"$/\1/p' data/vanilla/version.toml)
pinned_sha1=$(sed -n 's/^server_jar_sha1 = "\(.*\)"$/\1/p' data/vanilla/version.toml)
pinned_id=$(sed -n 's/^id = "\(.*\)"$/\1/p' data/vanilla/version.toml)

# Downloads a server jar into $1/server.jar and checks its SHA-1 ($3).
fetch_jar() {
    local dir=$1 url=$2 sha1=$3
    mkdir -p "$dir"
    if [ ! -f "$dir/server.jar" ] || [ "$(sha1sum "$dir/server.jar" | cut -d' ' -f1)" != "$sha1" ]; then
        echo "reference worlds: downloading $url" >&2
        curl -fsSL --retry 5 --retry-all-errors -o "$dir/server.jar.part" "$url"
        mv "$dir/server.jar.part" "$dir/server.jar"
    fi
    [ "$(sha1sum "$dir/server.jar" | cut -d' ' -f1)" = "$sha1" ] || {
        echo "reference worlds: SHA-1 mismatch of $url" >&2
        return 1
    }
}

# The server jar URL and SHA-1 of a release, from Mojang's version manifest.
release_jar() {
    local meta
    meta=$(curl -fsSL --retry 5 --retry-all-errors https://piston-meta.mojang.com/mc/game/version_manifest_v2.json |
        python3 -I -c 'import json, sys; print(next(v["url"] for v in json.load(sys.stdin)["versions"] if v["id"] == sys.argv[1]))' "$1")
    curl -fsSL --retry 5 --retry-all-errors "$meta" |
        python3 -I -c 'import json, sys; d = json.load(sys.stdin)["downloads"]["server"]; print(d["url"], d["sha1"])'
}

# Waits up to $2 seconds until the server log $1 holds the text $3; fails when the server ($4)
# ended before.
wait_log() {
    local log=$1 limit=$2 text=$3 pid=$4 start=$SECONDS
    until grep -qF -- "$text" "$log"; do
        if ! kill -0 "$pid" 2>/dev/null || [ $((SECONDS - start)) -ge "$limit" ]; then
            echo "reference worlds: the server did not say \"$text\"; the end of $log:" >&2
            tail -n 30 "$log" >&2
            return 1
        fi
        sleep 1
    done
}

# Runs the server jar of $1 in the run folder $2 (with server.properties) with the extra
# arguments in $4.., sends the commands of $3 (one per line) once it is up, then saves and stops it.
run_server() {
    local jar_dir=$1 run=$2 commands=$3 log pid rc=0
    shift 3
    log=$run/server.log
    echo "eula=true" >"$run/eula.txt"
    rm -f "$run/stdin"
    mkfifo "$run/stdin"
    (cd "$run" && exec "$java" -Xmx2G "-DbundlerRepoDir=$jar_dir" -jar "$jar_dir/server.jar" --nogui "$@" \
        <stdin >server.log 2>&1) &
    pid=$!
    exec 7>"$run/stdin"
    {
        wait_log "$log" 1500 "Done (" $pid
        if [ -n "$commands" ]; then printf '%s\n' "$commands" >&7; fi
        echo "save-all flush" >&7
        wait_log "$log" 600 "${SAVED_TEXT:-Saved the game}" $pid
        echo "stop" >&7
    } || rc=1
    exec 7>&-
    [ $rc = 0 ] || kill "$pid" 2>/dev/null || true
    wait "$pid" || rc=1
    rm -f "$run/stdin"
    [ $rc = 0 ] || echo "reference worlds: the server in $run failed; see $log" >&2
    return $rc
}

properties() {
    printf '%s\n' "level-name=world" "level-seed=$SEED" "online-mode=false" "server-ip=127.0.0.1" \
        "server-port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')" "enable-query=false" "enable-rcon=false" "enable-status=false" \
        "spawn-protection=0" "max-tick-time=-1" "view-distance=2" "simulation-distance=2" \
        "sync-chunk-writes=true"
}

# `forceload add` commands for the chunks x0..x1, z0..z1 (at most 256 chunks per command).
forceload() {
    local x0=$1 z0=$2 x1=$3 z1=$4 x z
    for ((x = x0; x <= x1; x += 16)); do
        for ((z = z0; z <= z1; z += 16)); do
            echo "forceload add $((x * 16)) $((z * 16)) $(((x + 15 < x1 ? x + 15 : x1) * 16 + 15)) $(((z + 15 < z1 ? z + 15 : z1) * 16 + 15))"
        done
    done
}

# The fixtures of a release before 1.20 (empty from 1.20 on).
fixtures() {
    case $1 in
    1.12*) cat scripts/reference-worlds/fixtures-1.12.txt ;;
    1.1[3-9]*) cat scripts/reference-worlds/fixtures-1.13.txt ;;
    esac
}

datafix=()
for entry in "${OLD_RELEASES[@]}"; do
    release=${entry%-debug}
    dir=$out/datafix/$entry
    datafix+=("$dir")
    [ -f "$dir/done" ] && continue
    rm -rf "$dir"
    fetch_jar "$out/jars/$pinned_id" "$pinned_url" "$pinned_sha1"
    read -r url sha1 < <(release_jar "$release")
    fetch_jar "$out/jars/$release" "$url" "$sha1"
    echo "reference worlds: $release generates a world ($entry)" >&2
    mkdir -p "$dir/old"
    properties >"$dir/old/server.properties"
    # 1.12 confirms a save with another text.
    case $release in 1.12*) SAVED_TEXT="Saved the world" ;; *) SAVED_TEXT="Saved the game" ;; esac
    if [ "$entry" != "$release" ]; then
        echo "level-type=debug_all_block_states" >>"$dir/old/server.properties"
        run_server "$out/jars/$release" "$dir/old" ""
    elif [ -n "$(fixtures "$release")" ]; then
        # The spawn (whose chunks stay loaded before 1.14) moves to the fixtures first.
        run_server "$out/jars/$release" "$dir/old" "setworldspawn 0 80 0
$(forceload -4 -4 3 3)"
        run_server "$out/jars/$release" "$dir/old" "$(fixtures "$release")"
    else
        run_server "$out/jars/$release" "$dir/old" "$(forceload -4 -4 3 3)"
    fi
    SAVED_TEXT="Saved the game"
    cp -a "$dir/old/world" "$dir/original"
    mkdir -p "$dir/run"
    cp -a "$dir/old/world" "$dir/run/world"
    # Without the chunk tickets (of every dimension) the pinned server saves no chunk again at
    # runtime.
    rm -f "$dir"/run/world/data/chunks.dat "$dir"/run/world/DIM*/data/chunks.dat
    properties >"$dir/run/server.properties"
    echo "reference worlds: $pinned_id upgrades the $release world (--forceUpgrade)" >&2
    run_server "$out/jars/$pinned_id" "$dir/run" "" --forceUpgrade
    rm -rf "$dir/old"
    touch "$dir/done"
done

# Frozen before the area loads: no block, fluid or random tick changes the generated chunks.
x0=$((AREA[0] - 1)) z0=$((AREA[1] - 1)) x1=$((AREA[2] + 1)) z1=$((AREA[3] + 1))
for name in "${GENERATED[@]}"; do
    dir=$out/generated/$name
    [ -f "$dir/done" ] && continue
    rm -rf "$dir"
    fetch_jar "$out/jars/$pinned_id" "$pinned_url" "$pinned_sha1"
    mkdir -p "$dir"
    properties >"$dir/server.properties"
    echo "reference worlds: $pinned_id generates world $name (seed $SEED)" >&2
    run_server "$out/jars/$pinned_id" "$dir" "tick freeze
$(forceload $x0 $z0 $x1 $z1)"
    touch "$dir/done"
done

# The chunk tickets are removed so that nothing loads before the game is frozen.
relit=$out/generated/relit
if [ ! -f "$relit/done" ]; then
    rm -rf "$relit"
    mkdir -p "$relit"
    cp -a "$out/generated/a/world" "$relit/world"
    rm -f "$relit"/world/dimensions/*/*/data/minecraft/chunk_tickets.dat
    properties >"$relit/server.properties"
    echo "reference worlds: $pinned_id lights world a again" >&2
    run_server "$out/jars/$pinned_id" "$relit" "tick freeze
$(forceload $x0 $z0 $x1 $z1)" --forceUpgrade --eraseCache
    touch "$relit/done"
fi

area=$(IFS=,; echo "${AREA[*]}")
overworld=world/dimensions/minecraft/overworld
[ ${#datafix[@]} -eq 0 ] || echo "HYBRID_DATAFIX_REFERENCE=$(IFS=:; echo "${datafix[*]}")"
if [ "${2:-}" != light ]; then
    echo "HYBRID_COMPARE_WORLD=$out/generated/a/$overworld"
    agree=$(for name in "${GENERATED[@]:1}"; do printf '%s' "${sep:-}$out/generated/$name/$overworld"; sep=:; done)
    echo "HYBRID_COMPARE_AGREE=$agree"
    echo "HYBRID_COMPARE_SEED=$SEED"
    echo "HYBRID_COMPARE_AREA=$area"
fi
echo "HYBRID_LIGHT_WORLD=$relit/$overworld"
echo "HYBRID_LIGHT_AREA=$area"

if [ "${2:-}" != light ]; then
    cargo build --locked -p hybrid --all-features >&2
    binary=$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd -P)/hybrid
    cargo xtask light-check --binary "$binary" --radius 144 --prepare "$out/stored-light.env" >&2
    cat "$out/stored-light.env"
fi
