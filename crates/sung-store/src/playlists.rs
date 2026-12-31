//! Changes to liked songs and playlists. Each runs inside the caller's transaction.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use sung_language::tr;
use sung_model::{
    CollectionId, Edit, Folder, FolderEdit, Smart, Track, TrackId, Unwanted, Version,
};

use crate::own::{self, all_smart, ours};
use crate::writer::set_note;
use crate::{Edited, StoreError, What, library, millis, tracks};

/// The most songs of one playlist. Moving a row writes all of them, in about 30 ms.
const ROWS: usize = 10_000;
/// The most letters of a title.
const TITLE: usize = 120;
/// How many earlier versions of a playlist there are: as many as can be undone one by one.
const VERSIONS: u32 = 20;
/// How many rows all versions of all playlists have together, in about 2 MB. The oldest go.
const VERSION_ROWS: u32 = 50_000;
/// The most groups that can be pinned.
const PINS: usize = sung_model::Library::PINS;

/// What an edit did.
#[derive(Debug, Default)]
pub(crate) struct Done {
    /// The playlist kept here whose page is another one now.
    pub(crate) playlist: Option<Arc<str>>,
    /// What to tell the person, or to take back.
    pub(crate) edited: Option<Edited>,
}

impl Done {
    fn page(id: Arc<str>) -> Self {
        Self {
            playlist: Some(id),
            edited: None,
        }
    }
}

/// Makes a change.
pub(crate) fn apply(connection: &Connection, edit: &Edit) -> Result<Done, StoreError> {
    match edit {
        Edit::Like(track, liked) => {
            like(connection, std::slice::from_ref(track), *liked)?;
            Ok(Done::default())
        }
        Edit::LikeAll(songs, liked) => {
            let changed = like(connection, songs, *liked)?;
            let what = if *liked {
                What::Liked(changed.len())
            } else {
                What::Unliked(changed)
            };
            Ok(Done {
                playlist: None,
                edited: Some(Edited::liked(what)),
            })
        }
        Edit::CreatePlaylist { title, tracks } => {
            let Some(title) = short(title, TITLE) else {
                return Ok(Done::default());
            };
            let id = new_id(connection)?;
            connection.execute(
                "INSERT INTO playlist (id, title, changed) VALUES (?1, ?2, ?3)",
                params![id, title, millis(SystemTime::now())],
            )?;
            append(connection, &id, tracks.get(..ROWS).unwrap_or(tracks))?;
            Ok(Done::page(id.into()))
        }
        Edit::RenamePlaylist { id, title } if id.is_smart() => rename_smart(connection, id, title),
        Edit::RenamePlaylist { id, title } => {
            let Some(title) = short(title, TITLE) else {
                return Ok(Done::default());
            };
            change(connection, id, |list| {
                list.title = title;
                What::Renamed
            })
        }
        Edit::DeletePlaylist(id) => {
            set_deleted(connection, id, true)?;
            Ok(Done::default())
        }
        Edit::AddToPlaylist { id, tracks } => add(connection, id, tracks, false),
        Edit::AddAgain { id, tracks } => add(connection, id, tracks, true),
        Edit::RemoveFromPlaylist { id, index, track } => {
            remove(connection, id, &[(*index, track.clone())])
        }
        Edit::RemoveRows { id, rows } => remove(connection, id, rows),
        Edit::MoveInPlaylist { id, from, to } => change(connection, id, |list| {
            if *from < list.rows.len() {
                let row = list.rows.remove(*from);
                list.rows.insert((*to).min(list.rows.len()), row);
            }
            What::Moved
        }),
        Edit::MoveRows { id, rows, to } => change(connection, id, |list| {
            let taken = list.take(rows);
            let to = (*to).min(list.rows.len());
            list.rows.splice(to..to, taken);
            What::Moved
        }),
        Edit::RestoreVersion { id, version } => {
            let Some(before) = read_version(connection, id, *version)? else {
                return Ok(Done::default());
            };
            change(connection, id, |list| {
                *list = before;
                What::Restored
            })
        }
        Edit::SetCover { id, file, .. } => change(connection, id, |list| {
            list.art = Some(file.to_string_lossy().into_owned());
            What::Covered
        }),
        Edit::RemoveCover(id) => change(connection, id, |list| {
            list.art = None;
            What::Covered
        }),
        Edit::SaveSmart { id, title, rules } => save_smart(connection, id.as_ref(), title, rules)
            .map(|edited| Done {
                playlist: None,
                edited,
            }),
        Edit::Pin(group, pinned) => {
            pin(connection, group, *pinned)?;
            Ok(Done::default())
        }
        Edit::Folder(edit) => {
            sort_into_folders(connection, edit)?;
            Ok(Done::default())
        }
        Edit::Rail(group, kept) => {
            keep_in_rail(connection, group, *kept)?;
            Ok(Done::default())
        }
        Edit::Avoid(what, avoided) => {
            avoid(connection, what, *avoided)?;
            Ok(Done::default())
        }
        Edit::Rate(song, stars) => {
            rate(connection, song, *stars)?;
            Ok(Done::default())
        }
        // This is kept by the server.
        Edit::CreateServerPlaylist { .. } => Ok(Done::default()),
    }
}

/// Makes a playlist what it was before the change that left `version` behind, as if that had
/// never happened.
pub(crate) fn take_back(
    connection: &Connection,
    id: &CollectionId,
    version: u64,
) -> Result<Done, StoreError> {
    let (Some(before), Some(_)) = (
        read_version(connection, id, version)?,
        List::read(connection, id)?,
    ) else {
        return Ok(Done::default());
    };
    before.write(connection, id)?;
    connection.execute("DELETE FROM version WHERE id = ?1", [version.cast_signed()])?;
    Ok(Done::page(Arc::clone(&id.id)))
}

/// Deletes a playlist until the next start, or brings it back.
pub(crate) fn set_deleted(
    connection: &Connection,
    id: &CollectionId,
    deleted: bool,
) -> Result<(), StoreError> {
    let change = if id.is_smart() {
        "UPDATE smart SET deleted = ?2 WHERE id = ?1"
    } else {
        "UPDATE playlist SET deleted = ?2 WHERE id = ?1"
    };
    connection.execute(change, params![&*id.id, deleted])?;
    Ok(())
}

/// Likes or unlikes songs. Returns those for which that changed something, with when they had
/// been liked.
fn like(
    connection: &Connection,
    songs: &[Arc<Track>],
    liked: bool,
) -> Result<Vec<(Arc<Track>, i64)>, StoreError> {
    let mut changed = Vec::new();
    // The first of several is on top afterwards, as it is in the list they were chosen from.
    for song in songs.iter().rev() {
        let id = &*song.id.0;
        let before: Option<i64> = connection
            .prepare_cached("SELECT at FROM liked WHERE track_id = ?1")?
            .query_row([id], |row| row.get(0))
            .optional()?;
        match (liked, before) {
            (true, None) => {
                tracks::put(connection, song)?;
                tracks::arrive_beside(connection, &song.id)?;
                connection
                    .prepare_cached(
                        // Later than every other like, even within one millisecond or after the
                        // clock was set back, because the time is what orders the list.
                        "INSERT INTO liked (track_id, at)
                         SELECT ?1, max(?2, coalesce(max(at) + 1, 0)) FROM liked",
                    )?
                    .execute(params![id, millis(SystemTime::now())])?;
                changed.push((Arc::clone(song), 0));
            }
            (false, Some(at)) => {
                connection
                    .prepare_cached("DELETE FROM liked WHERE track_id = ?1")?
                    .execute([id])?;
                changed.push((Arc::clone(song), at));
            }
            _ => {}
        }
    }
    Ok(changed)
}

/// Finds the pictures again that are named by where they were before the whole directory was moved,
/// such as to another computer. Their names are made from what is in them, so one name is one
/// picture.
pub(crate) fn find_covers(connection: &Connection, covers: &Path) -> Result<(), StoreError> {
    let named = connection
        .prepare(
            "SELECT art FROM playlist WHERE art IS NOT NULL
             UNION SELECT art FROM version WHERE art IS NOT NULL",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    for before in named {
        let Some(name) = Path::new(&before).file_name() else {
            continue;
        };
        let now = covers.join(name);
        let Some(now) = now.to_str().filter(|now| **now != *before) else {
            continue;
        };
        if !Path::new(&before).exists() && Path::new(now).is_file() {
            for table in ["playlist", "version"] {
                connection.execute(
                    &format!("UPDATE {table} SET art = ?2 WHERE art = ?1"),
                    [&*before, now],
                )?;
            }
        }
    }
    Ok(())
}

/// Removes the pictures in `covers` that nothing names any more. They are told by their names
/// alone: the same directory can be reached in more than one way.
///
/// None goes while a library that was put aside is there. It may name some that could not be read
/// of it, and whoever repairs it wants them back.
pub(crate) fn drop_covers(connection: &Connection, covers: &Path) -> Result<(), StoreError> {
    if !covers.is_dir() || covers.with_file_name("library.db.broken").exists() {
        return Ok(());
    }
    let named: HashSet<OsString> = connection
        .prepare("SELECT art FROM playlist UNION SELECT art FROM version")?
        .query_map([], |row| row.get::<_, Option<String>>(0))?
        .filter_map(Result::transpose)
        .map(|art| Ok(Path::new(&art?).file_name().map(ToOwned::to_owned)))
        .filter_map(Result::transpose)
        .collect::<Result<_, rusqlite::Error>>()?;
    for file in std::fs::read_dir(covers)? {
        let file = file?;
        if file.file_type()?.is_file() && !named.contains(&file.file_name()) {
            std::fs::remove_file(file.path())?;
        }
    }
    Ok(())
}

/// Puts likes back where they were.
pub(crate) fn like_again(
    connection: &Connection,
    songs: &[(Arc<Track>, i64)],
) -> Result<(), StoreError> {
    for (song, at) in songs {
        tracks::put(connection, song)?;
        connection.execute(
            "INSERT OR IGNORE INTO liked (track_id, at) VALUES (?1, ?2)",
            params![&*song.id.0, at],
        )?;
    }
    Ok(())
}

fn add(
    connection: &Connection,
    id: &CollectionId,
    songs: &[Arc<Track>],
    again: bool,
) -> Result<Done, StoreError> {
    for song in songs {
        tracks::put(connection, song)?;
        tracks::arrive_beside(connection, &song.id)?;
    }
    change(connection, id, |list| {
        let mut known: HashSet<String> = if again {
            HashSet::new()
        } else {
            list.rows.iter().cloned().collect()
        };
        let mut there = Vec::new();
        let before = list.rows.len();
        for song in songs {
            if again || known.insert(song.id.0.to_string()) {
                list.rows.push(song.id.0.to_string());
            } else {
                there.push(Arc::clone(song));
            }
        }
        What::Added {
            songs: list.rows.len() - before,
            there,
        }
    })
}

fn remove(
    connection: &Connection,
    id: &CollectionId,
    rows: &[(usize, TrackId)],
) -> Result<Done, StoreError> {
    change(connection, id, |list| What::Removed(list.take(rows).len()))
}

/// What makes up a playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
struct List {
    title: String,
    art: Option<String>,
    /// The ids of its songs.
    rows: Vec<String>,
}

impl List {
    fn read(connection: &Connection, id: &CollectionId) -> Result<Option<Self>, StoreError> {
        let about = connection
            .prepare_cached("SELECT title, art FROM playlist WHERE id = ?1 AND NOT deleted")?
            .query_row([&*id.id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let Some((title, art)) = about else {
            return Ok(None);
        };
        let rows = connection
            .prepare_cached(
                "SELECT track_id FROM playlist_item WHERE playlist_id = ?1 ORDER BY rank",
            )?
            .query_map([&*id.id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(Some(Self { title, art, rows }))
    }

    /// Ranks without gaps leave nothing to renumber later, so all of it is written.
    fn write(&self, connection: &Connection, id: &CollectionId) -> Result<(), StoreError> {
        connection.execute(
            "UPDATE playlist SET title = ?2, art = ?3, changed = ?4 WHERE id = ?1",
            params![&*id.id, self.title, self.art, millis(SystemTime::now())],
        )?;
        connection.execute(
            "DELETE FROM playlist_item WHERE playlist_id = ?1",
            [&*id.id],
        )?;
        insert(connection, &id.id, 0, self.rows.iter().map(|row| &**row))
    }

    /// Takes out the rows that hold the song that is expected there. Returns them in the order
    /// they had.
    fn take(&mut self, rows: &[(usize, TrackId)]) -> Vec<String> {
        let expected: HashSet<(usize, &str)> = rows
            .iter()
            .map(|(index, song)| (*index, &*song.0))
            .collect();
        let mut index = 0;
        let is_wanted = |row: &mut String| {
            index += 1;
            expected.contains(&(index - 1, row.as_str()))
        };
        self.rows.extract_if(.., is_wanted).collect()
    }
}

/// Changes a playlist and keeps what it was as a version. If it stays what it is, nothing is
/// written.
fn change(
    connection: &Connection,
    id: &CollectionId,
    change: impl FnOnce(&mut List) -> What,
) -> Result<Done, StoreError> {
    let Some(before) = List::read(connection, id)? else {
        return Ok(Done::default());
    };
    let mut now = before.clone();
    let what = change(&mut now);
    if now.rows.len() > ROWS && now.rows.len() > before.rows.len() {
        return Err(StoreError::Full(tr!(
            "A playlist holds at most 10,000 songs."
        )));
    }
    let mut version = None;
    if now != before {
        version = Some(keep_version(connection, id, &before)?);
        now.write(connection, id)?;
    }
    Ok(Done {
        playlist: version.is_some().then(|| Arc::clone(&id.id)),
        edited: Some(Edited {
            id: id.clone(),
            title: now.title.into(),
            what,
            version,
        }),
    })
}

/// Keeps a playlist as it is. Returns the number of the version.
fn keep_version(
    connection: &Connection,
    id: &CollectionId,
    list: &List,
) -> Result<u64, StoreError> {
    connection.execute(
        "INSERT INTO version (playlist_id, at, title, art, songs, tracks)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            &*id.id,
            millis(SystemTime::now()),
            list.title,
            list.art,
            u32::try_from(list.rows.len()).unwrap_or(u32::MAX),
            serde_json::to_string(&list.rows)?
        ],
    )?;
    let version = connection.last_insert_rowid();
    connection.execute(
        "DELETE FROM version WHERE playlist_id = ?1 AND id NOT IN (
             SELECT id FROM version WHERE playlist_id = ?1 ORDER BY id DESC LIMIT ?2)",
        params![&*id.id, VERSIONS],
    )?;
    // The one just made stays whatever its size.
    connection.execute(
        "DELETE FROM version WHERE id < ?1 AND id IN (
             SELECT id FROM (SELECT id, sum(songs) OVER (ORDER BY id DESC) AS upto FROM version)
             WHERE upto > ?2)",
        params![version, VERSION_ROWS],
    )?;
    Ok(version.cast_unsigned())
}

fn read_version(
    connection: &Connection,
    id: &CollectionId,
    version: u64,
) -> Result<Option<List>, StoreError> {
    let found: Option<(String, Option<String>, String)> = connection
        .query_row(
            "SELECT title, art, tracks FROM version WHERE id = ?1 AND playlist_id = ?2",
            params![version.cast_signed(), &*id.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((title, art, rows)) = found else {
        return Ok(None);
    };
    let rows = serde_json::from_str(&rows)?;
    Ok(Some(List { title, art, rows }))
}

/// The versions of a playlist, the last first.
pub(crate) fn versions(
    connection: &Connection,
    id: &CollectionId,
) -> Result<Vec<Version>, StoreError> {
    let versions = connection
        .prepare_cached(
            "SELECT id, at, songs, title FROM version WHERE playlist_id = ?1 ORDER BY id DESC",
        )?
        .query_map([&*id.id], |row| {
            Ok(Version {
                id: row.get::<_, i64>(0)?.cast_unsigned(),
                at: time(row.get(1)?),
                songs: usize::try_from(row.get::<_, u32>(2)?).unwrap_or_default(),
                title: row.get::<_, String>(3)?.into(),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(versions)
}

/// A time as the database keeps it.
pub(crate) fn time(millis: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis.max(0).cast_unsigned())
}

fn rename_smart(
    connection: &Connection,
    id: &CollectionId,
    title: &str,
) -> Result<Done, StoreError> {
    let Some(Smart { rules, .. }) = own::smart(connection, &id.id)? else {
        return Ok(Done::default());
    };
    let edited = save_smart(connection, Some(id), title, &rules)?;
    Ok(Done {
        playlist: None,
        edited,
    })
}

pub(crate) fn save_smart(
    connection: &Connection,
    id: Option<&CollectionId>,
    title: &str,
    rules: &sung_model::Rules,
) -> Result<Option<Edited>, StoreError> {
    let Some(title) = short(title, TITLE) else {
        return Ok(None);
    };
    let before = match id {
        // One that was deleted in the meantime does not come back.
        Some(id) => match own::smart(connection, &id.id)? {
            Some(before) => Some(before),
            None => return Ok(None),
        },
        None => None,
    };
    let id = if let Some(id) = id {
        id.clone()
    } else {
        if all_smart(connection)?.len() >= Smart::MOST {
            return Err(StoreError::Full(tr!(
                "There can be at most 32 playlists that fill themselves."
            )));
        }
        ours(format!("{}{}", CollectionId::SMART, new_id(connection)?).into())
    };
    connection.execute(
        "INSERT OR REPLACE INTO smart (id, title, rules) VALUES (?1, ?2, ?3)",
        params![&*id.id, title, serde_json::to_string(rules)?],
    )?;
    Ok(before.map(|before| Edited {
        id,
        title: title.into(),
        what: What::Smart(before),
        version: None,
    }))
}

fn pin(
    connection: &Connection,
    group: &sung_model::Collection,
    pinned: bool,
) -> Result<(), StoreError> {
    let key = crate::import::recent_key(&group.id);
    if !pinned {
        connection.execute("DELETE FROM pin WHERE id = ?1", [key])?;
        return Ok(());
    }
    let there = connection
        .prepare_cached("SELECT id FROM pin")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    if there.contains(&key) {
        return Ok(());
    }
    if there.len() >= PINS {
        return Err(StoreError::Full(tr!("At most 24 can be pinned.")));
    }
    connection.execute(
        "INSERT INTO pin (id, rank, body)
         SELECT ?1, coalesce(max(rank) + 1, 0), ?2 FROM pin",
        params![key, serde_json::to_string(group)?],
    )?;
    Ok(())
}

pub(crate) fn sort_into_folders(
    connection: &Connection,
    edit: &FolderEdit,
) -> Result<(), StoreError> {
    let before = library::folders(connection)?;
    let mut now = before.clone();
    if !Folder::apply(&mut now, edit) {
        return Err(StoreError::Full(if matches!(edit, FolderEdit::New(..)) {
            tr!("There can be at most 100 folders.")
        } else {
            tr!("A folder holds at most 1,000 playlists.")
        }));
    }
    // One that is only marked as deleted can still come back.
    let there = connection
        .prepare_cached("SELECT id FROM playlist UNION SELECT id FROM smart")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<HashSet<String>, _>>()?;
    for folder in &mut now {
        folder.lists.retain(|list| there.contains(&**list));
    }
    if now != before {
        set_note(connection, library::FOLDERS, &now)?;
    }
    Ok(())
}

/// Leaves something out of what plays by itself, or lets it back in.
fn avoid(connection: &Connection, what: &Unwanted, avoided: bool) -> Result<(), StoreError> {
    let Some(key) = what.key() else { return Ok(()) };
    if !avoided {
        connection.execute("DELETE FROM avoided WHERE id = ?1", [key])?;
        return Ok(());
    }
    let count: u32 = connection.query_row(
        "SELECT count(*) FROM avoided WHERE id != ?1",
        [&key],
        |row| row.get(0),
    )?;
    if usize::try_from(count).unwrap_or(usize::MAX) >= Unwanted::MOST {
        return Err(StoreError::Full(tr!(
            "5,000 songs and artists are left out, which is all there is room for."
        )));
    }
    connection.execute(
        // Later than every other, even within one millisecond, because that is their order.
        "INSERT OR IGNORE INTO avoided (id, at, body)
         SELECT ?1, max(?2, coalesce(max(at) + 1, 0)), ?3 FROM avoided",
        params![key, millis(SystemTime::now()), serde_json::to_string(what)?],
    )?;
    Ok(())
}

/// Gives a song stars, 0 for none.
fn rate(connection: &Connection, song: &Track, stars: u8) -> Result<(), StoreError> {
    if stars == 0 {
        connection.execute("DELETE FROM stars WHERE track_id = ?1", [&*song.id.0])?;
        return Ok(());
    }
    tracks::put(connection, song)?;
    connection.execute(
        "INSERT OR REPLACE INTO stars (track_id, stars) VALUES (?1, ?2)",
        params![&*song.id.0, stars.min(5)],
    )?;
    Ok(())
}

fn keep_in_rail(
    connection: &Connection,
    group: &sung_model::Collection,
    kept: bool,
) -> Result<(), StoreError> {
    let mut all: Vec<sung_model::Collection> =
        library::note(connection, library::RAIL)?.unwrap_or_default();
    let before = all.len();
    if !kept {
        all.retain(|one| one.id != group.id);
    } else if !all.iter().any(|one| one.id == group.id) {
        if before >= PINS {
            return Err(StoreError::Full(tr!("At most 24 can be kept in the rail.")));
        }
        all.push(group.clone());
    }
    if all.len() != before {
        set_note(connection, library::RAIL, &all)?;
    }
    Ok(())
}

/// Puts songs at the end.
pub(crate) fn append(
    connection: &Connection,
    playlist: &str,
    songs: &[Arc<Track>],
) -> Result<(), StoreError> {
    let end: i64 = connection.query_row(
        "SELECT coalesce(max(rank) + 1, 0) FROM playlist_item WHERE playlist_id = ?1",
        [playlist],
        |row| row.get(0),
    )?;
    for track in songs {
        tracks::put(connection, track)?;
        tracks::arrive_beside(connection, &track.id)?;
    }
    insert(
        connection,
        playlist,
        end,
        songs.iter().map(|song| &*song.id.0),
    )
}

/// Writes rows from a rank on.
fn insert<'a>(
    connection: &Connection,
    playlist: &str,
    first: i64,
    songs: impl Iterator<Item = &'a str>,
) -> Result<(), StoreError> {
    let mut statement = connection.prepare_cached(
        "INSERT INTO playlist_item (playlist_id, rank, track_id) VALUES (?1, ?2, ?3)",
    )?;
    for (rank, song) in (first..).zip(songs) {
        statement.execute(params![playlist, rank, song])?;
    }
    Ok(())
}

/// A name as it is kept: without blanks around it and not longer than `most` letters. `None` if
/// nothing is left.
pub(crate) fn short(name: &str, most: usize) -> Option<String> {
    let name: String = name.trim().chars().take(most).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A name no playlist has. SQLite's own random source is enough: it is an identity, not a secret.
pub(crate) fn new_id(connection: &Connection) -> Result<String, StoreError> {
    Ok(connection.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?)
}
