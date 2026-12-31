//! Comparing what is there with what was known.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sung_audio::Error;
use sung_model::{Art, TrackId};
use sung_process::Stop;

use crate::read::{Found, found};
use crate::walk::{File, Singles, Walk, Whole, plain_name, single};

/// How many files are read at once. Each starts a program, and more than a few of those get in
/// the way of the music.
const READERS: usize = 3;
/// So many songs, or those of so much time, are handed over at once.
const BATCH: usize = 500;
const EVERY: Duration = Duration::from_secs(2);
/// How often it is said how far it is.
const SAY: Duration = Duration::from_millis(200);

/// A file that was found before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownFile {
    /// The song it is.
    pub id: TrackId,
    /// As in [`Found::stamp`].
    pub stamp: String,
    /// It was not there the last time.
    pub gone: bool,
}

/// What was known before.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// Every file by its path.
    pub files: HashMap<PathBuf, KnownFile>,
    /// Files that turned out to be no music, with their stamps. They are not read again until
    /// they are changed.
    pub bad: HashMap<PathBuf, String>,
}

/// How far it is.
#[derive(Clone, Debug)]
pub enum Step {
    /// Going through the folders. So many files so far.
    Looking(usize),
    /// Reading what is new or changed.
    Reading {
        /// So many are done.
        done: usize,
        /// Of so many.
        of: usize,
    },
    /// These were read. They come in portions, so that a large library fills while one waits.
    Found(Vec<Found>),
}

/// What came of it, beside the songs that were handed over.
#[derive(Debug, Default)]
pub struct Looked {
    /// Songs whose file was there and is not any more.
    pub gone: Vec<TrackId>,
    /// Songs whose file was gone and is there again as it was.
    pub back: Vec<TrackId>,
    /// Folders that are not there. Their songs are not counted as gone.
    pub absent: Vec<PathBuf>,
    /// What could not be read, as in [`Known::bad`].
    pub bad: HashMap<PathBuf, String>,
    /// So many of those are new.
    pub unread: usize,
    /// The program that reads files is not installed. Its name.
    pub missing: Option<String>,
    /// There were more files or folders than are looked at.
    pub is_cut: bool,
    /// The folders to watch: every one with music, and for one that is not there the next above
    /// it that is.
    pub watch: Vec<PathBuf>,
}

/// Looks through `folders` and at every known file outside them. Blocks. `say` is called on this
/// thread. What was handed over before it was stopped is right; the rest it leaves alone.
pub fn look(folders: &[PathBuf], known: &Known, stop: &Stop, say: &dyn Fn(Step)) -> Looked {
    let last = Mutex::new(Instant::now());
    let walk = Walk::of(folders, stop, &|files| {
        let mut last = last.lock();
        if last.elapsed() >= SAY {
            *last = Instant::now();
            say(Step::Looking(files));
        }
    });
    let mut looked = Looked {
        is_cut: walk.is_cut,
        watch: walk.folders,
        ..Looked::default()
    };
    let mut there: HashSet<PathBuf> = HashSet::with_capacity(walk.files.len());
    let mut new = Vec::new();
    for file in walk.files {
        if !there.insert(file.path.clone()) {
            // Two links to one file.
            continue;
        }
        judge(file, known, &mut looked, &mut new);
    }
    // Which roots have music in them. An empty folder where there was some is where a disk is
    // mounted when it is plugged in.
    let filled = |root: &PathBuf| there.iter().any(|path| path.starts_with(root));
    // By the names that files have, which may write a folder in other letters than it was added
    // with.
    let named: Vec<PathBuf> = folders.iter().map(|root| plain_name(root)).collect();
    let roots: Vec<_> = named
        .iter()
        .zip(&walk.roots)
        .map(|(root, whole)| (root, *whole, filled(root)))
        .collect();
    let mut singles = Singles::default();
    for (path, file) in &known.files {
        if there.contains(path) {
            continue;
        }
        match roots.iter().find(|(root, ..)| path.starts_with(root)) {
            Some((_, Whole::Yes, true)) if !file.gone => looked.gone.push(file.id.clone()),
            Some(_) => {}
            // Added by itself, not with a folder.
            None => match singles.file(path) {
                Ok(Some(found)) => {
                    // Where small and capital letters are the same, this is found by a name it
                    // does not have any more.
                    if found.path != *path && !file.gone {
                        looked.gone.push(file.id.clone());
                    }
                    if there.insert(found.path.clone()) {
                        judge(found, known, &mut looked, &mut new);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound && !file.gone => {
                    looked.gone.push(file.id.clone());
                }
                Ok(None) | Err(_) => {}
            },
        }
    }
    for (root, (named, whole, is_filled)) in folders.iter().zip(roots) {
        let had = || known.files.keys().any(|path| path.starts_with(named));
        if whole == Whole::Absent || whole == Whole::Yes && !is_filled && had() {
            looked.absent.push(root.clone());
            let above = root.ancestors().skip(1).find(|above| above.is_dir());
            looked.watch.extend(above.map(Path::to_owned));
        }
    }
    if stop.is_stopped() {
        // What was not reached is not gone.
        looked.gone.clear();
        return looked;
    }
    let read = read_files(&new, stop, say);
    looked.unread = read.bad.len() + read.away;
    looked.missing = read.missing;
    looked.bad.extend(read.bad);
    looked
}

/// Sorts a file that is there: new, changed, back, or as it was.
fn judge(file: File, known: &Known, looked: &mut Looked, new: &mut Vec<(File, Option<TrackId>)>) {
    let before = known.files.get(&file.path);
    if let Some(before) = before
        && before.stamp == file.stamp
    {
        if before.gone {
            looked.back.push(before.id.clone());
        }
        return;
    }
    if known.bad.get(&file.path) == Some(&file.stamp) {
        looked.bad.insert(file.path, file.stamp);
        return;
    }
    new.push((file, before.map(|before| before.id.clone())));
}

/// What came of reading files.
#[derive(Debug, Default)]
struct Read {
    bad: Vec<(PathBuf, String)>,
    /// So many cannot be read at the moment.
    away: usize,
    missing: Option<String>,
}

/// Reads single files. Those that are no music, and those that cannot be read, are counted in
/// [`Looked::unread`].
pub fn read_all(paths: &[PathBuf], stop: &Stop, say: &dyn Fn(Step)) -> Looked {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut unread = 0;
    let mut singles = Singles::default();
    for path in paths {
        match singles.file(path) {
            Ok(Some(file)) if seen.insert(file.path.clone()) => files.push((file, None)),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => unread += 1,
        }
    }
    let read = read_files(&files, stop, say);
    Looked {
        unread: unread + read.bad.len() + read.away,
        missing: read.missing,
        ..Looked::default()
    }
}

/// Reads files, several at once, and hands the songs over.
fn read_files(files: &[(File, Option<TrackId>)], stop: &Stop, say: &dyn Fn(Step)) -> Read {
    let of = files.len();
    if of == 0 {
        return Read::default();
    }
    say(Step::Reading { done: 0, of });
    let next = AtomicUsize::new(0);
    let (results, inbox) = channel();
    std::thread::scope(|scope| {
        for _ in 0..READERS.min(of) {
            let (next, results) = (&next, results.clone());
            scope.spawn(move || reader(files, next, &results, stop));
        }
        drop(results);
        hand_over(&inbox, of, say)
    })
}

type Answer = Result<Found, Unread>;

/// Why a file did not become a song.
enum Unread {
    /// It is none.
    Bad(PathBuf, String),
    /// It is not there now, or not as it was found. The next look finds out.
    Away,
    /// Nobody can read any.
    Missing(String),
}

fn reader(
    files: &[(File, Option<TrackId>)],
    next: &AtomicUsize,
    results: &Sender<Answer>,
    stop: &Stop,
) {
    while !stop.is_stopped() {
        let Some((file, id)) = files.get(next.fetch_add(1, Ordering::Relaxed)) else {
            return;
        };
        let answer = match found(file.clone(), id.clone(), stop) {
            Ok(found) => Ok(found),
            // It says nothing about the file.
            Err(_) if stop.is_stopped() => return,
            Err(Error::Missing(name)) => Err(Unread::Missing(name)),
            Err(_) if is_there(file) => Err(Unread::Bad(file.path.clone(), file.stamp.clone())),
            Err(_) => Err(Unread::Away),
        };
        let is_last = matches!(answer, Err(Unread::Missing(_)));
        if results.send(answer).is_err() || is_last {
            return;
        }
    }
}

/// Whether a file can be read and is still the one that was found. When a disk is pulled out while
/// its songs are read, none of them is at fault, and they must not be passed over when it is back.
fn is_there(file: &File) -> bool {
    let is_same = matches!(single(&file.path), Ok(Some(now)) if now.stamp == file.stamp);
    let first = std::fs::File::open(&file.path).and_then(|mut file| file.read(&mut [0]));
    is_same && first.is_ok()
}

/// Collects what the readers send, until the last of them is done.
fn hand_over(inbox: &Receiver<Answer>, of: usize, say: &dyn Fn(Step)) -> Read {
    let (mut found, mut read, mut done) = (Vec::new(), Read::default(), 0);
    let mut covers = Covers::default();
    let (mut handed, mut said) = (Instant::now(), Instant::now());
    loop {
        let answer = inbox.recv_timeout(SAY);
        let is_over = matches!(answer, Err(RecvTimeoutError::Disconnected));
        match answer {
            Ok(Ok(mut song)) => {
                covers.share(&mut song);
                found.push(song);
                done += 1;
            }
            Ok(Err(Unread::Bad(path, stamp))) => {
                read.bad.push((path, stamp));
                done += 1;
            }
            Ok(Err(Unread::Away)) => {
                read.away += 1;
                done += 1;
            }
            Ok(Err(Unread::Missing(name))) => read.missing = Some(name),
            Err(_) => {}
        }
        let is_full = found.len() >= BATCH || handed.elapsed() >= EVERY;
        if !found.is_empty() && (is_full || is_over) {
            say(Step::Found(std::mem::take(&mut found)));
            handed = Instant::now();
        }
        if is_over {
            return read;
        }
        if said.elapsed() >= SAY {
            said = Instant::now();
            say(Step::Reading { done, of });
        }
    }
}

/// One cover for the songs of an album in a folder, which mostly all carry the same picture.
/// Otherwise it would be read, kept and drawn once for each of them.
#[derive(Default)]
struct Covers(HashMap<(PathBuf, String), Art>);

impl Covers {
    fn share(&mut self, song: &mut Found) {
        let album = song
            .track
            .album
            .as_ref()
            .and_then(|album| album.id.as_ref());
        let (Some(album), Some(folder), Some(art)) =
            (album, song.path.parent(), song.track.art.as_ref())
        else {
            return;
        };
        let key = (folder.to_owned(), album.to_string());
        let first = self.0.entry(key).or_insert_with(|| art.clone());
        song.track.art = Some(first.clone());
    }
}
