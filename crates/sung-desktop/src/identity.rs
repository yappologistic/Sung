//! Who the desktop is told this is.

/// How the player introduces itself.
#[derive(Clone, Copy, Debug)]
pub struct Identity {
    /// The last part of its name on the bus of Linux, `org.mpris.MediaPlayer2.<this>`.
    pub bus_name: &'static str,
    /// The name people see.
    pub name: &'static str,
    /// The name by which the desktop knows the program and finds its icon: that of the `.desktop` file
    /// without its ending, of the bundle on macOS and of the shortcut on Windows.
    pub desktop_entry: &'static str,
}
