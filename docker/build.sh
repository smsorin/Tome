#!/usr/bin/env bash
# Builds the image as tome:VERSION (see version.sh) and tome:latest
# (`make docker`). Older versions keep their tag, to go back to.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(docker/version.sh)
docker build --build-arg "TOME_VERSION=$version" -t "tome:$version" -t tome:latest .
echo "Built tome:$version (also tome:latest)"
