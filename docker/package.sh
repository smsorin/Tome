#!/usr/bin/env bash
# Builds the image and packs it with compose.yaml, the settings template and
# the install steps, for a machine that has only Docker (`make docker-package`).
set -euo pipefail
cd "$(dirname "$0")/.."
docker/build.sh
version=$(docker image inspect tome --format '{{index .Config.Labels "org.opencontainers.image.version"}}')
arch=$(docker image inspect tome --format '{{.Architecture}}')
out=target/tome-docker-$version-$arch.tar.gz

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/tome"
docker save -o "$tmp/tome/image.tar" "tome:$version" tome:latest
chmod 644 "$tmp/tome/image.tar"
cp compose.yaml compose.traefik.yaml docker/INSTALL.md "$tmp/tome/"
cp docker/env.example "$tmp/tome/.env.example"
mkdir -p target
tar -C "$tmp" --owner=0 --group=0 -czf "$out" tome
ls -lh "$out"
