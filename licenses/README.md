# Licence texts for statically linked code

`scripts/third-party-licenses.sh` adds these to `THIRD-PARTY-LICENSES.txt` in each release.
They cover code that is linked into the binary but is not a crate, so `cargo-about` does not
see it:

- `rust-std-LICENSE-MIT`: the Rust standard library, from
  https://github.com/rust-lang/rust/blob/master/LICENSE-MIT
- `musl-COPYRIGHT`: musl libc 1.2.5, linked into the `*-unknown-linux-musl` builds, from
  musl's `COPYRIGHT` file at tag v1.2.5

Update `musl-COPYRIGHT` when the Rust toolchain moves to a newer musl.
