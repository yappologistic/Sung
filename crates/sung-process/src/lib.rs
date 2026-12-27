//! The only place Sung starts another program.
//!
//! A [`Running`] program belongs to whoever holds it. Dropping it ends the program, with every
//! program that one started, and waits for it, so nothing is left behind, not even a zombie.
//! Should Sung itself be killed, a program notices by its pipes: its input ends, or writing its
//! output fails.
//!
//! What a program writes to its error stream is read by a small thread, so that it can never
//! block on a full pipe, and the last 2 KiB are kept for error messages.

mod again;
mod whole;

use std::ffi::OsStr;
use std::fmt;
use std::io::{self, Read as _};
use std::os::unix::process::CommandExt as _;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rustix::pipe::fcntl_setpipe_size;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

pub use again::begin_again;
pub use whole::{Finished, Stop, StopOnDrop};

/// How much of the error stream is kept, from its end.
const KEPT: usize = 2048;
/// The reader of the error stream needs little more than its buffer.
const STACK: usize = 128 * 1024;
/// How long to wait for the error stream to close once the program is gone. It closes at once
/// unless the program started one that left its group and holds the stream open.
const LINGER: Duration = Duration::from_millis(200);

/// Why a program did not start.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// It is not installed. Its name.
    #[error("{0} is not installed")]
    Missing(String),
    /// The system refused.
    #[error("could not start {name}: {error}")]
    Refused {
        /// Its name.
        name: String,
        /// The system's reason.
        error: io::Error,
    },
}

/// A program to start, with its arguments.
#[derive(Debug)]
pub struct Program {
    command: Command,
    name: String,
    wants_input: bool,
    room: Option<usize>,
    most: Option<Duration>,
}

impl Program {
    /// A program by its path, or by its name to be looked up on `PATH`.
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        let program = program.as_ref();
        let name = std::path::Path::new(program)
            .file_name()
            .unwrap_or(program)
            .to_string_lossy()
            .into_owned();
        Self {
            command: Command::new(program),
            name,
            wants_input: false,
            room: None,
            most: None,
        }
    }

    /// Adds an argument.
    #[must_use]
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.command.arg(arg);
        self
    }

    /// Adds arguments.
    #[must_use]
    pub fn args(mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.command.args(args);
        self
    }

    /// Sets an environment variable for the program. Never a secret: other programs of the same
    /// person can read it.
    #[must_use]
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.command.env(name, value);
        self
    }

    /// Opens a pipe to its input. Without this it reads nothing.
    #[must_use]
    pub fn with_input(mut self) -> Self {
        self.wants_input = true;
        self
    }

    /// Lets it write this many bytes before somebody has to read them, in place of the 64 KiB there
    /// are otherwise. The system may give less, and up to 1 MiB to anybody.
    #[must_use]
    pub fn with_room(mut self, bytes: usize) -> Self {
        self.room = Some(bytes);
        self
    }

    /// Lets [`Self::finish`] end it after this time, for one whose work may never be done.
    #[must_use]
    pub fn at_most(mut self, time: Duration) -> Self {
        self.most = Some(time);
        self
    }

    /// Starts it.
    pub fn spawn(mut self) -> Result<Running, Error> {
        let name = self.name;
        let input = if self.wants_input {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        let mut child = self
            .command
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Its own group: what it starts can be ended with it, and Ctrl+C in a terminal goes to
            // Sung, which ends its programs itself.
            .process_group(0)
            .spawn()
            .map_err(|error| match error.kind() {
                io::ErrorKind::NotFound => Error::Missing(name.clone()),
                _ => Error::Refused {
                    name: name.clone(),
                    error,
                },
            })?;
        let (input, output, errors) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        if let Some((output, room)) = output.as_ref().zip(self.room) {
            // Refused where a person has very many pipes open. Then it waits more often.
            let _ = fcntl_setpipe_size(output, room);
        }
        // From here on dropping `running` cleans up.
        let mut running = Running {
            group: Arc::new(Mutex::new(Group { child, ended: None })),
            input,
            output,
            said: Arc::default(),
            closed: None,
            reader: None,
        };
        if let Some(errors) = errors {
            let said = Arc::clone(&running.said);
            let (close, closed) = channel();
            let reader = std::thread::Builder::new()
                .name("errors".into())
                .stack_size(STACK)
                .spawn(move || {
                    // Dropped when the stream has closed, which is the signal.
                    let _close: std::sync::mpsc::Sender<()> = close;
                    keep_tail(errors, &said);
                })
                .map_err(|error| Error::Refused { name, error })?;
            running.reader = Some(reader);
            running.closed = Some(closed);
        }
        Ok(running)
    }
}

/// Reads until the stream closes and keeps its end.
fn keep_tail(mut errors: ChildStderr, said: &Mutex<Vec<u8>>) {
    let mut piece = [0; 1024];
    while let Ok(read) = errors.read(&mut piece) {
        let Some(new) = piece.get(..read).filter(|new| !new.is_empty()) else {
            return;
        };
        let mut said = said.lock();
        said.extend_from_slice(new);
        let surplus = said.len().saturating_sub(KEPT);
        said.drain(..surplus);
    }
}

/// A program and those it started, which share its process group.
struct Group {
    child: Child,
    /// Whether it ended well. Set once the system has forgotten it, after which its number may
    /// belong to somebody else.
    ended: Option<bool>,
}

impl Group {
    fn kill(&self) {
        if self.ended.is_none() {
            // Fails only when none of them is left.
            let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        }
    }

    /// Whether the program ended, and well. If so the ones it left behind are ended too.
    fn look(&mut self, options: WaitIdOptions) -> Option<bool> {
        if self.ended.is_none() {
            // Left in place while its number is needed to reach the others.
            let options = options | WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
            if let Ok(None) = waitid(WaitId::Pid(Pid::from_child(&self.child)), options) {
                return None;
            }
            self.kill();
            self.ended = Some(self.child.wait().is_ok_and(|status| status.success()));
        }
        self.ended
    }
}

/// A program that was started. Dropping it ends the program.
pub struct Running {
    group: Arc<Mutex<Group>>,
    input: Option<ChildStdin>,
    output: Option<ChildStdout>,
    said: Arc<Mutex<Vec<u8>>>,
    closed: Option<Receiver<()>>,
    reader: Option<JoinHandle<()>>,
}

impl fmt::Debug for Running {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Running").finish_non_exhaustive()
    }
}

impl Running {
    /// The pipe to its input, once, if one was asked for. Dropping it tells the program that
    /// there is no more.
    pub fn take_input(&mut self) -> Option<ChildStdin> {
        self.input.take()
    }

    /// The pipe from its output, once.
    pub fn take_output(&mut self) -> Option<ChildStdout> {
        self.output.take()
    }

    /// A handle that ends the program from another thread, which also ends reads from its
    /// output.
    pub fn killer(&self) -> Killer {
        Killer(Arc::clone(&self.group))
    }

    /// Waits at most `time` for it to end by itself. Returns whether it ended well, or `None`
    /// if it still runs.
    pub fn wait(&mut self, time: Duration) -> Option<bool> {
        let until = Instant::now() + time;
        let mut pause = Duration::from_millis(1);
        loop {
            // The lock is not held while waiting, so a killer gets its turn.
            let ended = self.group.lock().look(WaitIdOptions::NOHANG);
            if ended.is_some() {
                self.join_reader();
                return ended;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            std::thread::park_timeout(pause.min(left));
            pause = (pause * 2).min(Duration::from_millis(20));
        }
    }

    /// The last thing it said on its error stream.
    pub fn last_words(&self) -> String {
        String::from_utf8_lossy(&self.said.lock()).trim().to_owned()
    }

    fn join_reader(&mut self) {
        if let (Some(reader), Some(closed)) = (self.reader.take(), self.closed.take()) {
            // Left alone it ends with the last program that holds the stream.
            if matches!(
                closed.recv_timeout(LINGER),
                Err(RecvTimeoutError::Disconnected)
            ) {
                let _ = reader.join();
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.input.take());
        drop(self.output.take());
        {
            let mut group = self.group.lock();
            group.kill();
            group.look(WaitIdOptions::empty());
        }
        self.join_reader();
    }
}

/// Ends a [`Running`] program with those it started. Using it after the program ended does
/// nothing.
#[derive(Clone)]
pub struct Killer(Arc<Mutex<Group>>);

impl fmt::Debug for Killer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Killer").finish_non_exhaustive()
    }
}

impl Killer {
    /// Ends it at once.
    pub fn kill(&self) {
        self.0.lock().kill();
    }
}
