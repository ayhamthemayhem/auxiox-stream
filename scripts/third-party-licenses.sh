#!/usr/bin/env bash
# Writes THIRD-PARTY-LICENSES.txt: the licences of everything in a release that is not
# Auxiox's own code. The release workflow puts it next to the binary in every archive.
#   scripts/third-party-licenses.sh [output]   (default: target/THIRD-PARTY-LICENSES.txt)
# Needs cargo-about (cargo install cargo-about --locked --features cli) and a web build
# (npm run build in web/, which writes web/build/third-party-licenses.txt).
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-target/THIRD-PARTY-LICENSES.txt}
web=web/build/third-party-licenses.txt
if [ ! -f "$web" ]; then
  echo "missing $web: run 'npm run build' in web/ first" >&2
  exit 1
fi
mkdir -p "$(dirname "$out")"
rust=$(mktemp)
trap 'rm -f "$rust"' EXIT
cargo about generate --locked --fail -m crates/auxiox-server/Cargo.toml about.hbs -o "$rust"

rule() { printf '\n%s\n' "=============================================================================="; }
{
  cat <<'TXT'
Auxiox itself is licensed under 0BSD (see LICENSE). A release also contains software
written by others, under the licences reproduced in this file:

  1. The Rust standard library
  2. musl libc (statically linked into the Linux builds)
  3. The Rust crates built into the server
  4. The npm packages built into the web app
  5. The Bricolage Grotesque font served by the web app
TXT
  rule
  echo "1. The Rust standard library (MIT OR Apache-2.0; distributed here under MIT)"
  echo "   https://github.com/rust-lang/rust"
  echo
  cat licenses/rust-std-LICENSE-MIT
  rule
  echo "2. musl libc 1.2.5 (MIT), in the *-unknown-linux-musl builds"
  echo "   https://musl.libc.org"
  echo
  cat licenses/musl-COPYRIGHT
  rule
  echo "3. Rust crates"
  echo
  cat "$rust"
  rule
  echo "4. npm packages"
  echo
  cat "$web"
  rule
  echo "5. Bricolage Grotesque (SIL Open Font License 1.1), in the web app's fonts"
  echo "   https://github.com/ateliertriay/bricolage"
  echo
  cat licenses/bricolage-grotesque-OFL.txt
} >"$out"
echo "wrote $out ($(wc -c <"$out" | tr -d ' ') bytes)"
