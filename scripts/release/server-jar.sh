#!/usr/bin/env bash
# Builds the server jars for hosts that only start jars (`java -jar <jar> nogui`): one for every
# platform and one per platform. Each holds the launcher of tools/jar-launcher (Java 8 bytecode,
# so it starts on every Java a host offers) with the xz decoder of XZ for Java (0BSD, its licence
# in the jar's THIRD-PARTY-LICENSES), the programs of its platforms' release archives (Windows
# already code-signed) as one xz stream per platform (hybrid/<platform>/programs.xz, stored:
# xz -9e over all programs of a platform at once finds what the variants share), their sizes and
# SHA-256 in hybrid/release.txt, the Open Bukkit Layer pin (its `java` line is the Java the layer
# needs), LICENSE, NOTICE and each platform's THIRD-PARTY-LICENSES. On Linux x86_64 the jars are
# started once as a smoke test. Needs a JDK of Java 19 or newer (javac, jar --date), curl, xz,
# unzip.
#
#   scripts/release/server-jar.sh [--check] <dist dir>
#
# --check only names every platform archive that is missing (and fails if one is).
# Reads <dist dir>/hybrid-<version>-mc<minecraft>-<os>-<arch>.<tar.xz|zip> and writes
# <dist dir>/hybrid-<version>-mc<minecraft>.jar and
# <dist dir>/hybrid-<version>-mc<minecraft>-<os>-<arch>.jar.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
check=false
platforms=(linux-x86_64 linux-aarch64 windows-x86_64 macos-aarch64 macos-x86_64)
while [[ "${1:-}" == --* ]]; do
    case "$1" in
        --check) check=true; shift ;;
        --platforms) read -ra platforms <<<"$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done
# XZ for Java from Maven Central (or its mirror), checked against this SHA-256.
xz_jar="org/tukaani/xz/1.12/xz-1.12.jar"
xz_sha256=3e158a87bd73d8afb4b6e8239c013b7d049c48563f45860ce99cd2e448cf4a6b
mirrors=(https://repo1.maven.org/maven2 https://maven-central.storage-download.googleapis.com/maven2)

version="" mc="" name=""
eval "$("$root/scripts/release/meta.sh")"

# Every platform's archive is there, or all that are missing are named.
missing=()
for platform in "${platforms[@]}"; do
    archive="$1/$name-$platform.tar.xz"
    [[ "$platform" == windows-* ]] && archive="$1/$name-$platform.zip"
    [[ -f "$archive" ]] || missing+=("$platform ($(basename "$archive"))")
done
if ((${#missing[@]})); then
    printf '::error::missing the release archive of %s\n' "${missing[@]}" >&2
    exit 1
fi
"$check" && exit 0
dist="$(cd "$1" && pwd)"
jdk="${JAVA_HOME:+$JAVA_HOME/bin/}"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
classes="$stage/classes" common="$stage/common" packed="$stage/packed"
mkdir -p "$classes" "$common/hybrid" "$packed/hybrid" "$stage/unpack" "$stage/lines"

for mirror in "${mirrors[@]}"; do
    curl -fsSL --retry 6 --retry-all-errors --retry-delay 10 -o "$stage/xz.jar" "$mirror/$xz_jar" \
        && break
done
echo "$xz_sha256  $stage/xz.jar" | sha256sum -c --quiet - \
    || { echo "XZ for Java does not have the pinned SHA-256" >&2; exit 1; }
# Its Java 8 classes only: the Java 9 ones of the multi-release jar (and its module-info) speed
# up compressing, which the launcher does not do.
unzip -q "$stage/xz.jar" 'org/tukaani/xz/*' -d "$classes"
# shellcheck disable=SC2046 # the source files hold no spaces
"${jdk}javac" --release 8 -encoding UTF-8 -Xlint:all,-options -Werror -cp "$stage/xz.jar" \
    -d "$classes" $(find "$root/tools/jar-launcher/src" -name '*.java')

# Every platform's programs, in the order of the archive, compressed in parallel.
pids=()
for platform in "${platforms[@]}"; do
    archive="$dist/$name-$platform.tar.xz"
    [[ "$platform" == windows-* ]] && archive="$dist/$name-$platform.zip"
    unpack="$stage/unpack/$platform"
    mkdir -p "$unpack" "$packed/hybrid/$platform"
    if [[ "$archive" == *.zip ]]; then
        unzip -q "$archive" -d "$unpack"
    else
        tar -C "$unpack" -xJf "$archive"
    fi
    programs=()
    for file in "$unpack/$name-$platform"/*; do
        base="$(basename "$file")"
        case "$base" in
            LICENSE | NOTICE | README.txt) ;;
            THIRD-PARTY-LICENSES) cp "$file" "$packed/hybrid/$platform/" ;;
            *)
                echo "$platform $(sha256sum "$file" | cut -d' ' -f1) $(stat -c %s "$file") $base" \
                    >>"$stage/lines/$platform"
                programs+=("$file")
                ;;
        esac
    done
    # The launcher checks the SHA-256 of each program: CRC32 is enough for the stream itself.
    cat "${programs[@]}" | xz -T1 -9e --check=crc32 >"$packed/hybrid/$platform/programs.xz" &
    pids+=($!)
done
for pid in "${pids[@]}"; do
    wait "$pid"
done

cp "$root/crates/hybrid-plugin-bridge/openbukkit.txt" "$common/hybrid/"
grep -qE '^java [0-9]+$' "$common/hybrid/openbukkit.txt" \
    || { echo "openbukkit.txt has no line java <release>" >&2; exit 1; }
cp "$root/LICENSE" "$root/NOTICE" "$common/"
{
    echo "Third-party software in the starter of this jar. The Hybrid programs in it carry their"
    echo "own: hybrid/<platform>/THIRD-PARTY-LICENSES."
    echo
    cat "$root/scripts/release/licenses/xz-java.txt"
} >"$common/THIRD-PARTY-LICENSES"
# The commit's time on every entry: the same sources give the same jar.
date="$(git -C "$root" log -1 --format=%cI)"

# make_jar <file> <platform>...: the jar with the programs of these platforms.
make_jar() {
    local out="$1" files="$stage/files" platform
    shift
    rm -rf "$files" "$out"
    cp -r "$common" "$files"
    {
        echo "# The programs of this jar with their SHA-256 and size (scripts/release/server-jar.sh)."
        echo "release $version-mc$mc"
        echo "platforms ${platforms[*]}"
        for platform in "$@"; do
            cat "$stage/lines/$platform"
        done
    } >"$files/hybrid/release.txt"
    local packs=()
    for platform in "$@"; do
        mkdir -p "$files/hybrid/$platform"
        cp "$packed/hybrid/$platform/THIRD-PARTY-LICENSES" "$files/hybrid/$platform/"
        packs+=(-C "$packed" "hybrid/$platform/programs.xz")
    done
    "${jdk}jar" --create --file "$out" --main-class dev.hybrid.launcher.Launcher \
        --date "$date" -C "$classes" . -C "$files" .
    # The xz streams stored: Deflate on top of them only costs time.
    "${jdk}jar" --update --no-compress --file "$out" --date "$date" "${packs[@]}"
    unzip -tq "$out" >/dev/null
}

make_jar "$dist/$name.jar" "${platforms[@]}"
for platform in "${platforms[@]}"; do
    make_jar "$dist/$name-$platform.jar" "$platform"
done

if [[ "$(uname -s)-$(uname -m)" == Linux-x86_64 ]]; then
    for out in "$dist/$name.jar" "$dist/$name-linux-x86_64.jar"; do
        [[ -f "$out" ]] || continue
        smoke="$stage/smoke"
        rm -rf "$smoke"
        mkdir -p "$smoke"
        said="$(cd "$smoke" && "${jdk}java" -jar "$out" version nogui)"
        grep -q "^Hybrid $version " <<<"$said" || { echo "the jar said: $said" >&2; exit 1; }
        echo "smoke test $(basename "$out"): $said"
    done
    # A jar for another platform names the one for this machine.
    if [[ -f "$dist/$name-windows-x86_64.jar" ]]; then
        said="$(cd "$smoke" && "${jdk}java" -jar "$dist/$name-windows-x86_64.jar" version 2>&1)" && exit 1
        grep -qF "$name-linux-x86_64.jar" <<<"$said" || { echo "the jar said: $said" >&2; exit 1; }
    fi
fi
ls -l "$dist"/*.jar
