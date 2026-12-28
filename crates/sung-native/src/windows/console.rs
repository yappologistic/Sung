//! The terminal somebody started Sung from.

use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, FreeConsole};

/// Lets what is written appear in the terminal Sung was started from, if it was. A program with a
/// window has none by itself, or a black one would open beside it. An output that leads into a file
/// or another program stays as it is.
pub fn attach() {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions. It fails where there is no terminal.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Leaves it again. Who stays in a terminal ends with it, or when somebody presses Ctrl+C there.
/// <https://learn.microsoft.com/windows/console/console-process-groups>
pub fn leave() {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions. It fails where there is no terminal.
    let _ = unsafe { FreeConsole() };
}
