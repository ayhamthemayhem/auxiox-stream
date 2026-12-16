#!/usr/bin/env bash
# Tests the self-updater end to end without GitHub: builds a "new" release, serves it
# from a mock of the GitHub releases API, and checks that an "old" server
#   1. installs it on launch and re-executes into it,
#   2. installs it from the admin API while running and restarts,
#   3. with update.restart = "exit", installs it and exits with code 75,
#   4. refuses a mislabelled release whose binary reports another version.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
WORK=$ROOT/target/update-test
PORT=${PORT:-18530}
APP_PORT=${APP_PORT:-18531}
NEW=${NEW:-9.9.9}
TARGET=$(rustc -vV | sed -n 's/^host: //p')

rm -rf "$WORK" && mkdir -p "$WORK/release" "$WORK/bin" "$WORK/data"

echo "==> building the new release ($NEW)"
AUXIOX_BUILD_VERSION=$NEW cargo build --release -p auxiox-server -q
STAGE="$WORK/release/auxiox-$NEW-$TARGET"
mkdir -p "$STAGE" && cp target/release/auxiox "$STAGE/"
tar -czf "$STAGE.tar.gz" -C "$WORK/release" "auxiox-$NEW-$TARGET"
rm -rf "$STAGE"
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
(cd "$WORK/release" && sha256 ./*.tar.gz | sed 's# \./# #' > SHA256SUMS)

echo "==> building the installed version"
cargo build --release -p auxiox-server -q
cp target/release/auxiox "$WORK/bin/auxiox"
OLD=$("$WORK/bin/auxiox" version)

echo "==> starting the mock GitHub API"
# The version of the "latest release" is read from this file on every request.
echo "$NEW" > "$WORK/mock-version"
python3 - "$WORK/release" "$PORT" "$WORK/mock-version" >"$WORK/mock.log" 2>&1 <<'PY' &
import http.server, json, os, sys
root, port, version_file = sys.argv[1], int(sys.argv[2]), sys.argv[3]
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        base = f"http://127.0.0.1:{port}"
        version = open(version_file).read().strip()
        if self.path == "/repos/local/auxiox/releases/latest":
            assets = [{"name": n, "url": f"{base}/dl/{n}", "browser_download_url": f"{base}/dl/{n}"}
                      for n in sorted(os.listdir(root))]
            body = json.dumps({"tag_name": f"v{version}", "html_url": f"{base}/r", "body": "Test release",
                               "draft": False, "prerelease": False, "assets": assets}).encode()
            self.send_response(200); self.send_header("Content-Type", "application/json")
        elif self.path.startswith("/dl/") and os.path.isfile(os.path.join(root, self.path[4:])):
            body = open(os.path.join(root, self.path[4:]), "rb").read()
            self.send_response(200); self.send_header("Content-Type", "application/octet-stream")
        else:
            body = b"{}"; self.send_response(404)
        self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
http.server.HTTPServer(("127.0.0.1", port), H).serve_forever()
PY
MOCK=$!
for _ in $(seq 1 50); do
  curl -sf "http://127.0.0.1:$PORT/repos/local/auxiox/releases/latest" >/dev/null && break
  sleep 0.1
done
cat > "$WORK/auxiox.toml" <<TOML
[server]
bind = "127.0.0.1:$APP_PORT"
data_dir = "$WORK/data"
[update]
enabled = true
repo = "local/auxiox"
api_base_url = "http://127.0.0.1:$PORT"
TOML

echo "==> starting $OLD; it should update itself to $NEW"
"$WORK/bin/auxiox" --config "$WORK/auxiox.toml" >"$WORK/server.log" 2>&1 &
SERVER=$!
trap 'kill $SERVER $MOCK 2>/dev/null || true' EXIT

for _ in $(seq 1 100); do
  v=$(curl -sf "http://127.0.0.1:$APP_PORT/api/v1/health" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p' || true)
  [ -n "$v" ] && break
  sleep 0.2
done
echo "running: ${v:-nothing}  (pid $SERVER, same process re-executed)"
echo "on disk: $("$WORK/bin/auxiox" version)"
if [ "$v" = "$NEW" ]; then echo "PASS: updated on launch $OLD -> $NEW"; else echo "FAIL"; tail -20 "$WORK/server.log"; exit 1; fi
kill $SERVER; wait $SERVER 2>/dev/null || true

echo "==> phase 2: install from the admin API while running"
cp target/release/auxiox "$WORK/bin/auxiox"
rm -rf "$WORK/data" && mkdir -p "$WORK/data"
sed 's/^\[update\]$/[update]\ncheck_on_launch = false/' "$WORK/auxiox.toml" > "$WORK/auxiox2.toml"
"$WORK/bin/auxiox" --config "$WORK/auxiox2.toml" >"$WORK/server2.log" 2>&1 &
SERVER=$!
trap 'kill $SERVER $MOCK 2>/dev/null || true' EXIT
for _ in $(seq 1 50); do curl -sf "http://127.0.0.1:$APP_PORT/api/v1/health" >/dev/null && break; sleep 0.1; done
JAR="$WORK/cookies"
curl -sf -c "$JAR" -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"update-test-pw"}' "http://127.0.0.1:$APP_PORT/api/v1/auth/setup" >/dev/null
CSRF=$(awk '$6 == "auxiox_csrf" {print $7}' "$JAR")
curl -sf -b "$JAR" -X POST -H "X-CSRF-Token: $CSRF" "http://127.0.0.1:$APP_PORT/api/v1/admin/update/check" \
  | sed -n 's/.*"update_available":\([a-z]*\).*/update available: \1/p'; echo
curl -sf -b "$JAR" -X POST -H "X-CSRF-Token: $CSRF" "http://127.0.0.1:$APP_PORT/api/v1/admin/update/install" >/dev/null
v=""
for _ in $(seq 1 100); do
  v=$(curl -sf "http://127.0.0.1:$APP_PORT/api/v1/health" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p' || true)
  [ "$v" = "$NEW" ] && break
  sleep 0.2
done
if [ "$v" = "$NEW" ]; then echo "PASS: installed from the admin API and restarted into $NEW"; else echo "FAIL (running: $v)"; tail -20 "$WORK/server2.log"; exit 1; fi
kill $SERVER; wait $SERVER 2>/dev/null || true

echo "==> phase 3: restart = \"exit\" leaves the restart to the service manager"
cp target/release/auxiox "$WORK/bin/auxiox"
rm -rf "$WORK/data" && mkdir -p "$WORK/data"
sed 's/^\[update\]$/[update]\nrestart = "exit"/' "$WORK/auxiox.toml" > "$WORK/auxiox3.toml"
"$WORK/bin/auxiox" --config "$WORK/auxiox3.toml" >"$WORK/server3.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do kill -0 $SERVER 2>/dev/null || break; sleep 0.2; done
code=0; wait $SERVER 2>/dev/null || code=$?
disk=$("$WORK/bin/auxiox" version)
if [ "$code" = 75 ] && [ "$disk" = "auxiox $NEW ($TARGET)" ]; then
  echo "PASS: installed $NEW and exited with code 75"
else
  echo "FAIL (exit code $code, on disk: $disk)"; tail -20 "$WORK/server3.log"; exit 1
fi

echo "==> phase 4: a release whose binary reports another version is refused"
BAD=9.9.10
STAGE="$WORK/release/auxiox-$BAD-$TARGET"
mkdir -p "$STAGE" && cp "$WORK/bin/auxiox" "$STAGE/"   # really $NEW
tar -czf "$STAGE.tar.gz" -C "$WORK/release" "auxiox-$BAD-$TARGET"
rm -rf "$STAGE"
(cd "$WORK/release" && sha256 ./*.tar.gz | sed 's# \./# #' > SHA256SUMS)
echo "$BAD" > "$WORK/mock-version"
rm -rf "$WORK/data" && mkdir -p "$WORK/data"
"$WORK/bin/auxiox" --config "$WORK/auxiox.toml" >"$WORK/server4.log" 2>&1 &
SERVER=$!
v=""
for _ in $(seq 1 100); do
  v=$(curl -sf "http://127.0.0.1:$APP_PORT/api/v1/health" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p' || true)
  [ -n "$v" ] && break
  sleep 0.2
done
if [ "$v" = "$NEW" ] && grep -q "reports version $NEW" "$WORK/server4.log"; then
  echo "PASS: refused release $BAD (its binary reports $NEW) and kept running $NEW"
else
  echo "FAIL (running: ${v:-nothing})"; tail -20 "$WORK/server4.log"; exit 1
fi
