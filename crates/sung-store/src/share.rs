//! Taking the library to another computer: one file with what the person made, not with what was
//! counted or fetched.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sung_language::tr;
use sung_model::{
    Collection, CollectionKind, DeskChoice, Edit, Folder, FolderEdit, Rules, Setting, Settings,
    Staged, Track, Unwanted,
};

use crate::own::{self, all_smart};
use crate::{
    Brought, SavedFollows, StoreError, files, follows, library, millis, playlists, tracks, whole,
};

/// Says what the file is, and its shape.
const FORMAT: u32 = 1;
/// The largest file that is read. 100,000 liked songs make about 40 MB.
const LARGEST: u64 = 64 << 20;

#[derive(Serialize, Deserialize)]
struct File {
    sung: u32,
    #[serde(default)]
    liked: Vec<Arc<Track>>,
    #[serde(default)]
    playlists: Vec<List>,
    #[serde(default)]
    smart: Vec<Rule>,
    #[serde(default)]
    pins: Vec<Collection>,
    /// Songs with the stars they were given.
    #[serde(default)]
    stars: Vec<(Arc<Track>, u8)>,
    /// What does not play by itself, the last first.
    #[serde(default)]
    unwanted: Vec<Unwanted>,
    /// The artists and podcasts that are followed, the last one chosen last.
    #[serde(default)]
    follows: Vec<Collection>,
    /// Where the person's own files are.
    #[serde(default)]
    folders: Vec<String>,
    #[serde(default)]
    settings: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct List {
    title: Arc<str>,
    tracks: Vec<Arc<Track>>,
    /// The name of the folder it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<Arc<str>>,
}

#[derive(Serialize, Deserialize)]
struct Rule {
    title: Arc<str>,
    rules: Rules,
    /// The name of the folder it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<Arc<str>>,
}

/// Writes the library into a file, or leaves the one that is there as it is.
pub(crate) fn export(
    connection: &Connection,
    settings: &Settings,
    path: &Path,
) -> Result<(), StoreError> {
    let mut lists = Vec::new();
    let folders = library::folders(connection)?;
    let folder = |list: &str| {
        let holds = |folder: &&Folder| folder.lists.iter().any(|one| **one == *list);
        folders
            .iter()
            .find(holds)
            .map(|folder| Arc::clone(&folder.name))
    };
    for id in playlist_ids(connection)? {
        if let Some(list) = library::playlist(connection, &id)? {
            lists.push(List {
                title: list.summary.title,
                tracks: list.tracks.to_vec(),
                folder: folder(&id),
            });
        }
    }
    let smart = all_smart(connection)?;
    let file = File {
        sung: FORMAT,
        liked: own::Own::read(connection)?.liked(),
        playlists: lists,
        smart: smart
            .into_iter()
            .map(|smart| Rule {
                title: smart.title,
                rules: smart.rules,
                folder: folder(&smart.id.id),
            })
            .collect(),
        // The id of a playlist kept here means nothing elsewhere.
        pins: library::pins(connection)?
            .into_iter()
            .filter(|pin| pin.id.kind != CollectionKind::Playlist)
            .collect(),
        stars: stars(connection)?,
        unwanted: library::unwanted(connection)?,
        follows: library::note::<SavedFollows>(connection, follows::FOLLOWS)?
            .unwrap_or_default()
            .rows
            .into_iter()
            .map(|row| row.group)
            .collect(),
        folders: files::folders(connection)?
            .iter()
            .filter_map(|folder| folder.to_str().map(str::to_owned))
            .collect(),
        settings: taken_along(settings)?,
    };
    Ok(whole::replace_file(path, &serde_json::to_vec(&file)?)?)
}

fn stars(connection: &Connection) -> Result<Vec<(Arc<Track>, u8)>, StoreError> {
    let mut statement = connection.prepare_cached(
        "SELECT body, stars FROM stars JOIN track ON track.id = track_id ORDER BY track_id",
    )?;
    let mut rows = statement.query([])?;
    let mut all = Vec::new();
    while let Some(row) = rows.next()? {
        all.push((Arc::new(tracks::from_row(row, 0)?), row.get(1)?));
    }
    Ok(all)
}

fn playlist_ids(connection: &Connection) -> Result<Vec<String>, StoreError> {
    Ok(connection
        .prepare_cached("SELECT id FROM playlist WHERE NOT deleted ORDER BY title, id")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

/// Adds what such a file holds. Doing it twice adds nothing the second time.
pub(crate) fn import(
    connection: &mut Connection,
    settings: &Settings,
    path: &Path,
) -> Result<Brought, StoreError> {
    if std::fs::metadata(path)?.len() > LARGEST {
        return Err(StoreError::Import(tr!(
            "That file is too large to be a library."
        )));
    }
    let file: File = serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|_| StoreError::Import(tr!("That file is not a Sung library.")))?;
    if file.sung > FORMAT {
        return Err(StoreError::Import(tr!(
            "That file belongs to a newer version of Sung."
        )));
    }
    let mut brought = Brought::default();
    let change = connection.transaction()?;
    // The oldest like of all is older than any that comes, so these are behind what is here.
    let oldest: i64 = change.query_row(
        "SELECT coalesce(min(at), ?1) FROM liked",
        [millis(SystemTime::now())],
        |row| row.get(0),
    )?;
    for (behind, track) in (1..).zip(&file.liked) {
        tracks::put(&change, track)?;
        brought.liked += change.execute(
            "INSERT OR IGNORE INTO liked (track_id, at) VALUES (?1, ?2)",
            params![&*track.id.0, oldest.saturating_sub(behind)],
        )?;
    }
    let mut here = Vec::new();
    for id in playlist_ids(&change)? {
        here.extend(
            library::playlist(&change, &id)?.map(|list| content(&list.summary.title, &list.tracks)),
        );
    }
    for list in file.playlists {
        let content = content(&list.title, &list.tracks);
        if !here.contains(&content) {
            let made = playlists::apply(
                &change,
                &Edit::CreatePlaylist {
                    title: list.title,
                    tracks: list.tracks,
                },
            )?;
            if let (Some(id), Some(folder)) = (made.playlist, list.folder) {
                put(&change, id, folder)?;
            }
            brought.playlists += 1;
            here.push(content);
        }
    }
    let smart = all_smart(&change)?;
    let mut known: HashSet<_> = smart.iter().map(|smart| smart.id.clone()).collect();
    for rule in file.smart {
        let is_here =
            |smart: &sung_model::Smart| smart.title == rule.title && smart.rules == rule.rules;
        if !smart.iter().any(is_here) {
            let made = Edit::SaveSmart {
                id: None,
                title: rule.title,
                rules: rule.rules,
            };
            match playlists::apply(&change, &made) {
                Err(StoreError::Full(_)) => break,
                other => other?,
            };
            // The one that was not there before.
            let now = all_smart(&change)?;
            let new = now.into_iter().find(|now| !known.contains(&now.id));
            if let Some(new) = new {
                known.insert(new.id.clone());
                if let Some(folder) = rule.folder {
                    put(&change, new.id.id, folder)?;
                }
            }
            brought.playlists += 1;
        }
    }
    for pin in file.pins {
        match playlists::apply(&change, &Edit::Pin(pin, true)) {
            Err(StoreError::Full(_)) => break,
            other => other?,
        };
    }
    let rated: HashSet<_> = stars(&change)?
        .into_iter()
        .map(|(song, _)| song.id.clone())
        .collect();
    for (song, stars) in file.stars {
        if !rated.contains(&song.id) {
            playlists::apply(&change, &Edit::Rate(song, stars))?;
        }
    }
    // The last comes last again.
    for one in file.unwanted.into_iter().rev() {
        match playlists::apply(&change, &Edit::Avoid(one, true)) {
            Err(StoreError::Full(_)) => break,
            other => other?,
        };
    }
    files::add_folders(&change, file.folders.iter().map(String::as_str))?;
    change.commit()?;
    brought.settings = merged(settings, file.settings)?;
    brought.follows = file.follows;
    Ok(brought)
}

/// Puts a playlist that has just come in the folder of this name, which is made if need be. One
/// there is no room for is in none.
fn put(connection: &Connection, list: Arc<str>, folder: Arc<str>) -> Result<(), StoreError> {
    let all = library::folders(connection)?;
    let there = all.iter().find(|one| one.name == folder);
    let edit = match there {
        Some(there) => FolderEdit::Put(list, Some(there.id)),
        None => FolderEdit::New(folder, Some(list)),
    };
    match playlists::sort_into_folders(connection, &edit) {
        Err(StoreError::Full(_)) => Ok(()),
        other => other,
    }
}

fn content(title: &Arc<str>, tracks: &[Arc<Track>]) -> (Arc<str>, Vec<Arc<str>>) {
    let ids = tracks.iter().map(|track| Arc::clone(&track.id.0));
    (Arc::clone(title), ids.collect())
}

/// What the person chose here stays. Only settings nobody has touched are taken over.
fn merged(
    here: &Settings,
    theirs: serde_json::Map<String, serde_json::Value>,
) -> Result<Settings, StoreError> {
    let untouched = map(&Settings::default())?;
    let mut merged = here.clone();
    for (name, value) in theirs {
        // Another computer has other outputs, another screen, and its own first steps.
        if matches!(&*name, "output" | "interface_size" | "welcomed") {
            continue;
        }
        let mut candidate = map(&merged)?;
        if candidate.get(&name) != untouched.get(&name) || !untouched.contains_key(&name) {
            continue;
        }
        candidate.insert(name, value);
        // One by one, so that a value of another version of Sung spoils only itself.
        if let Ok(better) = serde_json::from_value(candidate.into()) {
            merged = better;
        }
    }
    // They are never in a file from here, and a file from somebody else must not send all that is
    // asked for through a computer of theirs, or point at a file on this disk.
    merged.desk.proxy.clone_from(&here.desk.proxy);
    merged.stage.picture.clone_from(&here.stage.picture);
    Ok(merged.bounded())
}

/// The settings as they are written into the file: none if the person left them out, and never
/// the way out of this network, which may hold a password, or where a picture lies on this disk.
fn taken_along(
    settings: &Settings,
) -> Result<serde_json::Map<String, serde_json::Value>, StoreError> {
    if settings.desk.bare_export {
        return Ok(serde_json::Map::new());
    }
    let mut settings = settings.clone();
    settings.apply(Setting::Desk(DeskChoice::Proxy(None)));
    settings.apply(Setting::Stage(Staged::Picture(None)));
    map(&settings)
}

fn map(settings: &Settings) -> Result<serde_json::Map<String, serde_json::Value>, StoreError> {
    match serde_json::to_value(settings)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Ok(serde_json::Map::new()),
    }
}
