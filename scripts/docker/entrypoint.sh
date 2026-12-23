#!/bin/sh
# Entrypoint of the server image.
#
# Pterodactyl (Wings) passes the egg's startup command in STARTUP, with {{VARIABLE}} placeholders,
# and mounts the server folder at /home/container. Without STARTUP the arguments go to the
# server binary (default: run --dir /data).
# The shell runs that command, as in Pterodactyl's own images; the values of its variables are only
# inserted. The image has no other programs than the shell and `env`.

# Replaces every $1 in $text by $2.
replace() {
    done=
    while :; do
        case $text in
            *"$1"*)
                done=$done${text%%"$1"*}$2
                text=${text#*"$1"}
                ;;
            *) break ;;
        esac
    done
    text=$done$text
}

if [ -n "${STARTUP:-}" ]; then
    cd /home/container || exit 1
    text=$STARTUP
    replace '{{' '${'
    replace '}}' '}'
    command=$text
    printf ':/home/container$ %s\n' "$command"
    # The server replaces the shell, so it gets the signals and the console.
    eval "exec $command"
fi
exec /hybrid "$@"
