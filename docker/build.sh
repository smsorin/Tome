#!/usr/bin/env bash
# Builds the image as tracker:VERSION (see version.sh) and tracker:latest
# (`make docker`). Older versions keep their tag, to go back to.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(docker/version.sh)
docker build --build-arg "TRACKER_VERSION=$version" -t "tracker:$version" -t tracker:latest .
echo "Built tracker:$version (also tracker:latest)"
