#!/usr/bin/env bash
# Prepare a server that already runs Docker and a Caddy that imports
# /srv/sites/*.caddy. Safe to run again. From your machine:
#   ssh HOST 'sudo bash -s' < deploy/server-setup.sh
set -euo pipefail

main() {
    [ "$(id -u)" = 0 ] || { echo "run this with sudo" >&2; exit 1; }
    local user=${SUDO_USER:?run this with sudo from the account that will deploy}
    install -d -o "$user" -g "$user" /srv/detour /srv/sites
    if [ ! -d /srv/detour/app/.git ]; then
        sudo -u "$user" git clone -q https://github.com/nateyuel/detour.git /srv/detour/app
    fi
    docker network inspect edge > /dev/null 2>&1 || docker network create edge > /dev/null
    echo "ready for Detour"
}

# Read the whole script before running any of it.
main "$@" < /dev/null
