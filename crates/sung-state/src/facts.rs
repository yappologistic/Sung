//! Answers to questions about the library, which are too long for the engine to wait for.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use sung_audio::{About, Stop};
use sung_lyrics::Lrclib;
use sung_model::{
    Answer, CollectionId, Details, Fact, Fault, Loadable, PageBody, Problem, Question, Source,
    Storage, Track, TrackId, Untidy,
};
use sung_net::{Cancel, CancelOnDrop};
use sung_process::StopOnDrop;
use sung_server::Connection;
use sung_store::{Store, StoreError};

use crate::cache::DiskCache;
use crate::core::Message;
use crate::jobs::Jobs;
use crate::needs;
use crate::renew::Libraries;

/// The most questions at once. A window asks two or three.
const MOST: usize = 16;

/// What an answer is made from, beside the library.
#[derive(Clone, Debug)]
pub(crate) struct Sources {
    pub(crate) store: Arc<Store>,
    pub(crate) songs: Arc<DiskCache>,
    pub(crate) pictures: Arc<DiskCache>,
    pub(crate) films: Arc<DiskCache>,
    /// Knows how its songs are rated.
    pub(crate) server: Connection,
    /// Knows other words for a song.
    pub(crate) lrclib: Arc<Lrclib>,
    /// What the catalogue's helper is run with.
    pub(crate) libraries: Libraries,
}

/// What the engine knows about a song somebody asks the details of.
#[derive(Clone, Debug, Default)]
pub(crate) struct Known {
    /// The song, if it is anywhere to be seen.
    pub(crate) track: Option<Arc<Track>>,
    /// How many stars it was given here.
    pub(crate) stars: Option<u8>,
    /// What the person adds to its level.
    pub(crate) trim: f32,
    /// The file it was kept in.
    pub(crate) kept: Option<PathBuf>,
}

#[derive(Debug)]
struct Entry {
    answer: Answer,
    /// The number of the work under way. Dropping the guards ends it.
    work: Option<(u64, StopOnDrop, CancelOnDrop)>,
    /// Something changed while that work was under way.
    again: bool,
}

#[derive(Debug)]
pub(crate) struct Facts {
    sources: Sources,
    inbox: Sender<Message>,
    entries: HashMap<Question, Entry>,
    last_number: u64,
    /// As the interface sees them. `None` after a change.
    view: Option<Arc<HashMap<Question, Answer>>>,
    /// After what stops them.
    jobs: Jobs,
}

impl Facts {
    pub(crate) fn new(sources: Sources, inbox: Sender<Message>) -> Self {
        Self {
            sources,
            inbox,
            entries: HashMap::new(),
            last_number: 0,
            view: None,
            jobs: Jobs::default(),
        }
    }

    pub(crate) fn view(&mut self) -> Arc<HashMap<Question, Answer>> {
        let entries = &self.entries;
        let made = self.view.get_or_insert_with(|| {
            let answers = entries.iter();
            let answers = answers.map(|(question, entry)| {
                let answer = Arc::clone(&entry.answer);
                (question.clone(), answer)
            });
            Arc::new(answers.collect())
        });
        Arc::clone(made)
    }

    pub(crate) fn ask(&mut self, question: &Question, known: impl Fn(&TrackId) -> Known) {
        if self.entries.contains_key(question) || self.entries.len() >= MOST {
            return;
        }
        let entry = Entry {
            answer: Arc::new(Loadable::Loading),
            work: None,
            again: false,
        };
        self.entries.insert(question.clone(), entry);
        self.view = None;
        self.work(question, &known);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn unask(&mut self, question: &Question) {
        self.entries.remove(question);
        self.view = None;
    }

    /// The libraries of the catalogue are in this directory now.
    pub(crate) fn renewed(&mut self, libraries: PathBuf) {
        self.sources.libraries.renewed = Some(libraries);
    }

    /// Answers anew what may be different now. The old answers stay until then.
    pub(crate) fn changed(
        &mut self,
        is_changed: impl Fn(&Question) -> bool,
        known: impl Fn(&TrackId) -> Known,
    ) {
        let mut work = Vec::new();
        for (question, entry) in &mut self.entries {
            if !is_changed(question) {
                continue;
            }
            // What is under way may have read the library before the change.
            if entry.work.is_some() {
                entry.again = true;
            } else {
                work.push(question.clone());
            }
        }
        for question in work {
            self.work(&question, &known);
        }
    }

    fn work(&mut self, question: &Question, known: &impl Fn(&TrackId) -> Known) {
        self.last_number += 1;
        let number = self.last_number;
        let known = match question {
            Question::Details(id) | Question::Words(id) => known(id),
            _ => Known::default(),
        };
        let (stop, cancel) = (Stop::new(), Cancel::new());
        let (stops, cancels) = (stop.on_drop(), cancel.on_drop());
        let (sources, inbox, asked) = (self.sources.clone(), self.inbox.clone(), question.clone());
        let started = self.jobs.start(move || {
            let answer = answer(&asked, &sources, known, &stop, &cancel);
            let _ = inbox.send(Message::Fact(number, Box::new(answer)));
        });
        let Some(entry) = self.entries.get_mut(question) else {
            return;
        };
        match started {
            Ok(()) => entry.work = Some((number, stops, cancels)),
            Err(error) => {
                entry.answer = Arc::new(Loadable::Failed(Problem::Other(error.to_string().into())));
                self.view = None;
            }
        }
    }

    pub(crate) fn arrived(
        &mut self,
        number: u64,
        answer: Result<Fact, Problem>,
        known: impl Fn(&TrackId) -> Known,
    ) {
        let is_for = |entry: &Entry| entry.work.as_ref().is_some_and(|(at, ..)| *at == number);
        let mut entries = self.entries.iter_mut();
        let Some((question, entry)) = entries.find(|(_, entry)| is_for(entry)) else {
            return;
        };
        entry.work = None;
        let answer = match answer {
            Ok(fact) => Loadable::Ready(fact),
            Err(problem) => Loadable::Failed(problem),
        };
        if *entry.answer != answer {
            entry.answer = Arc::new(answer);
            self.view = None;
        }
        if std::mem::take(&mut entry.again) {
            let question = question.clone();
            self.work(&question, &known);
        }
    }
}

fn answer(
    question: &Question,
    from: &Sources,
    known: Known,
    stop: &Stop,
    cancel: &Cancel,
) -> Result<Fact, Problem> {
    let said = |error: StoreError| Problem::Other(error.to_string().into());
    let store = &from.store;
    Ok(match question {
        Question::Statistics(span) => Fact::Statistics(store.statistics(*span).map_err(said)?),
        Question::Calendar => Fact::Calendar(store.calendar().map_err(said)?),
        Question::Versions(id) => Fact::Versions(store.versions(id).map_err(said)?.into()),
        Question::Untidy(id) => Fact::Untidy(untidy(id, store, stop).map_err(said)?.into()),
        Question::Details(id) => {
            let mut details = details(id, store, known, stop)?;
            // Without an answer the line is left out. A server that is away is not waited for.
            if from.server.owns(&details.track) {
                let theirs = from.server.rating(&details.track, cancel).ok().flatten();
                details.rating = theirs.or(details.rating);
            }
            Fact::Details(Box::new(details))
        }
        Question::Table => Fact::Table(Arc::new(store.table().map_err(said)?)),
        Question::Words(_) => {
            let found = known.track.map(|track| from.lrclib.others(&track, cancel));
            let found = found
                .unwrap_or(Ok(Vec::new()))
                .map_err(|error| match error {
                    sung_net::Error::Offline(_) => Problem::Offline,
                    other => Problem::Other(other.to_string().into()),
                })?;
            Fact::Words(found.into())
        }
        Question::Storage => {
            let (songs, song_count) = from.songs.used();
            let pictures = from.pictures.used().0 + from.films.used().0;
            Fact::Storage(Storage {
                songs,
                song_count,
                pictures,
            })
        }
        Question::Needs => {
            let missing = needs::missing(needs::PROGRAMS, &from.libraries, stop);
            Fact::Needs(missing.into())
        }
    })
}

/// Rows of a playlist that are there twice or whose file is gone.
fn untidy(id: &CollectionId, store: &Store, stop: &Stop) -> Result<Vec<Untidy>, StoreError> {
    let Some(PageBody::Playlist(list)) = store.collection(id)? else {
        return Ok(Vec::new());
    };
    let mut seen = HashSet::new();
    let mut untidy = Vec::new();
    for (index, track) in list.tracks.iter().enumerate() {
        if stop.is_stopped() {
            break;
        }
        let is_gone = track.source == Source::Local && !Path::new(&*track.remote).exists();
        let fault = if !seen.insert(&track.id) {
            Fault::Twice
        } else if is_gone {
            Fault::Gone
        } else {
            continue;
        };
        untidy.push(Untidy {
            index,
            track: Arc::clone(track),
            fault,
        });
    }
    Ok(untidy)
}

fn details(id: &TrackId, store: &Store, known: Known, stop: &Stop) -> Result<Details, Problem> {
    let kept = store
        .about(id)
        .map_err(|error| Problem::Other(error.to_string().into()))?;
    let (track, tags, loudness, plays, last_played) = match kept {
        Some(kept) => (
            // The one on screen may know more than the one in the library.
            known.track.unwrap_or(kept.track),
            kept.tags,
            kept.loudness,
            kept.plays,
            kept.last_played,
        ),
        None => (
            known.track.ok_or(Problem::Unavailable)?,
            sung_model::Tags::default(),
            None,
            0,
            None,
        ),
    };
    let own = (track.source == Source::Local).then(|| PathBuf::from(&*track.remote));
    let file = own.as_ref().or(known.kept.as_ref());
    let size = file.and_then(|file| std::fs::metadata(file).ok());
    // A file that cannot be asked leaves its lines out; that it does not play is said elsewhere.
    let about = file.and_then(|file| About::read(file, stop).ok());
    // The copy of a song from the catalogue has no tags of its own worth reading.
    let read = about
        .as_ref()
        .filter(|_| own.is_some())
        .map(sung_files::tags);
    Ok(Details {
        track,
        tags: read.unwrap_or(tags),
        sound: about.as_ref().map_or_default(sung_files::sound),
        file: own.map(Into::into),
        size: size.map(|about| about.len()),
        loudness: loudness.map(|measured| measured.integrated),
        trim: known.trim,
        plays,
        rating: known.stars,
        last_played,
    })
}
