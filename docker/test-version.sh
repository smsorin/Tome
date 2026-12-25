#!/usr/bin/env bash
# Checks docker/version.sh in a temp jj repo. Needs jj, not Docker.
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/version.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export JJ_USER=Test JJ_EMAIL=test@localhost
cd "$tmp"
jj git init --quiet
expect() { # WHAT PATTERN
  local got
  got=$("$script")
  [[ $got =~ $2 ]] || { echo "FAIL: version $1 is '$got'"; exit 1; }
  echo "ok: version $1 is $got"
}

echo one >file
jj commit --quiet -m one
expect "of a commit" '^[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{7}$'
first=$("$script")
expect "of the same commit again" "^$first\$"
echo two >file
expect "with uncommitted changes" "^$first-dirty\$"
jj commit --quiet -m two
expect "of the next commit" '^[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{7}$'
[[ $("$script") != "$first" ]] || { echo "FAIL: two commits share a version"; exit 1; }
