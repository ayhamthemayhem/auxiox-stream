#!/usr/bin/env bash
# End-to-end tests: builds the PWA and the server, scans the fixture library with a
# fresh data directory and runs the Playwright suite against it.
#   scripts/e2e.sh                 # all browsers/projects
#   SHOTS=/tmp/shots scripts/e2e.sh   # also save screenshots
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
WORK=$ROOT/target/e2e
PORT=${AUXIOX_E2E_PORT:-18421}

(cd web && npm run build >/dev/null)
# Metadata comes from the in-process fixture world (no requests to MusicBrainz & co.).
cargo build --release -p auxiox-server --features fixture-world
cargo xtask fixtures --out "$WORK/library" >/dev/null

rm -rf "$WORK/data"
mkdir -p "$WORK/data"
cat > "$WORK/auxiox.toml" <<TOML
[server]
bind = "127.0.0.1:$PORT"
data_dir = "$WORK/data"
[library]
paths = ["$WORK/library"]
watch = false
[update]
enabled = false
[metadata]
discogs_token = "e2e"
TOML

AUXIOX_FIXTURE_WORLD=1 "$ROOT/target/release/auxiox" --config "$WORK/auxiox.toml" >"$WORK/server.log" 2>&1 &
SERVER=$!
trap 'kill $SERVER 2>/dev/null || true' EXIT

for _ in $(seq 1 50); do
  curl -sf "http://127.0.0.1:$PORT/api/v1/health" >/dev/null && break
  sleep 0.2
done
# Wait for the startup scan, then for matching and enrichment.
for _ in $(seq 1 150); do
  grep -q "scan finished" "$WORK/server.log" && break
  sleep 0.2
done
for _ in $(seq 1 300); do
  grep -q "metadata run finished" "$WORK/server.log" && break
  sleep 0.2
done

cd web
AUXIOX_E2E_URL="http://127.0.0.1:$PORT" AUXIOX_E2E_SHOTS="${SHOTS:-}" npx playwright test "$@"
