#!/usr/bin/env bash
# Prints the version of the source in the current directory's jj repo, e.g.
# v0.0.1-2026-12-25-2f38ee5: the release in Cargo.toml, the date and id of the
# last commit, plus `-dirty` when there are uncommitted changes (D-048).
# Fails if Cargo.toml is behind the last release tag.
set -euo pipefail
release=v$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
[[ $release =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "no version in Cargo.toml" >&2; exit 1; }
tags=$(jj log --no-graph --color never -r '::@ & tags(glob:"v*")' \
  -T 'tags.map(|t| t.name()).join("\n") ++ "\n"')
last=$(grep -xE 'v[0-9]+\.[0-9]+\.[0-9]+' <<<"$tags" | sort -V | tail -1 || true)
if [[ $(printf '%s\n' "$last" "$release" | sort -V | tail -1) != "$release" ]]; then
  echo "Cargo.toml says $release, but $last is already tagged: update its version" >&2
  exit 1
fi
commit=$(jj log --no-graph --color never -r 'latest(@-)' \
  -T 'committer.timestamp().format("%Y-%m-%d") ++ "-" ++ commit_id.short(7)')
dirty=$(jj log --no-graph --color never -r '@ ~ empty()' -T '"-dirty"')
echo "$release-$commit$dirty"
