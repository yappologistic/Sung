//! Files that are written after what is in them was handed over.
//!
//! A picture that has arrived is wanted on the screen. The disk may be busy with something else,
//! and a cache puts one file away at a time: twenty covers once waited five seconds for that.

use std::collections::VecDeque;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::cache::DiskCache;

/// The most files that wait to be written, some 5 MiB of covers. The oldest is given up for one
/// beyond that, and is fetched again another day.
const WAITING: usize = 64;

/// Writes files into a cache, on a thread that is there only as long as there are any. Dropping
/// this ends it after the file it is at.
#[derive(Debug)]
pub(crate) struct Later {
    cache: Arc<DiskCache>,
    queue: Arc<Mutex<Queue>>,
}

#[derive(Debug, Default)]
struct Queue {
    /// Under their names, with the one that is being written first.
    files: VecDeque<(String, Arc<[u8]>)>,
    is_writing: bool,
}

impl Later {
    pub(crate) fn new(cache: Arc<DiskCache>) -> Self {
        Self {
            cache,
            queue: Arc::default(),
        }
    }

    /// Has `bytes` kept as `name`.
    pub(crate) fn keep(&self, name: String, bytes: Arc<[u8]>) {
        let mut queue = self.queue.lock();
        if queue.files.len() == WAITING {
            queue.files.pop_front();
        }
        queue.files.push_back((name, bytes));
        if queue.is_writing {
            return;
        }
        let (cache, of) = (Arc::clone(&self.cache), Arc::clone(&self.queue));
        let thread = std::thread::Builder::new().name("keep".into());
        queue.is_writing = thread.spawn(move || write(&cache, &of)).is_ok();
    }

    /// What is to be kept as `name`, while it is not there yet.
    pub(crate) fn get(&self, name: &str) -> Option<Arc<[u8]>> {
        let queue = self.queue.lock();
        let mut files = queue.files.iter();
        let (_, bytes) = files.find(|(waiting, _)| waiting == name)?;
        Some(Arc::clone(bytes))
    }
}

impl Drop for Later {
    fn drop(&mut self) {
        self.queue.lock().files.clear();
    }
}

fn write(cache: &DiskCache, queue: &Mutex<Queue>) {
    loop {
        let next = {
            let mut queue = queue.lock();
            let next = queue.files.front().cloned();
            queue.is_writing = next.is_some();
            next
        };
        let Some((name, bytes)) = next else {
            return;
        };
        cache.put(&name, &bytes);
        let mut queue = queue.lock();
        // Another may have taken its place at the front, or all were given up.
        if queue.files.front().is_some_and(|(first, _)| *first == name) {
            queue.files.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn wait(what: &str, is_so: impl Fn() -> bool) {
        let begun = Instant::now();
        while !is_so() {
            assert!(begun.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::park_timeout(Duration::from_millis(2));
        }
    }

    /// Nobody who has a picture waits for a disk that is busy.
    #[test]
    fn a_file_is_there_before_it_is_written_and_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Arc::new(DiskCache::open(dir.path().to_owned(), 1 << 20).unwrap());
        let later = Later::new(Arc::clone(&cache));
        let file = |name: &str| -> Arc<[u8]> { name.as_bytes().into() };
        let names: Vec<String> = (0..20).map(|n| format!("cover {n}")).collect();
        cache.while_busy(|| {
            for name in &names {
                later.keep(name.clone(), file(name));
            }
            for name in &names {
                assert_eq!(later.get(name), Some(file(name)));
                assert_eq!(cache.peek(name), None);
            }
        });
        wait("they are not written", || {
            names.iter().all(|name| cache.peek(name).is_some())
        });
        wait("the thread goes on", || !later.queue.lock().is_writing);
        assert_eq!(later.get("cover 0"), None);
        // It begins anew.
        later.keep("more".into(), file("more"));
        wait("no more is written", || cache.peek("more").is_some());
    }

    #[test]
    fn no_more_than_64_wait_and_none_outlive_the_owner() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Arc::new(DiskCache::open(dir.path().to_owned(), 1 << 20).unwrap());
        let later = Later::new(Arc::clone(&cache));
        let queue = Arc::clone(&later.queue);
        cache.while_busy(|| {
            for n in 0..500 {
                later.keep(n.to_string(), [0; 10].as_slice().into());
                assert!(queue.lock().files.len() <= WAITING);
            }
            assert!(later.get("499").is_some() && later.get("400").is_none());
            drop(later);
        });
        wait("the thread goes on", || !queue.lock().is_writing);
        // At most the one that was being written.
        assert!(cache.used().1 <= 1);
    }
}
