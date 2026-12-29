#!/usr/bin/env bash
# Prints the next release version (X.Y.Z): the newest vX.Y.Z tag with the patch number + 1,
# or 1.0.1 when there is no tag yet. Needs GH_TOKEN and GITHUB_REPOSITORY (set in Actions).
set -euo pipefail
# A failed request stops the script: it must never start again at 1.0.1.
refs=$(gh api "repos/$GITHUB_REPOSITORY/git/matching-refs/tags/v" --jq ".[].ref")
last=$(sed "s|^refs/tags/v||" <<< "$refs" | grep -E "^[0-9]+\.[0-9]+\.[0-9]+$" | sort -V | tail -n 1) || true
if [ -z "$last" ]; then
  echo 1.0.1
else
  IFS=. read -r major minor patch <<< "$last"
  echo "$major.$minor.$((patch + 1))"
fi
