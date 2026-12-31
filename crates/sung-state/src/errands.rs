//! Work with files that somebody asked for once and the engine does not wait for.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;

use parking_lot::Mutex;
use sung_language::tr;
use sung_model::{CollectionId, Crop, Tags, Track, TrackId};
use sung_process::{Stop, StopOnDrop};
use sung_store::{Songs, replace_file};

use crate::cache::DiskCache;
use crate::core::Message;
use crate::jobs::Jobs;
use crate::{Artwork, art, cookies, covers, m3u, reading};

/// How many files are asked for their tags at once. Each starts a program, and more than a few of
/// those get in the way of the music.
const READERS: usize = 3;

/// What came of an errand.
#[derive(Debug)]
pub(crate) enum Done {
    /// A picture was cut to a cover, or why not.
    Cover(CollectionId, Result<PathBuf, String>),
    /// Kept files were removed.
    Emptied,
    /// Fewer files may be kept.
    Trimmed,
    /// A playlist was written.
    Written {
        /// Where to.
        file: PathBuf,
        /// Songs that are not files here.
        left_out: usize,
    },
    /// A playlist was read.
    Read(List),
    /// The cookies in a file can be used, and are these.
    Cookies(String),
    /// It did not work, in words for the person.
    Failed(String),
}

/// A playlist out of a file.
#[derive(Debug)]
pub(crate) struct List {
    pub(crate) title: Arc<str>,
    pub(crate) songs: Vec<Arc<Track>>,
    /// What the files of songs new to the library say beyond them.
    pub(crate) tags: Vec<(TrackId, Tags)>,
    /// Lines that led to no music here.
    pub(crate) left_out: usize,
}

/// Runs them, each on a thread of its own that ends when this is dropped.
#[derive(Debug)]
pub(crate) struct Errands {
    /// Where pictures of the person's own are kept.
    covers: PathBuf,
    inbox: Sender<Message>,
    stop: Stop,
    /// Before `jobs`, which waits for them.
    _guard: StopOnDrop,
    jobs: Jobs,
}

impl Errands {
    pub(crate) fn new(covers: PathBuf, inbox: Sender<Message>) -> Self {
        let stop = Stop::new();
        Self {
            covers,
            inbox,
            _guard: stop.on_drop(),
            stop,
            jobs: Jobs::default(),
        }
    }

    fn run(&mut self, work: impl FnOnce(&Stop) -> Done + Send + 'static) {
        let stop = self.stop.clone();
        let inbox = self.inbox.clone();
        let started = self.jobs.start(move || {
            let _ = inbox.send(Message::Errand(work(&stop)));
        });
        if let Err(error) = started {
            let _ = self
                .inbox
                .send(Message::Errand(Done::Failed(error.to_string())));
        }
    }

    pub(crate) fn cover(&mut self, id: CollectionId, picture: PathBuf, crop: Crop) {
        let folder = self.covers.clone();
        self.run(move |stop| Done::Cover(id, covers::cut(&picture, crop, &folder, stop)));
    }

    pub(crate) fn empty(&mut self, cache: Arc<DiskCache>) {
        self.run(move |_| match cache.empty() {
            Ok(()) => Done::Emptied,
            Err(error) => Done::Failed(tr!("Not everything could be removed: {error}", error)),
        });
    }

    /// Lets a cache keep only so much from now on.
    pub(crate) fn limit(&mut self, cache: Arc<DiskCache>, bytes: u64) {
        self.run(move |_| match cache.set_limit(bytes) {
            Ok(()) => Done::Trimmed,
            Err(error) => Done::Failed(tr!("Not everything could be removed: {error}", error)),
        });
    }

    pub(crate) fn write_list(&mut self, file: PathBuf, title: Arc<str>, songs: Arc<[Arc<Track>]>) {
        self.run(move |_| {
            let (text, left_out) = m3u::write(&title, &songs);
            match replace_file(&file, text.as_bytes()) {
                Ok(()) => Done::Written { file, left_out },
                Err(error) => Done::Failed(tr!("The playlist could not be saved: {error}", error)),
            }
        });
    }

    /// Reads the cookies of a browser.
    pub(crate) fn read_cookies(&mut self, file: PathBuf) {
        self.run(move |_| match cookies::read(&file) {
            Ok(text) => Done::Cookies(text),
            Err(why) => Done::Failed(tr!("The cookies cannot be used: {why}", why)),
        });
    }

    /// Opens the connections for the pictures of a search while its words are typed.
    pub(crate) fn greet(&mut self, art: &Artwork) {
        for _ in 0..art::GREETED {
            let art = art.clone();
            // The pictures come without it.
            let _ = self.jobs.start(move || art.greet());
        }
    }

    /// Reads a playlist. The songs of the library are not looked at again.
    pub(crate) fn read_list(&mut self, file: PathBuf, known: Songs) {
        self.run(move |stop| match read_list(&file, &known, stop) {
            Ok(list) => Done::Read(list),
            Err(error) => Done::Failed(tr!("The playlist could not be read: {error}", error)),
        });
    }
}

fn read_list(file: &Path, known: &Songs, stop: &Stop) -> std::io::Result<List> {
    let bytes = reading::read(file, m3u::LARGEST)?;
    let bytes = bytes.ok_or_else(|| std::io::Error::other(tr!("it is larger than 4 MB")))?;
    let whole = std::path::absolute(file)?;
    let folder = whole.parent().unwrap_or(&whole);
    let list = m3u::read(&bytes, folder);
    let name = file.file_stem().map(|name| name.to_string_lossy());
    let title = list.title.as_deref().or(name.as_deref());
    let (songs, tags) = read_songs(&list.files, folder, known, stop);
    Ok(List {
        title: title.unwrap_or("Playlist").into(),
        left_out: list.others + list.files.len() - songs.len(),
        songs,
        tags,
    })
}

/// The songs in the files that a playlist in `folder` names, in their order, without what is not
/// music. Several are read at once.
fn read_songs(
    paths: &[PathBuf],
    folder: &Path,
    known: &Songs,
    stop: &Stop,
) -> (Vec<Arc<Track>>, Vec<(TrackId, Tags)>) {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::with_capacity(paths.len()));
    std::thread::scope(|scope| {
        for _ in 0..READERS.min(paths.len()) {
            let (next, found) = (&next, &found);
            scope.spawn(move || {
                while !stop.is_stopped() {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = paths.get(at) else {
                        break;
                    };
                    let id = sung_files::track_id(path);
                    // They are by id, and there may be a hundred thousand for each line.
                    let place = known.binary_search_by(|song| song.id.cmp(&id));
                    if let Some(song) = place.ok().and_then(|place| known.get(place)) {
                        found.lock().push((at, Arc::clone(song), None));
                    } else if !m3u::is_strange(path, folder)
                        && let Ok(Some(song)) = sung_files::read(path, stop)
                    {
                        found
                            .lock()
                            .push((at, Arc::new(song.track), Some(song.tags)));
                    }
                }
            });
        }
    });
    let mut found = found.into_inner();
    found.sort_by_key(|(at, ..)| *at);
    let tags = found
        .iter_mut()
        .filter_map(|(_, song, tags)| Some((song.id.clone(), tags.take()?)))
        .collect();
    (found.into_iter().map(|(_, song, _)| song).collect(), tags)
}
