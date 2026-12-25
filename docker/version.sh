#!/usr/bin/env bash
# Prints the version of the source in the current directory's jj repo, e.g.
# 2026-12-25-2f38ee5: the date and id of the last commit, plus `-dirty` when
# there are uncommitted changes. Nothing to bump by hand (D-048).
set -euo pipefail
version=$(jj log --no-graph --color never -r 'latest(@-)' \
  -T 'committer.timestamp().format("%Y-%m-%d") ++ "-" ++ commit_id.short(7)')
dirty=$(jj log --no-graph --color never -r '@ ~ empty()' -T '"-dirty"')
echo "$version$dirty"
