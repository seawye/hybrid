#!/bin/sh
# Hybrid installer for Linux (x86_64 and aarch64, e.g. Raspberry Pi OS Lite 64-bit, Debian,
# Ubuntu and other systemd distributions).
#
#   curl -fsSL https://raw.githubusercontent.com/seawye/hybrid/main/scripts/install.sh | sudo sh
#
# Options go after `sh -s --`, e.g. `... | sudo sh -s -- --accept-eula --port 25566`.
# Run it again to update: it replaces the program and keeps worlds and settings.
# `--help` lists all options.
#
# What it does: downloads a Hybrid release from GitHub, checks its SHA-256 (and the Sigstore
# signature when cosign is installed), installs it into /opt/hybrid (program in bin/, server
# folder in server/), creates the system user `hybrid` and a systemd service that starts with
# the machine. Only on small machines (up to 1.5 GiB RAM) the service gets memory and CPU limits
# that keep the system reachable; bigger machines run without limits.

set -eu

REPO=seawye/hybrid
API="https://api.github.com/repos/$REPO/releases"
RAW_URL="https://raw.githubusercontent.com/$REPO/main/scripts/install.sh"
EULA_URL=https://aka.ms/MinecraftEULA
SMALL_KB=1572864 # machines with at most 1.5 GiB RAM get limits
SLEEP_DEFAULT=300

usage() {
    cat <<EOF
Hybrid installer for Linux (x86_64, aarch64) with systemd.

Usage: install.sh [options]      (piped: curl -fsSL $RAW_URL | sudo sh -s -- [options])

  --dir DIR          installation folder (default /opt/hybrid)
  --port PORT        server port, written into server.properties (default 25565)
  --version VERSION  release to install, e.g. 0.1.0-beta.11 (default: the newest)
  --memory SIZE      memory limit of the service, e.g. 400M or 2G; "none" for no limit,
                     "auto" for the default (limits only on machines with up to 1.5 GiB RAM)
  --sleep SECONDS    sleep mode: an empty server shrinks to a few MiB after SECONDS without
                     players and wakes when someone joins; "off" disables it
  --zram, --no-zram  set up (or not) compressed swap in RAM on machines with up to 1 GiB
  --accept-eula      accept the Minecraft EULA ($EULA_URL) without asking
  --service NAME     name of the systemd service and system user (default hybrid)
  --no-start         install, but do not start the server now
  --force            download the release even if it is installed already
  -y, --yes          ask nothing (for scripts); without --accept-eula the server is not started
  --uninstall        remove the service and the program; worlds and settings stay
  --purge            with --uninstall: also delete the server folder and the system user
  -h, --help         this text

Every option can also be given as environment variable HYBRID_INSTALL_<OPTION>, e.g.
HYBRID_INSTALL_DIR=/srv/hybrid or HYBRID_INSTALL_ACCEPT_EULA=yes.
EOF
}

say() { printf '%s\n' "$*"; }
step() { printf '==> %s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}
have() { command -v "$1" >/dev/null 2>&1; }

# ---------------------------------------------------------------------------------------------
# Options

parse_args() {
    DIR=${HYBRID_INSTALL_DIR:-/opt/hybrid}
    PORT=${HYBRID_INSTALL_PORT:-}
    VERSION=${HYBRID_INSTALL_VERSION:-}
    MEMORY=${HYBRID_INSTALL_MEMORY:-}
    SLEEP=${HYBRID_INSTALL_SLEEP:-}
    ZRAM=${HYBRID_INSTALL_ZRAM:-}
    EULA=${HYBRID_INSTALL_ACCEPT_EULA:-}
    SERVICE=${HYBRID_INSTALL_SERVICE:-hybrid}
    START=yes
    [ -n "${HYBRID_INSTALL_NO_START:-}" ] && START=no
    FORCE=${HYBRID_INSTALL_FORCE:-}
    YES=${HYBRID_INSTALL_YES:-}
    UNINSTALL=${HYBRID_INSTALL_UNINSTALL:-}
    PURGE=${HYBRID_INSTALL_PURGE:-}
    while [ $# -gt 0 ]; do
        case $1 in
            --dir | --port | --version | --memory | --sleep | --service)
                [ $# -ge 2 ] || die "$1 needs a value"
                case $1 in
                    --dir) DIR=$2 ;;
                    --port) PORT=$2 ;;
                    --version) VERSION=$2 ;;
                    --memory) MEMORY=$2 ;;
                    --sleep) SLEEP=$2 ;;
                    --service) SERVICE=$2 ;;
                esac
                shift
                ;;
            --dir=* | --port=* | --version=* | --memory=* | --sleep=* | --service=*)
                opt=${1%%=*}
                value=${1#*=}
                shift
                set -- "$opt" "$value" "$@"
                continue
                ;;
            --zram) ZRAM=yes ;;
            --no-zram) ZRAM=no ;;
            --accept-eula) EULA=yes ;;
            --no-start) START=no ;;
            --force) FORCE=yes ;;
            -y | --yes | --non-interactive) YES=yes ;;
            --uninstall) UNINSTALL=yes ;;
            --purge) PURGE=yes ;;
            -h | --help)
                usage
                exit 0
                ;;
            *) die "unknown option $1 (--help lists the options)" ;;
        esac
        shift
    done
    case $DIR in /*) ;; *) die "--dir needs an absolute path" ;; esac
    DIR=${DIR%/}
    [ -n "$DIR" ] || die "--dir / is not allowed"
    case $SERVICE in *[!a-zA-Z0-9_-]* | '' | -*) die "--service: letters, digits, - and _ only" ;; esac
    if [ -n "$PORT" ]; then
        case $PORT in *[!0-9]* | '') die "--port needs a number" ;; esac
        if [ "$PORT" -lt 1 ] || [ "$PORT" -gt 65535 ]; then die "--port must be 1 to 65535"; fi
    fi
    if [ -n "$SLEEP" ]; then
        case $SLEEP in
            off | no | disabled | 0) SLEEP=off ;;
            on | yes) SLEEP=$SLEEP_DEFAULT ;;
            *[!0-9]*) die "--sleep needs seconds or off" ;;
        esac
    fi
    for v in EULA FORCE YES UNINSTALL PURGE; do
        eval "case \${$v} in 1 | true | yes) $v=yes ;; *) $v= ;; esac"
    done
    case $ZRAM in 1 | true | yes) ZRAM=yes ;; 0 | false | no) ZRAM=no ;; *) ZRAM= ;; esac
    BIN=$DIR/bin
    SERVER=$DIR/server
    CONF=$DIR/installer.conf
    UNIT=/etc/systemd/system/$SERVICE.service
    SOCKET=/etc/systemd/system/$SERVICE.socket
    FIFO=/run/$SERVICE.stdin
    CONSOLE=/usr/local/bin/$SERVICE-console
}

# Questions go to the terminal even when the script itself comes from a pipe.
interactive() {
    [ -z "$YES" ] && (: </dev/tty) 2>/dev/null
}

# ask QUESTION DEFAULT(y|n): true for yes.
ask() {
    if [ "$2" = y ]; then hint='[Y/n]'; else hint='[y/N]'; fi
    printf '%s %s ' "$1" "$hint" >/dev/tty
    read -r answer </dev/tty || answer=
    case ${answer:-$2} in [yY]*) return 0 ;; *) return 1 ;; esac
}

# The value of KEY in installer.conf (choices of earlier runs).
saved() {
    [ -f "$CONF" ] && sed -n "s/^$1=//p" "$CONF" | tail -n 1
    return 0
}

# ---------------------------------------------------------------------------------------------
# Machine

detect_machine() {
    case $(uname -s) in Linux) ;; *) die "this installer is for Linux" ;; esac
    case $(uname -m) in
        x86_64 | amd64) ARCH=x86_64 ;;
        aarch64 | arm64) ARCH=aarch64 ;;
        armv6* | armv7* | armhf)
            die "32-bit ARM is not supported: install the 64-bit OS (Raspberry Pi OS Lite 64-bit)"
            ;;
        *) die "unsupported CPU architecture $(uname -m) (x86_64 and aarch64 are supported)" ;;
    esac
    MEM_KB=$(sed -n 's/^MemTotal: *\([0-9]*\) kB$/\1/p' /proc/meminfo)
    CPUS=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 1)
    MODEL=
    if [ -r /proc/device-tree/model ]; then
        MODEL=$(tr -d '\0' </proc/device-tree/model)
    fi
    SMALL=
    [ "${MEM_KB:-0}" -le $SMALL_KB ] && SMALL=yes
    SYSTEMD=
    [ -d /run/systemd/system ] && SYSTEMD=yes
    say "Machine: ${MODEL:-$(uname -m)}, $CPUS CPU cores, $((MEM_KB / 1024)) MiB RAM"
}

fetch() { # URL FILE
    if have curl; then
        curl -fsSL --retry 3 -o "$2" "$1"
    elif have wget; then
        wget -q -O "$2" "$1"
    else
        die "curl or wget is needed (e.g. apt-get install curl)"
    fi
}

sha256() {
    if have sha256sum; then
        sha256sum "$1" | cut -d' ' -f1
    elif have shasum; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        die "sha256sum is needed to check the download"
    fi
}

# ---------------------------------------------------------------------------------------------
# Release

# Picks the release (the newest, pre-releases included, or --version) and its files.
find_release() {
    step "Looking for the ${VERSION:+release $VERSION}${VERSION:-newest release}"
    fetch "$API?per_page=100" "$TMP/releases.json" || die "cannot reach the GitHub releases of $REPO"
    want=${VERSION#v}
    # One "tag url" line per file of the first matching release (GitHub lists newest first).
    tr ',' '\n' <"$TMP/releases.json" | awk -v want="$want" '
        /"tag_name":/ {
            if (found) exit
            t = $0; sub(/.*"tag_name": *"/, "", t); sub(/".*/, "", t)
            ok = t ~ /^v/ && (want == "" || t == "v" want || index(t, "v" want "+") == 1)
            next
        }
        ok && /"browser_download_url":/ {
            u = $0; sub(/.*"browser_download_url": *"/, "", u); sub(/".*/, "", u)
            print t " " u; found = 1
        }' >"$TMP/files"
    [ -s "$TMP/files" ] || die "no release ${VERSION:+$VERSION }found on https://github.com/$REPO/releases"
    TAG=$(head -n 1 "$TMP/files" | cut -d' ' -f1)
    url_of() { sed -n "s|^[^ ]* \(.*/$1\)$|\1|p" "$TMP/files" | head -n 1; }
    SUMS_URL=$(url_of SHA256SUMS)
    BUNDLE_URL=$(url_of 'SHA256SUMS\.sigstore\.json')
    ASSET_URL=
    if have xz; then ASSET_URL=$(url_of "hybrid-[^/]*-linux-$ARCH\.tar\.xz"); fi
    [ -n "$ASSET_URL" ] || ASSET_URL=$(url_of "hybrid-[^/]*-linux-$ARCH\.tar\.gz")
    # Without an archive: the bare program (no AVX2 build; it downloads its plugin build itself).
    [ -n "$ASSET_URL" ] || ASSET_URL=$(url_of "hybrid-[^/]*-linux-$ARCH")
    [ -n "$ASSET_URL" ] || die "release $TAG has no Linux $ARCH download"
    [ -n "$SUMS_URL" ] || die "release $TAG has no SHA256SUMS"
    ASSET=${ASSET_URL##*/}
    say "Release: $TAG ($ASSET)"
}

download_release() {
    step "Downloading $ASSET"
    fetch "$SUMS_URL" "$TMP/SHA256SUMS" || die "cannot download SHA256SUMS"
    if [ -n "$BUNDLE_URL" ] && have cosign; then
        fetch "$BUNDLE_URL" "$TMP/SHA256SUMS.sigstore.json" || die "cannot download the signature"
        cosign verify-blob --bundle "$TMP/SHA256SUMS.sigstore.json" \
            --certificate-identity-regexp "^https://github.com/$REPO/.github/workflows/release.yml@refs/tags/v" \
            --certificate-oidc-issuer https://token.actions.githubusercontent.com \
            "$TMP/SHA256SUMS" >/dev/null 2>&1 || die "the Sigstore signature of SHA256SUMS is not valid"
        say "Signature of SHA256SUMS: valid (Sigstore)"
    fi
    fetch "$ASSET_URL" "$TMP/$ASSET" || die "cannot download $ASSET"
    expected=$(awk -v f="$ASSET" '{ n = $2; sub(/^\*/, "", n) } n == f { print $1; exit }' "$TMP/SHA256SUMS")
    [ -n "$expected" ] || die "$ASSET is not listed in SHA256SUMS"
    actual=$(sha256 "$TMP/$ASSET")
    [ "$actual" = "$expected" ] || die "SHA-256 of $ASSET does not match SHA256SUMS: download damaged or changed"
    say "SHA-256: ok"
    mkdir -p "$TMP/new"
    case $ASSET in
        *.tar.xz | *.tar.gz)
            case $ASSET in *.xz) z=-J ;; *) z=-z ;; esac
            tar -C "$TMP" $z -xf "$TMP/$ASSET"
            src=$TMP/${ASSET%.tar.*}
            [ -x "$src/hybrid" ] || die "$ASSET has no hybrid program"
            # Every file of the archive: the extra builds (hybrid-gnu for plugins,
            # hybrid-x86-64-v3) must lie next to hybrid, which starts them.
            cp -p "$src"/* "$TMP/new/"
            ;;
        *)
            cp "$TMP/$ASSET" "$TMP/new/hybrid"
            chmod 755 "$TMP/new/hybrid"
            ;;
    esac
    printf '%s\n' "$TAG" >"$TMP/new/VERSION"
    "$TMP/new/hybrid" --version >/dev/null 2>&1 || die "the downloaded program does not start on this machine"
}

# Swaps bin/ for the new one; a running server keeps its old files until it restarts.
install_program() {
    chown -R root:root "$TMP/new"
    chmod 755 "$TMP/new"
    rm -rf "$DIR/bin.old"
    if [ -d "$BIN" ]; then mv "$BIN" "$DIR/bin.old"; fi
    mv "$TMP/new" "$BIN"
    rm -rf "$DIR/bin.old"
}

# ---------------------------------------------------------------------------------------------
# Choices

choose() {
    # Memory: flag, then the earlier choice, then automatic.
    [ -n "$MEMORY" ] || MEMORY=$(saved MEMORY)
    MEMORY=${MEMORY:-auto}
    case $MEMORY in
        auto | none) ;;
        *)
            num=${MEMORY%[kKmMgG]}
            case $num in *[!0-9]* | '') die "--memory needs a size like 400M or 2G, auto or none" ;; esac
            case $MEMORY in
                *[kK]) MAX_MIB=$((num / 1024)) ;;
                *[gG]) MAX_MIB=$((num * 1024)) ;;
                *[mM]) MAX_MIB=$num ;;
                *) MAX_MIB=$((num / 1048576)) ;;
            esac
            [ "$MAX_MIB" -ge 128 ] || die "--memory below 128M is too little for the server"
            ;;
    esac

    # Sleep mode: offered on small machines, off elsewhere unless asked for.
    [ -n "$SLEEP" ] || SLEEP=$(saved SLEEP)
    if [ -z "$SLEEP" ]; then
        SLEEP=off
        if [ -n "$SMALL" ] && interactive; then
            say ""
            say "Sleep mode: when nobody is online for $SLEEP_DEFAULT seconds, the server saves and shrinks to a"
            say "few MiB; it wakes up when someone joins (the first join then takes a few seconds)."
            ask "Use the sleep mode?" y && SLEEP=$SLEEP_DEFAULT
        fi
    fi

    # zram: offered on machines with up to 1 GiB, only if no zram swap exists.
    [ -n "$ZRAM" ] || ZRAM=$(saved ZRAM)
    if [ -z "$ZRAM" ]; then
        ZRAM=no
        if [ "$MEM_KB" -le 1048576 ] && ! grep -q zram /proc/swaps 2>/dev/null && interactive; then
            say ""
            say "zram: compressed swap in RAM gives a machine with $((MEM_KB / 1024)) MiB more room without"
            say "wearing out the SD card."
            ask "Set up zram swap?" y && ZRAM=yes
        fi
    fi
}

save_choices() {
    {
        say "# Choices of the Hybrid installer, used again when it runs for an update."
        say "MEMORY=$MEMORY"
        say "SLEEP=$SLEEP"
        say "ZRAM=$ZRAM"
    } >"$CONF"
}

# ---------------------------------------------------------------------------------------------
# System

create_user() {
    if id "$SERVICE" >/dev/null 2>&1; then return; fi
    step "Creating the system user $SERVICE"
    nologin=/usr/sbin/nologin
    [ -x $nologin ] || nologin=/sbin/nologin
    [ -x $nologin ] || nologin=/bin/false
    if have useradd; then
        useradd --system --user-group --home-dir "$SERVER" --no-create-home --shell "$nologin" "$SERVICE"
    elif have adduser; then
        adduser -S -D -H -h "$SERVER" -s "$nologin" "$SERVICE"
    else
        die "useradd is needed to create the system user"
    fi
}

prepare_server_folder() {
    FRESH=
    [ -d "$SERVER/world" ] || FRESH=yes
    OWNER=$SERVICE:$(id -gn "$SERVICE")
    mkdir -p "$SERVER"
    chmod 755 "$DIR"
    chown "$OWNER" "$SERVER"
    if [ -n "$PORT" ]; then
        props=$SERVER/server.properties
        if [ -f "$props" ] && grep -q '^server-port=' "$props"; then
            sed -i "s/^server-port=.*/server-port=$PORT/" "$props"
        else
            printf 'server-port=%s\n' "$PORT" >>"$props"
            chown "$OWNER" "$props"
        fi
    fi
}

eula_accepted() {
    grep -qi '^[[:space:]]*eula[[:space:]]*=[[:space:]]*true' "$SERVER/eula.txt" 2>/dev/null
}

accept_eula() {
    eula_accepted && return 0
    if [ -z "$EULA" ] && interactive; then
        say ""
        say "Hybrid needs your agreement to the Minecraft EULA: $EULA_URL"
        ask "Do you accept the Minecraft EULA?" n && EULA=yes
    fi
    [ -n "$EULA" ] || return 1
    printf '#By changing the setting below to TRUE you are indicating your agreement to our EULA (%s).\neula=true\n' \
        "$EULA_URL" >"$SERVER/eula.txt"
    chown "$OWNER" "$SERVER/eula.txt"
}

write_units() {
    step "Writing the systemd service $SERVICE"
    before=$(cat "$UNIT" "$SOCKET" 2>/dev/null | cksum)
    limits=
    if [ "$MEMORY" = auto ] && [ -n "$SMALL" ]; then
        # Small machines (Raspberry Pi Zero 2 W, Pi 3): leave room for the system, ssh and the
        # page cache, and let the kernel end the server before sshd when memory runs out.
        MAX_MIB=$((MEM_KB * 80 / 100 / 1024))
    fi
    if [ -n "${MAX_MIB:-}" ] && [ "$MEMORY" != none ]; then
        high=$((MAX_MIB * 65 / 80))
        limits="MemoryHigh=${high}M
MemoryMax=${MAX_MIB}M
OOMScoreAdjust=500"
    fi
    if [ -n "$SMALL" ] && [ "$MEMORY" = auto ]; then
        limits="$limits
Nice=5"
        # One core stays free for the system: pinning instead of a CPU quota, which would stall
        # ticks when it runs out within a period. The server sees the cores it may use.
        if [ "$CPUS" -ge 4 ]; then
            limits="$limits
CPUAffinity=1-$((CPUS - 1))"
        fi
    fi
    env=
    if [ "$SLEEP" != off ]; then
        env="Environment=HYBRID_PERFORMANCE__SLEEP__AFTER=$SLEEP"
    fi
    cat >"$SOCKET" <<EOF
# Console of the Hybrid server: $CONSOLE sends commands to it.
[Unit]
Description=Hybrid server console ($SERVICE)

[Socket]
ListenFIFO=$FIFO
SocketMode=0600
RemoveOnStop=yes

[Install]
WantedBy=sockets.target
EOF
    cat >"$UNIT" <<EOF
# Written by the Hybrid installer; running it again rewrites this file.
[Unit]
Description=Hybrid Minecraft server ($SERVICE)
Documentation=https://github.com/seawye/hybrid#readme
Wants=network-online.target
After=network-online.target $SERVICE.socket
Requires=$SERVICE.socket

[Service]
Type=simple
User=$SERVICE
Group=$(id -gn "$SERVICE")
WorkingDirectory=$SERVER
ExecStart=$BIN/hybrid run --dir $SERVER
Sockets=$SERVICE.socket
StandardInput=socket
StandardOutput=journal
StandardError=journal
$env
Restart=on-failure
RestartSec=10
TimeoutStopSec=180
LimitNOFILE=65536
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=full
$limits

[Install]
WantedBy=multi-user.target
EOF
    cat >"$CONSOLE" <<EOF
#!/bin/sh
# Console of the Hybrid server ($SERVICE): with a command it runs it, e.g.
# \`sudo $SERVICE-console say Hello\`; without one it shows the log and sends every typed line.
fifo=$FIFO
[ -w "\$fifo" ] || { echo "Run it with sudo; is the service $SERVICE installed and running?" >&2; exit 1; }
if [ \$# -gt 0 ]; then
    since=\$(date +%s)
    printf '%s\n' "\$*" >"\$fifo"
    sleep 1
    journalctl -u $SERVICE --since "@\$since" -o cat --no-pager
    exit 0
fi
journalctl -u $SERVICE -f -n 30 -o cat &
log=\$!
trap 'kill \$log 2>/dev/null' EXIT INT TERM
echo "Type commands for the server (Ctrl+D or Ctrl+C leaves the console, the server keeps running)."
while IFS= read -r line; do printf '%s\n' "\$line" >"\$fifo"; done
EOF
    chmod 755 "$CONSOLE"
    UNIT_CHANGED=
    [ "$(cat "$UNIT" "$SOCKET" | cksum)" = "$before" ] || UNIT_CHANGED=yes
    [ -z "$SYSTEMD" ] || systemctl daemon-reload
}

setup_zram() {
    [ "$ZRAM" = yes ] || return 0
    if grep -q zram /proc/swaps 2>/dev/null; then return 0; fi
    step "Setting up zram swap"
    if have apt-get; then
        pkg=systemd-zram-generator
        DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "$pkg" >/dev/null 2>&1 || pkg=zram-tools
        [ "$pkg" = zram-tools ] && { DEBIAN_FRONTEND=noninteractive apt-get install -y -qq zram-tools >/dev/null 2>&1 || pkg=; }
    elif have dnf; then
        pkg=zram-generator
        dnf install -y -q zram-generator >/dev/null 2>&1 || pkg=
    else
        pkg=
    fi
    case $pkg in
        *zram-generator)
            [ -f /etc/systemd/zram-generator.conf ] || printf '[zram0]\nzram-size = ram / 2\ncompression-algorithm = zstd\n' \
                >/etc/systemd/zram-generator.conf
            systemctl daemon-reload
            systemctl start systemd-zram-setup@zram0.service 2>/dev/null || warn "zram starts with the next boot"
            ;;
        zram-tools)
            sed -i -e 's/^#*ALGO=.*/ALGO=zstd/' -e 's/^#*PERCENT=.*/PERCENT=50/' /etc/default/zramswap 2>/dev/null || true
            systemctl restart zramswap.service 2>/dev/null || warn "zram starts with the next boot"
            ;;
        *) warn "could not install zram (needs systemd-zram-generator or zram-tools); continuing without" ;;
    esac
}

# ---------------------------------------------------------------------------------------------
# Main parts

do_uninstall() {
    [ -d "$DIR" ] || [ -f "$UNIT" ] || die "nothing installed in $DIR"
    step "Removing the service $SERVICE"
    if [ -n "$SYSTEMD" ]; then
        systemctl disable --now --quiet "$SERVICE.service" "$SERVICE.socket" 2>/dev/null || true
    fi
    rm -f "$UNIT" "$SOCKET" "$CONSOLE"
    [ -n "$SYSTEMD" ] && systemctl daemon-reload
    rm -rf "$BIN" "$DIR/bin.old" "$DIR/.installer" "$CONF"
    if [ -n "$PURGE" ]; then
        step "Deleting $DIR and the user $SERVICE"
        rm -rf "$SERVER"
        rmdir "$DIR" 2>/dev/null || warn "$DIR is not empty, kept"
        if id "$SERVICE" >/dev/null 2>&1; then
            if have userdel; then userdel "$SERVICE" 2>/dev/null || true; else deluser "$SERVICE" 2>/dev/null || true; fi
        fi
        say "Hybrid is removed."
    else
        say "Hybrid is removed. Worlds and settings are kept in $SERVER"
        say "(delete them with --uninstall --purge)."
    fi
}

join_address() {
    ip=
    if have hostname; then ip=$(hostname -I 2>/dev/null | cut -d' ' -f1); fi
    if [ -z "$ip" ] && have ip; then
        ip=$(ip -4 -o addr show scope global 2>/dev/null | awk '{ sub(/\/.*/, "", $4); print $4; exit }')
    fi
    addr=${ip:-<this machine>}
    [ "$port" = 25565 ] || addr="$addr:$port"
    say "$addr"
    if have systemctl && systemctl is-active --quiet avahi-daemon 2>/dev/null; then
        name="$(hostname).local"
        [ "$port" = 25565 ] || name="$name:$port"
        say "  or $name"
    fi
}

hints() {
    if have ufw && ufw status 2>/dev/null | grep -q '^Status: active'; then
        say ""
        say "The firewall (ufw) is on: allow the server with  sudo ufw allow $port/tcp"
    fi
    case $MODEL in
        *"Raspberry Pi"*)
            if [ -n "$SMALL" ]; then
                say ""
                cma=$(sed -n 's/^CmaTotal: *\([0-9]*\) kB$/\1/p' /proc/meminfo)
                say "Headless Raspberry Pi: the graphics driver reserves $((${cma:-0} / 1024)) MiB (CmaTotal in /proc/meminfo)."
                say "Without a screen or camera you can reserve less, e.g. 32 MiB with cma-size=33554432 on the"
                say "vc4-kms-v3d line of /boot/firmware/config.txt (dtoverlay=vc4-kms-v3d,cma-size=33554432),"
                say "then reboot. The installer does not change boot settings: too little CMA breaks the display,"
                say "camera and video, and a mistake there can stop the Pi from booting. Keep a copy of config.txt."
            fi
            ;;
    esac
}

summary() {
    port=$(sed -n 's/^server-port=//p' "$SERVER/server.properties" 2>/dev/null | tail -n 1)
    port=${port:-25565}
    say ""
    say "Hybrid $TAG is installed in $DIR (worlds and settings in $SERVER)."
    if [ -n "$STARTED" ]; then
        if [ -n "$FRESH" ]; then
            say "The server is starting; the first start downloads Mojang's server jar and creates the world."
        else
            say "The server is running."
        fi
        say ""
        say "Join with Minecraft Java Edition: $(join_address)"
    elif ! eula_accepted; then
        say "The server is not started: the Minecraft EULA ($EULA_URL) is not accepted."
        say "Run the installer again and accept it (or add --accept-eula)."
    else
        say "Start the server with  sudo systemctl start $SERVICE"
    fi
    if [ "$SLEEP" != off ]; then
        say "Sleep mode: on, after $SLEEP seconds without players."
    fi
    say ""
    say "Console:    sudo $SERVICE-console            (or one command: sudo $SERVICE-console say Hello)"
    say "Log:        journalctl -u $SERVICE -f        (also $SERVER/logs/latest.log)"
    say "Stop/start: sudo systemctl stop $SERVICE  /  sudo systemctl start $SERVICE"
    say "Settings:   $SERVER/server.properties and hybrid.toml"
    say "Update:     curl -fsSL $RAW_URL | sudo sh"
    say "Uninstall:  curl -fsSL $RAW_URL | sudo sh -s -- --uninstall   (keeps the world; --purge deletes it)"
    hints
}

main() {
    parse_args "$@"
    [ "$(id -u)" = 0 ] || die "run it as root, e.g.: curl -fsSL $RAW_URL | sudo sh"
    detect_machine
    if [ -n "$UNINSTALL" ]; then
        do_uninstall
        exit 0
    fi
    [ -n "$SYSTEMD" ] || warn "systemd is not running: the service is written but not enabled or started"

    mkdir -p "$DIR"
    TMP=$DIR/.installer
    rm -rf "$TMP"
    mkdir -p "$TMP"
    # On disk, not in /tmp: on small machines /tmp is often RAM.
    trap 'rm -rf "$TMP"' EXIT
    trap 'exit 1' INT TERM

    find_release
    if [ -z "$FORCE" ] && [ -x "$BIN/hybrid" ] && [ "$(cat "$BIN/VERSION" 2>/dev/null)" = "$TAG" ]; then
        say "$TAG is installed already (--force downloads it again)."
        UPDATED=
    else
        download_release
        UPDATED=yes
    fi

    choose
    create_user
    [ -z "$UPDATED" ] || install_program
    prepare_server_folder
    save_choices
    write_units
    setup_zram

    STARTED=
    # Autostart only once the EULA is accepted: without it the server would stop at every boot.
    if accept_eula && [ -n "$SYSTEMD" ]; then
        systemctl enable --quiet "$SERVICE.socket" "$SERVICE.service"
        if [ "$START" = yes ]; then
            systemctl start "$SERVICE.socket"
            if ! systemctl is-active --quiet "$SERVICE.service"; then
                step "Starting $SERVICE"
                systemctl start "$SERVICE.service"
            elif [ -n "$UPDATED$UNIT_CHANGED" ]; then
                step "Restarting $SERVICE (players are disconnected, the world is saved)"
                systemctl restart "$SERVICE.service"
            fi
            STARTED=yes
        fi
    fi
    summary
}

main "$@"
