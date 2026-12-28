//! Giving this very program more in its environment.

use std::ffi::{OsStr, OsString};
use std::io;

/// Begins this program from its start with more in its environment, as the same process and with the
/// arguments it was given. What a library reads from the environment as it is loaded can only be
/// told to it so. Nothing is dropped, so it is for the very beginning, before anything is open.
///
/// Comes back only when that did not work, with the reason. The program is as it was then.
#[cfg(unix)]
pub fn begin_again(
    added: impl IntoIterator<Item = (impl AsRef<OsStr>, OsString)>,
) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;

    let mut arguments = std::env::args_os();
    let mut again = std::process::Command::new(std::env::current_exe()?);
    if let Some(name) = arguments.next() {
        again.arg0(name);
    }
    Err(again.args(arguments).envs(added).exec())
}

/// Adds to the environment of this program and of those it starts. Here it can be changed at any
/// time, so the program goes on.
#[cfg(windows)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "it can fail on the systems where the program begins again"
)]
pub fn begin_again(
    added: impl IntoIterator<Item = (impl AsRef<OsStr>, OsString)>,
) -> io::Result<()> {
    sung_native::environment::add(added);
    Ok(())
}
