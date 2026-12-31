//! The person's own files: looking for them, reading them, and noticing that they changed.
//!
//! One thing at a time is done, on a thread of its own. What somebody asks for goes before looking
//! through the folders, which takes long the first time and goes on afterwards.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};

use sung_files::{Found, Known, KnownFile, Looked, Step, Watch, look, read, read_all};
use sung_language::{tr, trn};
use sung_model::{Files, Scan, TrackId};
use sung_process::{Stop, StopOnDrop};
use sung_store::{Marks, OwnFile, Store};

use crate::core::Message;
use crate::jobs::Jobs;

/// Nobody is waiting for the first look after the start, and everything else is.
const FIRST: Duration = Duration::from_secs(5);
/// The most things that wait for their turn. More are only asked for by a finger that slipped.
const WAITING: usize = 32;

/// What there is to do.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Work {
    /// Look through the folders, and say what came of it if it is `loud`.
    Look { loud: bool },
    /// Take these, whether or not they are in a folder.
    Add(Vec<PathBuf>),
    /// The file of a song is here now.
    Locate(TrackId, PathBuf),
}

/// What the thread says.
#[derive(Debug)]
pub(crate) enum Event {
    /// How far the work with this number is.
    Step(u64, Step),
    /// It is done.
    Done(u64, Box<Outcome>),
    /// Something in the folders is different now.
    Changed,
}

/// What came of some work.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    looked: Looked,
    /// Songs nobody knew before.
    new: usize,
    /// Songs that were known and were read again.
    changed: usize,
    /// Folders somebody wants looked through.
    folders: Vec<PathBuf>,
    /// Why it did not work.
    trouble: Option<String>,
    /// When it began.
    since: Option<SystemTime>,
}

/// What the engine does about it.
#[derive(Debug, Default)]
pub(crate) struct Ended {
    /// For the library.
    pub(crate) marks: Option<Marks>,
    /// Folders to add.
    pub(crate) folders: Vec<PathBuf>,
    /// What the person is told, and whether it is a problem.
    pub(crate) text: Option<(String, bool)>,
}

impl Work {
    /// Whether its songs were chosen one by one, and do not come from a folder.
    fn is_by_hand(&self) -> bool {
        !matches!(self, Self::Look { .. })
    }
}

#[derive(Debug)]
struct Running {
    number: u64,
    work: Work,
    _guard: StopOnDrop,
}

#[derive(Debug)]
pub(crate) struct Local {
    store: Arc<Store>,
    inbox: Sender<Message>,
    running: Option<Running>,
    /// The number of what the person stopped, and whether its songs were chosen by hand. What it
    /// had read by then is still taken.
    stopped: Option<(u64, bool)>,
    waiting: VecDeque<Work>,
    scan: Scan,
    /// The folders of the last look, or of the one that is due.
    folders: Vec<PathBuf>,
    due: Option<Instant>,
    /// Whether changes are to be noticed.
    watches: bool,
    watch: Option<Watch>,
    /// Files that are no music, so that they are not read again at each look.
    bad: HashMap<PathBuf, String>,
    /// It was said that the program is missing that reads files.
    is_missing: bool,
    last_number: u64,
    /// After what stops them.
    jobs: Jobs,
}

impl Local {
    /// Looks through the folders a little later.
    pub(crate) fn new(
        store: Arc<Store>,
        inbox: Sender<Message>,
        files: &Files,
        watches: bool,
    ) -> Self {
        Self {
            store,
            inbox,
            running: None,
            stopped: None,
            waiting: VecDeque::new(),
            scan: Scan::Idle,
            folders: paths(files),
            due: (files.songs > 0 || !files.folders.is_empty()).then(|| Instant::now() + FIRST),
            watches,
            watch: None,
            bad: HashMap::new(),
            is_missing: false,
            last_number: 0,
            jobs: Jobs::default(),
        }
    }

    pub(crate) fn scan(&self) -> Scan {
        self.scan
    }

    pub(crate) fn wake_at(&self) -> Option<Instant> {
        self.due
    }

    /// Does what is due.
    pub(crate) fn tend(&mut self) {
        if self.due.is_some_and(|due| due <= Instant::now()) {
            self.look(false);
        }
    }

    pub(crate) fn look(&mut self, loud: bool) {
        self.due = None;
        let is_look = |work: &&mut Work| matches!(work, Work::Look { .. });
        let running = self.running.iter_mut().map(|running| &mut running.work);
        let mut all = running.chain(&mut self.waiting);
        match all.find(is_look) {
            // What changed since it began is found by the next one, which the watch asks for.
            Some(Work::Look { loud: is_loud }) => *is_loud |= loud,
            _ => self.waiting.push_back(Work::Look { loud }),
        }
        self.go_on();
    }

    pub(crate) fn add(&mut self, paths: Vec<PathBuf>) {
        self.first(Work::Add(paths));
    }

    pub(crate) fn locate(&mut self, id: TrackId, file: PathBuf) {
        self.first(Work::Locate(id, file));
    }

    /// Lets something go before a look that is under way, which begins again after it. It loses
    /// little: what was read stays read.
    fn first(&mut self, work: Work) {
        self.let_go();
        if self.waiting.len() < WAITING {
            let looks = |work: &Work| matches!(work, Work::Look { .. });
            let at = self.waiting.iter().position(looks);
            self.waiting.insert(at.unwrap_or(self.waiting.len()), work);
        }
        self.go_on();
    }

    /// Ends what is under way and forgets what waits.
    pub(crate) fn stop(&mut self) {
        let running = self.running.take();
        self.stopped = running.map(|running| (running.number, running.work.is_by_hand()));
        self.waiting.clear();
        self.due = None;
        self.scan = Scan::Idle;
    }

    /// Looks again if there are other folders than the last time.
    pub(crate) fn folders_are(&mut self, files: &Files) {
        let folders = paths(files);
        if folders == self.folders {
            return;
        }
        let is_new = folders.iter().any(|path| !self.folders.contains(path));
        self.folders = folders;
        self.let_go();
        self.look(is_new);
    }

    /// Ends a look that is under way, until [`Self::go_on`]. What it has read and not handed over
    /// is not taken any more, because it may be from a folder that is to be forgotten.
    pub(crate) fn let_go(&mut self) {
        self.stopped = None;
        let is_look = |running: &mut Running| matches!(running.work, Work::Look { .. });
        if let Some(running) = self.running.take_if(is_look) {
            self.waiting.push_back(running.work);
        }
    }

    /// Whether to look again when something changes in the folders.
    pub(crate) fn set_watching(&mut self, watches: bool) {
        if self.watches != watches {
            self.watches = watches;
            self.watch = None;
            if watches && self.due.is_none() {
                self.look(false);
            }
        }
    }

    pub(crate) fn go_on(&mut self) {
        while self.running.is_none()
            && let Some(work) = self.waiting.pop_front()
        {
            self.last_number += 1;
            let number = self.last_number;
            let stop = Stop::new();
            let guard = stop.on_drop();
            let (store, inbox) = (Arc::clone(&self.store), self.inbox.clone());
            let (todo, bad) = (work.clone(), self.bad.clone());
            let started = self.jobs.start(move || {
                let say = |step| {
                    let _ = inbox.send(Message::Files(Event::Step(number, step)));
                };
                let outcome = do_it(todo, bad, &store, &stop, &say);
                let _ = inbox.send(Message::Files(Event::Done(number, Box::new(outcome))));
            });
            if started.is_ok() {
                self.scan = Scan::Looking(0);
                self.running = Some(Running {
                    number,
                    work,
                    _guard: guard,
                });
            }
        }
    }

    /// Takes how far some work is. Returns songs to keep.
    pub(crate) fn step(&mut self, number: u64, step: Step) -> Vec<OwnFile> {
        let running = self.running.as_ref();
        let running = running.map(|running| (running.number, running.work.is_by_hand()));
        let (by_hand, is_stopped) = match (running, self.stopped) {
            (Some((this, by_hand)), _) if this == number => (by_hand, false),
            (_, Some((this, by_hand))) if this == number => (by_hand, true),
            _ => return Vec::new(),
        };
        match step {
            Step::Looking(_) | Step::Reading { .. } if is_stopped => {}
            Step::Looking(files) => self.scan = Scan::Looking(files),
            Step::Reading { done, of } => self.scan = Scan::Reading { done, of },
            Step::Found(found) => {
                let own = |found: Found| OwnFile {
                    path: found.path,
                    stamp: found.stamp,
                    track: found.track,
                    tags: found.tags,
                    by_hand,
                };
                return found.into_iter().map(own).collect();
            }
        }
        Vec::new()
    }

    /// Takes what came of some work, and goes on with the next.
    pub(crate) fn done(&mut self, number: u64, outcome: Outcome) -> Ended {
        let Some(running) = self.running.take_if(|work| work.number == number) else {
            return Ended::default();
        };
        self.scan = Scan::Idle;
        let text = self.words(&running.work, &outcome);
        let Outcome {
            looked,
            folders,
            since,
            ..
        } = outcome;
        let mut marks = None;
        if matches!(running.work, Work::Look { .. }) {
            self.bad = looked.bad;
            marks = Some(Marks {
                gone: looked.gone,
                back: looked.back,
                absent: looked.absent,
            });
            if self.watches {
                self.notice(looked.watch, since);
            }
        }
        self.go_on();
        Ended {
            marks,
            folders,
            text,
        }
    }

    /// Watches these folders. Without a watch, which the system may refuse, the next start finds
    /// what is new.
    fn notice(&mut self, folders: Vec<PathBuf>, since: Option<SystemTime>) {
        if self.watch.is_none() {
            let inbox = self.inbox.clone();
            let changed = move || {
                let _ = inbox.send(Message::Files(Event::Changed));
            };
            self.watch = Watch::new(changed).ok();
        }
        if let (Some(watch), Some(since)) = (&self.watch, since) {
            watch.set(folders, since);
        }
    }

    /// What to tell the person, and whether it is a problem.
    fn words(&mut self, work: &Work, outcome: &Outcome) -> Option<(String, bool)> {
        if let Some(trouble) = &outcome.trouble {
            return Some((trouble.clone(), true));
        }
        if let Some(name) = &outcome.looked.missing {
            // Even if nobody asked, but once: otherwise the songs just do not come.
            let is_said = std::mem::replace(&mut self.is_missing, true);
            let text = tr!("Music files cannot be read: {name} is not installed", name);
            return (!is_said || *work != Work::Look { loud: false }).then_some((text, true));
        }
        let (new, changed) = (outcome.new, outcome.changed);
        let unread = match outcome.looked.unread {
            0 => None,
            files => Some(trn!(
                files,
                "1 file could not be read",
                "{count} files could not be read"
            )),
        };
        match work {
            Work::Look { loud: false } => None,
            Work::Locate(..) => {
                (new + changed > 0).then(|| (tr!("Found it again").to_owned(), false))
            }
            // The look that follows says what is in them.
            Work::Add(_) if new + changed == 0 && unread.is_none() => None,
            _ => {
                let mut text = match (new, changed) {
                    (0, 0) if unread.is_some() => String::new(),
                    (0, 0) => tr!("Nothing new in the music folders").to_owned(),
                    (0, changed) => {
                        trn!(changed, "Read 1 song again", "Read {count} songs again")
                    }
                    (new, _) => trn!(new, "Added 1 song", "Added {count} songs"),
                };
                let is_problem = text.is_empty();
                let cut = outcome.looked.is_cut;
                let cut = cut.then(|| tr!("There are more files than Sung looks at").to_owned());
                for more in unread.into_iter().chain(cut) {
                    if !text.is_empty() {
                        text.push_str(". ");
                    }
                    text.push_str(&more);
                }
                Some((text, is_problem))
            }
        }
    }
}

fn paths(files: &Files) -> Vec<PathBuf> {
    let folders = files.folders.iter();
    folders.map(|folder| folder.path.to_path_buf()).collect()
}

/// Runs on a thread of its own.
fn do_it(
    work: Work,
    bad: HashMap<PathBuf, String>,
    store: &Store,
    stop: &Stop,
    say: &dyn Fn(Step),
) -> Outcome {
    let since = Some(SystemTime::now());
    let failed = |trouble: String| Outcome {
        trouble: Some(trouble),
        ..Outcome::default()
    };
    match work {
        Work::Look { .. } => {
            // The files first: that waits until a folder that is being forgotten is.
            let (files, folders) = match (store.files(), store.folders()) {
                (Ok(files), Ok(folders)) => (files, folders),
                (Err(error), _) | (_, Err(error)) => return failed(error.to_string()),
            };
            let files = files.into_iter().map(|(path, id, stamp, gone)| {
                let file = KnownFile { id, stamp, gone };
                (path, file)
            });
            let known = Known {
                files: files.collect(),
                bad,
            };
            let ids: HashSet<&TrackId> = known.files.values().map(|file| &file.id).collect();
            let count = std::cell::Cell::new((0, 0));
            let looked = look(&folders, &known, stop, &|step| {
                if let Step::Found(found) = &step {
                    let (new, changed) = count.get();
                    let again = found.iter().filter(|song| ids.contains(&song.track.id));
                    let again = again.count();
                    count.set((new + found.len() - again, changed + again));
                }
                say(step);
            });
            let (new, changed) = count.get();
            Outcome {
                looked,
                new,
                changed,
                since,
                ..Outcome::default()
            }
        }
        Work::Add(paths) => {
            let (folders, files): (Vec<_>, Vec<_>) =
                paths.into_iter().partition(|path| !path.is_file());
            let mut there = Vec::new();
            for folder in &folders {
                match whole(folder) {
                    Ok(path) => there.push(path),
                    Err(error) => {
                        let name = folder.display();
                        return failed(tr!("“{name}” cannot be read: {error}", name, error));
                    }
                }
            }
            let new = std::cell::Cell::new(0);
            let looked = read_all(&files, stop, &|step| {
                if let Step::Found(found) = &step {
                    new.set(new.get() + found.len());
                }
                say(step);
            });
            Outcome {
                looked,
                new: new.get(),
                folders: there,
                ..Outcome::default()
            }
        }
        Work::Locate(id, file) => match read(&file, stop) {
            Ok(Some(mut found)) => {
                found.track.id = id;
                say(Step::Found(vec![found]));
                Outcome {
                    changed: 1,
                    ..Outcome::default()
                }
            }
            Ok(None) => failed(tr!("That is not a music file").to_owned()),
            Err(error) => failed(tr!("That file could not be read: {error}", error)),
        },
    }
}

/// A folder without links and dots in its path, if it can be read.
fn whole(folder: &Path) -> std::io::Result<PathBuf> {
    let path = sung_files::plain_name(folder);
    std::fs::read_dir(&path)?;
    Ok(path)
}
