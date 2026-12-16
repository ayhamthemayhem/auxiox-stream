#!/usr/bin/env bash
# Bumps the workspace version and commits it. Pushing that commit to main makes the
# release workflow build and publish the release; installed servers then update.
#   scripts/release.sh patch|minor|major|<x.y.z>
set -euo pipefail
cd "$(dirname "$0")/.."
kind=${1:-patch}
current=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
IFS=. read -r major minor patch <<<"${current%%-*}"
case "$kind" in
  patch) next="$major.$minor.$((patch + 1))" ;;
  minor) next="$major.$((minor + 1)).0" ;;
  major) next="$((major + 1)).0.0" ;;
  [0-9]*.[0-9]*.[0-9]*) next="$kind" ;;
  *) echo "usage: $0 patch|minor|major|<x.y.z>" >&2; exit 2 ;;
esac
if [ -n "$(git status --porcelain)" ]; then
  echo "Commit or stash your changes first." >&2
  exit 1
fi
# Only the [workspace.package] version line.
awk -v ver="$next" '
  /^\[workspace.package\]/ { in_ws = 1 }
  /^\[/ && !/^\[workspace.package\]/ { in_ws = 0 }
  in_ws && /^version = / && !done { print "version = \"" ver "\""; done = 1; next }
  { print }
' Cargo.toml > Cargo.toml.tmp && mv Cargo.toml.tmp Cargo.toml
cargo update --workspace --offline >/dev/null 2>&1 || cargo update --workspace >/dev/null
git add Cargo.toml Cargo.lock
git commit -m "Release $next"
echo "Version $current -> $next committed. Push to main to publish the release."
