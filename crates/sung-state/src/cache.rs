//! A directory of files that may be fetched again, kept under a size.
//!
//! A file's modification time is when it was last used, so the directory needs no index and
//! nothing can disagree with it. Every method may be called from any thread.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use sha2::{Digest as _, Sha256};

/// Unfinished files have this ending. One left behind by a crash is removed after a day, which
/// is longer than any download takes.
const PART: &str = "part";
const STALE: Duration = Duration::from_hours(24);

/// Files by key, the least recently used removed first.
#[derive(Debug)]
pub(crate) struct DiskCache {
    directory: PathBuf,
    limit: AtomicU64,
    /// Files that somebody has open or is about to open. They are not removed.
    held: Mutex<Vec<PathBuf>>,
    /// Bytes in the directory. `None` until it has been looked at. Held while files come and go.
    used: Mutex<Option<u64>>,
    parts: AtomicU64,
}

impl DiskCache {
    /// Keeps files in `directory`, which is made if it is missing.
    pub(crate) fn open(directory: PathBuf, limit: u64) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        Ok(Self {
            directory,
            limit: AtomicU64::new(limit),
            held: Mutex::default(),
            used: Mutex::new(None),
            parts: AtomicU64::new(0),
        })
    }

    fn path(&self, key: &str) -> PathBuf {
        let digest = Sha256::digest(key.as_bytes());
        let mut name = String::with_capacity(32);
        for byte in digest.iter().take(16) {
            let _ = write!(name, "{byte:02x}");
        }
        self.directory.join(name)
    }

    /// Keeps the files of these keys, whatever the limit, and those from the last time no longer:
    /// if there is too much, they go now. Returns whether there was.
    pub(crate) fn hold(&self, keys: &[String]) -> bool {
        *self.held.lock() = keys.iter().map(|key| self.path(key)).collect();
        let (mut used, limit) = (self.used.lock(), self.limit());
        let is_too_much = used.is_some_and(|bytes| bytes > limit);
        if is_too_much {
            // After an error it is looked at anew when the next file comes.
            *used = self.trim(None, limit).ok();
        }
        is_too_much
    }

    /// Changes how much may be here, and removes what is more than that.
    pub(crate) fn set_limit(&self, limit: u64) -> io::Result<()> {
        self.limit.store(limit, Ordering::Relaxed);
        let mut used = self.used.lock();
        let (total, _) = sum(&self.look()?);
        *used = Some(if total > limit {
            self.trim(None, limit)?
        } else {
            total
        });
        Ok(())
    }

    pub(crate) fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }

    /// Removes everything that is not held.
    pub(crate) fn empty(&self) -> io::Result<()> {
        let mut used = self.used.lock();
        *used = Some(self.trim(None, 0)?);
        Ok(())
    }

    /// The bytes and the number of files there are.
    pub(crate) fn used(&self) -> (u64, usize) {
        // Without a directory there are none.
        sum(&self.look().unwrap_or_default())
    }

    /// The file for `key` without using it.
    pub(crate) fn peek(&self, key: &str) -> Option<PathBuf> {
        Some(self.path(key)).filter(|path| path.is_file())
    }

    /// The file for `key`, which now counts as just used.
    pub(crate) fn get(&self, key: &str) -> Option<PathBuf> {
        let path = self.path(key);
        let file = File::options().append(true).open(&path).ok()?;
        // Failing to touch it only makes it look older than it is.
        file.set_modified(SystemTime::now()).ok();
        Some(path)
    }

    /// A name for a file being written, in the same directory so that keeping it is a rename.
    pub(crate) fn part(&self) -> PathBuf {
        let number = self.parts.fetch_add(1, Ordering::Relaxed);
        self.directory
            .join(format!("{}-{number}.{PART}", std::process::id()))
    }

    /// Takes over a finished file from [`Self::part`] under `key` and makes room for it.
    pub(crate) fn keep(&self, key: &str, part: &Path) -> io::Result<PathBuf> {
        let path = self.path(key);
        let bytes = fs::metadata(part)?.len();
        // From here on, or the same file is replaced, or counted, by two threads at once.
        let mut used = self.used.lock();
        let replaced = fs::metadata(&path).map_or(0, |old| old.len());
        fs::rename(part, &path)?;
        // Taken out, so that after an error it is looked at anew.
        let total = match used.take() {
            Some(before) => (before + bytes).saturating_sub(replaced),
            None => sum(&self.look()?).0,
        };
        let limit = self.limit();
        *used = Some(if total > limit {
            self.trim(Some(&path), limit)?
        } else {
            total
        });
        Ok(path)
    }

    /// Writes a file and keeps it. A full disk must not hide what has arrived, so nobody is told if
    /// that does not work.
    pub(crate) fn put(&self, key: &str, bytes: &[u8]) {
        let part = self.part();
        if fs::write(&part, bytes).is_err() || self.keep(key, &part).is_err() {
            fs::remove_file(&part).ok();
        }
    }

    /// Does `act` while no file comes or goes.
    #[cfg(test)]
    pub(crate) fn while_busy(&self, act: impl FnOnce()) {
        let _used = self.used.lock();
        act();
    }

    /// Removes the file for `key`, because it turned out to be bad.
    pub(crate) fn forget(&self, key: &str) {
        let mut used = self.used.lock();
        if fs::remove_file(self.path(key)).is_ok() {
            *used = None;
        }
    }

    /// Removes the oldest files until nine tenths of `limit` are left, so that this does not run
    /// again for each new file. `newest` stays whatever its size, as do those that are held.
    fn trim(&self, newest: Option<&Path>, limit: u64) -> io::Result<u64> {
        let mut files = self.look()?;
        files.sort_by_key(|file| file.used);
        let mut total: u64 = files.iter().map(|file| file.bytes).sum();
        for file in files {
            if total <= limit / 10 * 9 {
                break;
            }
            let stays = newest == Some(&file.path) || self.held.lock().contains(&file.path);
            if !stays && fs::remove_file(&file.path).is_ok() {
                total -= file.bytes;
            }
        }
        Ok(total)
    }

    /// The finished files there are. Removes unfinished ones that nobody writes any more.
    fn look(&self) -> io::Result<Vec<Kept>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            // Another thread may have removed it since it was listed.
            let Ok(about) = entry.metadata() else {
                continue;
            };
            let path = entry.path();
            let used = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if path.extension().is_some_and(|ending| ending == PART) {
                if used.elapsed().is_ok_and(|age| age > STALE) {
                    fs::remove_file(&path).ok();
                }
            } else if about.is_file() {
                files.push(Kept {
                    path,
                    bytes: about.len(),
                    used,
                });
            }
        }
        Ok(files)
    }
}

struct Kept {
    path: PathBuf,
    bytes: u64,
    used: SystemTime,
}

fn sum(files: &[Kept]) -> (u64, usize) {
    (files.iter().map(|file| file.bytes).sum(), files.len())
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::{Duration, SystemTime};

    use super::DiskCache;
    use crate::random::Random;

    fn put(cache: &DiskCache, key: &str, bytes: usize, age: u64) {
        let part = cache.part();
        fs::write(&part, vec![0; bytes]).unwrap();
        let path = cache.keep(key, &part).unwrap();
        assert!(!part.exists());
        let used = SystemTime::now() - Duration::from_secs(age);
        File::options()
            .append(true)
            .open(path)
            .unwrap()
            .set_modified(used)
            .unwrap();
    }

    #[test]
    fn the_least_recently_used_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let cache = DiskCache::open(dir.path().join("a"), 1000).unwrap();
        put(&cache, "one", 400, 50);
        put(&cache, "two", 400, 40);
        // Using the oldest makes the other one the oldest.
        assert!(cache.get("one").is_some());
        put(&cache, "three", 400, 0);
        assert!(cache.get("one").is_some() && cache.get("three").is_some());
        assert!(cache.get("two").is_none());
        // A file larger than the limit is kept while it is the newest.
        put(&cache, "huge", 5000, 0);
        assert!(cache.get("huge").is_some() && cache.get("one").is_none());
    }

    #[test]
    fn replacing_and_forgetting_keep_the_sum_right() {
        let dir = tempfile::tempdir().unwrap();
        let cache = DiskCache::open(dir.path().to_owned(), 1000).unwrap();
        for _ in 0..5 {
            put(&cache, "same", 600, 0);
        }
        assert_eq!(*cache.used.lock(), Some(600));
        cache.forget("same");
        assert!(cache.get("same").is_none());
        put(&cache, "other", 100, 0);
        assert_eq!(*cache.used.lock(), Some(100));
    }

    #[test]
    fn what_plays_stays_whatever_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let cache = DiskCache::open(dir.path().to_owned(), 1000).unwrap();
        for (key, age) in [("one", 50), ("two", 40), ("three", 30)] {
            put(&cache, key, 300, age);
        }
        assert_eq!(cache.used(), (900, 3));
        assert!(!cache.hold(&["one".to_owned()]));
        // The oldest one is held, so the next goes.
        cache.set_limit(700).unwrap();
        let left = |cache: &DiskCache| ["one", "two", "three"].map(|key| cache.peek(key).is_some());
        assert_eq!(left(&cache), [true, false, true]);
        cache.empty().unwrap();
        assert_eq!(left(&cache), [true, false, false]);
        // Nothing may be kept: the newest is there until the next one comes.
        cache.set_limit(0).unwrap();
        assert!(cache.hold(&["two".to_owned()]));
        assert_eq!(left(&cache), [false; 3]);
        put(&cache, "two", 300, 0);
        assert_eq!(left(&cache), [false, true, false]);
        put(&cache, "three", 300, 0);
        assert_eq!(left(&cache), [false, true, true]);
    }

    #[test]
    fn a_part_left_by_a_crash_is_removed_and_a_new_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let cache = DiskCache::open(dir.path().to_owned(), 1000).unwrap();
        let (old, new) = (cache.part(), cache.part());
        assert_ne!(old, new);
        for part in [&old, &new] {
            fs::write(part, "x").unwrap();
        }
        let long_ago = SystemTime::now() - Duration::from_secs(100_000);
        File::options()
            .append(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        put(&cache, "any", 1, 0);
        assert!(!old.exists() && new.exists());
    }

    /// Songs, covers and films end their downloads on threads of their own. What is remembered as
    /// used is what is there, whoever came first, and never more than allowed.
    #[test]
    fn threads_that_finish_together_are_counted_right() {
        const LIMIT: u64 = 20_000;
        for seed in 0..40 {
            let dir = tempfile::tempdir().unwrap();
            let cache = DiskCache::open(dir.path().to_owned(), LIMIT).unwrap();
            std::thread::scope(|threads| {
                for thread in 0..4 {
                    let cache = &cache;
                    threads.spawn(move || {
                        let mut dice = Random::seeded(seed * 4 + thread);
                        for _ in 0..40 {
                            let key = format!("{}", dice.below(6));
                            match dice.below(8) {
                                0 => cache.forget(&key),
                                1 => drop(cache.get(&key)),
                                _ => {
                                    let part = cache.part();
                                    fs::write(&part, vec![0; dice.below(5000)]).unwrap();
                                    cache.keep(&key, &part).unwrap();
                                }
                            }
                        }
                    });
                }
            });
            let there = cache.used().0;
            assert!(there <= LIMIT, "{there}");
            let remembered = *cache.used.lock();
            assert!(
                remembered.is_none_or(|bytes| bytes == there),
                "{remembered:?} and not {there}"
            );
        }
    }
}
