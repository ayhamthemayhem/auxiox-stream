#!/usr/bin/env bash
# Regenerates the PWA's API types from the server's OpenAPI document (API-007).
# CI runs this and fails if the result differs from what is committed.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo run --quiet -p auxiox-server -- openapi > web/src/lib/api/openapi.json
(cd web && npx openapi-typescript src/lib/api/openapi.json -o src/lib/api/schema.d.ts && npx prettier --write src/lib/api/schema.d.ts src/lib/api/openapi.json >/dev/null)
