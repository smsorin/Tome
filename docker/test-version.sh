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

printf '[workspace.package]\nversion = "0.0.9"\n' >Cargo.toml
jj commit --quiet -m one
expect "of a commit" '^v0\.0\.9-[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{7}$'
first=$("$script")
expect "of the same commit again" "^$first\$"
echo two >file
expect "with uncommitted changes" "^$first-dirty\$"
jj commit --quiet -m two
expect "of the next commit" '^v0\.0\.9-[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{7}$'
[[ $("$script") != "$first" ]] || { echo "FAIL: two commits share a version"; exit 1; }

jj tag set --quiet v0.0.9 -r @-
expect "at its own release tag" '^v0\.0\.9-'
jj tag set --quiet v0.0.10 -r @-
if out=$("$script" 2>&1) || [[ $out != *"v0.0.10 is already tagged"* ]]; then
  echo "FAIL: Cargo.toml behind the last tag gave '$out'"; exit 1
fi
echo "ok: refuses a Cargo.toml behind the last tag"
sed -i 's/0\.0\.9/0.1.0/' Cargo.toml
expect "being prepared for release" '^v0\.1\.0-.*-dirty$'
