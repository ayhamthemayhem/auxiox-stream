#!/usr/bin/env bash
# Refreshes .sqlx/ (compile-time query metadata) after changing a query or a migration.
# CI and normal builds use it offline (SQLX_OFFLINE=true in .cargo/config.toml).
set -euo pipefail
cd "$(dirname "$0")/.."
DB="$PWD/target/sqlx-dev.db"
rm -f "$DB" "$DB-wal" "$DB-shm"
mkdir -p target
export DATABASE_URL="sqlite:$DB"
export SQLX_OFFLINE=false
cargo sqlx database create
cargo sqlx migrate run --source crates/auxiox-db/migrations
cargo sqlx prepare --workspace -- --all-targets
