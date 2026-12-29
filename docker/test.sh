#!/usr/bin/env bash
# Builds the image and checks that it starts only with a proper notes mount.
# Uses copies of tests/fixtures/graph only, never real notes. Run by
# `make docker-test`; needs a running Docker daemon and jj on the host.
set -euo pipefail
cd "$(dirname "$0")/.."
IMAGE=${IMAGE:-tome:test}
NAME=tome-test-$$
docker build --build-arg "TOME_VERSION=$(docker/version.sh)" -t "$IMAGE" .

tmp=$(mktemp -d)
trap 'docker rm -f "$NAME" >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT
user="$(id -u):$(id -g)"
fail=0

# Expects `docker run ARGS IMAGE` to exit non-zero, saying MESSAGE.
refuses() {
  local message=$1 what=$2
  shift 2
  local out
  if out=$(docker run --rm --user "$user" "$@" "$IMAGE" 2>&1); then
    echo "FAIL: started $what"; fail=1
  elif [[ $out != *"$message"* ]]; then
    echo "FAIL: $what said:"; echo "$out"; fail=1
  else
    echo "ok: refuses $what"
  fi
}

# GET PORT PATH [HEADER] over bash's /dev/tcp: prints the response, fails
# if it can't connect.
get() {
  exec 3<>"/dev/tcp/127.0.0.1/$1" || return 1
  printf 'GET %s HTTP/1.0\r\nHost: localhost\r\n%s\r\n' "$2" "${3:+$3$'\r\n'}" >&3
  cat <&3
  exec 3<&-
}

# PORT: asks for a device token, as the app does; prints the response.
new_device() {
  exec 3<>"/dev/tcp/127.0.0.1/$1" || return 1
  printf 'POST /api/device HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}' >&3
  cat <&3
  exec 3<&-
}

refuses "/notes is not a mounted volume" "without a volume"
mkdir "$tmp/empty"
refuses "not the root of a jj repository" "an empty directory" -v "$tmp/empty:/notes"
refuses "not the root of a jj repository" "an anonymous volume" -v /notes

cp -r tests/fixtures/graph "$tmp/notes"
(cd "$tmp/notes" && jj git init --colocate --quiet)
refuses "can't write to" "a read-only mount" -v "$tmp/notes:/notes:ro"

docker run -d --name "$NAME" --user "$user" -e TZ=Europe/Zurich \
  -v "$tmp/notes:/notes" -p 127.0.0.1::4747 "$IMAGE" >/dev/null
port=$(docker port "$NAME" 4747/tcp | head -1 | sed 's/.*://')
issued=
for _ in $(seq 50); do
  issued=$(new_device "$port" 2>/dev/null) && break
  sleep 0.2
done
cookie=$(sed -n 's/^set-cookie: \(tracker_device=[0-9a-f]*\);.*/\1/p' <<<"$issued" | tr -d '\r')
denied=$(get "$port" /api/today "Cookie: $cookie")
code=$(sed -n 's/.*"code":"\([A-Z0-9]*\)".*/\1/p' <<<"$denied")
if [[ $denied == *" 403 "* && -n $code && -n $cookie ]]; then
  echo "ok: refuses an unapproved device (code $code)"
else
  echo "FAIL: expected a refusal with a code: $denied"; docker logs "$NAME"; fail=1
fi
docker exec "$NAME" tome devices allow "$code" --name test
today=$(get "$port" /api/today "Cookie: $cookie")
if [[ $today == *'"timezone":"Europe/Zurich"'* ]] && get "$port" / | grep -q '<html'; then
  echo "ok: serves the UI, and the API to an approved device"
else
  echo "FAIL: server didn't answer: $today"; docker logs "$NAME"; fail=1
fi
exit $fail
