//! Asks the linker for one thing that Cargo has no setting for.

use std::io::{self, Write};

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
    Ok(())
}
