//! Noticing that something in a folder changed.

use std::fmt;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use parking_lot::Mutex;
use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};

use crate::walk::{FOLDERS, is_music, is_picture};

/// About music it is said once nothing has happened for this long: an album is copied file by
/// file.
const QUIET: Duration = Duration::from_millis(1_500);
/// It is said after this long in any case.
const LATEST: Duration = Duration::from_secs(15);
/// The longest tick Linux can be built with.
const TICK: Duration = Duration::from_millis(10);

/// Watches folders on a thread of its own, which sleeps while nothing happens. Dropping this ends
/// it.
pub struct Watch {
    /// The folders to go over to, and since when nothing may be missed.
    wanted: Arc<Mutex<Option<Wanted>>>,
    bell: Arc<OwnedFd>,
    thread: Option<JoinHandle<()>>,
}

enum Wanted {
    Folders(Vec<PathBuf>, SystemTime),
    End,
}

impl fmt::Debug for Watch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    /// Watches nothing yet. `changed` is called on the thread of its own when it is worth looking
    /// for music again.
    pub fn new(changed: impl Fn() + Send + 'static) -> io::Result<Self> {
        Self::over(QUIET, |file| is_music(file) || is_picture(file), changed)
    }

    /// The same for other files: those with names like this, and any folder. `changed` is called
    /// once nothing has happened for as long as `quiet`.
    pub fn over(
        quiet: Duration,
        is_wanted: impl Fn(&Path) -> bool + Send + 'static,
        changed: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let wanted = Arc::new(Mutex::new(None));
        let bell = Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?);
        let (theirs, rings) = (Arc::clone(&wanted), Arc::clone(&bell));
        let thread = std::thread::Builder::new()
            .name("folders".into())
            .spawn(move || run(&theirs, &rings, quiet, &is_wanted, &changed))?;
        Ok(Self {
            wanted,
            bell,
            thread: Some(thread),
        })
    }

    /// Watches these folders and no others, at most 4,096 of them. They were read at `since`: one
    /// that has changed meanwhile counts as well.
    pub fn set(&self, folders: Vec<PathBuf>, since: SystemTime) {
        self.want(Wanted::Folders(folders, since));
    }

    fn want(&self, wanted: Wanted) {
        *self.wanted.lock() = Some(wanted);
        // It can only fail if it is full of rings already.
        let _ = rustix::io::write(&*self.bell, &1_u64.to_ne_bytes());
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.want(Wanted::End);
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

fn run(
    wanted: &Mutex<Option<Wanted>>,
    bell: &OwnedFd,
    quiet: Duration,
    is_wanted: &dyn Fn(&Path) -> bool,
    changed: &dyn Fn(),
) {
    let mut watch: Option<OwnedFd> = None;
    // When the first thing happened that was not said yet, and the last.
    let mut news: Option<(Instant, Instant)> = None;
    loop {
        let due = news.map(|(first, last)| (last + quiet).min(first + LATEST));
        let left = due.map(|due| due.saturating_duration_since(Instant::now()));
        if left.is_some_and(|left| left.is_zero()) {
            news = None;
            changed();
            continue;
        }
        let mut files = vec![PollFd::new(bell, PollFlags::IN)];
        files.extend(watch.iter().map(|watch| PollFd::new(watch, PollFlags::IN)));
        // A time that does not fit is far beyond the fifteen seconds there are at most.
        let left = left.and_then(|left| Timespec::try_from(left).ok());
        match poll(&mut files, left.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(_) => return,
        }
        let mut rings = [0; 8];
        let _ = rustix::io::read(bell, &mut rings);
        let next = wanted.lock().take();
        let now = Instant::now();
        let is_news = match next {
            Some(Wanted::End) => return,
            Some(Wanted::Folders(folders, since)) => {
                watch = start(&folders);
                folders.iter().any(|folder| is_newer(folder, since))
            }
            None => watch
                .as_ref()
                .is_some_and(|watch| has_news(watch, is_wanted)),
        };
        if is_news {
            news = Some((news.map_or(now, |(first, _)| first), now));
        }
    }
}

/// Whether a folder changed after `since`, or so shortly before that nobody can tell: the time of
/// a file is that of the last tick of the system, which is up to 10 ms ago.
fn is_newer(folder: &Path, since: SystemTime) -> bool {
    let changed = std::fs::metadata(folder).and_then(|about| about.modified());
    let since = since.checked_sub(TICK).unwrap_or(since);
    changed.is_ok_and(|at| at > since)
}

/// `None` if the system has no more room for watches. Then somebody has to look by hand.
fn start(folders: &[PathBuf]) -> Option<OwnedFd> {
    if folders.is_empty() {
        return None;
    }
    let watch = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?;
    let what = WatchFlags::CREATE
        | WatchFlags::DELETE
        | WatchFlags::MOVED_FROM
        | WatchFlags::MOVED_TO
        | WatchFlags::CLOSE_WRITE
        | WatchFlags::DELETE_SELF
        | WatchFlags::MOVE_SELF
        | WatchFlags::ONLYDIR;
    for folder in folders.iter().take(FOLDERS) {
        // One that went away since is what the time is compared for.
        let _ = inotify::add_watch(&watch, folder, what);
    }
    Some(watch)
}

/// Reads everything that happened. Returns whether any of it is about a wanted file.
fn has_news(watch: &OwnedFd, is_wanted: &dyn Fn(&Path) -> bool) -> bool {
    let mut room = [MaybeUninit::uninit(); 4_096];
    let mut reader = inotify::Reader::new(watch.as_fd(), &mut room);
    let mut is_news = false;
    while let Ok(event) = reader.next() {
        let events = event.events();
        // One of ours that ended, because its folder is gone, was announced by that.
        is_news |= match event.file_name() {
            Some(name) => {
                let name = Path::new(std::ffi::OsStr::from_bytes(name.to_bytes()));
                events.contains(ReadFlags::ISDIR) || is_wanted(name)
            }
            None => !events.contains(ReadFlags::IGNORED),
        };
    }
    is_news
}
