#!/usr/bin/env bash
# Put a commit on the public server: ./deploy.sh [commit]   (default: HEAD)
# Only commits that are pushed to main and passed CI, which also builds the images.
# Roll back by naming an older one.
set -euo pipefail

SITE=${DETOUR_SITE:-detour.68-210-144-189.sslip.io}
HOST=${DETOUR_HOST:-deploy@68.210.144.189}
KEY=${DETOUR_SSH_KEY:-$HOME/.ssh/cited_azure}

die() { echo "deploy: $*" >&2; exit 1; }

sha=$(git rev-parse --verify "${1:-HEAD}^{commit}") || die "no such commit"
git fetch -q origin main
git merge-base --is-ancestor "$sha" origin/main || die "$sha is not on origin/main; push it first"

curl -fsS "https://api.github.com/repos/nateyuel/detour/commits/$sha/check-runs" | python3 -c '
import json, sys
runs = json.load(sys.stdin)["check_runs"]
bad = [r["name"] for r in runs if r["conclusion"] != "success"]
if "publish" not in [r["name"] for r in runs]:
    sys.exit("deploy: CI has not built images for this commit")
if bad:
    sys.exit("deploy: CI has not passed: " + ", ".join(bad))
' || die "not deploying"

echo "== deploying ${sha:0:7} to $HOST"
ssh -i "$KEY" "$HOST" bash -s -- "$sha" <<'REMOTE'
set -euo pipefail
main() {
    export TAG=$1
    cd /srv/detour/app
    [ -f /srv/detour/.env ] || { echo "no /srv/detour/.env; run deploy/set-keys.sh first" >&2; exit 1; }
    git fetch -q origin
    git checkout -q --detach "$TAG"
    compose() { docker compose -f docker-compose.prod.yml --env-file /srv/detour/.env "$@"; }
    compose pull -q
    compose up -d --remove-orphans --wait --wait-timeout 180
    # Check the new site before the running proxy sees it.
    proxy=$(docker ps -q -f name=cited-prod-caddy)
    [ -n "$proxy" ] || { echo "the proxy is not running" >&2; exit 1; }
    old=$(cat /srv/sites/detour.caddy 2>/dev/null || true)
    cp deploy/detour.caddy /srv/sites/detour.caddy
    if ! docker exec "$proxy" caddy reload --config /etc/caddy/Caddyfile; then
        if [ -n "$old" ]; then printf '%s\n' "$old" > /srv/sites/detour.caddy
        else rm /srv/sites/detour.caddy; fi
        echo "the proxy refused the site, so it was put back" >&2
        exit 1
    fi
    # Older versions of these two images, and nothing else on the server.
    docker images --format '{{.Repository}}:{{.Tag}}' 'ghcr.io/nateyuel/detour-*' \
        | grep -v ":$TAG$" | xargs -r docker rmi > /dev/null || true
}
main "$@" < /dev/null
REMOTE

# A new address waits for its certificate the first time.
curl -fsS --retry 20 --retry-delay 3 --retry-all-errors "https://$SITE/api/health"
echo
echo "== live at https://$SITE"
