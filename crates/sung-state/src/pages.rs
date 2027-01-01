//! The pages that are open, on their way, or were just closed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};

use sung_catalog::{Catalog, Error, Part, Ticket};
use sung_cider::Connection;
use sung_model::{
    Collection, CollectionId, CollectionKind, Explored, Library, Loadable, More, Page, PageBody,
    PageRequest, Playlist, Problem, SearchResults, Shelf, Show, Source, Tags, Target, Track,
    TrackId,
};
use sung_net::{Cancel, CancelOnDrop};
use sung_server::Trouble;
use sung_store::{SavedExplored, SavedHome, Songs, Store};

use crate::core::Message;
use crate::jobs::Jobs;
use crate::own::Own;
use crate::queue::Renewed;

mod exploring;

/// How many closed pages stay, so that Back shows them at once.
const KEPT: usize = 12;
/// Home changes over the day. An older one is shown and fetched again behind it.
pub(crate) const HOME_AGE: Duration = Duration::from_mins(30);

/// The most rows of one page. Nobody scrolls that far, and they are all kept.
const ROWS: usize = 5_000;
/// How long a list that could not go on is left alone, however often it is asked to.
const REST: Duration = Duration::from_secs(5);

/// Home as it was is shown at the start, unless that is this long ago.
const HOME_LASTS: Duration = Duration::from_hours(14 * 24);
/// The most of it that is kept on the disk. The site sends up to 20 shelves of 10 to 20 groups.
const SHELVES: usize = 32;
const GROUPS: usize = 50;

/// The answer to a request for a page.
pub(crate) type Answer = Result<Found, Problem>;

/// A page, or the rows that follow in one.
#[derive(Debug)]
pub(crate) struct Found {
    pub(crate) body: PageBody,
    /// Where it goes on, for whoever answered.
    pub(crate) next: Option<Arc<str>>,
    /// Whether nothing else follows. A part that is not the last is followed by one with all of it
    /// and more.
    pub(crate) is_last: bool,
}

impl Found {
    /// An answer in one piece.
    pub(crate) fn whole(body: PageBody, next: Option<Arc<str>>) -> Self {
        Self {
            body,
            next,
            is_last: true,
        }
    }
}

/// A question under way. Dropping it withdraws it.
#[derive(Debug)]
pub(crate) enum Asked {
    Catalog { _ticket: Ticket },
    Afar { _cancel: CancelOnDrop },
}

#[derive(Debug)]
struct Entry {
    page: Page,
    open: bool,
    /// The number of the question and the question, while one is under way.
    asked: Option<(u64, Option<Asked>)>,
    /// When it was fetched. `None` for one out of an earlier run of the program.
    arrived: Option<Instant>,
    /// Where it goes on.
    next: Option<Arc<str>>,
    /// The question is about the rows that follow.
    goes_on: bool,
    /// What is on the page is a part of the answer that is still coming.
    grows: bool,
    /// When the rows that follow could not be had.
    stuck: Option<Instant>,
}

#[derive(Debug)]
pub(crate) struct Pages {
    catalog: Arc<Catalog>,
    cider: Connection,
    server: sung_server::Connection,
    /// Which kind of server there is, and the part of its music to show.
    shown: Option<(Source, Option<Arc<str>>)>,
    /// Answers about the person's files, on a thread of its own.
    files: Arc<Store>,
    inbox: Sender<Message>,
    entries: HashMap<PageRequest, Entry>,
    /// The closed ones, the latest last.
    closed: VecDeque<PageRequest>,
    last_number: u64,
    home_age: Duration,
    /// When the site last named all of Home.
    home_whole: SystemTime,
    /// What there was to discover, once somebody looked.
    explored: Option<SavedExplored>,
    library: Arc<Library>,
    own: Own,
    /// The open ones as the interface sees them. `None` after a change.
    view: Option<Arc<HashMap<PageRequest, Page>>>,
    /// After what cancels them.
    jobs: Jobs,
}

impl Pages {
    pub(crate) fn new(
        catalog: Arc<Catalog>,
        cider: Connection,
        server: sung_server::Connection,
        files: Arc<Store>,
        inbox: Sender<Message>,
        home_age: Duration,
    ) -> Self {
        Self {
            catalog,
            cider,
            server,
            shown: None,
            files,
            inbox,
            entries: HashMap::new(),
            closed: VecDeque::new(),
            last_number: 0,
            home_age,
            home_whole: SystemTime::now(),
            explored: None,
            library: Arc::default(),
            own: Own::default(),
            view: None,
            jobs: Jobs::default(),
        }
    }

    /// Takes over the library as it was read. Before any page is opened.
    pub(crate) fn begin(&mut self, library: Arc<Library>, songs: Songs) {
        self.library = library;
        self.own = Own::new(songs);
    }

    /// Shows Home as it was the last time. It is fetched again as soon as somebody opens it.
    pub(crate) fn remember_home(&mut self, home: SavedHome, is_open: bool) {
        // `None` is a moment no clock knows, out of a damaged file.
        let at = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(home.at));
        // A clock that was turned back since makes it no older.
        let is_old = at.is_none_or(|at| at.elapsed().is_ok_and(|age| age > HOME_LASTS));
        if is_old || home.shelves.is_empty() {
            return;
        }
        self.home_whole = at.unwrap_or_else(SystemTime::now);
        let body = PageBody::Home(home.shelves);
        let entry = Entry {
            page: Arc::new(Loadable::Ready(body)),
            open: is_open,
            asked: None,
            arrived: None,
            next: None,
            goes_on: false,
            grows: false,
            stuck: None,
        };
        self.entries.insert(PageRequest::Home, entry);
        if !is_open {
            self.closed.push_back(PageRequest::Home);
        }
        self.view = None;
    }

    /// Says which kind of server there is from now on, and which part of its music to show.
    pub(crate) fn show_server(&mut self, shown: Option<(Source, Option<Arc<str>>)>) {
        self.shown = shown;
    }

    /// Every song of the library.
    pub(crate) fn songs(&self) -> Songs {
        self.own.songs()
    }

    /// A song by its id, if it is in the library or on a page.
    pub(crate) fn song(&self, id: &str) -> Option<Arc<Track>> {
        let pages = self
            .entries
            .values()
            .filter_map(|entry| match &*entry.page {
                Loadable::Ready(body) => Some(rows(body)),
                _ => None,
            });
        let mut all = self.own.song(id).into_iter().chain(pages.flatten());
        all.find(|track| *track.id.0 == *id).cloned()
    }

    /// The song of the library that is the best match for some words.
    pub(crate) fn first_own(&mut self, words: &str) -> Option<Arc<Track>> {
        match self.own.find(words, &self.library) {
            Loadable::Ready(PageBody::Search(found)) => found.tracks.first().cloned(),
            _ => None,
        }
    }

    /// Asks for a song by its id. [`Message::Song`] follows with the number.
    pub(crate) fn ask_song(&mut self, id: &str) -> (u64, Ticket) {
        self.last_number += 1;
        let (number, inbox) = (self.last_number, self.inbox.clone());
        let ticket = self.catalog.song(id, move |answer| {
            let _ = inbox.send(Message::Song(number, answer));
        });
        (number, ticket)
    }

    /// The open pages.
    pub(crate) fn view(&mut self) -> Arc<HashMap<PageRequest, Page>> {
        let entries = &self.entries;
        let made = self.view.get_or_insert_with(|| {
            let open = entries.iter().filter(|(_, entry)| entry.open);
            Arc::new(
                open.map(|(request, entry)| (request.clone(), Arc::clone(&entry.page)))
                    .collect(),
            )
        });
        Arc::clone(made)
    }

    pub(crate) fn open(&mut self, request: PageRequest, store: &Store) {
        self.view = None;
        if let Some(words) = words(&request) {
            // Nobody waits for the words from before the last letter.
            self.entries.retain(|other, entry| {
                self::words(other).is_none_or(|other| other == words)
                    || !matches!(*entry.page, Loadable::Loading)
            });
        }
        self.closed.retain(|closed| *closed != request);
        self.revive(&request, store);
        let fresh = match self.entries.get_mut(&request) {
            Some(entry) => {
                entry.open = true;
                match &*entry.page {
                    Loadable::Loading => entry.asked.is_some(),
                    Loadable::Ready(_) => {
                        // How long those stay as they are that change by themselves.
                        let lasts = match request {
                            PageRequest::Home | PageRequest::Browse { .. } => Some(self.home_age),
                            PageRequest::Explore(_) => Some(exploring::AGE),
                            _ => None,
                        };
                        let is_new = |age| entry.arrived.is_some_and(|at| at.elapsed() < age);
                        lasts.is_none_or(is_new)
                    }
                    Loadable::Failed(_) => false,
                }
            }
            None => false,
        };
        if !fresh {
            self.load(request, store);
        }
    }

    /// Makes ready for a search of the catalogue.
    pub(crate) fn expect_search(&self) {
        self.catalog.expect_search();
    }

    pub(crate) fn retry(&mut self, request: PageRequest, store: &Store) {
        if self.entries.get(&request).is_some_and(|entry| entry.open) {
            self.view = None;
            self.load(request, store);
        }
    }

    pub(crate) fn close(&mut self, request: &PageRequest) {
        let Some(entry) = self.entries.get_mut(request) else {
            return;
        };
        self.view = None;
        entry.open = false;
        let is_short = std::mem::take(&mut entry.grows) && {
            // The rest is of no use to anybody now.
            entry.asked = None;
            entry.is_short()
        };
        // What is found in the library is found again in a moment.
        let is_own = matches!(request, PageRequest::Own { .. });
        if matches!(*entry.page, Loadable::Ready(_))
            && !is_short
            && !is_own
            && !fills_itself(request)
        {
            self.closed.push_back(request.clone());
        } else {
            self.entries.remove(request);
        }
        if self.closed.len() > KEPT
            && let Some(oldest) = self.closed.pop_front()
        {
            self.entries.remove(&oldest);
        }
    }

    /// Fetches a page that is open.
    fn load(&mut self, request: PageRequest, store: &Store) {
        let page = match &request {
            PageRequest::Own { query } => Some(self.own.find(query, &self.library)),
            _ => from_library(&request, store),
        };
        let (page, asked) = match page {
            Some(page) => (page, None),
            None => (Loadable::Loading, Some(self.ask(&request, None))),
        };
        match self.entries.get_mut(&request) {
            // What is there stays until there is something newer.
            Some(entry) if asked.is_some() && matches!(*entry.page, Loadable::Ready(_)) => {
                entry.asked = asked;
                entry.goes_on = false;
            }
            _ => {
                let entry = Entry {
                    page: Arc::new(page),
                    open: true,
                    asked,
                    arrived: Some(Instant::now()),
                    next: None,
                    goes_on: false,
                    grows: false,
                    stuck: None,
                };
                self.entries.insert(request, entry);
            }
        }
    }

    /// Asks for the rows that follow in a page, if there are some and nobody has yet.
    pub(crate) fn more(&mut self, request: &PageRequest) {
        let Some(entry) = self.entries.get(request) else {
            return;
        };
        let rests = entry.stuck.is_some_and(|at| at.elapsed() < REST);
        let next = entry.next.clone();
        let Some(next) = next.filter(|_| entry.open && entry.asked.is_none() && !rests) else {
            return;
        };
        let asked = self.ask(request, Some(next));
        if let Some(entry) = self.entries.get_mut(request) {
            entry.asked = Some(asked);
            entry.goes_on = true;
            entry.set_more(More::Coming);
            self.view = None;
        }
    }

    /// Fetches the pages of a source anew that are open and failed, because it is there now.
    pub(crate) fn source_came(&mut self, source: Source, store: &Store) {
        for (request, is_open) in self.of(source) {
            let failed = |entry: &Entry| matches!(*entry.page, Loadable::Failed(_));
            if is_open && self.entries.get(&request).is_some_and(failed) {
                self.view = None;
                self.load(request, store);
            }
        }
    }

    /// Forgets the pages of a source, because it is another one now or none.
    pub(crate) fn source_went(&mut self, source: Source, store: &Store) {
        for (request, is_open) in self.of(source) {
            self.entries.remove(&request);
            self.closed.retain(|closed| *closed != request);
            if is_open {
                self.load(request, store);
            }
        }
        self.view = None;
    }

    /// Fetches these pages of a source anew, because something in them changed.
    pub(crate) fn anew(
        &mut self,
        source: Source,
        is_changed: impl Fn(&PageRequest) -> bool,
        store: &Store,
    ) {
        for (request, is_open) in self.of(source) {
            if !is_changed(&request) {
                continue;
            }
            if is_open {
                self.view = None;
                self.load(request, store);
            } else {
                self.entries.remove(&request);
                self.closed.retain(|closed| *closed != request);
            }
        }
    }

    /// Forgets a group that is gone. If it is open the page says so.
    pub(crate) fn is_gone(&mut self, id: &CollectionId) {
        if let Some(entry) = self.entries.get_mut(&PageRequest::Collection(id.clone())) {
            entry.page = Arc::new(Loadable::Failed(Problem::Unavailable));
            entry.asked = None;
            entry.next = None;
            self.view = None;
        }
    }

    /// The pages of a source, and which are open.
    fn of(&self, source: Source) -> Vec<(PageRequest, bool)> {
        let ours = self
            .entries
            .iter()
            .filter(|(request, _)| self::source(request) == source);
        ours.map(|(request, entry)| (request.clone(), entry.open))
            .collect()
    }

    /// Asks for a page, or for the rows of it from `next` on. [`Message::Page`] follows with the
    /// number.
    pub(crate) fn ask(
        &mut self,
        request: &PageRequest,
        next: Option<Arc<str>>,
    ) -> (u64, Option<Asked>) {
        self.last_number += 1;
        let number = self.last_number;
        match source(request) {
            Source::AppleMusic => return (number, self.ask_cider(number, request.clone(), next)),
            Source::YouTube => {}
            Source::Local => {
                self.ask_files(number, request.clone());
                return (number, None);
            }
            Source::Subsonic | Source::Jellyfin => {
                return (number, self.ask_server(number, request.clone(), next));
            }
        }
        let (catalog, inbox) = (&self.catalog, self.inbox.clone());
        let after = next.as_deref();
        let ticket = match request {
            PageRequest::Home => catalog.home(reply(inbox, number, |shelves: Vec<Shelf>| {
                PageBody::Home(shelves.into())
            })),
            PageRequest::Search { query, filter } | PageRequest::Find { query, filter, .. } => {
                let done = reply_with(inbox, number, PageBody::Search);
                catalog.search(query, *filter, after, done)
            }
            PageRequest::Explore(what) => self.ask_explore(number, what.clone()),
            PageRequest::Browse { .. } | PageRequest::Own { .. } => {
                let _ = inbox.send(Message::Page(number, Err(Problem::Unavailable)));
                return (number, None);
            }
            PageRequest::Collection(CollectionId { kind, id }) => match kind {
                CollectionKind::Album => catalog.album(id, reply(inbox, number, PageBody::Album)),
                CollectionKind::Artist => {
                    catalog.artist(id, reply_with(inbox, number, PageBody::Artist))
                }
                // The other two are kept here and never asked for.
                CollectionKind::OnlinePlaylist
                | CollectionKind::Playlist
                | CollectionKind::Liked => {
                    let done = reply_with(inbox, number, PageBody::Playlist);
                    catalog.playlist(id, after, done)
                }
            },
        };
        (number, Some(Asked::Catalog { _ticket: ticket }))
    }

    fn ask_files(&mut self, number: u64, request: PageRequest) {
        let (store, inbox) = (Arc::clone(&self.files), self.inbox.clone());
        let started = self.jobs.start(move || {
            let found = match &request {
                PageRequest::Browse { view, .. } => store.browse_files(*view),
                PageRequest::Find { query, filter, .. } => {
                    store.find_files(query, *filter).map(Some)
                }
                _ => Ok(None),
            };
            let answer = match found {
                Ok(Some(found)) => Ok(Found::whole(PageBody::Search(found), None)),
                Ok(None) => Err(Problem::Unavailable),
                Err(error) => Err(Problem::Other(error.to_string().into())),
            };
            let _ = inbox.send(Message::Page(number, answer));
        });
        if let Err(error) = started {
            let gone = Err(Problem::Other(error.to_string().into()));
            let _ = self.inbox.send(Message::Page(number, gone));
        }
    }

    fn ask_cider(
        &mut self,
        number: u64,
        request: PageRequest,
        next: Option<Arc<str>>,
    ) -> Option<Asked> {
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (cider, inbox) = (self.cider.clone(), self.inbox.clone());
        let started = self.jobs.start(move || {
            let answer = sung_cider::page(&cider, &request, next.as_deref(), &cancel);
            let answer = answer.map_err(Problem::from);
            let answer = answer.map(|answer| Found::whole(answer.body, answer.next));
            let _ = inbox.send(Message::Page(number, answer));
        });
        self.is_asked(number, started, guard)
    }

    fn ask_server(
        &mut self,
        number: u64,
        request: PageRequest,
        next: Option<Arc<str>>,
    ) -> Option<Asked> {
        let shown = self.shown.clone();
        let shown = shown.filter(|(source, _)| *source == self::source(&request));
        let Some((_, folder)) = shown else {
            let _ = self
                .inbox
                .send(Message::Page(number, Err(Trouble::Elsewhere.into())));
            return None;
        };
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (server, inbox) = (self.server.clone(), self.inbox.clone());
        let started = self.jobs.start(move || {
            let answer = server.page(&request, next.as_deref(), folder.as_deref(), &cancel);
            let answer = answer.map_err(Problem::from);
            let answer = answer.map(|answer| Found::whole(answer.body, answer.next));
            let _ = inbox.send(Message::Page(number, answer));
        });
        self.is_asked(number, started, guard)
    }

    /// What to keep of a question that was given to a thread, if there is one for it.
    fn is_asked(
        &self,
        number: u64,
        started: std::io::Result<()>,
        guard: CancelOnDrop,
    ) -> Option<Asked> {
        if let Err(error) = started {
            let gone = Err(Problem::Other(error.to_string().into()));
            let _ = self.inbox.send(Message::Page(number, gone));
            return None;
        }
        Some(Asked::Afar { _cancel: guard })
    }

    /// Fills up an answer for Home with the shelves it had before, if it names less than half as
    /// many. The site has moments in which it sends one shelf where it sends seven before and after
    /// that, and the next start would open on an empty page.
    pub(crate) fn filled(&mut self, mut found: Found) -> Found {
        let PageBody::Home(new) = &mut found.body else {
            return found;
        };
        let before = self
            .entries
            .get(&PageRequest::Home)
            .map(|entry| &*entry.page);
        if let Some(Loadable::Ready(PageBody::Home(old))) = before
            && !new.is_empty()
            && new.len() * 2 < old.len()
        {
            let is_new = |shelf: &&Shelf| new.iter().all(|one| one.title != shelf.title);
            let filled = new.iter().chain(old.iter().filter(is_new));
            *new = filled.take(old.len()).cloned().collect();
        } else {
            self.home_whole = SystemTime::now();
        }
        found
    }

    /// Home as it is kept for the next start. `None` if this is another page or there is nothing on
    /// it.
    pub(crate) fn kept_home(&self, body: &PageBody) -> Option<SavedHome> {
        let PageBody::Home(shelves) = body else {
            return None;
        };
        // One that was filled up is as old as what filled it, or that would never go.
        let at = self.home_whole.duration_since(SystemTime::UNIX_EPOCH);
        let shelves = shelves.iter().take(SHELVES).map(|shelf| Shelf {
            title: Arc::clone(&shelf.title),
            items: shelf.items.iter().take(GROUPS).cloned().collect(),
        });
        Some(SavedHome {
            at: at.ok()?.as_secs(),
            shelves: shelves.collect(),
        })
        .filter(|home| !home.shelves.is_empty())
    }

    /// Takes an answer. Returns why a list does not go on, which the page itself does not show.
    pub(crate) fn arrived(&mut self, number: u64, answer: Answer) -> Option<Problem> {
        let waiting = |entry: &Entry| {
            entry
                .asked
                .as_ref()
                .is_some_and(|(asked, _)| *asked == number)
        };
        // Nobody waits for one that was withdrawn, which may say just that.
        let request = self
            .entries
            .iter()
            .find(|(_, entry)| waiting(entry))
            .map(|(request, _)| request.clone())?;
        let entry = self.entries.get_mut(&request)?;
        let is_last = answer.as_ref().map_or(true, |found| found.is_last);
        if is_last {
            entry.asked = None;
        }
        if let (Ok(found), Loadable::Ready(before)) = (&answer, &*entry.page)
            && !entry.goes_on
        {
            if found.body == *before {
                // Asked again, and it is as it was. Nobody has to draw it again.
                entry.grows &= !is_last;
                entry.arrived = Some(Instant::now());
                return None;
            }
            if !is_last && !entry.grows {
                // The page that is there is whole, and stays until the new one is.
                return None;
            }
        }
        self.view = None;
        if std::mem::take(&mut entry.goes_on) {
            let fetch_more = match answer {
                Ok(found) => {
                    entry.append(&found);
                    matches!(&*entry.page, Loadable::Ready(body) if eager_playlist(&request, body))
                        && entry.next.is_some()
                }
                Err(problem) => {
                    entry.stuck = Some(Instant::now());
                    entry.set_more(More::There);
                    return Some(problem);
                }
            };
            if fetch_more {
                entry.asked = None;
                self.more(&request);
            }
            return None;
        }
        let mut fetch_more = false;
        match answer {
            // An older one is better than none. Whoever opens it next has it asked for again.
            Err(_) if matches!(*entry.page, Loadable::Ready(_)) && !entry.grows => {}
            // The site has moments in which it names no music at all for Home. That is no news.
            Ok(Found {
                body: PageBody::Home(shelves),
                ..
            }) if shelves.is_empty() && matches!(*entry.page, Loadable::Ready(_)) => {}
            Ok(found) => {
                entry.arrived = Some(Instant::now());
                entry.next = found.next;
                entry.grows = !is_last;
                fetch_more = eager_playlist(&request, &found.body) && entry.next.is_some();
                entry.page = Arc::new(Loadable::Ready(found.body));
            }
            Err(problem) => {
                entry.grows = false;
                entry.page = Arc::new(Loadable::Failed(problem));
            }
        }
        if fetch_more {
            entry.asked = None;
            self.more(&request);
        }
        None
    }

    /// Brings the pages about the person's files up to date after those changed.
    pub(crate) fn files_changed(&mut self, store: &Store) {
        for (request, is_open) in self.of(Source::Local) {
            if !is_open {
                self.entries.remove(&request);
                self.closed.retain(|closed| *closed != request);
                continue;
            }
            match from_library(&request, store) {
                Some(page) => {
                    let entry = self.entries.get_mut(&request);
                    if let Some(entry) = entry.filter(|entry| *entry.page != page) {
                        entry.page = Arc::new(page);
                        self.view = None;
                    }
                }
                None => self.load(request, store),
            }
        }
    }

    /// Describes songs as they are now, wherever they are listed.
    pub(crate) fn renew(&mut self, new: &Renewed) {
        for entry in self.entries.values_mut() {
            if let Loadable::Ready(body) = &*entry.page
                && let Some(body) = renewed(body, new)
            {
                entry.page = Arc::new(Loadable::Ready(body));
                self.view = None;
            }
        }
    }

    /// Brings the pages about the library up to date after it changed.
    pub(crate) fn library_changed(&mut self, library: Arc<Library>, songs: Songs, store: &Store) {
        if !Arc::ptr_eq(&songs, &self.own.songs()) {
            self.own.renew(songs);
        }
        let before = std::mem::replace(&mut self.library, library);
        let now = Arc::clone(&self.library);
        let changed = |request: &PageRequest| {
            let id = match request {
                PageRequest::Collection(id) => id,
                PageRequest::Own { .. } => return true,
                _ => return false,
            };
            match id.kind {
                // What is in them goes by likes, plays and more.
                CollectionKind::Playlist if fills_itself(request) => true,
                CollectionKind::Liked => !Arc::ptr_eq(&before.liked, &now.liked),
                // Its songs come with an event of their own. This is about being deleted and
                // coming back.
                CollectionKind::Playlist => !Arc::ptr_eq(&before.playlists, &now.playlists),
                CollectionKind::Album => !Arc::ptr_eq(&before.albums, &now.albums),
                CollectionKind::Artist => !Arc::ptr_eq(&before.artists, &now.artists),
                CollectionKind::OnlinePlaylist => false,
            }
        };
        for (request, entry) in &mut self.entries {
            if !changed(request) {
                continue;
            }
            let page = match request {
                PageRequest::Own { query } => Some(self.own.find(query, &self.library)),
                _ => from_library(request, store),
            };
            if let Some(page) = page.filter(|page| *entry.page != *page) {
                entry.page = Arc::new(page);
                self.view = None;
            }
        }
    }

    /// Takes the new content of a playlist.
    pub(crate) fn playlist_changed(&mut self, playlist: Playlist) {
        let request = PageRequest::Collection(playlist.summary.id.clone());
        if let Some(entry) = self.entries.get_mut(&request) {
            entry.page = Arc::new(Loadable::Ready(PageBody::Playlist(playlist)));
            self.view = None;
        }
    }

    /// The songs and the name of a group, if it is here.
    pub(crate) fn group(&self, id: &CollectionId, store: &Store) -> Option<Page> {
        let request = PageRequest::Collection(id.clone());
        match self.entries.get(&request) {
            Some(entry) if matches!(*entry.page, Loadable::Ready(_)) => {
                Some(Arc::clone(&entry.page))
            }
            _ => from_library(&request, store).map(Arc::new),
        }
    }

    /// The open group that these are the songs of.
    pub(crate) fn group_of(
        &self,
        tracks: &[Arc<Track>],
    ) -> Option<(Collection, Arc<[Arc<Track>]>)> {
        let open = self.entries.values().filter(|entry| entry.open);
        open.filter_map(|entry| match &*entry.page {
            Loadable::Ready(body) => songs(body),
            _ => None,
        })
        .find(|(_, songs)| {
            let same = |(a, b): (&Arc<Track>, &Arc<Track>)| a.id == b.id;
            songs.len() == tracks.len() && songs.iter().zip(tracks).all(same)
        })
        .map(|(summary, songs)| (summary.clone(), Arc::clone(songs)))
    }

    /// Finds the source collection when a displayed, unfiltered prefix was sent to play.
    pub(crate) fn group_of_collection(
        &self,
        id: &CollectionId,
        tracks: &[Arc<Track>],
    ) -> Option<(Collection, Arc<[Arc<Track>]>)> {
        let entry = self.entries.get(&PageRequest::Collection(id.clone()))?;
        let Loadable::Ready(body) = &*entry.page else {
            return None;
        };
        let (summary, songs) = songs(body)?;
        let same = |(a, b): (&Arc<Track>, &Arc<Track>)| a.id == b.id;
        (songs.len() >= tracks.len() && songs.iter().zip(tracks).all(same))
            .then(|| (summary.clone(), Arc::clone(songs)))
    }

    /// Where a group goes on, if only its beginning is here.
    pub(crate) fn rest_of(&self, id: &CollectionId) -> Option<Arc<str>> {
        let entry = self.entries.get(&PageRequest::Collection(id.clone()))?;
        entry.next.clone()
    }

    /// The words of an open search whose results are there, if they are not an address.
    pub(crate) fn searched(&self) -> Option<Arc<str>> {
        self.entries.iter().find_map(|(request, entry)| {
            let found = entry.open && matches!(*entry.page, Loadable::Ready(_));
            match request {
                PageRequest::Search { query, .. } | PageRequest::Find { query, .. }
                    if found && Target::read(query).is_none() =>
                {
                    Some(Arc::clone(query))
                }
                _ => None,
            }
        })
    }
}

impl Entry {
    /// Whether something is missing on a page whose answer is still coming, other than the end of
    /// long lists.
    fn is_short(&self) -> bool {
        match &*self.page {
            Loadable::Ready(PageBody::Search(found)) => found.more == More::Coming,
            _ => true,
        }
    }

    fn set_more(&mut self, more: More) {
        let body = match &*self.page {
            Loadable::Ready(PageBody::Search(results)) => PageBody::Search(SearchResults {
                more,
                ..results.clone()
            }),
            Loadable::Ready(PageBody::Playlist(playlist)) => {
                let detail = playlist_detail(&playlist.summary.detail, playlist.tracks.len(), more);
                PageBody::Playlist(Playlist {
                    summary: Collection {
                        detail,
                        ..playlist.summary.clone()
                    },
                    more,
                    ..playlist.clone()
                })
            }
            _ => return,
        };
        self.page = Arc::new(Loadable::Ready(body));
    }

    /// Puts the rows that follow behind those that are there.
    fn append(&mut self, found: &Found) {
        let (body, rows) = match (&*self.page, &found.body) {
            (Loadable::Ready(PageBody::Search(before)), PageBody::Search(new)) => {
                let results = SearchResults {
                    words: Arc::clone(&before.words),
                    top: before.top.clone(),
                    tracks: joined(&before.tracks, &new.tracks, |track| &track.id),
                    albums: joined(&before.albums, &new.albums, |group| &group.id),
                    artists: joined(&before.artists, &new.artists, |group| &group.id),
                    playlists: joined(&before.playlists, &new.playlists, |group| &group.id),
                    more: More::End,
                };
                let groups = [&results.albums, &results.artists, &results.playlists];
                let groups: usize = groups.into_iter().map(|list| list.len()).sum();
                let rows = groups + results.tracks.len();
                (PageBody::Search(results), rows)
            }
            (Loadable::Ready(PageBody::Playlist(before)), PageBody::Playlist(new)) => {
                // The same song may be there twice because somebody wants it so.
                let tracks: Arc<[_]> = before.tracks.iter().chain(&*new.tracks).cloned().collect();
                let rows = tracks.len();
                let playlist = Playlist {
                    tracks,
                    more: More::End,
                    show: before.show.as_ref().map(|show| {
                        let new = new.show.iter().flat_map(|show| &*show.notes);
                        Arc::new(Show {
                            about: Arc::clone(&show.about),
                            notes: show.notes.iter().chain(new).cloned().collect(),
                        })
                    }),
                    ..before.clone()
                };
                (PageBody::Playlist(playlist), rows)
            }
            _ => return,
        };
        self.next = found.next.clone().filter(|_| rows < ROWS);
        self.page = Arc::new(Loadable::Ready(body));
        self.set_more(if self.next.is_some() {
            More::There
        } else {
            More::End
        });
    }
}

/// Shows the number already loaded while a playlist is being continued. The total comes from
/// YouTube Music's playlist header and is retained when continuation pages are appended.
fn playlist_detail(detail: &str, loaded: usize, more: More) -> Arc<str> {
    let (author, count) = detail.rsplit_once(" · ").unwrap_or(("", detail));
    let count = count.strip_suffix(" songs").unwrap_or_default();
    let total = count.split_whitespace().last().and_then(|word| {
        let total = word.split_once('/').map_or(word, |(_, total)| total);
        total.parse::<usize>().ok()
    });
    let Some(total) = total else {
        return detail.into();
    };
    if more == More::End {
        return if author.is_empty() {
            format!("{total} songs").into()
        } else {
            format!("{author} · {total} songs").into()
        };
    }
    if author.is_empty() {
        format!("{loaded}/{total} songs").into()
    } else {
        format!("{author} · {loaded}/{total} songs").into()
    }
}

/// Whether this page is an online playlist whose continuation should be loaded eagerly.
fn eager_playlist(request: &PageRequest, body: &PageBody) -> bool {
    matches!(
        (request, body),
        (
            PageRequest::Collection(id),
            PageBody::Playlist(_)
        ) if id.kind == CollectionKind::OnlinePlaylist && !id.is_show() && !id.is_genre()
    )
}

/// Two parts of a list as one. A source that moved a row in between sends it twice.
fn joined<T: Clone, K: std::hash::Hash + Eq>(
    before: &Arc<[T]>,
    new: &[T],
    id: impl Fn(&T) -> &K,
) -> Arc<[T]> {
    if new.is_empty() {
        return Arc::clone(before);
    }
    let mut there: HashSet<&K> = before.iter().map(&id).collect();
    let new = new.iter().filter(|row| there.insert(id(row)));
    before.iter().chain(new).cloned().collect()
}

/// The same page with these songs as they are now. `None` if none of them is on it.
fn renewed(body: &PageBody, new: &Renewed) -> Option<PageBody> {
    if !rows(body).iter().any(|track| new.contains_key(&track.id)) {
        return None;
    }
    let mut body = body.clone();
    let tracks = match &mut body {
        PageBody::Search(found) => &mut found.tracks,
        PageBody::Album(album) => &mut album.tracks,
        PageBody::Playlist(list) => &mut list.tracks,
        PageBody::Artist(artist) => &mut artist.popular,
        PageBody::Home(_) | PageBody::Explored(_) => return None,
    };
    let now = tracks
        .iter()
        .map(|track| new.get(&track.id).unwrap_or(track));
    *tracks = now.cloned().collect();
    Some(body)
}

/// Whether it is a list that the library puts together itself.
fn fills_itself(request: &PageRequest) -> bool {
    matches!(request, PageRequest::Collection(id) if id.is_smart() || id.is_mix())
}

/// Whose page it is.
fn source(request: &PageRequest) -> Source {
    match request {
        PageRequest::Home
        | PageRequest::Search { .. }
        | PageRequest::Own { .. }
        | PageRequest::Explore(_) => Source::YouTube,
        PageRequest::Browse { source, .. } | PageRequest::Find { source, .. } => *source,
        PageRequest::Collection(id) => Source::of(&id.id),
    }
}

/// The words of a search.
fn words(request: &PageRequest) -> Option<&Arc<str>> {
    match request {
        PageRequest::Search { query, .. } | PageRequest::Find { query, .. } => Some(query),
        _ => None,
    }
}

/// Sends an answer to the engine as the content of a page.
fn reply<T>(
    inbox: Sender<Message>,
    number: u64,
    body: impl FnOnce(T) -> PageBody + Send + 'static,
) -> impl FnOnce(Result<T, Error>) + Send + 'static {
    move |answer| {
        let found = answer.map_err(Problem::from);
        let found = found.map(|what| Found::whole(body(what), None));
        let _ = inbox.send(Message::Page(number, found));
    }
}

/// The same for one that comes in parts or may go on.
fn reply_with<T>(
    inbox: Sender<Message>,
    number: u64,
    body: impl Fn(T) -> PageBody + Send + 'static,
) -> impl FnMut(Result<Part<T>, Error>) + Send + 'static {
    move |answer| {
        let found = answer.map_err(Problem::from).map(|part| Found {
            body: body(part.what),
            next: part.next,
            is_last: part.is_last,
        });
        let _ = inbox.send(Message::Page(number, found));
    }
}

/// What an album says about its songs beyond them.
pub(crate) fn tags(body: &PageBody) -> Vec<(TrackId, Tags)> {
    let PageBody::Album(album) = body else {
        return Vec::new();
    };
    let year = album.year.as_ref().and_then(|year| year.parse().ok());
    let artist = album.artists.first().map(|artist| Arc::clone(&artist.name));
    let songs = album.tracks.iter().enumerate().map(|(at, track)| {
        let (disc, number) = album.number(at);
        let tags = Tags {
            album_artist: artist.clone(),
            year,
            number: u16::try_from(number).ok(),
            disc,
            ..Tags::default()
        };
        (track.id.clone(), tags)
    });
    songs.collect()
}

/// The songs on a page.
pub(crate) fn rows(body: &PageBody) -> &[Arc<Track>] {
    match body {
        PageBody::Search(found) => &found.tracks,
        PageBody::Home(_) => &[],
        PageBody::Explored(page) => match page {
            Explored::Front(front) => &front.videos,
            Explored::Charts(charts) => &charts.songs,
            Explored::Songs(songs) => songs,
            Explored::Shelves(_) => &[],
        },
        PageBody::Album(_) | PageBody::Playlist(_) | PageBody::Artist(_) => {
            songs(body).map_or(&[], |(_, songs)| songs)
        }
    }
}

/// The name and the songs of a group.
pub(crate) fn songs(body: &PageBody) -> Option<(&Collection, &Arc<[Arc<Track>]>)> {
    match body {
        PageBody::Album(album) => Some((&album.summary, &album.tracks)),
        PageBody::Playlist(playlist) => Some((&playlist.summary, &playlist.tracks)),
        PageBody::Artist(artist) => Some((&artist.summary, &artist.popular)),
        PageBody::Home(_) | PageBody::Search(_) | PageBody::Explored(_) => None,
    }
}

/// A page that the library answers. `None` for one to ask the catalogue for.
fn from_library(request: &PageRequest, store: &Store) -> Option<Loadable<PageBody>> {
    let PageRequest::Collection(id) = request else {
        return None;
    };
    let ours = matches!(id.kind, CollectionKind::Playlist | CollectionKind::Liked)
        || Source::of(&id.id) == Source::Local;
    match store.collection(id) {
        Ok(Some(body)) => Some(Loadable::Ready(body)),
        Ok(None) if ours => Some(Loadable::Failed(Problem::Unavailable)),
        Ok(None) => None,
        Err(error) => Some(Loadable::Failed(Problem::Other(error.to_string().into()))),
    }
}
