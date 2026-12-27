//! Following artists and podcasts: a look at each of them now and then, and what is new since the
//! last one.
//!
//! The catalogue is asked for one page at a time and rarely, because nobody waits for the answer.
//! It is not told who asks or that somebody follows anything: it is the same question as for a page
//! that is opened. While nobody is followed nothing here ever wakes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sung_catalog::{Catalog, Error, Ticket};
use sung_model::{
    Artist, Collection, CollectionId, CollectionKind, Follows as View, Listened, Playlist, Track,
    TrackId,
};
use sung_store::{Followed, News, SavedFollows, Store};

use crate::core::Message;
use crate::kept::Kept;

/// The most that are followed.
pub(crate) const MOST: usize = 100;
/// How long after a look the next one is due: at most twice a day.
const EVERY: u64 = 12 * 60 * 60;
/// Between two questions.
const APART: Duration = Duration::from_secs(20);
/// The start of the program is busy enough.
const FIRST: Duration = Duration::from_secs(45);
/// The next try after there was no network.
const OFFLINE: Duration = Duration::from_mins(30);
/// How long something stays new.
const FRESH: u64 = 30 * DAY;
const DAY: u64 = 24 * 60 * 60;
/// What had come before somebody followed a podcast is new if it is no older than this.
const RECENT: u64 = 7 * DAY;
/// The most news of one, and the most ids that are known of it.
const NEWS: usize = 10;
const KNOWN: usize = 200;
/// The most recordings of which it is remembered that they were heard.
const HEARD: usize = 1000;
/// Seconds in a year, for telling this year from the last.
const YEAR: u64 = 31_556_952;

/// What a look at one of them has found, the newest first as far as the catalogue knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    Albums(Vec<Collection>),
    /// With when each came, in the catalogue's words.
    Episodes(Vec<(Arc<Track>, Arc<str>)>),
}

impl Seen {
    fn artist(artist: &Artist) -> Self {
        let groups = artist.shelves.iter().flat_map(|shelf| shelf.items.iter());
        let albums = groups.filter(|group| group.id.kind == CollectionKind::Album);
        Self::Albums(albums.cloned().collect())
    }

    fn show(list: &Playlist) -> Self {
        let notes = list.show.iter().flat_map(|show| &*show.notes);
        let rows = list.tracks.iter().cloned();
        let rows = rows.zip(notes.map(|note| Arc::clone(&note.when)));
        Self::Episodes(rows.collect())
    }
}

/// How many seconds ago "5h ago" or "3d ago" is. `None` for a date, which is older than a week.
fn ago(words: &str) -> Option<u64> {
    let words = words.strip_suffix(" ago")?;
    let end = words.find(|c: char| !c.is_ascii_digit())?;
    let (number, unit) = words.split_at(end);
    let of = match unit.trim() {
        "s" => 1,
        "m" => 60,
        "h" => 60 * 60,
        "d" => DAY,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(of)
}

/// Whether an album may be new by the year at the end of its line. The site turns the order of a
/// page now and then, and an old album that comes into sight for the first time is no news.
fn is_of_late(album: &Collection, now: u64) -> bool {
    let year = album.detail.rsplit(' ').next().unwrap_or_default();
    let year = year.parse::<u64>().ok().filter(|_| year.len() == 4);
    year.is_none_or(|year| year + 1 >= 1970 + now / YEAR)
}

/// Takes what a look found. Pure, so that every order of looks can be tried.
fn take(row: &mut Followed, seen: &Seen, now: u64) {
    // A look that failed has seen nothing, and what was there then is no news.
    let is_first = row.known.is_empty();
    row.looked = now;
    let mut found: Vec<News> = Vec::new();
    let mut ids: Vec<Arc<str>> = match seen {
        Seen::Albums(albums) => {
            for album in albums {
                if !is_first && !row.known.contains(&album.id.id) && is_of_late(album, now) {
                    found.push(News {
                        id: Arc::clone(&album.id.id),
                        shown: album.clone(),
                        at: now,
                    });
                }
            }
            albums
                .iter()
                .map(|album| Arc::clone(&album.id.id))
                .collect()
        }
        Seen::Episodes(episodes) => {
            // The newest stand first. What comes after one that is known is old, even if it was
            // not seen before: it moved up when another was taken away.
            let known = |(track, _): &(Arc<Track>, _)| row.known.contains(&track.id.0);
            let first = episodes.iter().position(known).unwrap_or(episodes.len());
            for (track, when) in episodes.iter().take(first) {
                let ago = ago(when);
                let is_new = !is_first || ago.is_some_and(|ago| ago <= RECENT);
                if is_new {
                    found.push(News {
                        id: Arc::clone(&track.id.0),
                        shown: Collection {
                            id: row.group.id.clone(),
                            title: Arc::clone(&track.title),
                            detail: Arc::clone(&row.group.title),
                            art: track.art.clone().or_else(|| row.group.art.clone()),
                        },
                        at: now.saturating_sub(ago.unwrap_or_default()),
                    });
                }
            }
            let ids = episodes.iter().map(|(track, _)| Arc::clone(&track.id.0));
            ids.collect()
        }
    };
    found.append(&mut row.news);
    // The site names some twice, on two shelves of a page.
    let mut there = HashSet::new();
    found.retain(|news| news.at + FRESH > now && there.insert(Arc::clone(&news.id)));
    found.truncate(NEWS);
    row.news = found;
    ids.append(&mut row.known);
    let mut there = HashSet::new();
    ids.retain(|id| there.insert(Arc::clone(id)));
    ids.truncate(KNOWN);
    row.known = ids;
}

/// Whom somebody follows.
pub(crate) struct Follows {
    rows: Vec<Followed>,
    heard: Kept<()>,
    catalog: Arc<Catalog>,
    inbox: Sender<Message>,
    /// The question that is out, and for whom.
    asked: Option<(u64, CollectionId, Ticket)>,
    number: u64,
    /// Before then nobody is asked.
    not_before: Instant,
    view: Arc<View>,
}

impl std::fmt::Debug for Follows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Follows").finish_non_exhaustive()
    }
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

impl Follows {
    pub(crate) fn new(saved: SavedFollows, catalog: Arc<Catalog>, inbox: Sender<Message>) -> Self {
        let mut rows = saved.rows;
        rows.truncate(MOST);
        let heard = saved.heard.into_iter().map(|id| (id, ())).collect();
        Self {
            rows,
            heard: Kept::new(heard, HEARD),
            catalog,
            inbox,
            asked: None,
            number: 0,
            not_before: Instant::now() + FIRST,
            view: Arc::default(),
        }
    }

    /// Begins or ends following one. Returns whether there is no room for it.
    pub(crate) fn follow(&mut self, group: Collection, on: bool) -> bool {
        if self
            .asked
            .as_ref()
            .is_some_and(|(_, id, _)| *id == group.id)
        {
            self.asked = None;
        }
        let at = self.rows.iter().position(|row| row.group.id == group.id);
        match (on, at) {
            (false, Some(at)) => {
                self.rows.remove(at);
            }
            (true, None) if self.rows.len() >= MOST => return true,
            (true, None) => {
                self.rows.push(Followed {
                    group,
                    looked: 0,
                    known: Vec::new(),
                    news: Vec::new(),
                });
                // Somebody is there and online, and may look for it on Home next.
                self.not_before = self.not_before.min(Instant::now() + Duration::from_secs(1));
            }
            _ => {}
        }
        false
    }

    pub(crate) fn count(&self) -> usize {
        self.rows.len()
    }

    /// Remembers that a recording was heard to its end. Returns whether that is new.
    pub(crate) fn heard(&mut self, id: &TrackId) -> bool {
        self.heard.get(id).is_none() && self.heard.put(id, Some(()))
    }

    /// The one to look at next, and in how many seconds it is due.
    fn next(&self, now: u64) -> Option<(usize, u64)> {
        // A clock that was set back would hold everything up for as long.
        let looked = |row: &Followed| if row.looked > now { 0 } else { row.looked };
        let rows = self.rows.iter().enumerate();
        let (at, row) = rows.min_by_key(|(_, row)| looked(row))?;
        Some((at, (looked(row) + EVERY).saturating_sub(now)))
    }

    /// When there is something to do here, if ever.
    pub(crate) fn wake_at(&self) -> Option<Instant> {
        if self.asked.is_some() {
            return None;
        }
        let (_, due) = self.next(now())?;
        Some(
            self.not_before
                .max(Instant::now() + Duration::from_secs(due)),
        )
    }

    /// Asks if it is time.
    pub(crate) fn tend(&mut self) {
        if self.asked.is_some() || Instant::now() < self.not_before {
            return;
        }
        let Some((at, 0)) = self.next(now()) else {
            return;
        };
        let Some(id) = self.rows.get(at).map(|row| row.group.id.clone()) else {
            return;
        };
        self.number += 1;
        let number = self.number;
        self.not_before = Instant::now() + APART;
        let inbox = self.inbox.clone();
        let send = move |answer: Result<Seen, Error>| {
            let _ = inbox.send(Message::Followed(number, answer));
        };
        let ticket = if id.kind == CollectionKind::Artist {
            // The first part has the albums. Taking it withdraws the question for the second.
            self.catalog.artist(&id.id, move |answer| {
                send(answer.map(|part| Seen::artist(&part.what)));
            })
        } else {
            self.catalog.playlist(&id.id, None, move |answer| {
                send(answer.map(|part| Seen::show(&part.what)));
            })
        };
        self.asked = Some((number, id, ticket));
    }

    /// Takes an answer. Returns whether there is something to save.
    pub(crate) fn arrived(&mut self, number: u64, answer: Result<Seen, Error>) -> bool {
        let Some((_, id, _)) = self.asked.take_if(|(asked, ..)| *asked == number) else {
            return false;
        };
        let Some(row) = self.rows.iter_mut().find(|row| row.group.id == id) else {
            return false;
        };
        match answer {
            Ok(seen) => take(row, &seen, now()),
            Err(Error::Offline) => {
                self.not_before = Instant::now() + OFFLINE;
                return false;
            }
            // Asking again at once would only be told the same.
            Err(_) => row.looked = now(),
        }
        true
    }

    /// All of it, to be saved.
    pub(crate) fn saved(&self) -> SavedFollows {
        SavedFollows {
            rows: self.rows.clone(),
            heard: self.heard.rows().into_iter().map(|(id, ())| id).collect(),
        }
    }

    /// Makes the view anew, with where long recordings were left.
    pub(crate) fn renew(&mut self, left: Vec<(TrackId, Duration)>) {
        let now = now();
        let mut heard: HashMap<TrackId, Listened> = self
            .heard
            .rows()
            .into_iter()
            .map(|(id, ())| (id, Listened::Whole))
            .collect();
        // One that is heard again goes on where it was left.
        heard.extend(left.into_iter().map(|(id, at)| (id, Listened::Until(at))));
        let mut releases: Vec<&News> = Vec::new();
        let mut episodes: Vec<&News> = Vec::new();
        for row in &self.rows {
            let mut fresh = row.news.iter().filter(|news| news.at + FRESH > now);
            if row.group.id.is_show() {
                let is_heard = |news: &&News| {
                    heard.get(&TrackId(Arc::clone(&news.id))) == Some(&Listened::Whole)
                };
                // One card for each, for the first of them that is still to be heard.
                episodes.extend(fresh.find(|news| !is_heard(news)));
            } else {
                releases.extend(fresh);
            }
        }
        let shown = |mut news: Vec<&News>| -> Arc<[Collection]> {
            news.sort_by_key(|news| std::cmp::Reverse(news.at));
            let mut there: Vec<Collection> = Vec::with_capacity(news.len());
            for news in news {
                // An album of two artists who are both followed is one album.
                if there.iter().all(|other| other.id != news.shown.id) {
                    there.push(news.shown.clone());
                }
            }
            there.into()
        };
        let view = View {
            groups: self
                .rows
                .iter()
                .rev()
                .map(|row| row.group.clone())
                .collect(),
            episodes: shown(episodes),
            releases: shown(releases),
            heard: Arc::new(heard),
        };
        if *self.view != view {
            self.view = Arc::new(view);
        }
    }

    pub(crate) fn view(&self) -> &Arc<View> {
        &self.view
    }

    pub(crate) fn save(&self, store: &Store) {
        store.save_follows(&self.saved());
    }
}

#[cfg(test)]
#[path = "follows/tests.rs"]
mod tests;
