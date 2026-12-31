//! Repository automation.
//!
//! `cargo xtask tidy` checks the rules the compiler and Clippy cannot. `cargo xtask check` is
//! the gate for a commit: formatting, tidy, lints, documentation and tests, all without a
//! warning. `cargo xtask check -p <crate>` limits the slow part to some crates.
//!
//! `cargo xtask install [--prefix DIR] [--destdir DIR]` builds the program and puts it in place
//! for one person (`~/.local`) or, with another prefix, for everybody. `cargo xtask uninstall`
//! with the same words takes it away again. Both are for Linux: what others install is made by the
//! scripts in `packaging`.
//!
//! `cargo xtask languages [CODE]` brings the words that are marked in the source into the catalogue of
//! every language, or into that of one, which is made if there is none yet.
//!
//! `cargo xtask licences FILE [DIR]...` writes the licences of everything in the program, and of what
//! goes along with it, one in each file of the directories.

#[cfg(target_os = "linux")]
mod install;
mod languages;
mod licences;
mod packaging;
mod tidy;

use std::path::Path;
use std::process::{Command, ExitCode};

use anyhow::{Context, bail};

fn main() -> anyhow::Result<ExitCode> {
    let mut arguments = std::env::args().skip(1);
    let command = arguments.next().unwrap_or_default();
    let rest: Vec<String> = arguments.collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("xtask is not inside the workspace")?;
    let passed = match command.as_str() {
        "tidy" => run_tidy(root)?,
        "check" => check(root, &rest)?,
        #[cfg(target_os = "linux")]
        "install" => {
            let target = install::Target::read(&rest, std::env::home_dir())?;
            install::install(root, &target)?;
            true
        }
        #[cfg(target_os = "linux")]
        "uninstall" => {
            install::uninstall(&install::Target::read(&rest, std::env::home_dir())?)?;
            true
        }
        "languages" => {
            for told in languages::update(root, rest.first().map(String::as_str))? {
                report(&told);
            }
            true
        }
        "licences" => {
            let mut places = rest.iter().map(Path::new);
            let to = places.next().context("licences needs a file to write to")?;
            let text = licences::text(root, &licences::metadata(root)?, places)?;
            std::fs::write(to, text).with_context(|| format!("writing {}", to.display()))?;
            true
        }
        _ => bail!(
            "usage: cargo xtask tidy | check [-p <crate>]... | languages [CODE] \
             | licences FILE [DIR]... \
             | install [--prefix DIR] [--destdir DIR] | uninstall [--prefix DIR] [--destdir DIR]"
        ),
    };
    Ok(if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn run_tidy(root: &Path) -> anyhow::Result<bool> {
    let problems = tidy::check(root)?;
    for problem in &problems {
        report(problem);
    }
    if problems.is_empty() {
        report("tidy: clean");
    }
    Ok(problems.is_empty())
}

/// Runs every step even after one fails, so one run shows everything there is to fix.
fn check(root: &Path, crates: &[String]) -> anyhow::Result<bool> {
    let scope: Vec<&str> = if crates.is_empty() {
        vec!["--workspace"]
    } else {
        crates.iter().map(String::as_str).collect()
    };
    let formatting: &[&str] = if crates.is_empty() {
        &["--all"]
    } else {
        &scope
    };
    let lints = ["--", "-D", "warnings"];
    let mut failed = Vec::new();
    if !cargo(root, &["fmt"], formatting, &["--", "--check"], None)? {
        failed.push("formatting");
    }
    if !run_tidy(root)? {
        failed.push("tidy");
    }
    if !packaging::check(root)? {
        failed.push("packaging");
    }
    if !cargo(root, &["clippy", "--all-targets"], &scope, &lints, None)? {
        failed.push("clippy");
    }
    let strict = Some(("RUSTDOCFLAGS", "-D warnings"));
    if !cargo(
        root,
        &["doc", "--no-deps", "--document-private-items"],
        &scope,
        &[],
        strict,
    )? {
        failed.push("documentation");
    }
    // One process per test: the soak tests count what their own process holds.
    let nextest = ["nextest", "run", "--no-tests", "pass"];
    if !cargo(root, &nextest, &scope, &[], None)? {
        failed.push("tests");
    }
    // Cargo refuses to look for documentation tests where there is no library.
    let library = |name: &String| root.join("crates").join(name).join("src/lib.rs").exists();
    let documented = crates.is_empty() || crates.iter().any(library);
    if documented && !cargo(root, &["test", "--doc"], &scope, &[], None)? {
        failed.push("documentation tests");
    }
    if failed.is_empty() {
        report("check: passed");
    } else {
        report(&format!("check: failed in {}", failed.join(", ")));
    }
    Ok(failed.is_empty())
}

fn cargo(
    root: &Path,
    command: &[&str],
    scope: &[&str],
    last: &[&str],
    variable: Option<(&str, &str)>,
) -> anyhow::Result<bool> {
    report(&format!("check: cargo {}", command.join(" ")));
    let program = option_env!("CARGO").unwrap_or("cargo");
    let status = Command::new(program)
        .current_dir(root)
        .args(command)
        .args(scope)
        .args(last)
        .envs(variable)
        .status()
        .context("cargo did not start")?;
    Ok(status.success())
}

/// The one place this tool writes to the terminal.
#[expect(
    clippy::print_stderr,
    reason = "a command line tool reports on the terminal"
)]
fn report(line: &str) {
    eprintln!("{line}");
}
