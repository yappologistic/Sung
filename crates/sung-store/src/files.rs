//! The person's own files: which there are, in which folders, and what they are grouped by.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use sung_language::tr;
use sung_model::{
    Album, Art, Artist, ArtistRef, Collection, CollectionId, CollectionKind, Files, More,
    MusicFolder, PageBody, Playlist, Scan, SearchFilter, SearchResults, Shelf, Source, Track,
    TrackId, View, fold,
};

use crate::index::Index;
use crate::library::songs;
use crate::own::Own;
use crate::{KnownFile, Marks, OwnFile, StoreError, tags, tracks};

/// How many songs, and how many groups of each kind, a search for a little of everything shows.
const SOME: (usize, usize) = (25, 12);
/// How many a search for one kind shows.
const MOST: usize = 200;

/// The songs of the person's files, those that were taken out left out.
const FROM: &str = "FROM file JOIN track ON track.id = track_id WHERE NOT hidden";

/// A folder is refused if it is in another one, takes the place of those in it, and there is an
/// end to them.
pub(crate) fn add_folder(connection: &Connection, path: &Path) -> Result<(), StoreError> {
    let Some(name) = path.to_str().filter(|_| path.has_root()) else {
        return Err(StoreError::Import(tr!(
            "That folder's name cannot be kept."
        )));
    };
    let folders = folders(connection)?;
    if folders.iter().any(|folder| path.starts_with(folder)) {
        return Err(StoreError::Full(tr!(
            "That folder is looked through already."
        )));
    }
    for within in folders.iter().filter(|folder| folder.starts_with(path)) {
        connection.execute("DELETE FROM folder WHERE path = ?1", [text(within)])?;
    }
    if folders.len() >= Files::FOLDERS {
        return Err(StoreError::Full(tr!(
            "There can be at most 64 music folders."
        )));
    }
    connection.execute(
        "INSERT INTO folder (path, rank) SELECT ?1, coalesce(max(rank) + 1, 0) FROM folder",
        [name],
    )?;
    // What was taken out before is wanted again, and none of it is alone any more.
    connection.execute(
        "UPDATE file SET hidden = 0, alone = 0 WHERE path > ?1 AND path < ?2",
        between(name),
    )?;
    Ok(())
}

/// Adds folders another library had, but for those that are here already or too many.
pub(crate) fn add_folders<'a>(
    connection: &Connection,
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), StoreError> {
    for path in paths {
        match add_folder(connection, Path::new(path)) {
            Err(StoreError::Full(_) | StoreError::Import(_)) => {}
            other => other?,
        }
    }
    Ok(())
}

/// Its songs go with it, those that were added by themselves as well: they are in it.
pub(crate) fn remove_folder(connection: &Connection, path: &Path) -> Result<(), StoreError> {
    let removed = connection.execute("DELETE FROM folder WHERE path = ?1", [text(path)])?;
    if removed > 0 {
        connection.execute(
            "DELETE FROM file WHERE path > ?1 AND path < ?2",
            between(&text(path)),
        )?;
    }
    Ok(())
}

pub(crate) fn folders(connection: &Connection) -> Result<Vec<PathBuf>, StoreError> {
    let mut statement = connection.prepare_cached("SELECT path FROM folder ORDER BY rank")?;
    let rows = statement.query_map([], |row| Ok(PathBuf::from(row.get::<_, String>(0)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// What every path in a folder is between: `/` comes just before `0`, and on Windows `\` before `]`.
fn between(folder: &str) -> [String; 2] {
    let (sign, next) = if cfg!(windows) && folder.contains('\\') {
        ('\\', ']')
    } else {
        ('/', '0')
    };
    let folder = folder.trim_end_matches(sign);
    [format!("{folder}{sign}"), format!("{folder}{next}")]
}

/// Every file, for [`crate::Store::files`].
pub(crate) fn known(connection: &Connection) -> Result<Vec<KnownFile>, StoreError> {
    let mut statement = connection.prepare("SELECT path, track_id, stamp, gone FROM file")?;
    let rows = statement.query_map([], |row| {
        let path = PathBuf::from(row.get::<_, String>(0)?);
        let id = TrackId(row.get::<_, String>(1)?.into());
        Ok((path, id, row.get(2)?, row.get(3)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Keeps files that were read, in place of what was known about them. Returns the songs that were
/// known and are others now.
pub(crate) fn put(
    connection: &Connection,
    files: &[OwnFile],
) -> Result<Vec<Arc<Track>>, StoreError> {
    let folders = folders(connection)?;
    let mut changed = Vec::new();
    for file in files {
        let track = &file.track;
        let before = tracks::get(connection, &track.id.0)?;
        if before.as_deref() != Some(track) {
            tracks::replace(connection, track)?;
            if before.is_some() {
                changed.push(Arc::new(track.clone()));
            }
        }
        tags::replace(connection, &track.id, &file.tags)?;
        // One that was there before this was noted is as old as its file says.
        let is_known = connection
            .prepare_cached("SELECT 1 FROM file WHERE track_id = ?1")?
            .exists([&*track.id.0])?;
        if !is_known {
            tracks::arrive(connection, &track.id)?;
        }
        let group = |id: Option<&Arc<str>>| id.map(ToString::to_string);
        let folder = file.path.parent().map_or_default(text);
        let alone = !folders.iter().any(|folder| file.path.starts_with(folder));
        connection
            .prepare_cached("DELETE FROM file WHERE path = ?1 AND track_id != ?2")?
            .execute(params![text(&file.path), &*track.id.0])?;
        connection
            .prepare_cached(
                "INSERT INTO file (track_id, path, folder, stamp, album, artist, genre, disc,
                     number, alone)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT (track_id) DO UPDATE SET path = excluded.path,
                     folder = excluded.folder, stamp = excluded.stamp, album = excluded.album,
                     artist = excluded.artist, genre = excluded.genre, disc = excluded.disc,
                     number = excluded.number, alone = excluded.alone, gone = 0,
                     hidden = CASE WHEN ?11 THEN 0 ELSE hidden END",
            )?
            .execute(params![
                &*track.id.0,
                text(&file.path),
                folder,
                file.stamp,
                group(track.album.as_ref().and_then(|album| album.id.as_ref())),
                group(track.artists.first().and_then(|artist| artist.id.as_ref())),
                file.tags.genre.as_deref(),
                file.tags.disc,
                file.tags.number,
                alone,
                file.by_hand
            ])?;
    }
    Ok(changed)
}

/// Marks what is gone, what is back, and which folders are not there.
pub(crate) fn mark(connection: &Connection, marks: &Marks) -> Result<(), StoreError> {
    for (ids, gone) in [(&marks.gone, true), (&marks.back, false)] {
        for id in ids {
            connection
                .prepare_cached("UPDATE file SET gone = ?2 WHERE track_id = ?1")?
                .execute(params![&*id.0, gone])?;
        }
    }
    connection.execute("UPDATE folder SET is_there = 1", [])?;
    for folder in &marks.absent {
        connection.execute(
            "UPDATE folder SET is_there = 0 WHERE path = ?1",
            [text(folder)],
        )?;
    }
    Ok(())
}

/// Takes songs out until somebody adds them by hand, or lets them back in. The next look through
/// their folder does not bring them back.
pub(crate) fn hide(connection: &Connection, ids: &[TrackId], hide: bool) -> Result<(), StoreError> {
    for id in ids {
        connection
            .prepare_cached("UPDATE file SET hidden = ?2 WHERE track_id = ?1")?
            .execute(params![&*id.0, hide])?;
    }
    Ok(())
}

/// The files as the interface sees them. Nobody is looking.
pub(crate) fn view(connection: &Connection) -> Result<Files, StoreError> {
    let count = |range: Option<[String; 2]>| -> Result<usize, StoreError> {
        let count: u32 = match range {
            Some(range) => connection
                .prepare_cached(
                    "SELECT count(*) FROM file WHERE NOT hidden AND path > ?1 AND path < ?2",
                )?
                .query_row(range, |row| row.get(0))?,
            None => connection
                .prepare_cached("SELECT count(*) FROM file WHERE NOT hidden")?
                .query_row([], |row| row.get(0))?,
        };
        Ok(usize::try_from(count).unwrap_or(usize::MAX))
    };
    let mut statement =
        connection.prepare_cached("SELECT path, is_there FROM folder ORDER BY rank")?;
    let folders = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .map(|row| {
            let (path, is_there): (String, bool) = row?;
            Ok(MusicFolder {
                songs: count(Some(between(&path)))?,
                path: Path::new(&path).into(),
                is_there,
            })
        })
        .collect::<Result<_, StoreError>>()?;
    let gone = tracks::read(connection, &format!("SELECT body {FROM} AND gone"), [])?;
    Ok(Files {
        folders,
        songs: count(None)?,
        genres: connection
            .prepare_cached("SELECT 1 FROM file WHERE genre IS NOT NULL AND NOT hidden LIMIT 1")?
            .exists([])?,
        scan: Scan::Idle,
        gone: Arc::new(
            gone.into_iter()
                .map(|song| (song.id.clone(), song))
                .collect(),
        ),
    })
}

/// All of them by id. Those of the library are the ones it has, so that a page of a hundred thousand
/// songs is neither read again nor there twice.
pub(crate) fn all(
    connection: &Connection,
    own: &Mutex<Own>,
) -> Result<Vec<Arc<Track>>, StoreError> {
    let mut statement = connection
        .prepare_cached("SELECT track_id FROM file WHERE NOT hidden ORDER BY track_id")?;
    let mut ids = statement.query([])?;
    // The writer waits for the lock, so what is not there is read when it is free again.
    let (mut songs, mut others) = (Vec::new(), Vec::new());
    let own = own.lock();
    let mut known = own.songs.iter().peekable();
    while let Some(row) = ids.next()? {
        let id = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
        while known.next_if(|song| *song.id.0 < *id).is_some() {}
        match known.next_if(|song| *song.id.0 == *id && own.is_current(song)) {
            Some(song) => songs.push(Arc::clone(song)),
            None => others.push(id.to_owned()),
        }
    }
    drop(own);
    for id in others {
        songs.extend(tracks::get(connection, &id)?);
    }
    Ok(songs)
}

/// A part of the person's files. `None` for one that they do not have.
pub(crate) fn browse(
    connection: &Connection,
    own: &Mutex<Own>,
    view: View,
) -> Result<Option<SearchResults>, StoreError> {
    let mut found = SearchResults::default();
    match view {
        View::Songs => {
            let mut all = all(connection, own)?;
            all.sort_by_cached_key(|song| (fold(&song.title), Arc::clone(&song.id.0)));
            found.tracks = all.into();
        }
        View::Albums => found.albums = groups(connection, Group::Album, None)?.into(),
        View::Artists => found.artists = groups(connection, Group::Artist, None)?.into(),
        View::Genres => found.playlists = groups(connection, Group::Genre, None)?.into(),
        View::Folders => found.playlists = groups(connection, Group::Folder, None)?.into(),
        View::Playlists | View::Discover | View::Liked => return Ok(None),
    }
    Ok(Some(found))
}

/// Files whose title, artist or album has all the words, and the groups that have.
pub(crate) fn find(
    connection: &Connection,
    own: &Mutex<Own>,
    index: &mut Index,
    words: &str,
    filter: SearchFilter,
) -> Result<SearchResults, StoreError> {
    index.renew(connection, own)?;
    let words = fold(words);
    let wants = |one| filter == SearchFilter::All || filter == one;
    let (some_songs, some_groups) = if filter == SearchFilter::All {
        SOME
    } else {
        (MOST, MOST)
    };
    let mut found = SearchResults::default();
    if wants(SearchFilter::Songs) {
        found.tracks = index.songs(&words, some_songs).into();
    }
    if wants(SearchFilter::Albums) {
        found.albums = index.groups(connection, Group::Album, &words, some_groups)?;
    }
    if wants(SearchFilter::Artists) {
        found.artists = index.groups(connection, Group::Artist, &words, some_groups)?;
    }
    Ok(found)
}

/// What files are put together by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Album,
    Artist,
    Genre,
    Folder,
}

impl Group {
    fn column(self) -> &'static str {
        match self {
            Self::Album => "album",
            Self::Artist => "artist",
            Self::Genre => "genre",
            Self::Folder => "folder",
        }
    }

    /// The group that an id stands for, and what its column then holds.
    fn of(id: &CollectionId) -> Option<(Self, &str)> {
        match id.kind {
            CollectionKind::Album => Some((Self::Album, &id.id)),
            CollectionKind::Artist => Some((Self::Artist, &id.id)),
            CollectionKind::OnlinePlaylist => {
                let genre = || {
                    id.id
                        .strip_prefix("local_")?
                        .strip_prefix(CollectionId::GENRE)
                };
                match id.id.strip_prefix(CollectionId::FOLDER) {
                    Some(folder) => Some((Self::Folder, folder)),
                    None => Some((Self::Genre, genre()?)),
                }
            }
            CollectionKind::Playlist | CollectionKind::Liked => None,
        }
    }

    /// The tile for a group. `song` is any of it.
    fn tile(self, value: &str, song: &Track, count: u32, art: Option<Art>) -> Collection {
        let online = CollectionKind::OnlinePlaylist;
        let (kind, id, title, detail) = match self {
            Self::Album => {
                let (_, artist) = value.split_once('\u{1f}').unwrap_or_default();
                let title = song.album.as_ref().map(|album| Arc::clone(&album.title));
                let title = title.unwrap_or_default();
                (
                    CollectionKind::Album,
                    value.to_owned(),
                    title,
                    artist.to_owned(),
                )
            }
            Self::Artist => {
                let name = song.artists.first().map(|artist| Arc::clone(&artist.name));
                let name = name.unwrap_or_default();
                (CollectionKind::Artist, value.to_owned(), name, songs(count))
            }
            Self::Genre => {
                let id = format!("local_{}{value}", CollectionId::GENRE);
                (online, id, value.into(), songs(count))
            }
            Self::Folder => {
                let name = Path::new(value).file_name().and_then(|name| name.to_str());
                let id = format!("{}{value}", CollectionId::FOLDER);
                (online, id, name.unwrap_or(value).into(), songs(count))
            }
        };
        Collection {
            id: CollectionId {
                kind,
                id: id.into(),
            },
            title,
            detail: detail.into(),
            art,
        }
    }
}

/// Every group of a kind, or the albums of one artist, by title.
pub(crate) fn groups(
    connection: &Connection,
    group: Group,
    artist: Option<&str>,
) -> Result<Vec<Collection>, StoreError> {
    let column = group.column();
    let mut statement = connection.prepare_cached(&format!(
        "SELECT body, {column}, count(*), min(json_extract(body, '$.art')) {FROM}
         AND {column} IS NOT NULL AND (?1 IS NULL OR artist = ?1) GROUP BY {column}"
    ))?;
    let mut rows = statement.query([artist])?;
    let mut tiles = Vec::new();
    while let Some(row) = rows.next()? {
        let song = tracks::from_row(row, 0)?;
        let value: String = row.get(1)?;
        let art = row.get::<_, Option<String>>(3)?;
        tiles.push(group.tile(&value, &song, row.get(2)?, art.map(|art| Art(art.into()))));
    }
    tiles.sort_by_cached_key(|tile| (fold(&tile.title), Arc::clone(&tile.id.id)));
    Ok(tiles)
}

/// The page of a group of files. `None` if there is none, or it is no such group.
pub(crate) fn page(
    connection: &Connection,
    id: &CollectionId,
) -> Result<Option<PageBody>, StoreError> {
    if Source::of(&id.id) != Source::Local {
        return Ok(None);
    }
    let Some((group, value)) = Group::of(id) else {
        return Ok(None);
    };
    // A song that does not say its place comes after those that do.
    let order = match group {
        Group::Album => "ifnull(disc, 1), ifnull(number, 10000), path",
        Group::Artist => "album IS NULL, album, ifnull(disc, 1), ifnull(number, 10000), path",
        Group::Genre => "artist, album, ifnull(disc, 1), ifnull(number, 10000), path",
        Group::Folder => "path",
    };
    let column = group.column();
    let mut tracks = tracks::read(
        connection,
        &format!("SELECT body {FROM} AND {column} = ?1 ORDER BY {order}"),
        [value],
    )?;
    if group == Group::Folder {
        tracks.sort_by_cached_key(|song| natural(&song.remote));
    }
    let Some(first) = tracks.first() else {
        return Ok(None);
    };
    let count = u32::try_from(tracks.len()).unwrap_or(u32::MAX);
    let art = tracks.iter().find_map(|song| song.art.clone());
    let summary = group.tile(value, first, count, art);
    Ok(Some(match group {
        Group::Album => PageBody::Album(Album {
            artists: artists_of(&summary, &tracks),
            year: year(connection, value)?.map(|year| year.to_string().into()),
            summary,
            tracks: tracks.into(),
            discs: discs(connection, value, order)?,
            extra: Arc::default(),
        }),
        Group::Artist => {
            let albums = groups(connection, Group::Album, Some(value))?;
            let shelf = |items: Vec<_>| Shelf {
                title: "Albums".into(),
                items: items.into(),
            };
            PageBody::Artist(Artist {
                summary,
                popular: tracks.into(),
                shelves: (!albums.is_empty())
                    .then(|| shelf(albums))
                    .into_iter()
                    .collect(),
                extra: Arc::default(),
            })
        }
        Group::Genre | Group::Folder => PageBody::Playlist(Playlist {
            summary,
            editable: false,
            tracks: tracks.into(),
            more: More::End,
            show: None,
        }),
    }))
}

/// Whose album it is, with their page if a song of it has one.
fn artists_of(album: &Collection, tracks: &[Arc<Track>]) -> Vec<ArtistRef> {
    if album.detail.is_empty() {
        return Vec::new();
    }
    let mut all = tracks.iter().flat_map(|song| &song.artists);
    let known = all.find(|artist| artist.name == album.detail).cloned();
    vec![known.unwrap_or_else(|| ArtistRef {
        name: Arc::clone(&album.detail),
        id: None,
    })]
}

/// The disc each song of an album is on, in the same order as the songs.
fn discs(connection: &Connection, album: &str, order: &str) -> Result<Arc<[u16]>, StoreError> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT disc {FROM} AND album = ?1 ORDER BY {order}"
    ))?;
    let songs = statement.query_map([album], |row| row.get(0))?;
    let songs = songs.collect::<Result<Vec<Option<u16>>, _>>()?;
    Ok(Album::on_discs(songs.into_iter()))
}

fn year(connection: &Connection, album: &str) -> Result<Option<u16>, StoreError> {
    Ok(connection
        .prepare_cached("SELECT max(year) FROM file JOIN fact USING (track_id) WHERE album = ?1")?
        .query_row([album], |row| row.get(0))
        .optional()?
        .flatten())
}

/// Orders names as a person does: "2" before "10", and capitals beside small letters.
fn natural(name: &str) -> Vec<(u128, String)> {
    let mut parts = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (number, after) = rest.split_at(digits);
        let end = after
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(after.len());
        let (words, next) = after.split_at(end);
        // A number without words before it comes first; one with too many digits is the largest.
        let number = match number {
            "" => 0,
            number => number.parse().unwrap_or(u128::MAX - 1).saturating_add(1),
        };
        parts.push((number, fold(words)));
        rest = next;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_ordered_as_a_person_does() {
        let mut names = [
            "a 10.mp3", "A 2.mp3", "a 2b.mp3", "10.mp3", "9.mp3", "b.mp3", "ä 3.mp3",
        ];
        names.sort_by_key(|name| natural(name));
        let wanted = [
            "A 2.mp3", "a 2b.mp3", "ä 3.mp3", "a 10.mp3", "b.mp3", "9.mp3", "10.mp3",
        ];
        assert_eq!(names, wanted);
    }

    #[test]
    fn everything_in_a_folder_is_between_its_bounds() {
        let [from, to] = between("/a/b");
        let within = |path: &str| *path > *from && *path < *to;
        for path in ["/a/b/c", "/a/b/ü", "/a/b/\u{10ffff}", "/a/b/c/d"] {
            assert!(within(path), "{path}");
        }
        for path in ["/a/b", "/a/bc/d", "/a/b.c/d", "/a/b0", "/a/c", "/a/B/c"] {
            assert!(!within(path), "{path}");
        }
        assert_eq!(between("/"), ["/", "0"], "the whole disk");
        #[cfg(windows)]
        assert_eq!(between(r"C:\"), [r"C:\", "C:]"], "the whole disk");
    }
}
