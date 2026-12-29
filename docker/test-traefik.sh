#!/usr/bin/env bash
# Checks compose.traefik.yaml with a real Traefik container (its self-signed
# certificate) and a copy of tests/fixtures/graph, never real notes.
# Needs the `tome` image. Pulls TRAEFIK_IMAGE if it's missing.
set -euo pipefail
cd "$(dirname "$0")/.."
name=tome-traefik-test-$$
export COMPOSE_PROJECT_NAME=$name PORT=${PORT:-4752}
unset TOME_VERSION NOTES UID_GID TZ BIND COMPOSE_FILE ANTHROPIC_API_KEY GEMINI_API_KEY \
  TRAEFIK_HOST TRAEFIK_NETWORK TRAEFIK_ENTRYPOINT TRAEFIK_CERTRESOLVER
tmp=$(mktemp -d)
cleanup() {
  [[ -f $tmp/app/.env ]] && (cd "$tmp/app" && docker compose down >/dev/null 2>&1)
  docker rm -f "$name" >/dev/null 2>&1
  docker network rm "$name" >/dev/null 2>&1
  rm -rf "$tmp"
}
trap cleanup EXIT
die() { echo "FAIL: $1"; docker logs "$name" 2>&1 | tail -20; docker compose logs; exit 1; }

cp -r tests/fixtures/graph "$tmp/notes"
(cd "$tmp/notes" && jj git init --colocate --quiet)
mkdir "$tmp/app"
cp compose.yaml compose.traefik.yaml "$tmp/app/"
sed -e "s|^NOTES=.*|NOTES=$tmp/notes|" -e "s|^UID_GID=.*|UID_GID=$(id -u):$(id -g)|" \
  -e "s|^#COMPOSE_FILE=|COMPOSE_FILE=|" -e "s|^#TRAEFIK_HOST=.*|TRAEFIK_HOST=tome.test|" \
  -e "s|^#TRAEFIK_NETWORK=.*|TRAEFIK_NETWORK=$name|" docker/env.example >"$tmp/app/.env"

docker network create "$name" >/dev/null
# The constraint keeps this Traefik away from other containers on this machine.
docker run -d --name "$name" --network "$name" -p 127.0.0.1::443 \
  -v /var/run/docker.sock:/var/run/docker.sock:ro "${TRAEFIK_IMAGE:-traefik:v3}" \
  --providers.docker --providers.docker.exposedbydefault=false \
  --providers.docker.constraints="Label(\`com.docker.compose.project\`,\`$name\`)" \
  --entrypoints.websecure.address=:443 >/dev/null
cd "$tmp/app"
docker compose up -d 2>up.log || { cat up.log; die "compose up failed"; }

port=$(docker port "$name" 443/tcp | head -1 | sed 's/.*://')
url=https://tome.test:$port
get() { curl -sk --max-time 5 --resolve "tome.test:$port:127.0.0.1" -b "$tmp/cookies" -c "$tmp/cookies" "$@"; }
up=
for _ in $(seq 100); do get -f "$url/api/health" >/dev/null && up=1 && break; sleep 0.2; done
[[ -n $up ]] || die "Traefik doesn't reach Tome"
echo "ok: Traefik serves Tome over HTTPS"

issued=$(get -i -H 'Content-Type: application/json' -d '{}' "$url/api/device")
grep -qi '^set-cookie: tracker_device=.*secure' <<<"$issued" || die "the cookie isn't Secure: $issued"
code=$(get "$url/api/today" | sed -n 's/.*"code":"\([A-Z0-9]*\)".*/\1/p')
docker compose exec -T tome tome devices allow "$code" --name test
[[ $(get "$url/api/today") == *'"timezone"'* ]] || die "the approved device isn't let in"
echo "ok: devices are approved through Traefik, with a Secure cookie"
curl -sf "http://127.0.0.1:$PORT/api/health" >/dev/null || die "plain HTTP doesn't work"
echo "ok: plain HTTP on the published port still works"
