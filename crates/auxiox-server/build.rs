//! Bakes build facts into the binary for the self-updater (docs/updates.md).
fn main() {
    // The target triple selects the release asset to download.
    let target = std::env::var("TARGET").unwrap_or_default();
    println!("cargo:rustc-env=AUXIOX_TARGET={target}");
    // CI sets AUXIOX_UPDATE_REPO=<owner/name> so release binaries know where to look.
    println!("cargo:rerun-if-env-changed=AUXIOX_UPDATE_REPO");
}
