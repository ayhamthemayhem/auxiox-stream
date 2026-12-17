# Licence texts for statically linked code

`scripts/third-party-licenses.sh` adds these to `THIRD-PARTY-LICENSES.txt` in each release.
They cover code and fonts that are built into the binary but are not crates or npm
packages, so `cargo-about` and the web build do not see them:

- `rust-std-LICENSE-MIT`: the Rust standard library, from
  https://github.com/rust-lang/rust/blob/master/LICENSE-MIT
- `musl-COPYRIGHT`: musl libc 1.2.5, linked into the `*-unknown-linux-musl` builds, from
  musl's `COPYRIGHT` file at tag v1.2.5
- `bricolage-grotesque-OFL.txt`: the Bricolage Grotesque font files in `web/static/fonts`
  (Google Fonts' latin and latin-ext subsets, width axis pinned at 100 and weight cut to
  300–800 with fontTools' instancer), from https://github.com/ateliertriay/bricolage/blob/main/OFL.txt

Update `musl-COPYRIGHT` when the Rust toolchain moves to a newer musl.
