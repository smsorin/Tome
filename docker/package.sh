#!/usr/bin/env bash
# Builds the image and packs it with compose.yaml, the settings template and
# the install steps, for a machine that has only Docker (`make docker-package`).
set -euo pipefail
cd "$(dirname "$0")/.."
docker/build.sh
version=$(docker image inspect tracker --format '{{index .Config.Labels "org.opencontainers.image.version"}}')
arch=$(docker image inspect tracker --format '{{.Architecture}}')
out=target/tracker-docker-$version-$arch.tar.gz

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/tracker"
docker save -o "$tmp/tracker/image.tar" "tracker:$version" tracker:latest
chmod 644 "$tmp/tracker/image.tar"
cp compose.yaml compose.traefik.yaml docker/INSTALL.md "$tmp/tracker/"
cp docker/env.example "$tmp/tracker/.env.example"
mkdir -p target
tar -C "$tmp" --owner=0 --group=0 -czf "$out" tracker
ls -lh "$out"
