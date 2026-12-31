//! The person's own songs, and the playlists that are made of them by a rule.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OptionalExtension};
use sung_language::mark;
use sung_model::{
    Art, Collection, CollectionId, CollectionKind, Known, More, NotForMe, Playlist, Rules, Smart,
    SmartOrder, Table, Track, TrackId, Unheard, fold, has_words,
};

use crate::library::{COVERS, songs};
use crate::stale::{Part, Stale};
use crate::{Songs, StoreError, millis, table, tracks};

/// The songs that make up the library: liked, in a playlist, or a file of the person's own.
const OWNED: &str = "SELECT body FROM track WHERE id IN (
    SELECT track_id FROM liked UNION SELECT track_id FROM file WHERE NOT hidden UNION
    SELECT track_id FROM playlist_item JOIN playlist ON playlist.id = playlist_id
        WHERE NOT deleted)";

/// How many songs a mix holds.
const MIX: usize = 50;
/// What was not heard for so long is worth finding again.
const FORGOTTEN: Duration = Duration::from_hours(30 * 24);

/// The mixes in the order they are shown: how the id goes on after `mix:`, and the title.
const MIXES: [(&str, &str); 3] = [
    ("liked", mark!("Recently liked")),
    ("rediscover", mark!("Rediscover")),
    ("unplayed", mark!("Not played yet")),
];

/// The library's songs with what rules ask about, kept in memory from one change to the next.
#[derive(Debug, Default)]
pub(crate) struct Own {
    /// By id.
    pub(crate) songs: Songs,
    /// Those that are liked and since when, the last first.
    liked: Vec<(i64, Arc<Track>)>,
    /// When each song was heard last, for those that were. They need not be in the library.
    heard: HashMap<Arc<str>, i64>,
    /// The same in the order of time.
    times: BTreeSet<(i64, Arc<str>)>,
    /// What no mix has.
    pub(crate) unwanted: Arc<NotForMe>,
    /// Songs whose files were read again since this was brought up to date, which waits while files
    /// are looked through.
    behind: HashSet<TrackId>,
}

/// What became another in [`Own`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "each of them can be so without the others"
)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Renewed {
    /// Songs came, went or are described differently.
    pub(crate) songs: bool,
    /// A song that stayed has another picture.
    pub(crate) art: bool,
    pub(crate) liked: bool,
    pub(crate) heard: bool,
}

impl Renewed {
    /// This and what was another before.
    pub(crate) fn with(self, other: Self) -> Self {
        Self {
            songs: self.songs || other.songs,
            art: self.art || other.art,
            liked: self.liked || other.liked,
            heard: self.heard || other.heard,
        }
    }
}

impl Own {
    pub(crate) fn read(connection: &Connection) -> Result<Self, StoreError> {
        // Cheaper than to have the database sort all it knows of them.
        let mut songs = tracks::read(connection, OWNED, [])?;
        songs.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        let mut own = Self {
            songs: songs.into(),
            ..Self::default()
        };
        let mut statement = connection
            .prepare_cached("SELECT at, track_id FROM liked ORDER BY at DESC, track_id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let song = own
                .song(row.get_ref(1)?.as_str().map_err(rusqlite::Error::from)?)
                .cloned();
            if let Some(song) = song {
                own.liked.push((row.get(0)?, song));
            }
        }
        own.heard = connection
            .prepare_cached("SELECT track_id, max(at) FROM play GROUP BY track_id")?
            .query_map([], |row| Ok((row.get::<_, String>(0)?.into(), row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let times = own.heard.iter().map(|(id, at)| (*at, Arc::clone(id)));
        own.times = times.collect();
        Ok(own)
    }

    /// Brings it up to date. If something cannot be read it stays what it was.
    pub(crate) fn renew(
        &mut self,
        connection: &Connection,
        stale: &Stale,
    ) -> Result<Renewed, StoreError> {
        if stale.is_all() {
            *self = Self::read(connection)?;
            return Ok(Renewed {
                songs: true,
                art: true,
                liked: true,
                heard: true,
            });
        }
        let songs = self.other_songs(connection, stale)?;
        let mut statement =
            connection.prepare_cached("SELECT at FROM liked WHERE track_id = ?1")?;
        let mut liked = Vec::new();
        for id in stale.ids(Part::Liked) {
            let at: Option<i64> = statement.query_row([id], |row| row.get(0)).optional()?;
            liked.extend(at.map(|at| (at, id)));
        }
        let mut statement =
            connection.prepare_cached("SELECT max(at) FROM play WHERE track_id = ?1")?;
        let mut heard: Vec<(&str, Option<i64>)> = Vec::new();
        for id in stale.ids(Part::Heard) {
            heard.push((id, statement.query_row([id], |row| row.get(0))?));
        }

        // From here on nothing can fail.
        self.behind.clear();
        let replaced = |song: &Track| songs.get(&*song.id.0).and_then(Option::as_ref);
        let mut renewed = Renewed {
            songs: !songs.is_empty(),
            liked: stale.is(Part::Liked),
            ..Renewed::default()
        };
        let mut is_liked = false;
        if !songs.is_empty() {
            for (id, new) in &songs {
                let (Some(old), Some(new)) = (self.song(id), new) else {
                    continue;
                };
                renewed.art |= old.art != new.art;
                is_liked = true;
            }
            self.songs = merged(&self.songs, &songs);
        }
        if renewed.liked || is_liked {
            self.liked
                .retain(|(_, song)| !stale.has(Part::Liked, &song.id.0));
            for (_, song) in &mut self.liked {
                if let Some(new) = replaced(song) {
                    *song = Arc::clone(new);
                }
            }
            for (at, id) in liked {
                let song = self.song(id).cloned();
                self.liked.extend(song.map(|song| (at, song)));
            }
            self.liked.sort_by(|(a, one), (b, other)| {
                (Reverse(a), &one.id).cmp(&(Reverse(b), &other.id))
            });
            renewed.liked = true;
        }
        for (id, at) in heard {
            let before = self.heard.get_key_value(id);
            if before.map(|(_, at)| *at) == at {
                continue;
            }
            renewed.heard = true;
            let id = before.map_or_else(|| id.into(), |(id, _)| Arc::clone(id));
            if let Some(before) = self.heard.remove(&id) {
                self.times.remove(&(before, Arc::clone(&id)));
            }
            if let Some(at) = at {
                self.times.insert((at, Arc::clone(&id)));
                self.heard.insert(id, at);
            }
        }
        Ok(renewed)
    }

    /// The songs that came or are described differently, and those that went as `None`.
    fn other_songs<'a>(
        &self,
        connection: &Connection,
        stale: &'a Stale,
    ) -> Result<BTreeMap<&'a str, Option<Arc<Track>>>, StoreError> {
        let mut others = BTreeMap::new();
        for id in stale.ids(Part::Member).chain(stale.ids(Part::Song)) {
            let before = self.song(id);
            let is_ours = if stale.has(Part::Member, id) {
                stale.members.contains(id)
            } else {
                before.is_some()
            };
            if !is_ours {
                if before.is_some() {
                    others.insert(id, None);
                }
            } else if before.is_none() || stale.has(Part::Song, id) {
                let now = tracks::get(connection, id)?;
                if now.as_ref() != before {
                    others.insert(id, now);
                }
            }
        }
        Ok(others)
    }

    /// Has these songs read from the database until the next [`Self::renew`].
    pub(crate) fn fall_behind(&mut self, songs: &[Arc<Track>]) {
        self.behind.extend(songs.iter().map(|song| song.id.clone()));
    }

    /// How many songs are described here as they were before.
    pub(crate) fn behind(&self) -> usize {
        self.behind.len()
    }

    /// Whether a song is described here as it is in the database.
    pub(crate) fn is_current(&self, song: &Track) -> bool {
        !self.behind.contains(&song.id)
    }

    /// A song of the library.
    pub(crate) fn song(&self, id: &str) -> Option<&Arc<Track>> {
        let place = self.songs.binary_search_by(|song| (*song.id.0).cmp(id));
        self.songs.get(place.ok()?)
    }

    /// The liked songs, the last first.
    pub(crate) fn liked(&self) -> Vec<Arc<Track>> {
        self.liked
            .iter()
            .map(|(_, song)| Arc::clone(song))
            .collect()
    }

    /// What was heard after a time, the last first, and by id what was heard at once.
    pub(crate) fn heard_since(&self, since: i64) -> impl Iterator<Item = &Arc<str>> {
        let first: Arc<str> = "".into();
        let last = self.times.last().map(|(at, _)| *at);
        let before = first.clone();
        let times = std::iter::successors(last, move |at| {
            let mut earlier = self.times.range(..(*at, Arc::clone(&before)));
            earlier.next_back().map(|(at, _)| *at)
        });
        times
            .take_while(move |at| *at > since)
            .flat_map(move |at| {
                let all = self.times.range((at, Arc::clone(&first))..);
                all.take_while(move |(other, _)| *other == at)
            })
            .map(|(_, id)| id)
    }

    fn heard(&self, song: &Track) -> Option<i64> {
        self.heard.get(&*song.id.0).copied()
    }

    /// The mixes that have songs.
    pub(crate) fn mixes(&self) -> Vec<Collection> {
        let full = MIXES.iter().map(|(id, title)| {
            let songs = self.mix(id);
            (!songs.is_empty()).then(|| {
                let id = format!("{}{id}", CollectionId::MIX);
                summary(id.into(), (*title).into(), &songs)
            })
        });
        full.flatten().collect()
    }

    /// The songs of the mix with this name, without those that are not to play by themselves.
    fn mix(&self, name: &str) -> Vec<Arc<Track>> {
        let wanted = |song: &&Arc<Track>| !self.unwanted.leaves_out(song);
        match name {
            "liked" => {
                let songs = self.liked.iter().map(|(_, song)| song);
                songs.filter(wanted).take(MIX).cloned().collect()
            }
            "rediscover" => {
                let until = before(FORGOTTEN);
                let heard = self.times.iter().take_while(|(at, _)| *at <= until);
                let songs = heard.filter_map(|(_, id)| self.song(id));
                songs.filter(wanted).take(MIX).cloned().collect()
            }
            "unplayed" => {
                let is_new = |song: &&Arc<Track>| self.heard(song).is_none() && wanted(song);
                // Those liked last are the ones somebody meant to hear.
                let liked = self.liked.iter().map(|(_, song)| song).filter(is_new);
                let mut songs: Vec<_> = liked.take(MIX).cloned().collect();
                if songs.len() < MIX {
                    // All that are liked are here already.
                    let known: HashSet<Arc<str>> =
                        songs.iter().map(|song| Arc::clone(&song.id.0)).collect();
                    let others = self.songs.iter().filter(is_new);
                    let others = others.filter(|song| !known.contains(&song.id.0));
                    songs.extend(others.take(MIX - known.len()).cloned());
                }
                songs
            }
            _ => Vec::new(),
        }
    }

    /// The songs that fit, in the order the rules say. `table` is there if
    /// [`Rules::ask_table`] says that it is needed.
    pub(crate) fn fitting(&self, rules: &Rules, table: Option<&Table>) -> Vec<Arc<Track>> {
        let liked: HashSet<&str> = if rules.ask_likes() {
            self.liked.iter().map(|(_, song)| &*song.id.0).collect()
        } else {
            HashSet::new()
        };
        let nothing = Known::default();
        let nothing = &nothing;
        let known = move |song: &Track| {
            let known = table.and_then(|table| table.of(&song.id));
            known.unwrap_or(nothing)
        };
        let [title, artist, album, genre] =
            [&rules.title, &rules.artist, &rules.album, &rules.genre].map(|words| fold(words));
        // The second of two bounds only counts if it is not before the first.
        let to_year = rules.to_year.filter(|to| Some(*to) >= rules.from_year);
        let longest = rules.longest.filter(|most| Some(*most) >= rules.shortest);
        let plays_most = rules
            .plays_most
            .filter(|most| Some(*most) >= rules.plays_least);
        let seconds = |bound: u32| Duration::from_secs(bound.into());
        let has = |text: &str, words: &str| has_words(&fold(text), words);
        // Only what was asked for, so that nothing else is looked at.
        let mut all: Vec<Holds<'_>> = Vec::new();
        if let Some(source) = rules.source {
            all.push(Box::new(move |song| song.source == source));
        }
        if rules.liked {
            all.push(Box::new(move |song| liked.contains(&*song.id.0)));
        }
        match rules.unheard {
            Unheard::Any => {}
            Unheard::Never => all.push(Box::new(|song| self.heard(song).is_none())),
            Unheard::Days(days) => {
                let until = before(days_long(days));
                all.push(Box::new(move |song| {
                    self.heard(song).is_none_or(|at| at <= until)
                }));
            }
        }
        if let Some(least) = rules.shortest.map(seconds) {
            all.push(Box::new(move |song| {
                song.duration.is_some_and(|long| long >= least)
            }));
        }
        if let Some(most) = longest {
            // "At most 4 minutes" means a song that is shown as 4:00.
            let end = seconds(most.saturating_add(1));
            all.push(Box::new(move |song| {
                song.duration.is_some_and(|long| long < end)
            }));
        }
        if let Some(from) = rules.from_year {
            all.push(Box::new(move |song| {
                known(song).year.is_some_and(|year| year >= from)
            }));
        }
        if let Some(to) = to_year {
            all.push(Box::new(move |song| {
                known(song).year.is_some_and(|year| year <= to)
            }));
        }
        if !title.is_empty() {
            all.push(Box::new(move |song| has(&song.title, &title)));
        }
        if !artist.is_empty() {
            all.push(Box::new(move |song| has(&song.artist_line(), &artist)));
        }
        if !album.is_empty() {
            all.push(Box::new(move |song| {
                song.album.as_ref().is_some_and(|of| has(&of.title, &album))
            }));
        }
        if !genre.is_empty() {
            all.push(Box::new(move |song| {
                known(song)
                    .genre
                    .as_ref()
                    .is_some_and(|name| has(name, &genre))
            }));
        }
        if let Some(since) = rules.added.map(|days| before(days_long(days))) {
            all.push(Box::new(move |song| {
                known(song)
                    .added
                    .is_some_and(|at| at.cast_signed() >= since)
            }));
        }
        if let Some(least) = rules.plays_least {
            all.push(Box::new(move |song| known(song).plays >= least));
        }
        if let Some(most) = plays_most {
            all.push(Box::new(move |song| known(song).plays <= most));
        }
        if let Some(least) = rules.stars {
            all.push(Box::new(move |song| known(song).stars >= least));
        }
        let fits = |song: &Track| {
            if rules.any && !all.is_empty() {
                all.iter().any(|holds| holds(song))
            } else {
                all.iter().all(|holds| holds(song))
            }
        };
        let songs = self.songs.iter().filter(|song| fits(song));
        let mut songs: Vec<_> = songs.cloned().collect();
        self.arrange(&mut songs, rules.order, known);
        if let Some(most) = rules.most {
            songs.truncate(most.into());
        }
        songs
    }

    /// Puts songs in an order. What is equal in it is ordered by title.
    fn arrange<'a>(
        &self,
        songs: &mut [Arc<Track>],
        order: SmartOrder,
        known: impl Fn(&Track) -> &'a Known,
    ) {
        let title = |song: &Arc<Track>| (fold(&song.title), Arc::clone(&song.id.0));
        match order {
            SmartOrder::Title => songs.sort_by_cached_key(|song| fold(&song.title)),
            SmartOrder::Added => {
                songs.sort_by_cached_key(|song| (Reverse(known(song).added), title(song)));
            }
            SmartOrder::MostPlayed => {
                songs.sort_by_cached_key(|song| (Reverse(known(song).plays), title(song)));
            }
            SmartOrder::LastHeard => {
                songs.sort_by_cached_key(|song| (Reverse(self.heard(song)), title(song)));
            }
            // One that was never heard was not heard for longest.
            SmartOrder::LongestUnheard => {
                songs.sort_by_cached_key(|song| (self.heard(song), title(song)));
            }
            SmartOrder::Stars => {
                songs.sort_by_cached_key(|song| (Reverse(known(song).stars), title(song)));
            }
            SmartOrder::Newest => {
                songs.sort_by_cached_key(|song| (Reverse(known(song).year), title(song)));
            }
            // Another one each day, and the same all day long: a list that changes under the hand
            // cannot be played from.
            SmartOrder::Chance => {
                let today = millis(SystemTime::now()) / DAY;
                songs.sort_by_cached_key(|song| {
                    let mut hash = DefaultHasher::new();
                    (today, &song.id).hash(&mut hash);
                    hash.finish()
                });
            }
        }
    }
}

/// A day in milliseconds.
const DAY: i64 = 86_400_000;

/// Says whether a song keeps to a rule.
type Holds<'a> = Box<dyn Fn(&Track) -> bool + 'a>;

fn days_long(days: u16) -> Duration {
    Duration::from_hours(24 * u64::from(days))
}

/// The time that was so long ago.
fn before(long: Duration) -> i64 {
    let long = i64::try_from(long.as_millis()).unwrap_or(i64::MAX);
    millis(SystemTime::now()).saturating_sub(long)
}

/// Songs by id with some of them replaced, added, or taken out where there is `None`.
fn merged(songs: &Songs, others: &BTreeMap<&str, Option<Arc<Track>>>) -> Songs {
    let mut all = Vec::with_capacity(songs.len() + others.len());
    let mut others = others.iter().peekable();
    for song in &**songs {
        while let Some((_, new)) = others.next_if(|(id, _)| ***id < *song.id.0) {
            all.extend(new.clone());
        }
        match others.next_if(|(id, _)| ***id == *song.id.0) {
            Some((_, new)) => all.extend(new.clone()),
            None => all.push(Arc::clone(song)),
        }
    }
    all.extend(others.filter_map(|(_, new)| new.clone()));
    all.into()
}

/// The playlists that fill themselves.
pub(crate) fn all_smart(connection: &Connection) -> Result<Vec<Smart>, StoreError> {
    let mut statement = connection
        .prepare_cached("SELECT id, title, rules FROM smart WHERE NOT deleted ORDER BY id")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    rows.map(|row| read_smart(row?)).collect()
}

/// One of them.
pub(crate) fn smart(connection: &Connection, id: &str) -> Result<Option<Smart>, StoreError> {
    connection
        .prepare_cached("SELECT id, title, rules FROM smart WHERE id = ?1 AND NOT deleted")?
        .query_row([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .optional()?
        .map(read_smart)
        .transpose()
}

fn read_smart((id, title, rules): (String, String, String)) -> Result<Smart, StoreError> {
    Ok(Smart {
        id: ours(id.into()),
        title: title.into(),
        rules: serde_json::from_str(&rules)?,
    })
}

/// The page of a playlist that fills itself or of a mix. `None` if there is none of this name.
pub(crate) fn page(
    connection: &Connection,
    own: &Own,
    id: &Arc<str>,
) -> Result<Option<Playlist>, StoreError> {
    let (title, songs) = if let Some(mix) = id.strip_prefix(CollectionId::MIX) {
        let Some((_, title)) = MIXES.iter().find(|(name, _)| *name == mix) else {
            return Ok(None);
        };
        ((*title).into(), own.mix(mix))
    } else {
        let Some(smart) = smart(connection, id)? else {
            return Ok(None);
        };
        let rules = &smart.rules;
        let table = rules
            .ask_table()
            .then(|| table::read(connection))
            .transpose()?;
        let songs = own.fitting(rules, table.as_ref());
        (smart.title, songs)
    };
    Ok(Some(Playlist {
        summary: summary(Arc::clone(id), title, &songs),
        editable: false,
        more: More::End,
        tracks: songs.into(),
        show: None,
    }))
}

pub(crate) fn summary(id: Arc<str>, title: Arc<str>, tracks: &[Arc<Track>]) -> Collection {
    Collection {
        id: ours(id),
        title,
        detail: songs(u32::try_from(tracks.len()).unwrap_or(u32::MAX)).into(),
        art: Art::of_list(
            tracks
                .iter()
                .take(COVERS as usize)
                .filter_map(|track| track.art.as_ref()),
        ),
    }
}

/// The id of a playlist kept here.
pub(crate) fn ours(id: Arc<str>) -> CollectionId {
    CollectionId {
        kind: CollectionKind::Playlist,
        id,
    }
}
