//! Windows and macOS tell of a folder with all that is in it, so of folders in folders only the
//! topmost are watched.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use rune_fs_watch::{EventKind, RecursiveMode, WatchEvent, Watcher};

use super::{News, QUIET, is_newer};
use crate::walk::{is_music, is_picture};

/// Watches folders on a thread of its own, which sleeps while nothing happens. Dropping this ends
/// it.
pub struct Watch {
    /// Gone once this is dropped.
    inbox: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
}

enum Message {
    /// The folders to go over to, and since when nothing may be missed.
    Folders(Vec<PathBuf>, SystemTime),
    /// Something wanted happened in a folder.
    News,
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
        is_wanted: impl Fn(&Path) -> bool + Send + Sync + 'static,
        changed: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let (inbox, messages) = channel();
        let is_wanted = Arc::new(is_wanted);
        let news = inbox.clone();
        let heard = move |event: Result<WatchEvent, rune_fs_watch::Error>| {
            // An error means that something was missed.
            let is_news = event.map_or(true, |event| {
                // A folder is also said to have changed when anything in it did, and that is told
                // by itself.
                let may_be_news = event.kind != EventKind::Modify;
                let is_news =
                    |path: &PathBuf| is_wanted(path) || may_be_news && may_be_folder(path);
                event.rescan || event.paths.is_empty() || event.paths.iter().any(is_news)
            });
            if is_news {
                let _ = news.send(Message::News);
            }
        };
        let thread = std::thread::Builder::new()
            .name("folders".into())
            .spawn(move || run(&messages, heard, quiet, &changed))?;
        Ok(Self {
            inbox: Some(inbox),
            thread: Some(thread),
        })
    }

    /// Watches these folders, with all that is in them, and no others. They were read at `since`:
    /// one that has changed meanwhile counts as well.
    pub fn set(&self, folders: Vec<PathBuf>, since: SystemTime) {
        self.send(Message::Folders(folders, since));
    }

    fn send(&self, message: Message) {
        if let Some(inbox) = &self.inbox {
            let _ = inbox.send(message);
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.send(Message::End);
        self.inbox = None;
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

fn run(
    messages: &Receiver<Message>,
    heard: impl Fn(Result<WatchEvent, rune_fs_watch::Error>) + Clone + Send + 'static,
    quiet: Duration,
    changed: &dyn Fn(),
) {
    let mut watch: Option<Watcher> = None;
    let mut news = News::new(quiet);
    loop {
        let next = match news.left() {
            Some(left) if left.is_zero() => {
                news.told();
                changed();
                continue;
            }
            Some(left) => messages.recv_timeout(left),
            None => messages.recv().map_err(RecvTimeoutError::from),
        };
        match next {
            Ok(Message::News) => news.came(),
            Ok(Message::Folders(folders, since)) => {
                // The old one first, or both would tell of the same.
                drop(watch.take());
                watch = start(&folders, heard.clone());
                if folders.iter().any(|folder| is_newer(folder, since)) {
                    news.came();
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Message::End) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Whether it is a folder, or was one: of what is gone only the name is left.
fn may_be_folder(path: &Path) -> bool {
    path.is_dir() || (path.extension().is_none() && !path.exists())
}

/// `None` if there is nothing to watch, or it cannot be. Then somebody has to look by hand.
fn start(
    folders: &[PathBuf],
    heard: impl Fn(Result<WatchEvent, rune_fs_watch::Error>) + Send + 'static,
) -> Option<Watcher> {
    if folders.is_empty() {
        return None;
    }
    let mut watch = Watcher::new(heard).ok()?;
    for folder in topmost(folders) {
        // Windows would not let anybody pull out a disk while it is watched.
        #[cfg(windows)]
        if sung_native::folders::is_removable(folder) {
            continue;
        }
        // One that went away since is what the time is compared for.
        let _ = watch.watch(folder, RecursiveMode::Recursive);
    }
    Some(watch)
}

/// Those that are not in another one.
fn topmost(folders: &[PathBuf]) -> Vec<&Path> {
    let mut sorted: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    // What is in a folder comes right after it.
    sorted.sort_unstable();
    sorted.dedup_by(|next, kept| next.starts_with(*kept));
    sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_in_another_is_not_watched_twice() {
        let all = ["b/c", "a", "a/b/c", "a b", "a/b", "b/c d"].map(PathBuf::from);
        let top = ["a", "a b", "b/c", "b/c d"].map(Path::new);
        assert_eq!(topmost(&all), top);
        assert_eq!(topmost(&[]), Vec::<PathBuf>::new());
    }
}
