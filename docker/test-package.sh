#!/usr/bin/env bash
# Installs the package made by docker/package.sh in a temp directory, as
# INSTALL.md says, and checks what matters once deployed: edits are saved and
# versioned, files keep their owner, and nothing is lost when the container is
# replaced. Uses a copy of tests/fixtures/graph only, never real notes.
set -euo pipefail
cd "$(dirname "$0")/.."
export COMPOSE_PROJECT_NAME=tome-test-$$
export PORT=${PORT:-4751}
# The settings under test are those in .env, not the caller's.
unset TOME_VERSION NOTES UID_GID TZ BIND ANTHROPIC_API_KEY GEMINI_API_KEY
arch=$(docker image inspect tome --format '{{.Architecture}}')
version=$(docker image inspect tome --format '{{index .Config.Labels "org.opencontainers.image.version"}}')
tmp=$(mktemp -d)
cleanup() {
  [[ -f $tmp/tome/.env ]] && (cd "$tmp/tome" && docker compose down >/dev/null 2>&1)
  rm -rf "$tmp"
}
trap cleanup EXIT
die() { echo "FAIL: $1"; [[ -f .env ]] && docker compose logs; exit 1; }

cp -r tests/fixtures/graph "$tmp/notes"
(cd "$tmp/notes" && jj git init --colocate --quiet)
tar -C "$tmp" -xzf "target/tome-docker-$version-$arch.tar.gz"
cd "$tmp/tome"
docker load -q -i image.tar
if docker compose up -d >out 2>&1 || ! grep -q "set NOTES" out; then die "started without NOTES"; fi
echo "ok: refuses to start without settings"

sed -e "s|^NOTES=.*|NOTES=$tmp/notes|" -e "s|^UID_GID=.*|UID_GID=$(id -u):$(id -g)|" .env.example >.env
docker compose up -d --quiet-pull
url=http://127.0.0.1:$PORT
api() { curl -sS --fail-with-body -b "$tmp/cookies" -c "$tmp/cookies" "$@"; }
wait_up() {
  for _ in $(seq 50); do curl -sf "$url/api/health" >/dev/null 2>&1 && return; sleep 0.2; done
  die "server isn't up"
}
wait_up
[[ $(docker compose port tome 4747) == "127.0.0.1:$PORT" ]] || die "not only on 127.0.0.1"

api -H 'Content-Type: application/json' -d '{}' "$url/api/device"
code=$(api "$url/api/today" 2>/dev/null | sed -n 's/.*"code":"\([A-Z0-9]*\)".*/\1/p') || true
[[ -n $code ]] || die "no code for a new device"
docker compose exec -T tome tome devices allow "$code" --name test
[[ $(api "$url/api/today") == *'"timezone":"Europe/Zurich"'* ]] || die "not let in, or wrong time zone"
echo "ok: starts from .env and lets an approved device in"

page="$url/api/pages/Fix%20bike"
save() { # TEXT: replaces the page's content, prints the answer
  local version
  version=$(api "$page" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p')
  api -X PUT -H 'Content-Type: application/json' \
    -d "{\"content\":\"- $1\\n\",\"base_version\":\"$version\"}" "$page"
}
file="$tmp/notes/pages/Fix bike.md"
save "saved from docker" >/dev/null || die "save failed"
grep -q "saved from docker" "$file" || die "the edit isn't in the file"
(cd "$tmp/notes" && jj file show -r 'latest(::@ ~ empty())' "pages/Fix bike.md" --ignore-working-copy) \
  | grep -q "saved from docker" || die "the edit isn't in jj"
[[ -z $(find "$tmp/notes" ! -uid "$(id -u)") ]] || die "some files changed owner"
(cd "$tmp/notes" && jj st >/dev/null) || die "the host's jj can't use the repo any more"
echo "ok: an edit is written, versioned, and owned by the user"

start=$SECONDS
docker compose stop 2>/dev/null
(( SECONDS - start < 8 )) || die "stopping took $((SECONDS - start)) s: SIGTERM ignored?"
[[ $(docker inspect "$(docker compose ps -aq tome)" --format '{{.State.ExitCode}}') == 0 ]] || die "unclean exit"
echo "ok: stops cleanly"

docker compose down 2>/dev/null
docker compose up -d 2>/dev/null
wait_up
[[ $(api "$page") == *"saved from docker"* ]] || die "the device or the edit is gone in a new container"
save "saved again" >/dev/null || die "save failed in the new container"
grep -q "saved again" "$file" || die "the second edit isn't in the file"
echo "ok: a new container keeps the approved device and the notes"

docker compose exec -T tome tome --version | grep -qxF "tome $version" || die "tome --version isn't $version"
sed -i "s|^#TOME_VERSION=.*|TOME_VERSION=$version|" .env
docker compose up -d 2>/dev/null
wait_up
[[ $(docker inspect "$(docker compose ps -q tome)" --format '{{.Config.Image}}') == "tome:$version" ]] \
  || die "TOME_VERSION doesn't choose the image"
echo "ok: runs the version chosen in .env ($version)"
