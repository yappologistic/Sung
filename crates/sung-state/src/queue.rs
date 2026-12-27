//! The queue: which songs, in which order, and which one follows. Pure: no clock, no threads.
//!
//! Shuffle is an order, not a dice roll at each step. Turning it on puts the current song first
//! and the others in a random order after it, so every song plays once, going back walks the same
//! way back, and the next song is known early enough to prepare it. The order from before is kept
//! and comes back when shuffle is turned off.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sung_model::{Origin, Queue, QueueItem, Repeat, Track, TrackId};

use crate::levels::same_album;
use crate::random::Random;

/// The largest key that is believed of a saved row. Nobody gets here by adding songs, and there is
/// room above it for as many again.
const LAST_KEY: u64 = 1 << 62;

/// What taking out a row did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Removed {
    /// There was no such row.
    Nothing,
    /// The current song is still the current song.
    Other,
    /// The current song went, and the one after it is current now.
    Current,
    /// The current song went and nothing came after it. The row before it is current, if any.
    Last,
}

/// The queue at one moment, to go back to.
#[derive(Clone, Debug)]
pub(crate) struct Before {
    items: Arc<[QueueItem]>,
    unshuffled: Option<Vec<u64>>,
    current: Option<u64>,
    next_key: u64,
}

impl Before {
    /// See [`PlayQueue::renew`].
    pub(crate) fn renew(&mut self, new: &Renewed) {
        renew(&mut self.items, new);
    }
}

/// Songs that are described differently now, by their ids.
pub(crate) type Renewed = HashMap<TrackId, Arc<Track>>;

fn renew(items: &mut Arc<[QueueItem]>, new: &Renewed) {
    if items.iter().any(|item| new.contains_key(&item.track.id)) {
        let items_now = items.iter().map(|item| QueueItem {
            track: Arc::clone(new.get(&item.track.id).unwrap_or(&item.track)),
            ..item.clone()
        });
        *items = items_now.collect();
    }
}

/// The rows in playing order.
#[derive(Debug)]
pub(crate) struct PlayQueue {
    items: Arc<[QueueItem]>,
    current: Option<usize>,
    /// The keys in the order from before shuffling. `Some` while shuffled.
    unshuffled: Option<Vec<u64>>,
    repeat: Repeat,
    next_key: u64,
    /// The order of the next round, chosen early so that its first song can be prepared.
    round: Option<Arc<[QueueItem]>>,
    random: Random,
}

impl PlayQueue {
    pub(crate) fn new(random: Random) -> Self {
        Self {
            items: Arc::default(),
            current: None,
            unshuffled: None,
            repeat: Repeat::Off,
            next_key: 1,
            round: None,
            random,
        }
    }

    /// Takes over a saved queue. A saved order that does not fit the rows is ignored, and so are
    /// keys that do not tell them apart or leave none for new ones.
    pub(crate) fn load(&mut self, mut queue: Queue, unshuffled: Option<Vec<u64>>, repeat: Repeat) {
        let keys: HashSet<u64> = queue.items.iter().map(|item| item.key).collect();
        let last = keys.iter().max().copied().unwrap_or(0);
        if keys.len() == queue.items.len() && last <= LAST_KEY {
            self.next_key = last + 1;
        } else {
            let rows = (1..).zip(queue.items.iter());
            let rows = rows.map(|(key, item)| QueueItem {
                key,
                ..item.clone()
            });
            queue.items = rows.collect();
            self.next_key = queue.items.len() as u64 + 1;
        }
        self.current = queue.current.filter(|index| *index < queue.items.len());
        if self.current.is_none() && !queue.items.is_empty() {
            self.current = Some(0);
        }
        self.unshuffled = unshuffled.filter(|keys| {
            let named: HashSet<u64> = keys.iter().copied().collect();
            keys.len() == queue.items.len()
                && named.len() == keys.len()
                && queue.items.iter().all(|item| named.contains(&item.key))
        });
        self.items = queue.items;
        self.repeat = repeat;
        self.round = None;
    }

    /// The same with other keys, for a queue that was put away: rows that were here since may
    /// have the keys it was saved with.
    pub(crate) fn take_over(&mut self, queue: &Queue, unshuffled: Option<&[u64]>, repeat: Repeat) {
        let first = self.next_key;
        let keys: HashMap<u64, u64> = queue
            .items
            .iter()
            .map(|item| item.key)
            .zip(first..)
            .collect();
        let new = |key: u64| keys.get(&key).copied().unwrap_or(0);
        // Not by their old keys, which a damaged file may have twice.
        let items = (first..).zip(queue.items.iter());
        let items = items.map(|(key, item)| QueueItem {
            key,
            ..item.clone()
        });
        let unshuffled = unshuffled.map(|order| order.iter().map(|key| new(*key)).collect());
        let queue = Queue {
            items: items.collect(),
            current: queue.current,
        };
        self.load(queue, unshuffled, repeat);
        self.next_key = first + self.items.len() as u64;
    }

    /// What the interface sees.
    pub(crate) fn view(&self) -> Queue {
        Queue {
            items: Arc::clone(&self.items),
            current: self.current,
        }
    }

    pub(crate) fn unshuffled(&self) -> Option<&Vec<u64>> {
        self.unshuffled.as_ref()
    }

    pub(crate) fn is_shuffled(&self) -> bool {
        self.unshuffled.is_some()
    }

    pub(crate) fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub(crate) fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub(crate) fn current(&self) -> Option<&QueueItem> {
        self.items.get(self.current?)
    }

    /// The rows around this one that are of the same album, with itself: all that would play
    /// one after the other. At most a hundred to each side.
    pub(crate) fn album_around(&self, key: u64) -> Arc<[QueueItem]> {
        const FAR: usize = 100;
        let Some(place) = self.place(key) else {
            return Arc::default();
        };
        let (before, from) = self.items.split_at(place);
        let Some(row) = from.first() else {
            return Arc::default();
        };
        let mate = |item: &&QueueItem| same_album(&item.track, &row.track);
        let start = place - before.iter().rev().take(FAR).take_while(mate).count();
        let after = from.iter().skip(1).take(FAR).take_while(mate).count();
        self.items
            .get(start..=place + after)
            .unwrap_or_default()
            .into()
    }

    fn place(&self, key: u64) -> Option<usize> {
        self.items.iter().position(|item| item.key == key)
    }

    fn rows(&mut self, tracks: Vec<Arc<Track>>, origin: Origin) -> Vec<QueueItem> {
        let first = self.next_key;
        self.next_key += tracks.len() as u64;
        (first..)
            .zip(tracks)
            .map(|(key, track)| QueueItem { key, track, origin })
            .collect()
    }

    /// Replaces every row and makes `start` current. While shuffled, the others come in a random
    /// order after it.
    pub(crate) fn replace(&mut self, tracks: Vec<Arc<Track>>, start: usize, origin: Origin) {
        let shuffled = self.unshuffled.take().is_some();
        self.items = self.rows(tracks, origin).into();
        self.round = None;
        self.current = match self.items.len() {
            0 => None,
            len => Some(start.min(len - 1)),
        };
        self.set_shuffled(shuffled);
    }

    /// Replaces every row with a shuffled order that starts anywhere.
    pub(crate) fn replace_shuffled(&mut self, tracks: Vec<Arc<Track>>, origin: Origin) {
        self.unshuffled = Some(Vec::new());
        let start = self.random.below(tracks.len());
        self.replace(tracks, start, origin);
    }

    pub(crate) fn set_shuffled(&mut self, on: bool) {
        if on == self.is_shuffled() {
            return;
        }
        self.round = None;
        let playing = self.current().map(|item| item.key);
        if let Some(keys) = self.unshuffled.take() {
            let place: HashMap<u64, usize> = keys.into_iter().zip(0..).collect();
            let mut items = self.items.to_vec();
            items.sort_by_key(|item| place.get(&item.key).copied().unwrap_or(usize::MAX));
            self.items = items.into();
            self.current = playing.and_then(|key| self.place(key));
        } else {
            self.unshuffled = Some(self.items.iter().map(|item| item.key).collect());
            let mut items = self.items.to_vec();
            if let Some(first) = self.current.filter(|first| *first < items.len()) {
                items.swap(0, first);
                if let Some(others) = items.get_mut(1..) {
                    self.random.shuffle(others);
                }
                self.current = Some(0);
            }
            self.items = items.into();
        }
    }

    /// Puts a song straight after the current one and moves to it. If it is still to come it is
    /// taken from there.
    pub(crate) fn play_now(&mut self, track: Arc<Track>) {
        let next = self.current.map_or(0, |at| at + 1);
        let mut upcoming = self.items.iter().skip(next);
        let there = upcoming
            .find(|item| item.track.id == track.id)
            .map(|item| item.key);
        let key = if let Some(key) = there {
            self.move_to(&HashSet::from([key]), next);
            key
        } else {
            let key = self.next_key;
            self.insert_next(vec![track]);
            key
        };
        self.jump(key);
    }

    /// Puts songs straight after the current one, in both orders.
    pub(crate) fn insert_next(&mut self, tracks: Vec<Arc<Track>>) {
        self.insert_after(None, tracks);
    }

    /// Puts songs straight after this row, in both orders, or after the current one if that comes
    /// later or the row is gone.
    pub(crate) fn insert_after(&mut self, row: Option<u64>, tracks: Vec<Arc<Track>>) {
        let before = row.and_then(|key| self.place(key)).max(self.current);
        let anchor = before
            .and_then(|at| self.items.get(at))
            .map(|item| item.key);
        let rows = self.rows(tracks, Origin::Manual);
        if let Some(keys) = &mut self.unshuffled {
            let at = anchor.and_then(|key| keys.iter().position(|other| *other == key));
            let at = at.map_or(0, |at| at + 1);
            keys.splice(at..at, rows.iter().map(|item| item.key));
        }
        let at = before.map_or(0, |at| at + 1);
        self.edit(|items| {
            items.splice(at..at, rows);
        });
    }

    /// Puts songs at the end.
    pub(crate) fn append(&mut self, tracks: Vec<Arc<Track>>, origin: Origin) {
        let rows = self.rows(tracks, origin);
        self.append_rows(rows);
    }

    /// Puts the rest of a group that plays already at its end. While shuffled the rows go to random
    /// places after the current one instead, so that the first ones of a long playlist do not
    /// all come first.
    pub(crate) fn append_rest(&mut self, tracks: Vec<Arc<Track>>) {
        let next = self.current.map_or(0, |at| at + 1);
        self.append(tracks, Origin::Collection);
        if self.is_shuffled() {
            let mut items = self.items.to_vec();
            if let Some(upcoming) = items.get_mut(next..) {
                self.random.shuffle(upcoming);
            }
            self.items = items.into();
        }
    }

    /// Takes out the oldest played rows so that at most `most` stay before the current one. A
    /// queue that goes on by itself would grow for as long as the music plays.
    pub(crate) fn forget_played(&mut self, most: usize) {
        let extra = self.current.map_or(0, |at| at.saturating_sub(most));
        if extra == 0 {
            return;
        }
        let gone: HashSet<u64> = self.items.iter().take(extra).map(|item| item.key).collect();
        if let Some(keys) = &mut self.unshuffled {
            keys.retain(|key| !gone.contains(key));
        }
        self.edit(|items| {
            items.drain(..extra);
        });
        self.current = self.current.map(|at| at - extra);
    }

    fn append_rows(&mut self, rows: Vec<QueueItem>) {
        if let Some(keys) = &mut self.unshuffled {
            keys.extend(rows.iter().map(|item| item.key));
        }
        self.edit(|items| items.extend(rows));
    }

    /// Changes the rows. Whoever calls this keeps `unshuffled` in step.
    fn edit(&mut self, change: impl FnOnce(&mut Vec<QueueItem>)) {
        let mut items = self.items.to_vec();
        change(&mut items);
        self.items = items.into();
        self.round = None;
        if self.current.is_none() && !self.items.is_empty() {
            self.current = Some(0);
        }
    }

    /// Takes out rows. If the current song is among them the next one that stays is current.
    pub(crate) fn remove(&mut self, keys: &HashSet<u64>) -> Removed {
        let goes = |item: &QueueItem| keys.contains(&item.key);
        if !self.items.iter().any(goes) {
            return Removed::Nothing;
        }
        if let Some(order) = &mut self.unshuffled {
            order.retain(|key| !keys.contains(key));
        }
        let removed = match self.current {
            Some(at) if self.items.get(at).is_some_and(goes) => {
                if self.items.iter().skip(at).any(|item| !goes(item)) {
                    Removed::Current
                } else {
                    Removed::Last
                }
            }
            _ => Removed::Other,
        };
        let before = self.items.iter().take(self.current.unwrap_or(0));
        let at = before.filter(|item| !goes(item)).count();
        self.edit(|items| items.retain(|item| !goes(item)));
        self.current = match self.items.len() {
            0 => None,
            len => Some(at.min(len - 1)),
        };
        removed
    }

    /// Moves rows together, in the order they have, to a place counted after they are taken out.
    /// Returns whether anything moved.
    pub(crate) fn move_to(&mut self, keys: &HashSet<u64>, to: usize) -> bool {
        let playing = self.current().map(|item| item.key);
        let (moved, mut rows): (Vec<_>, Vec<_>) = self
            .items
            .iter()
            .cloned()
            .partition(|item| keys.contains(&item.key));
        let to = to.min(rows.len());
        rows.splice(to..to, moved);
        if *rows == *self.items {
            return false;
        }
        self.edit(|items| *items = rows);
        self.current = playing.and_then(|key| self.place(key));
        true
    }

    /// Puts the rows after the current one in an order in which no two songs of one artist follow
    /// each other, as far as that is possible. A row only moves if it has to. Returns whether
    /// anything moved.
    pub(crate) fn spread(&mut self) -> bool {
        let from = self.current.map_or(0, |at| at + 1);
        let artist = |item: &QueueItem| {
            let first = item.track.artists.first();
            first.map(|artist| artist.name.to_lowercase())
        };
        let playing = self.current().and_then(artist);
        let upcoming = self.items.get(from..).unwrap_or_default();
        let artists: Vec<_> = upcoming.iter().map(artist).collect();
        let order = spread(playing.as_ref(), &artists);
        if order.is_sorted() {
            return false;
        }
        let rows: Vec<_> = order
            .into_iter()
            .filter_map(|at| upcoming.get(at).cloned())
            .collect();
        self.edit(|items| {
            items.truncate(from);
            items.extend(rows);
        });
        true
    }

    /// Takes out every row after the current one. Returns whether there were any.
    pub(crate) fn clear_upcoming(&mut self) -> bool {
        let keep = self.current.map_or(0, |at| at + 1);
        if keep >= self.items.len() {
            return false;
        }
        self.edit(|items| items.truncate(keep));
        if let Some(keys) = &mut self.unshuffled {
            let left: HashSet<u64> = self.items.iter().map(|item| item.key).collect();
            keys.retain(|key| left.contains(key));
        }
        true
    }

    /// The row that follows by itself when the current song ends. `None` is the end.
    pub(crate) fn peek(&mut self) -> Option<QueueItem> {
        if self.repeat == Repeat::One {
            return self.current().cloned();
        }
        self.peek_skip()
    }

    fn peek_skip(&mut self) -> Option<QueueItem> {
        if let Some(next) = self.items.get(self.current? + 1) {
            return Some(next.clone());
        }
        if self.repeat == Repeat::Off {
            return None;
        }
        if self.is_shuffled() && self.round.is_none() {
            let mut round = self.items.to_vec();
            self.random.shuffle(&mut round);
            // The song just heard does not come twice in a row.
            if round.len() > 1 && round.first() == self.current() {
                let last = round.len() - 1;
                round.swap(0, last);
            }
            self.round = Some(round.into());
        }
        let items = self.round.as_ref().unwrap_or(&self.items);
        items.first().cloned()
    }

    /// The rows that going on leads to, in that order and no more than so many. Each is named once,
    /// and the current one is not.
    pub(crate) fn coming(&mut self, most: usize) -> Vec<QueueItem> {
        let (Some(at), Some(_)) = (self.current, self.peek_skip()) else {
            return Vec::new();
        };
        let mut coming: Vec<QueueItem> =
            self.items.iter().skip(at + 1).take(most).cloned().collect();
        if self.repeat != Repeat::Off {
            // The round after this one is only drawn where this one ends.
            let round = match &self.round {
                Some(round) => &round[..],
                None if self.is_shuffled() => &[],
                None => &self.items[..],
            };
            let current = self.current().map(|item| item.key);
            for item in round.iter().take(most + 1) {
                let is_new = coming.iter().all(|other| other.key != item.key);
                if coming.len() < most && is_new && Some(item.key) != current {
                    coming.push(item.clone());
                }
            }
        }
        coming
    }

    /// The row that going back leads to.
    pub(crate) fn before(&self) -> Option<QueueItem> {
        self.items.get(self.current?.checked_sub(1)?).cloned()
    }

    /// Moves on as [`Self::peek`] foretold. Returns whether there was something to move to.
    pub(crate) fn advance(&mut self) -> bool {
        self.repeat == Repeat::One && self.current.is_some() || self.skip()
    }

    /// Moves to the next row because the person asked: repeating one song does not hold them.
    pub(crate) fn skip(&mut self) -> bool {
        let Some(next) = self.peek_skip() else {
            return false;
        };
        if self.current.is_some_and(|at| at + 1 >= self.items.len())
            && let Some(round) = self.round.take()
        {
            self.items = round;
        }
        self.jump(next.key)
    }

    /// Moves to the row before. Returns whether there was one.
    pub(crate) fn back(&mut self) -> bool {
        match self.current {
            Some(at) if at > 0 => {
                self.current = Some(at - 1);
                true
            }
            _ => false,
        }
    }

    /// Makes a row current.
    pub(crate) fn jump(&mut self, key: u64) -> bool {
        let Some(at) = self.place(key) else {
            return false;
        };
        self.current = Some(at);
        true
    }

    /// Describes songs as they are now. The rows stay the same.
    pub(crate) fn renew(&mut self, new: &Renewed) {
        renew(&mut self.items, new);
        if let Some(round) = &mut self.round {
            renew(round, new);
        }
    }

    /// Remembers the queue as it is.
    pub(crate) fn save(&self) -> Before {
        Before {
            items: Arc::clone(&self.items),
            unshuffled: self.unshuffled.clone(),
            current: self.current().map(|item| item.key),
            next_key: self.next_key,
        }
    }

    /// Brings remembered rows back. The current song stays current if it was among them, and
    /// songs that were added by themselves since then stay at the end. Returns whether the
    /// current song is still the same one.
    pub(crate) fn restore(&mut self, before: Before) -> bool {
        let playing = self.current().map(|item| item.key);
        let since: Vec<QueueItem> = self
            .items
            .iter()
            .filter(|item| item.origin == Origin::Autoplay && item.key >= before.next_key)
            .cloned()
            .collect();
        self.items = before.items;
        self.unshuffled = before.unshuffled;
        self.round = None;
        let kept = playing.is_some_and(|key| self.place(key).is_some());
        if kept {
            self.append_rows(since);
        }
        self.current = if kept { playing } else { before.current }.and_then(|key| self.place(key));
        kept
    }
}

/// The first of an artist's songs.
fn first<'a>((artist, places): (&&'a String, &Vec<usize>)) -> Option<(usize, &'a String)> {
    Some((*places.last()?, *artist))
}

/// An order of these songs, as places in the list, in which neighbours differ, `before` included.
/// Always takes the first song that will do. A song without an artist goes with any other.
fn spread(before: Option<&String>, artists: &[Option<String>]) -> Vec<usize> {
    // The places of each artist's songs, the first last.
    let mut left: HashMap<&String, Vec<usize>> = HashMap::new();
    let mut nameless = Vec::new();
    for (place, artist) in artists.iter().enumerate().rev() {
        match artist {
            Some(artist) => left.entry(artist).or_default().push(place),
            None => nameless.push(place),
        }
    }
    let mut order = Vec::with_capacity(artists.len());
    let mut last = before;
    while order.len() < artists.len() {
        let songs = artists.len() - order.len();
        // More than half of what is left is of one artist only if it has to be every other one
        // from here on.
        let must = left
            .iter()
            .find(|(artist, places)| places.len() * 2 > songs && Some(**artist) != last);
        let next = must.and_then(first).or_else(|| {
            let others = left.iter().filter(|(artist, _)| Some(**artist) != last);
            let named = others.filter_map(first).min();
            let nameless = nameless.last();
            named.filter(|(place, _)| nameless.is_none_or(|other| place < other))
        });
        let (place, artist) = match (next, nameless.pop()) {
            (Some((place, artist)), other) => {
                nameless.extend(other);
                (place, Some(artist))
            }
            (None, Some(place)) => (place, None),
            // Nothing but songs of the last artist.
            (None, None) => match left.iter().find_map(first) {
                Some((place, artist)) => (place, Some(artist)),
                None => break,
            },
        };
        if let Some(places) = artist.and_then(|artist| left.get_mut(artist)) {
            places.pop();
        }
        left.retain(|_, places| !places.is_empty());
        order.push(place);
        last = artist;
    }
    order
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use sung_model::{AlbumRef, Origin, Queue, QueueItem, Repeat, Source, Track, TrackId};

    use super::{LAST_KEY, PlayQueue, Removed, spread};
    use crate::random::Random;

    fn track(name: usize) -> Arc<Track> {
        let name: Arc<str> = format!("song {name}").into();
        Arc::new(Track {
            id: TrackId(Arc::clone(&name)),
            source: Source::YouTube,
            remote: Arc::clone(&name),
            title: name,
            artists: Vec::new(),
            album: None,
            duration: None,
            art: None,
            explicit: false,
        })
    }

    fn queue(len: usize, start: usize, seed: u64) -> PlayQueue {
        let mut queue = PlayQueue::new(Random::seeded(seed));
        queue.replace((0..len).map(track).collect(), start, Origin::Collection);
        queue
    }

    fn keys(queue: &PlayQueue) -> Vec<u64> {
        queue.items.iter().map(|item| item.key).collect()
    }

    fn playing(queue: &PlayQueue) -> u64 {
        queue.current().unwrap().key
    }

    /// Every rule the parts of a queue keep among themselves.
    fn check(queue: &PlayQueue) {
        let names: HashSet<u64> = keys(queue).into_iter().collect();
        assert_eq!(names.len(), queue.items.len(), "two rows share a key");
        assert_eq!(queue.current.is_none(), queue.items.is_empty());
        assert!(queue.current.is_none_or(|at| at < queue.items.len()));
        if let Some(order) = &queue.unshuffled {
            assert_eq!(order.len(), queue.items.len());
            assert_eq!(order.iter().copied().collect::<HashSet<_>>(), names);
        }
    }

    /// Its loudness is worked out from all it returns, so an album without end would be too.
    #[test]
    fn an_album_is_looked_at_for_a_hundred_songs_to_each_side() {
        let songs = (0..500).map(|n| {
            let mut song = Track::clone(&track(n));
            song.album = (n >= 50).then(|| AlbumRef {
                title: "All".into(),
                id: None,
            });
            Arc::new(song)
        });
        let mut queue = PlayQueue::new(Random::seeded(1));
        queue.replace(songs.collect(), 0, Origin::Collection);
        let around = |at: usize| {
            let rows = queue.album_around(keys(&queue)[at]);
            let place = |key: u64| keys(&queue).iter().position(|one| *one == key).unwrap();
            (place(rows[0].key), place(rows[rows.len() - 1].key))
        };
        assert_eq!(around(250), (150, 350));
        assert_eq!(around(60), (50, 160));
        assert_eq!(around(499), (399, 499));
        assert_eq!(around(49), (49, 49));
    }

    #[test]
    fn a_queue_that_was_put_away_comes_back_with_other_keys() {
        for shuffled in [false, true] {
            let mut queue = queue(6, 2, 1);
            queue.set_shuffled(shuffled);
            let saved = queue.view();
            let order = queue.unshuffled().cloned();
            let titles = |queue: &Queue| -> Vec<Arc<Track>> {
                queue
                    .items
                    .iter()
                    .map(|item| Arc::clone(&item.track))
                    .collect()
            };
            let mut seen: HashSet<u64> = keys(&queue).into_iter().collect();
            for _ in 0..3 {
                queue.take_over(&saved, order.as_deref(), Repeat::All);
                check(&queue);
                assert_eq!(queue.is_shuffled(), shuffled);
                assert_eq!(titles(&queue.view()), titles(&saved));
                assert_eq!(queue.view().current, saved.current);
                let fresh = keys(&queue).into_iter().all(|key| seen.insert(key));
                assert!(fresh, "a key names a row that was there before");
                if shuffled {
                    queue.set_shuffled(false);
                    let first = titles(&queue.view());
                    assert_eq!(first, (0..6).map(track).collect::<Vec<_>>());
                }
            }
        }
    }

    #[test]
    fn a_queue_that_goes_on_by_itself_forgets_its_beginning() {
        for shuffled in [false, true] {
            let mut queue = queue(10, 0, 1);
            queue.set_shuffled(shuffled);
            while queue.advance() {}
            let last = keys(&queue).split_off(6);
            queue.forget_played(3);
            check(&queue);
            assert_eq!(keys(&queue), last);
            assert_eq!(queue.current().map(|item| item.key), last.last().copied());
            queue.forget_played(3);
            assert_eq!(keys(&queue), last);
        }
    }

    #[test]
    fn shuffle_walks_each_song_once_and_back_the_same_way() {
        for (seed, number) in (0..200).zip(0_usize..) {
            let len = 1 + (number % 40);
            let mut queue = queue(len, number % len, seed);
            let first = playing(&queue);
            queue.set_shuffled(true);
            assert_eq!(playing(&queue), first, "the song that plays goes on");
            let mut walked = vec![first];
            while let Some(next) = queue.peek() {
                assert!(queue.advance());
                assert_eq!(playing(&queue), next.key, "peek told the truth");
                walked.push(next.key);
            }
            assert_eq!(walked.iter().collect::<HashSet<_>>().len(), len);
            assert_eq!(walked.len(), len);
            let mut back = vec![playing(&queue)];
            while queue.back() {
                back.push(playing(&queue));
            }
            back.reverse();
            assert_eq!(back, walked);
        }
    }

    #[test]
    fn shuffling_changes_the_order_and_unshuffling_restores_it() {
        let mut queue = queue(50, 20, 7);
        let before = keys(&queue);
        queue.set_shuffled(true);
        assert_ne!(keys(&queue), before);
        for _ in 0..5 {
            queue.advance();
        }
        let current = playing(&queue);
        queue.set_shuffled(false);
        assert_eq!(keys(&queue), before);
        assert_eq!(playing(&queue), current);
    }

    #[test]
    fn a_shuffled_round_does_not_begin_with_the_song_just_heard() {
        for seed in 0..100 {
            let mut queue = queue(3, 0, seed);
            queue.set_shuffled(true);
            queue.set_repeat(Repeat::All);
            for _ in 0..30 {
                let heard = playing(&queue);
                let promised = queue.peek().unwrap().key;
                assert!(queue.advance());
                assert_eq!(playing(&queue), promised);
                assert_ne!(playing(&queue), heard);
                check(&queue);
            }
        }
    }

    #[test]
    fn a_shuffled_start_may_be_any_song() {
        let mut firsts = HashSet::new();
        for seed in 0..100 {
            let mut queue = PlayQueue::new(Random::seeded(seed));
            queue.replace_shuffled((0..5).map(track).collect(), Origin::Collection);
            check(&queue);
            assert!(queue.is_shuffled());
            assert_eq!(queue.current, Some(0));
            firsts.insert(queue.current().unwrap().track.id.clone());
        }
        assert_eq!(firsts.len(), 5);
    }

    #[test]
    fn the_end_depends_on_repeat() {
        let mut queue = queue(2, 1, 1);
        assert_eq!(queue.peek(), None);
        assert!(!queue.advance());
        queue.set_repeat(Repeat::One);
        let song = playing(&queue);
        assert_eq!(queue.peek().unwrap().key, song);
        assert!(queue.advance());
        assert_eq!(playing(&queue), song);
        assert!(
            queue.skip(),
            "asking for the next song leaves a repeated one"
        );
        assert_eq!(queue.current, Some(0));
        queue.set_repeat(Repeat::All);
        assert!(queue.advance() && queue.advance());
        assert_eq!(queue.current, Some(0));
    }

    #[test]
    fn play_next_follows_the_current_song_in_both_orders() {
        let mut queue = queue(6, 2, 3);
        queue.set_shuffled(true);
        queue.advance();
        let current = playing(&queue);
        queue.insert_next(vec![track(10), track(11)]);
        let next: Vec<_> = queue.items[2..4]
            .iter()
            .map(|item| &*item.track.title)
            .collect();
        assert_eq!(next, ["song 10", "song 11"]);
        queue.set_shuffled(false);
        let at = queue.place(current).unwrap();
        assert_eq!(&*queue.items[at + 1].track.title, "song 10");
        assert_eq!(&*queue.items[at + 2].track.title, "song 11");
        check(&queue);
    }

    /// Whatever the queue is like, songs put after a row are there, and never among what was played.
    #[test]
    fn songs_are_put_after_a_row_in_both_orders() {
        for seed in 0..300 {
            let mut dice = Random::seeded(seed + 9000);
            let len = 1 + dice.below(8);
            let mut queue = queue(len, dice.below(len), seed);
            queue.set_shuffled(dice.below(2) == 1);
            queue.advance();
            let rows = keys(&queue);
            let (now, at) = (queue.current.unwrap(), dice.below(len + 1));
            // One more than there are rows: one that went while the songs were on their way.
            let row = rows.get(at).copied().unwrap_or(999);
            queue.insert_after(Some(row), vec![track(70), track(71)]);
            check(&queue);
            let after = if at < len { at.max(now) } else { now };
            let title = |at: usize| &*queue.items[at].track.title;
            assert_eq!([title(after + 1), title(after + 2)], ["song 70", "song 71"]);
            assert_eq!(playing(&queue), rows[now]);
            let new = [queue.items[after + 1].key, queue.items[after + 2].key];
            queue.set_shuffled(false);
            let mut others = keys(&queue);
            let there = queue.place(rows[after]).unwrap();
            assert_eq!(others[there + 1..=there + 2], new);
            others.retain(|key| !new.contains(key));
            assert_eq!(others.len(), len);
        }
    }

    #[test]
    fn removing_the_current_song_goes_to_the_one_after() {
        let mut queue = queue(3, 1, 1);
        let rows = keys(&queue);
        assert_eq!(queue.remove(&HashSet::from([99])), Removed::Nothing);
        assert_eq!(queue.remove(&HashSet::from([rows[0]])), Removed::Other);
        assert_eq!(playing(&queue), rows[1]);
        assert_eq!(queue.remove(&HashSet::from([rows[1]])), Removed::Current);
        assert_eq!(playing(&queue), rows[2]);
        assert_eq!(queue.remove(&HashSet::from([rows[2]])), Removed::Last);
        assert_eq!(queue.current, None);
        check(&queue);
    }

    #[test]
    fn a_song_played_now_leaves_the_rest_as_it_was() {
        let mut queue = queue(5, 1, 1);
        let rows = keys(&queue);
        queue.play_now(track(3));
        // It was still to come, so it is not there twice.
        assert_eq!(keys(&queue), [rows[0], rows[1], rows[3], rows[2], rows[4]]);
        assert_eq!(playing(&queue), rows[3]);
        // One that was played before comes again.
        queue.play_now(track(0));
        assert_eq!(queue.items.len(), 6);
        assert_eq!(queue.current, Some(3));
        assert_eq!(&*queue.current().unwrap().track.title, "song 0");
        let mut empty = PlayQueue::new(Random::seeded(1));
        empty.play_now(track(0));
        assert_eq!(empty.current, Some(0));
        check(&empty);
    }

    /// Taking out and moving several rows, compared with doing it by hand on a plain list.
    #[test]
    fn several_rows_go_and_move_together() {
        for seed in 0..500 {
            let mut dice = Random::seeded(seed);
            let len = 1 + dice.below(10);
            let mut queue = queue(len, dice.below(len), seed);
            queue.set_shuffled(dice.below(2) == 1);
            let rows = keys(&queue);
            let at = queue.current.unwrap();
            let mut chosen: HashSet<u64> = rows
                .iter()
                .copied()
                .filter(|_| dice.below(3) == 0)
                .collect();
            // A row that is not there does no harm.
            chosen.insert(999);
            let stays = |key: &&u64| !chosen.contains(key);
            if dice.below(2) == 0 {
                let to = dice.below(len + 2);
                queue.move_to(&chosen, to);
                let mut wanted: Vec<u64> = rows.iter().filter(stays).copied().collect();
                let to = to.min(wanted.len());
                let moved = rows.iter().filter(|key| chosen.contains(key)).copied();
                wanted.splice(to..to, moved.collect::<Vec<_>>());
                assert_eq!(keys(&queue), wanted);
                assert_eq!(playing(&queue), rows[at]);
            } else {
                let removed = queue.remove(&chosen);
                let wanted: Vec<u64> = rows.iter().filter(stays).copied().collect();
                assert_eq!(keys(&queue), wanted);
                let next = rows[at..].iter().find(stays);
                let current = queue.current().map(|item| item.key);
                assert_eq!(current, next.or(wanted.last()).copied());
                let expected = if wanted.len() == len {
                    Removed::Nothing
                } else if stays(&&rows[at]) {
                    Removed::Other
                } else if next.is_some() {
                    Removed::Current
                } else {
                    Removed::Last
                };
                assert_eq!(removed, expected);
            }
            check(&queue);
        }
    }

    /// Whether there is any order without two neighbours of one artist.
    fn can_be_spread(before: Option<&String>, songs: &[Option<String>]) -> bool {
        songs.is_empty()
            || (0..songs.len()).any(|at| {
                let mut rest = songs.to_vec();
                let next = rest.remove(at);
                (next.is_none() || next.as_ref() != before) && can_be_spread(next.as_ref(), &rest)
            })
    }

    /// Every list of up to six songs by three artists and by nobody: none is lost, no artist
    /// comes twice in a row if any order avoids that, and a list that is fine stays as it is.
    #[test]
    fn artists_are_spread_whenever_that_is_possible() {
        let artist = |number: usize| (number > 0).then(|| format!("artist {number}"));
        for len in 0..=6 {
            for case in 0..4_usize.pow(len) {
                let songs: Vec<_> = (0..len)
                    .map(|place| artist(case / 4_usize.pow(place) % 4))
                    .collect();
                for before in [None, artist(1)] {
                    let order = spread(before.as_ref(), &songs);
                    let mut places = order.clone();
                    places.sort_unstable();
                    assert_eq!(places, (0..songs.len()).collect::<Vec<_>>());
                    let is_spread = |order: &[usize]| {
                        let mut last = before.as_ref();
                        order.iter().all(|at| {
                            let next = songs[*at].as_ref();
                            let differs = next.is_none() || next != last;
                            last = next;
                            differs
                        })
                    };
                    assert_eq!(is_spread(&order), can_be_spread(before.as_ref(), &songs));
                    if is_spread(&places) {
                        assert_eq!(order, places, "it moved songs for nothing");
                    }
                }
            }
        }
    }

    #[test]
    fn spreading_leaves_the_current_song_and_what_was_played() {
        let by = |name: usize, artist: &str| {
            let mut track = (*track(name)).clone();
            track.artists = vec![sung_model::ArtistRef {
                name: artist.into(),
                id: None,
            }];
            Arc::new(track)
        };
        let mut queue = PlayQueue::new(Random::seeded(1));
        let songs = ["A", "a", "A", "B", "C"].iter().zip(0..);
        let songs = songs.map(|(artist, name)| by(name, artist)).collect();
        queue.replace(songs, 1, Origin::Collection);
        let rows = keys(&queue);
        assert!(queue.spread());
        assert_eq!(keys(&queue), [rows[0], rows[1], rows[3], rows[2], rows[4]]);
        assert_eq!(playing(&queue), rows[1]);
        assert!(!queue.spread());
        check(&queue);
    }

    #[test]
    fn a_moved_row_lands_where_asked_and_the_song_goes_on() {
        let mut queue = queue(5, 2, 1);
        let rows = keys(&queue);
        assert!(queue.move_to(&HashSet::from([rows[0]]), 3));
        assert_eq!(keys(&queue), [rows[1], rows[2], rows[3], rows[0], rows[4]]);
        assert_eq!(playing(&queue), rows[2]);
        assert!(queue.move_to(&HashSet::from([rows[2]]), 100));
        assert_eq!(queue.current, Some(4));
        assert!(!queue.move_to(&HashSet::from([rows[2]]), 4));
    }

    /// Random edits, each taken back at once: every row, both orders and the current song are as
    /// they were.
    #[test]
    fn undo_restores_exactly() {
        for seed in 0..300 {
            let mut dice = Random::seeded(seed + 1000);
            let len = 2 + dice.below(12);
            let mut queue = queue(len, dice.below(len), seed);
            queue.set_shuffled(dice.below(2) == 1);
            for _ in 0..12 {
                let before = (keys(&queue), queue.unshuffled.clone(), queue.current);
                let saved = queue.save();
                let any = keys(&queue)[dice.below(queue.items.len())];
                match dice.below(9) {
                    8 => queue.insert_after(Some(any), vec![track(52)]),
                    0 => drop(queue.remove(&HashSet::from([any]))),
                    1 => drop(queue.move_to(&HashSet::from([any]), dice.below(len + 2))),
                    2 => drop(queue.clear_upcoming()),
                    3 => queue.insert_next(vec![track(50)]),
                    4 => queue.append(vec![track(51)], Origin::Manual),
                    5 => queue.play_now(track(dice.below(len))),
                    6 => drop(queue.spread()),
                    _ => queue.replace(vec![track(60), track(61)], 0, Origin::Collection),
                }
                check(&queue);
                let went_on = before.2.map(|at| before.0[at]) == queue.current().map(|i| i.key);
                queue.restore(saved);
                check(&queue);
                assert_eq!(
                    (keys(&queue), queue.unshuffled.clone()),
                    (before.0, before.1)
                );
                if went_on {
                    assert_eq!(queue.current, before.2);
                }
                queue.advance();
            }
        }
    }

    /// The next song is prepared long before it begins, so what is foretold has to be what comes,
    /// whatever was done to the queue before. Whoever asks twice is told the same.
    #[test]
    fn what_was_foretold_comes() {
        for seed in 0..300 {
            let mut dice = Random::seeded(seed + 5000);
            let len = 1 + dice.below(8);
            let mut queue = queue(len, dice.below(len), seed);
            for _ in 0..40 {
                let rows = keys(&queue);
                let any = rows.get(dice.below(rows.len())).copied().unwrap_or(0);
                match dice.below(12) {
                    0 => queue.set_shuffled(!queue.is_shuffled()),
                    1 => queue.set_repeat([Repeat::Off, Repeat::One, Repeat::All][dice.below(3)]),
                    2 => drop(queue.remove(&HashSet::from([any]))),
                    3 => drop(queue.move_to(&HashSet::from([any]), dice.below(len))),
                    4 => queue.insert_next(vec![track(50)]),
                    5 => queue.append_rest(vec![track(51), track(52)]),
                    6 => queue.forget_played(1),
                    7 => drop(queue.jump(any)),
                    8 => drop(queue.back()),
                    _ => {}
                }
                check(&queue);
                let foretold = queue.peek().map(|item| item.key);
                assert_eq!(queue.peek().map(|item| item.key), foretold);
                if dice.below(3) == 0 {
                    // Something else is done before the song ends.
                    continue;
                }
                let is_last = queue.current.is_some_and(|at| at + 1 == queue.items.len());
                let before: HashSet<u64> = keys(&queue).into_iter().collect();
                let heard = queue.current().map(|item| item.key);
                assert_eq!(queue.advance(), foretold.is_some());
                check(&queue);
                // A new round has the same rows.
                assert_eq!(keys(&queue).into_iter().collect::<HashSet<_>>(), before);
                if let Some(foretold) = foretold {
                    assert_eq!(queue.current().map(|item| item.key), Some(foretold));
                    let is_other = Some(foretold) != heard;
                    let repeats = queue.repeat() == Repeat::One || before.len() == 1;
                    assert!(is_other || repeats, "the same song twice in a row");
                    // And begins at its beginning, or a part of it would not be heard.
                    if is_last && queue.repeat() == Repeat::All {
                        assert_eq!(queue.current, Some(0));
                    }
                }
            }
        }
    }

    /// What is fetched ahead is what somebody hears who goes on and on.
    #[test]
    fn those_that_come_are_the_ones_that_going_on_leads_to() {
        for seed in 0..300 {
            let mut dice = Random::seeded(seed + 7000);
            let len = 1 + dice.below(8);
            let mut queue = queue(len, dice.below(len), seed);
            queue.set_shuffled(dice.below(2) == 0);
            queue.set_repeat([Repeat::Off, Repeat::One, Repeat::All][dice.below(3)]);
            for _ in 0..10 {
                let most = 1 + dice.below(4);
                let coming: Vec<u64> = queue.coming(most).iter().map(|item| item.key).collect();
                assert!(coming.len() <= most);
                let rest = queue.items.len() - queue.current.unwrap() - 1;
                let is_all = coming.len() == rest || coming.len() == len - 1;
                assert!(coming.len() == most || is_all, "{coming:?} of {len}");
                // Each once, and not the one that plays.
                let mut heard = vec![playing(&queue)];
                while heard.len() <= coming.len() {
                    assert!(queue.skip());
                    let next = playing(&queue);
                    if !heard.contains(&next) {
                        heard.push(next);
                    }
                }
                assert_eq!(heard[1..], coming);
            }
        }
    }

    #[test]
    fn the_one_before_is_where_going_back_leads() {
        let mut queue = queue(3, 0, 1);
        assert_eq!(queue.before(), None);
        queue.skip();
        let before = queue.before().unwrap().key;
        assert!(queue.back());
        assert_eq!(playing(&queue), before);
    }

    #[test]
    fn undo_keeps_what_radio_added_and_the_song_that_plays() {
        let mut queue = queue(3, 0, 1);
        let rows = keys(&queue);
        let saved = queue.save();
        queue.remove(&HashSet::from([rows[1]]));
        queue.advance();
        queue.append(vec![track(9)], Origin::Autoplay);
        assert!(queue.restore(saved));
        assert_eq!(keys(&queue)[..3], rows);
        assert_eq!(queue.items.len(), 4);
        assert_eq!(playing(&queue), rows[2]);
    }

    #[test]
    fn a_saved_queue_comes_back() {
        let mut old = queue(8, 3, 5);
        old.set_shuffled(true);
        old.advance();
        let mut new = PlayQueue::new(Random::seeded(1));
        new.load(old.view(), old.unshuffled.clone(), Repeat::All);
        assert_eq!(new.view(), old.view());
        assert_eq!(new.unshuffled, old.unshuffled);
        new.append(vec![track(20)], Origin::Manual);
        check(&new);
        // An order that names other rows is not used, and a current row that is not there is not.
        new.load(
            Queue {
                items: old.view().items,
                current: Some(80),
            },
            Some(vec![1, 2, 3]),
            Repeat::Off,
        );
        check(&new);
        assert!(!new.is_shuffled());
    }

    /// The rows are read from a file, which may be damaged.
    #[test]
    fn rows_that_cannot_be_told_apart_get_new_keys() {
        for damaged in [[7, 7, 9], [1, u64::MAX, 2], [LAST_KEY + 1, 1, 2]] {
            let rows = damaged.into_iter().zip(0..);
            let rows = rows.map(|(key, n)| QueueItem {
                key,
                track: track(n),
                origin: Origin::Manual,
            });
            let saved = Queue {
                items: rows.collect(),
                current: Some(1),
            };
            let mut queue = PlayQueue::new(Random::seeded(1));
            queue.load(saved.clone(), Some(damaged.to_vec()), Repeat::Off);
            queue.append(vec![track(20), track(21)], Origin::Manual);
            check(&queue);
            let distinct: HashSet<u64> = keys(&queue).into_iter().collect();
            assert_eq!(distinct.len(), 5);
            assert_eq!(queue.view().current, Some(1));
            // Put away and taken out again, they get none that another row had.
            let mut other = PlayQueue::new(Random::seeded(1));
            other.append(vec![track(30), track(31)], Origin::Manual);
            let before = keys(&other);
            other.take_over(&saved, Some(&damaged), Repeat::Off);
            other.append(vec![track(20), track(21)], Origin::Manual);
            check(&other);
            assert_eq!(other.items.len(), 5);
            assert!(keys(&other).iter().all(|key| !before.contains(key)));
        }
    }
}
