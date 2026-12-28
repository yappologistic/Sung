//! Asks the linker for what Cargo has no setting for.

use std::io::{self, Write};
use std::path::Path;

use rune_update::win_install::resources::{Resources, embed};

#[expect(
    clippy::disallowed_methods,
    reason = "Cargo tells a build script what it builds in the environment"
)]
fn main() -> io::Result<()> {
    let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|now| now == value);
    let mut out = io::stdout();
    writeln!(out, "cargo::rerun-if-changed=build.rs")?;
    // A program that may lie anywhere in memory has a list of the places to correct when it starts.
    // As a list of bits it is 12 KB instead of 860. The loader of glibc reads that since 2.36.
    // https://sourceware.org/glibc/wiki/Release/2.36
    if is("PROFILE", "release") && is("CARGO_CFG_TARGET_ENV", "gnu") {
        let packed = "-Wl,-z,pack-relative-relocs";
        writeln!(out, "cargo::rustc-link-arg-bins={packed}")?;
    }
    // What Windows wants to find in a program before it runs it.
    if is("CARGO_CFG_TARGET_OS", "windows") {
        let packaging = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging");
        let (icon, manifest) = (packaging.join("sung.ico"), packaging.join("sung.manifest"));
        let version = env!("CARGO_PKG_VERSION");
        let resources = Resources::new(&icon, &manifest, "Sung.exe", version);
        embed(&resources.names("Sung", "Sung", "Sung")).map_err(io::Error::other)?;
    }
    Ok(())
}
