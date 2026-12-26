//! Taking the library to another computer: one file with what the person made, not with what was
//! counted or fetched.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sung_model::{Collection, CollectionKind, Edit, Rules, Settings, Track};

use crate::own::{self, all_smart};
use crate::{Brought, StoreError, files, library, millis, playlists, tracks, whole};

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
}

#[derive(Serialize, Deserialize)]
struct Rule {
    title: Arc<str>,
    rules: Rules,
}

/// Writes the library into a file, or leaves the one that is there as it is.
pub(crate) fn export(
    connection: &Connection,
    settings: &Settings,
    path: &Path,
) -> Result<(), StoreError> {
    let mut lists = Vec::new();
    for id in playlist_ids(connection)? {
        if let Some(list) = library::playlist(connection, &id)? {
            lists.push(List {
                title: list.summary.title,
                tracks: list.tracks.to_vec(),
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
            })
            .collect(),
        // The id of a playlist kept here means nothing elsewhere.
        pins: library::pins(connection)?
            .into_iter()
            .filter(|pin| pin.id.kind != CollectionKind::Playlist)
            .collect(),
        folders: files::folders(connection)?
            .iter()
            .filter_map(|folder| folder.to_str().map(str::to_owned))
            .collect(),
        settings: map(settings)?,
    };
    Ok(whole::replace_file(path, &serde_json::to_vec(&file)?)?)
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
        return Err(StoreError::Import(
            "That file is too large to be a library.",
        ));
    }
    let file: File = serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|_| StoreError::Import("That file is not a Sung library."))?;
    if file.sung > FORMAT {
        return Err(StoreError::Import(
            "That file belongs to a newer version of Sung.",
        ));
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
            playlists::apply(
                &change,
                &Edit::CreatePlaylist {
                    title: list.title,
                    tracks: list.tracks,
                },
            )?;
            brought.playlists += 1;
            here.push(content);
        }
    }
    let smart = all_smart(&change)?;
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
            brought.playlists += 1;
        }
    }
    for pin in file.pins {
        match playlists::apply(&change, &Edit::Pin(pin, true)) {
            Err(StoreError::Full(_)) => break,
            other => other?,
        };
    }
    files::add_folders(&change, file.folders.iter().map(String::as_str))?;
    change.commit()?;
    brought.settings = merged(settings, file.settings)?;
    Ok(brought)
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
    Ok(merged.bounded())
}

fn map(settings: &Settings) -> Result<serde_json::Map<String, serde_json::Value>, StoreError> {
    match serde_json::to_value(settings)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Ok(serde_json::Map::new()),
    }
}
