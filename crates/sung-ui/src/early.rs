//! Files of covers that are fetched before their turn.
//!
//! Rune fetches four pictures at a time and the newest first. A page of a search asks for twenty,
//! and nearly all the time each of them takes is spent waiting for a server. A few more threads
//! begin at the other end meanwhile. They fetch only what somebody still waits for, and end when
//! there is nothing left.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use parking_lot::Mutex;

use crate::Fetch;

/// How many are fetched beside Rune's four. A cover that nobody looked at lately takes its server
/// 150 to 200 ms, so twenty take 1.1 s four at a time, 0.6 s eight at a time and 0.4 s sixteen at a
/// time. Browsers ask for all at once, over one connection.
const THREADS: usize = 12;
/// How many may wait for these threads, which is more than a window shows. Those beyond come with
/// Rune's.
const WAITING: usize = 48;

/// A file that a picture is waiting for. Once the picture is let go this is as well.
pub(crate) struct Wanted {
    address: Arc<str>,
    pixels: u32,
    /// The most bytes it may have.
    most: usize,
    fetch: Fetch,
    /// Whether somebody has begun with it.
    begun: AtomicBool,
    file: OnceLock<Result<Arc<[u8]>, String>>,
}

impl Wanted {
    pub(crate) fn new(address: &str, pixels: u32, most: usize, fetch: &Fetch) -> Self {
        Self {
            address: address.into(),
            pixels,
            most,
            fetch: Arc::clone(fetch),
            begun: AtomicBool::new(false),
            file: OnceLock::new(),
        }
    }

    /// The file. Blocks until it is there, whoever fetches it.
    pub(crate) fn file(&self) -> Result<Arc<[u8]>, String> {
        self.begun.store(true, Ordering::Relaxed);
        let fetched = || (self.fetch)(&self.address, self.pixels, self.most);
        self.file.get_or_init(fetched).clone()
    }

    /// Whether it comes from a server. Other pictures are read, or made by a program, and more of
    /// those at a time are not faster.
    fn is_far(&self) -> bool {
        self.address.starts_with("https://")
    }
}

/// The threads, and what they have yet to fetch.
#[derive(Default)]
pub(crate) struct Early(Arc<Mutex<Queue>>);

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Weak<Wanted>>,
    threads: usize,
}

impl fmt::Debug for Early {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let queue = self.0.lock();
        f.debug_struct("Early")
            .field("waiting", &queue.waiting.len())
            .field("threads", &queue.threads)
            .finish()
    }
}

impl Early {
    /// Has it fetched, if anything waits for it.
    pub(crate) fn begin(&self, wanted: &Weak<Wanted>) {
        if !wanted.upgrade().is_some_and(|wanted| wanted.is_far()) {
            return;
        }
        let mut queue = self.0.lock();
        if queue.waiting.len() == WAITING {
            queue.waiting.pop_front();
        }
        queue.waiting.push_back(Weak::clone(wanted));
        if queue.threads == THREADS {
            return;
        }
        let shared = Arc::clone(&self.0);
        let thread = std::thread::Builder::new().name("early cover".into());
        // Without it Rune's threads fetch them all.
        if thread.spawn(move || work(&shared)).is_ok() {
            queue.threads += 1;
        }
    }
}

impl Drop for Early {
    fn drop(&mut self) {
        // Each thread ends after the file it is at.
        self.0.lock().waiting.clear();
    }
}

fn work(queue: &Mutex<Queue>) {
    loop {
        let next = {
            let mut queue = queue.lock();
            let Some(next) = queue.waiting.pop_front() else {
                queue.threads -= 1;
                return;
            };
            next
        };
        if let Some(wanted) = next.upgrade()
            && !wanted.begun.swap(true, Ordering::Relaxed)
        {
            // Whoever wants it finds it there, or why it is not.
            let _ = wanted.file();
        }
    }
}
