//! Reading the library back as the interface sees it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use sung_model::{
    Album, Art, Artist, Collection, CollectionId, CollectionKind, Folder, Library, More, NotForMe,
    PageBody, Playlist, Queue, QueueItem, Shelf, Source, Track, TrackId, Unwanted, fold,
};

use crate::own::{Own, Renewed};
use crate::stale::{self, Part, Stale};
use crate::{
    SavedLyrics, SavedPlayer, StoreError, files, import, own, schema, sessions, table, tracks,
};

/// Marks an album or artist that no source has a page for, only songs in the library name it.
const LOCAL: &str = "library:";
/// How many songs history shows.
const HISTORY: usize = 200;
/// How many groups "Jump back in" can show.
const RECENT: u32 = 12;
/// How many searches are remembered.
const SEARCHES: u32 = 12;

/// The library as the interface sees it and what it is made of, kept from one change to the next so
/// that a change costs what it changes. It is as large as the library, and there is one.
#[derive(Debug)]
pub(crate) struct Kept {
    /// Also read by [`crate::Store::collection`]. Never held while anything waits.
    pub(crate) own: Arc<Mutex<Own>>,
    pub(crate) library: Arc<Library>,
    /// The playlists that somebody made, by id.
    lists: HashMap<String, Collection>,
    /// Until when the history was cleared.
    forgotten: i64,
    /// What became another in `own` and did not reach `library`, because something could not be
    /// read on the way.
    owed: Renewed,
    /// Where an older version may have left its library.
    old: Option<PathBuf>,
}

impl Kept {
    /// Reads all of it.
    pub(crate) fn read(connection: &Connection, old: Option<PathBuf>) -> Result<Self, StoreError> {
        let mut kept = Self {
            own: Arc::default(),
            library: Arc::default(),
            lists: HashMap::new(),
            forgotten: -1,
            owed: Renewed::default(),
            old,
        };
        kept.renew(connection, &Stale::all())?;
        Ok(kept)
    }

    /// Brings it up to date with what a connection noted since the last time, and returns whether
    /// anything is another one. Lists that are not are the same `Arc` as before.
    pub(crate) fn follow(&mut self, connection: &Connection) -> Result<bool, StoreError> {
        let stale = Stale::read(connection)?;
        let changed = self.renew(connection, &stale)?;
        stale::forget(connection)?;
        Ok(changed)
    }

    fn renew(&mut self, connection: &Connection, stale: &Stale) -> Result<bool, StoreError> {
        let mut own = self.own.lock();
        let new = own.renew(connection, stale)?.with(self.owed);
        self.owed = new;
        let before = &*self.library;
        let mut now = before.clone();
        now.ready = true;
        if new.liked {
            now.liked = keep(&before.liked, own.liked());
        }
        if new.songs {
            now.albums = keep(&before.albums, albums(&own.songs));
            now.artists = keep(&before.artists, artists(&own.songs));
        }
        // A time of 0 is "some time ago". It counts until the history is cleared.
        let forgotten = note(connection, FORGOTTEN)?.unwrap_or(-1_i64);
        if new.heard || stale.is(Part::Song) || forgotten != self.forgotten {
            let songs = history(connection, &own, &before.history, stale, forgotten)?;
            now.history = keep(&before.history, songs);
        }

        if stale.is_all() || new.art {
            // Any of them may show the picture that is another one now.
            let mut statement = connection.prepare_cached("SELECT id FROM playlist")?;
            let ids = statement.query_map([], |row| row.get(0))?;
            let ids = ids.collect::<Result<Vec<String>, _>>()?;
            renew_lists(connection, &mut self.lists, ids.iter().map(|id| &**id))?;
        } else {
            renew_lists(connection, &mut self.lists, stale.ids(Part::List))?;
        }
        let other_taste = stale.is(Part::Avoided);
        if other_taste {
            now.unwanted = Arc::new(NotForMe::new(unwanted(connection)?));
        }
        if stale.is(Part::Stars) {
            now.stars = Arc::new(stars(connection)?);
        }
        own.unwanted = Arc::clone(&now.unwanted);
        if stale.is(Part::Smart) {
            now.smart = keep(&before.smart, own::all_smart(connection)?);
        }
        let mut playlists: Vec<Collection> = self.lists.values().cloned().collect();
        let mut table = None;
        for one in &*now.smart {
            let was = before.smart.iter().find(|was| was.id == one.id);
            let shown = before.playlists.iter().find(|list| list.id == one.id);
            let rules = &one.rules;
            let is_other = was != Some(one)
                || new.songs
                || new.liked && rules.ask_likes()
                || new.heard && rules.ask_plays()
                || stale.is(Part::Stars) && rules.ask_stars()
                || stale.is(Part::Facts) && rules.ask_tags();
            if let Some(shown) = shown.filter(|_| !is_other) {
                playlists.push(shown.clone());
            } else {
                if rules.ask_table() && table.is_none() {
                    table = Some(table::read(connection)?);
                }
                let songs = own.fitting(rules, table.as_ref());
                let (id, title) = (Arc::clone(&one.id.id), Arc::clone(&one.title));
                playlists.push(own::summary(id, title, &songs));
            }
        }
        playlists.sort_by_cached_key(|list| (fold(&list.title), Arc::clone(&list.id.id)));
        now.playlists = keep(&before.playlists, playlists);
        if new.songs || new.liked || new.heard || other_taste {
            now.mixes = keep(&before.mixes, own.mixes());
        }
        drop(own);

        let pins = pins(connection)?
            .into_iter()
            .filter_map(|pin| as_now(&now, pin))
            .collect();
        now.pins = keep(&before.pins, pins);
        let rail: Vec<Collection> = note(connection, RAIL)?.unwrap_or_default();
        let rail = rail.into_iter().filter_map(|one| as_now(&now, one));
        now.rail = keep(&before.rail, rail.take(Library::PINS).collect());
        if stale.is_all() || stale.has(Part::Note, FOLDERS) {
            now.folders = keep(&before.folders, folders(connection)?);
        }
        // A session shows the song it is at.
        if stale.is(Part::Sessions) || stale.is(Part::Song) {
            now.sessions = keep(&before.sessions, sessions::all(connection)?);
        }
        let recent = connection
            .prepare_cached("SELECT body FROM recent ORDER BY at DESC, id LIMIT ?1")?
            .query_map([RECENT], |row| row.get::<_, String>(0))?
            .map(|body| Ok(serde_json::from_str(&body?)?))
            .collect::<Result<Vec<Collection>, StoreError>>()?;
        now.recent = keep(&before.recent, recent);
        let searches = connection
            .prepare_cached("SELECT query FROM search ORDER BY at DESC, query LIMIT ?1")?
            .query_map([SEARCHES], |row| row.get::<_, String>(0))?
            .map(|query| Ok(query?.into()))
            .collect::<Result<Vec<Arc<str>>, StoreError>>()?;
        now.searches = keep(&before.searches, searches);
        let imported = connection
            .query_row("SELECT 1 FROM note WHERE name = ?1", [import::DONE], |_| {
                Ok(())
            })
            .optional()?
            .is_some();
        let old = self.old.as_deref();
        now.importable = old
            .filter(|directory| !imported && directory.join(import::FILE).is_file())
            .map(Into::into);
        self.forgotten = forgotten;
        self.owed = Renewed::default();
        let changed = new.songs || now != *before;
        if changed {
            self.library = Arc::new(now);
        }
        Ok(changed)
    }
}

/// The songs heard last that are not forgotten. One that is in `before` and was not noted is as it
/// was.
fn history(
    connection: &Connection,
    own: &Own,
    before: &[Arc<Track>],
    stale: &Stale,
    forgotten: i64,
) -> Result<Vec<Arc<Track>>, StoreError> {
    let before: HashMap<&str, &Arc<Track>> =
        before.iter().map(|song| (&*song.id.0, song)).collect();
    let mut songs = Vec::new();
    for id in own.heard_since(forgotten) {
        let known = before.get(&**id).copied();
        let known = known.filter(|_| !stale.has(Part::Song, id));
        songs.extend(match own.song(id).or(known) {
            Some(song) => Some(Arc::clone(song)),
            None => tracks::get(connection, id)?,
        });
        if songs.len() == HISTORY {
            break;
        }
    }
    Ok(songs)
}

/// Reads the summaries of these playlists again.
fn renew_lists<'a>(
    connection: &Connection,
    lists: &mut HashMap<String, Collection>,
    ids: impl Iterator<Item = &'a str>,
) -> Result<(), StoreError> {
    for id in ids {
        match summary(connection, id)? {
            Some(list) => lists.insert(id.to_owned(), list),
            None => lists.remove(id),
        };
    }
    Ok(())
}

/// A group that was put somewhere, as it is now. The title and the songs of a playlist may have
/// changed, or it may be gone.
fn as_now(library: &Library, group: Collection) -> Option<Collection> {
    if group.id.kind != CollectionKind::Playlist {
        return Some(group);
    }
    let mut kept = library.playlists.iter().chain(&*library.mixes);
    kept.find(|kept| kept.id == group.id).cloned()
}

/// The note with the folders of the playlists.
pub(crate) const FOLDERS: &str = "folders";
/// The note with what is kept in the rail.
pub(crate) const RAIL: &str = "rail";

/// The folders of the playlists.
pub(crate) fn folders(connection: &Connection) -> Result<Vec<Folder>, StoreError> {
    let all: Option<Vec<Folder>> = note(connection, FOLDERS)?;
    Ok(Folder::bounded(all.unwrap_or_default()))
}

fn stars(connection: &Connection) -> Result<HashMap<TrackId, u8>, StoreError> {
    connection
        .prepare_cached("SELECT track_id, stars FROM stars")?
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))?
        .map(|row| row.map(|(id, stars)| (TrackId(id.into()), stars)))
        .collect::<Result<_, _>>()
        .map_err(StoreError::from)
}

/// What is left out of what plays by itself, the last first.
pub(crate) fn unwanted(connection: &Connection) -> Result<Vec<Unwanted>, StoreError> {
    connection
        .prepare_cached("SELECT body FROM avoided ORDER BY at DESC, id")?
        .query_map([], |row| row.get::<_, String>(0))?
        // As many as can be put there, in case another program put in more.
        .take(Unwanted::MOST)
        .map(|body| Ok(serde_json::from_str(&body?)?))
        .collect()
}

/// What is pinned, as it was then.
pub(crate) fn pins(connection: &Connection) -> Result<Vec<Collection>, StoreError> {
    connection
        .prepare_cached("SELECT body FROM pin ORDER BY rank")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|body| Ok(serde_json::from_str(&body?)?))
        .collect()
}

fn keep<T: PartialEq>(before: &Arc<[T]>, now: Vec<T>) -> Arc<[T]> {
    if **before == *now {
        Arc::clone(before)
    } else {
        now.into()
    }
}

/// A playlist that somebody made as a tile shows it.
fn summary(connection: &Connection, id: &str) -> Result<Option<Collection>, StoreError> {
    let found: Option<(String, Option<String>)> = connection
        .prepare_cached("SELECT title, art FROM playlist WHERE id = ?1 AND NOT deleted")?
        .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let Some((title, art)) = found else {
        return Ok(None);
    };
    let count: u32 = connection
        .prepare_cached("SELECT count(*) FROM playlist_item WHERE playlist_id = ?1")?
        .query_row([id], |row| row.get(0))?;
    let art = if let Some(art) = art {
        Some(Art(art.into()))
    } else {
        let covers: Vec<Art> = connection
            .prepare_cached(
                "SELECT json_extract(body, '$.art') AS art FROM playlist_item
                     JOIN track ON track.id = track_id
                     WHERE playlist_id = ?1 AND rank < ?2 AND art IS NOT NULL ORDER BY rank",
            )?
            .query_map(params![id, COVERS], |row| {
                row.get::<_, String>(0).map(|art| Art(art.into()))
            })?
            .collect::<Result<_, _>>()?;
        Art::of_list(covers.iter())
    };
    Ok(Some(Collection {
        id: own::ours(id.into()),
        title: title.into(),
        detail: songs(count).into(),
        art,
    }))
}

/// How many songs of a list are looked at for its picture.
pub(crate) const COVERS: u32 = 64;

/// "1 song", "12 songs".
pub(crate) fn songs(count: u32) -> String {
    if count == 1 {
        "1 song".into()
    } else {
        format!("{count} songs")
    }
}

/// The key two songs share when they are from the same album: the source's id, or without one
/// the title and the main artist.
pub(crate) fn album_key(track: &Track) -> Option<Arc<str>> {
    let album = track.album.as_ref()?;
    Some(album.id.clone().unwrap_or_else(|| {
        let artist = track.artists.first().map_or("", |artist| &*artist.name);
        format!("{LOCAL}{}\u{1f}{artist}", album.title).into()
    }))
}

/// The same for the main artist.
pub(crate) fn artist_key(track: &Track) -> Option<Arc<str>> {
    let artist = track.artists.first()?;
    let id = artist.id.clone();
    Some(id.unwrap_or_else(|| format!("{LOCAL}{}", artist.name.to_lowercase()).into()))
}

/// Groups songs by a key into tiles sorted by title. `name` gives a song's idea of the title and
/// the line under it.
fn group<'a>(
    owned: &'a [Arc<Track>],
    kind: CollectionKind,
    key: fn(&Track) -> Option<Arc<str>>,
    name: impl Fn(&'a Track) -> (&'a Arc<str>, String),
) -> Vec<Collection> {
    let mut groups: HashMap<Arc<str>, (Collection, u32)> = HashMap::new();
    for track in owned {
        let Some(id) = key(track) else { continue };
        let (title, detail) = name(track);
        let (group, count) = groups.entry(Arc::clone(&id)).or_insert_with(|| {
            let id = CollectionId { kind, id };
            let summary = Collection {
                id,
                title: Arc::clone(title),
                detail: detail.into(),
                art: track.art.clone(),
            };
            (summary, 0)
        });
        *count += 1;
        // A guest makes the artist read "A, B" under A's id. The shortest name is A's own.
        if title.len() < group.title.len() {
            group.title = Arc::clone(title);
        }
        if group.art.is_none() {
            group.art.clone_from(&track.art);
        }
    }
    let mut groups: Vec<_> = groups
        .into_values()
        .map(|(mut group, count)| {
            if group.detail.is_empty() {
                group.detail = songs(count).into();
            }
            group
        })
        .collect();
    groups.sort_by_cached_key(|group| (group.title.to_lowercase(), Arc::clone(&group.id.id)));
    groups
}

fn albums(owned: &[Arc<Track>]) -> Vec<Collection> {
    static NONE: std::sync::LazyLock<Arc<str>> = std::sync::LazyLock::new(|| "".into());
    group(owned, CollectionKind::Album, album_key, |track| {
        let title = track.album.as_ref().map_or(&*NONE, |album| &album.title);
        // The album of a file says itself whose it is, which matters if its songs have guests.
        let id = track.album.as_ref().and_then(|album| album.id.as_deref());
        let owner = id.filter(|_| track.source == Source::Local);
        let owner = owner.and_then(|id| id.split_once('\u{1f}'));
        let line = owner.map(|(_, artist)| artist.to_owned());
        (title, line.unwrap_or_else(|| track.artist_line()))
    })
}

fn artists(owned: &[Arc<Track>]) -> Vec<Collection> {
    static NONE: std::sync::LazyLock<Arc<str>> = std::sync::LazyLock::new(|| "".into());
    group(owned, CollectionKind::Artist, artist_key, |track| {
        let name = track.artists.first().map_or(&*NONE, |artist| &artist.name);
        (name, String::new())
    })
}

/// See [`crate::Store::collection`].
pub(crate) fn collection(
    connection: &Connection,
    own: &Mutex<Own>,
    id: &CollectionId,
) -> Result<Option<PageBody>, StoreError> {
    match id.kind {
        CollectionKind::Liked => {
            let liked: Arc<[_]> = own.lock().liked().into();
            Ok(Some(PageBody::Playlist(Playlist {
                summary: Collection {
                    id: id.clone(),
                    title: "Liked songs".into(),
                    detail: songs(u32::try_from(liked.len()).unwrap_or(u32::MAX)).into(),
                    art: None,
                },
                editable: false,
                more: More::End,
                tracks: liked,
                show: None,
            })))
        }
        CollectionKind::Playlist if id.is_smart() || id.is_mix() => {
            Ok(own::page(connection, &own.lock(), &id.id)?.map(PageBody::Playlist))
        }
        CollectionKind::Playlist => Ok(playlist(connection, &id.id)?.map(PageBody::Playlist)),
        CollectionKind::Album if id.id.starts_with(LOCAL) => {
            let owned = Arc::clone(&own.lock().songs);
            let Some(summary) = albums(&owned).into_iter().find(|album| album.id == *id) else {
                return Ok(None);
            };
            let ours = |track: &&Arc<Track>| album_key(track).as_ref() == Some(&id.id);
            let mut tracks: Vec<_> = owned.iter().filter(ours).cloned().collect();
            tracks.sort_by(|a, b| a.title.cmp(&b.title));
            let artists = tracks.first().map(|track| track.artists.clone());
            Ok(Some(PageBody::Album(Album {
                summary,
                artists: artists.unwrap_or_default(),
                year: None,
                tracks: tracks.into(),
                discs: Arc::default(),
                extra: Arc::default(),
            })))
        }
        CollectionKind::Artist if id.id.starts_with(LOCAL) => {
            let owned = Arc::clone(&own.lock().songs);
            let Some(summary) = artists(&owned).into_iter().find(|artist| artist.id == *id) else {
                return Ok(None);
            };
            let ours = |track: &&Arc<Track>| artist_key(track).as_ref() == Some(&id.id);
            let mut tracks: Vec<_> = owned.iter().filter(ours).cloned().collect();
            tracks.sort_by(|a, b| a.title.cmp(&b.title));
            let albums = albums(&tracks);
            let shelves: Vec<Shelf> = if albums.is_empty() {
                Vec::new()
            } else {
                vec![Shelf {
                    title: "Albums".into(),
                    items: albums.into(),
                }]
            };
            Ok(Some(PageBody::Artist(Artist {
                summary,
                popular: tracks.into(),
                shelves: shelves.into(),
                extra: Arc::default(),
            })))
        }
        CollectionKind::Album | CollectionKind::Artist | CollectionKind::OnlinePlaylist => {
            files::page(connection, id)
        }
    }
}

/// A playlist kept here, with its songs.
pub(crate) fn playlist(connection: &Connection, id: &str) -> Result<Option<Playlist>, StoreError> {
    let Some(summary) = summary(connection, id)? else {
        return Ok(None);
    };
    Ok(Some(Playlist {
        summary,
        editable: true,
        more: More::End,
        tracks: tracks::read(
            connection,
            "SELECT body FROM playlist_item JOIN track ON track.id = track_id
             WHERE playlist_id = ?1 ORDER BY rank",
            [id],
        )?
        .into(),
        show: None,
    }))
}

/// See [`crate::Store::lyrics`].
pub(crate) fn lyrics(connection: &Connection, id: &TrackId) -> Result<SavedLyrics, StoreError> {
    Ok(connection
        .prepare_cached("SELECT text, shift FROM lyrics WHERE track_id = ?1")?
        .query_row([&*id.0], |row| {
            Ok(SavedLyrics {
                text: row.get(0)?,
                shift: row.get(1)?,
            })
        })
        .optional()?
        .unwrap_or_default())
}

/// The most bytes that the words of the person's own take together.
const WORDS: i64 = 8 << 20;

/// Keeps words for a song, or forgets them. Returns whether there was room.
pub(crate) fn put_words(
    connection: &Connection,
    id: &TrackId,
    text: Option<&str>,
) -> Result<bool, StoreError> {
    let others: i64 = connection.query_row(
        "SELECT coalesce(sum(length(CAST(text AS BLOB))), 0) FROM lyrics WHERE track_id != ?1",
        [&*id.0],
        |row| row.get(0),
    )?;
    let new = text.map_or(0, str::len);
    if i64::try_from(new).unwrap_or(i64::MAX) > WORDS.saturating_sub(others) {
        return Ok(false);
    }
    connection.execute(
        "INSERT INTO lyrics (track_id, text) VALUES (?1, ?2)
         ON CONFLICT (track_id) DO UPDATE SET text = excluded.text",
        params![&*id.0, text],
    )?;
    forget_empty(connection, id)?;
    Ok(true)
}

/// Keeps by how many milliseconds the words of a song come later.
pub(crate) fn put_shift(connection: &Connection, id: &TrackId, by: i32) -> Result<(), StoreError> {
    connection
        .prepare_cached(
            "INSERT INTO lyrics (track_id, shift) VALUES (?1, ?2)
             ON CONFLICT (track_id) DO UPDATE SET shift = excluded.shift",
        )?
        .execute(params![&*id.0, by])?;
    forget_empty(connection, id)
}

fn forget_empty(connection: &Connection, id: &TrackId) -> Result<(), StoreError> {
    connection
        .prepare_cached("DELETE FROM lyrics WHERE track_id = ?1 AND text IS NULL AND shift = 0")?
        .execute([&*id.0])?;
    Ok(())
}

/// The name of the note that holds [`SavedPlayer`].
pub(crate) const PLAYER: &str = "player";
/// The name of the note that holds [`SavedPlayer::unshuffled`]. It is as long as the queue, while
/// the player is saved every few seconds.
pub(crate) const ORDER: &str = "order";
/// The name of the note that holds the current queue row's key.
pub(crate) const CURRENT: &str = "current";
/// The name of the note that holds how much louder some songs are wanted.
pub(crate) const TRIMS: &str = "trims";
/// The name of the note that holds where long recordings were left.
pub(crate) const MARKS: &str = "marks";
/// The name of the note that holds what moves the covers of some songs.
pub(crate) const FILMS: &str = "films";
/// The name of the note that holds the covers that were found for songs.
pub(crate) const FINDS: &str = "finds";
/// The name of the note that holds the last Home of the catalogue.
pub(crate) const HOME: &str = "home";
/// The name of the note that holds how the window was drawn.
pub(crate) const SIGHT: &str = "sight";
/// The name of the note that holds where the window was.
pub(crate) const PLACE: &str = "place";
/// The name of the note that holds what was listened to and has not been told to others.
pub(crate) const LISTENS: &str = "listens";
/// The name of the note that holds until when the history was cleared.
pub(crate) const FORGOTTEN: &str = "forgotten";
/// The name of the note that holds until when the statistics were cleared.
pub(crate) const COUNTED: &str = "counted";

/// Reads the queue and the player as they were left. A song of the library is shared with it.
pub(crate) fn read_player(
    connection: &Connection,
    own: &Own,
) -> Result<(Queue, SavedPlayer), StoreError> {
    let mut statement =
        connection.prepare("SELECT track_id, item_key, origin FROM queue_item ORDER BY rank")?;
    let mut rows = statement.query([])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let track = match own.song(&id) {
            Some(track) => Some(Arc::clone(track)),
            None => tracks::get(connection, &id)?,
        };
        let Some(track) = track else { continue };
        items.push(QueueItem {
            track,
            // SQLite's integers are signed. Keys are written with the same cast.
            key: row.get::<_, i64>(1)?.cast_unsigned(),
            origin: serde_json::from_str(&row.get::<_, String>(2)?)?,
        });
    }
    let current: Option<u64> = note(connection, CURRENT)?.flatten();
    let current = current.and_then(|key| items.iter().position(|item| item.key == key));
    let mut player: SavedPlayer = note(connection, PLAYER)?.unwrap_or_default();
    if player.unshuffled.is_none() {
        player.unshuffled = note(connection, ORDER)?.flatten();
    }
    let items = items.into();
    Ok((Queue { items, current }, player))
}

/// A small value kept by name. One that cannot be read is damage like any other: taken as absent
/// it would be written over by the next change.
pub(crate) fn note<T: serde::de::DeserializeOwned>(
    connection: &Connection,
    name: &str,
) -> Result<Option<T>, StoreError> {
    let text: Option<String> = connection
        .query_row("SELECT value FROM note WHERE name = ?1", [name], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(text.map(|text| serde_json::from_str(&text)).transpose()?)
}

/// The same for what can be fetched or found out again: nothing is lost with one that cannot be
/// read.
pub(crate) fn passing_note<T: serde::de::DeserializeOwned>(
    connection: &Connection,
    name: &str,
) -> Result<Option<T>, StoreError> {
    match note(connection, name) {
        Err(error) if schema::is_damage(&error) => Ok(None),
        other => other,
    }
}
