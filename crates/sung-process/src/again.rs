//! Beginning this very program once more.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::process::CommandExt as _;
use std::process::Command;

/// Begins this program from its start with more in its environment, as the same process and with the
/// arguments it was given. What a library reads from the environment as it is loaded can only be
/// told to it so. Nothing is dropped, so it is for the very beginning, before anything is open.
///
/// Comes back only when that did not work, with the reason. The program is as it was then.
pub fn begin_again(added: impl IntoIterator<Item = (impl AsRef<OsStr>, OsString)>) -> io::Error {
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => return error,
    };
    let mut arguments = std::env::args_os();
    let mut again = Command::new(program);
    if let Some(name) = arguments.next() {
        again.arg0(name);
    }
    again.args(arguments).envs(added).exec()
}
