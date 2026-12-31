//! Copying the library of the C++ version, which kept everything in one `library.json`.
//!
//! That library is only read. Rows that make no sense are skipped and counted, everything else
//! goes in, in one transaction. What is already here wins, so a second run adds nothing.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};
use sung_language::tr;
use sung_model::{
    AlbumRef, Art, ArtistRef, Collection, CollectionId, CollectionKind, Lyrics, Origin, Queue,
    QueueItem, Source, Tags, Track, TrackId,
};

use crate::library::{PLAYER, lyrics, put_words};
use crate::writer::{set_note, write_queue};
use crate::{OwnFile, SavedPlayer, StoreError, files, millis, playlists, tracks};

/// The old library's file name.
pub(crate) const FILE: &str = "library.json";
/// The note that says an import was made.
pub(crate) const DONE: &str = "imported";
/// Larger than any real library, small enough to read into memory.
const LARGEST: u64 = 256 << 20;
/// The largest file with words, in bytes.
const WORDS: u64 = 256 << 10;
/// How many recently played albums to offer on Home.
const RECENT: usize = 8;

/// What an import did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Liked songs added.
    pub liked: usize,
    /// Playlists added.
    pub playlists: usize,
    /// Plays added to the history.
    pub plays: usize,
    /// Rows left out: damaged ones, and playlists that fill themselves by rules.
    pub skipped: usize,
}

type Row = Map<String, Value>;

/// Copies the library in `directory`.
pub(crate) fn run(connection: &mut Connection, directory: &Path) -> Result<Report, StoreError> {
    let path = directory.join(FILE);
    if std::fs::metadata(&path)?.len() > LARGEST {
        return Err(StoreError::Import(tr!(
            "That library is too large to be one."
        )));
    }
    let old: Row = serde_json::from_slice(&std::fs::read(&path)?)
        .map_err(|_| StoreError::Import(tr!("That file is not a Sung library.")))?;
    let mut report = Report::default();
    let now = millis(SystemTime::now());
    let change = connection.transaction()?;

    // Newest first, as it was shown. One millisecond apart keeps that order.
    for (index, row) in (1..).zip(rows(&old, "favorites")) {
        let Some(track) = track(row) else {
            report.skipped += 1;
            continue;
        };
        tracks::put(&change, &track)?;
        report.liked += change.execute(
            "INSERT OR IGNORE INTO liked (track_id, at) VALUES (?1, ?2)",
            params![&*track.id.0, now - index],
        )?;
    }
    for row in rows(&old, "playlists") {
        import_playlist(&change, row, now, &mut report)?;
    }
    import_files(&change, &old)?;
    import_history(&change, &old, now, &mut report)?;
    import_recent(&change, &old, now)?;
    import_queue(&change, &old, &mut report)?;
    import_lyrics(&change, &old, directory)?;
    set_note(&change, DONE, &now)?;
    change.commit()?;
    Ok(report)
}

fn import_playlist(
    connection: &Connection,
    row: &Row,
    now: i64,
    report: &mut Report,
) -> Result<(), StoreError> {
    let (Some(id), Some(title)) = (text(row, "id"), text(row, "title")) else {
        report.skipped += 1;
        return Ok(());
    };
    if row.contains_key("rules") {
        report.skipped += 1;
        return Ok(());
    }
    // One that was deleted since then stays so until the next start, and may be taken back.
    let is_known: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM playlist WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?;
    if is_known {
        return Ok(());
    }
    let mut songs = Vec::new();
    for row in rows(row, "tracks") {
        match track(row) {
            Some(track) => songs.push(Arc::new(track)),
            None => report.skipped += 1,
        }
    }
    connection.execute(
        "INSERT INTO playlist (id, title, art, changed) VALUES (?1, ?2, ?3, ?4)",
        params![id, title, text(row, "customCover"), now],
    )?;
    playlists::append(connection, id, &songs)?;
    report.playlists += 1;
    Ok(())
}

/// Takes over the music folders and the files that were known. Their stamps are not, so the first
/// look reads each of them again.
fn import_files(connection: &Connection, old: &Row) -> Result<(), StoreError> {
    let paths = old.get("musicFolders").and_then(Value::as_array);
    let paths = paths.into_iter().flatten().filter_map(Value::as_str);
    files::add_folders(connection, paths)?;
    let known: HashSet<TrackId> = files::known(connection)?
        .into_iter()
        .map(|(_, id, ..)| id)
        .collect();
    for track in rows(old, "localTracks").filter_map(track) {
        if track.source != Source::Local || known.contains(&track.id) {
            continue;
        }
        let file = OwnFile {
            path: PathBuf::from(&*track.remote),
            stamp: String::new(),
            track,
            tags: Tags::default(),
            by_hand: true,
        };
        files::put(connection, &[file])?;
    }
    Ok(())
}

/// The seconds of a day. More was not heard in one.
const DAY: i64 = 24 * 60 * 60;

/// A time in seconds as it is kept here. What makes no sense is "some time ago", or now if it is
/// still to come.
fn moment(seconds: i64, now: i64) -> i64 {
    seconds.max(0).saturating_mul(1000).min(now)
}

/// The old app kept plays with a date, a list of the last 200 songs, and totals per day.
fn import_history(
    connection: &Connection,
    old: &Row,
    now: i64,
    report: &mut Report,
) -> Result<(), StoreError> {
    let mut add = connection.prepare(
        "INSERT OR IGNORE INTO play (track_id, at, listened, finished, estimated)
         VALUES (?1, ?2, ?3, 1, 1)",
    )?;
    let last = old.get("lastPlayed").and_then(Value::as_object);
    // History first: its rows describe the song fully, those in `plays` only name it.
    let mut dated = Vec::new();
    for row in rows(old, "history") {
        let Some(track) = track(row) else {
            report.skipped += 1;
            continue;
        };
        tracks::put(connection, &track)?;
        dated.push(track);
    }
    // Without plays every day counts, until today.
    let mut first = now / 1000 + DAY;
    for row in rows(old, "plays") {
        let (Some(track), Some(at)) = (track(row), row.get("at").and_then(Value::as_i64)) else {
            report.skipped += 1;
            continue;
        };
        if at > 0 {
            first = first.min(at);
        }
        tracks::put(connection, &track)?;
        // The old number is the song's length, not what was heard, hence "estimated".
        report.plays += add.execute(params![&*track.id.0, moment(at, now), length(&track)])?;
    }
    for track in dated {
        let known = connection
            .query_row(
                "SELECT 1 FROM play WHERE track_id = ?1",
                [&*track.id.0],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !known {
            let at = last
                .and_then(|last| last.get(&*track.id.0))
                .and_then(Value::as_i64);
            // 0 is "some time ago": it sorts last and no date is made up for it.
            let at = moment(at.unwrap_or(0), now);
            report.plays += add.execute(params![&*track.id.0, at, length(&track)])?;
        }
    }
    // Days that the plays above already cover would count twice.
    let days = old.get("listeningDays").and_then(Value::as_object);
    for (day, value) in days.into_iter().flatten() {
        let number = |index: usize| value.get(index).and_then(Value::as_i64).unwrap_or(0);
        connection.execute(
            "INSERT OR IGNORE INTO play_day (day, listened, plays)
             SELECT ?1, ?2, ?3
             WHERE ?1 = date(?1) AND ?1 < date(?4, 'unixepoch', 'localtime')",
            params![
                day,
                number(0).clamp(0, DAY) * 1000,
                number(1).clamp(0, DAY),
                first
            ],
        )?;
    }
    Ok(())
}

/// Fills "Jump back in" with the albums played last, which the old app did not record.
fn import_recent(connection: &Connection, old: &Row, now: i64) -> Result<(), StoreError> {
    let mut added = 0;
    for track in rows(old, "history").filter_map(track) {
        let Some(AlbumRef {
            title,
            id: Some(id),
        }) = &track.album
        else {
            continue;
        };
        let collection = Collection {
            id: CollectionId {
                kind: CollectionKind::Album,
                id: Arc::clone(id),
            },
            title: Arc::clone(title),
            detail: track.artist_line().into(),
            art: track.art.clone(),
        };
        added += connection.execute(
            "INSERT OR IGNORE INTO recent (id, at, body) VALUES (?1, ?2, ?3)",
            params![
                recent_key(&collection.id),
                now - i64::try_from(added).unwrap_or(0),
                serde_json::to_string(&collection)?
            ],
        )?;
        if added >= RECENT {
            break;
        }
    }
    Ok(())
}

/// The key of a group in the `recent` table. Two kinds may share an id.
pub(crate) fn recent_key(id: &CollectionId) -> String {
    format!("{:?}:{}", id.kind, id.id)
}

/// Takes over what was playing, unless something already is.
fn import_queue(connection: &Connection, old: &Row, report: &mut Report) -> Result<(), StoreError> {
    let busy: bool =
        connection.query_row("SELECT EXISTS (SELECT 1 FROM queue_item)", [], |row| {
            row.get(0)
        })?;
    if busy {
        return Ok(());
    }
    let index = old.get("index").and_then(Value::as_u64);
    let mut current = None;
    let mut items = Vec::new();
    for (place, row) in (0..).zip(rows(old, "queue")) {
        let Some(track) = track(row) else {
            report.skipped += 1;
            continue;
        };
        if index == Some(place) {
            current = Some(items.len());
        }
        items.push(QueueItem {
            key: place + 1,
            track: Arc::new(track),
            origin: match text(row, "_queueOrigin") {
                Some("autoplay") => Origin::Autoplay,
                Some("collection") => Origin::Collection,
                _ => Origin::Manual,
            },
        });
    }
    if items.is_empty() {
        return Ok(());
    }
    let items = items.into();
    write_queue(connection, &Queue { items, current }, None)?;
    let position = old.get("position").and_then(Value::as_u64).unwrap_or(0);
    let player = SavedPlayer {
        position: Duration::from_millis(position).min(Track::LONGEST),
        ..SavedPlayer::default()
    };
    set_note(connection, PLAYER, &player)
}

fn import_lyrics(connection: &Connection, old: &Row, directory: &Path) -> Result<(), StoreError> {
    let shifts = old.get("lyricOffsets").and_then(Value::as_object);
    for (id, shift) in shifts.into_iter().flatten() {
        // There a number above 0 has the words come sooner, here later. The limit is the same.
        let shift = shift.as_i64().and_then(|shift| i32::try_from(shift).ok());
        let shift = shift.filter(|shift| (-Lyrics::SHIFT..=Lyrics::SHIFT).contains(shift));
        if let Some(shift) = shift.map(std::ops::Neg::neg) {
            connection.execute(
                "INSERT OR IGNORE INTO lyrics (track_id, shift) VALUES (?1, ?2)",
                params![id, shift],
            )?;
        }
    }
    let Ok(files) = std::fs::read_dir(directory.join("lyrics")) else {
        return Ok(());
    };
    for path in files.flatten().map(|file| file.path()) {
        let is_lrc = path.extension().is_some_and(|extension| extension == "lrc");
        if let Some(id) = path.file_stem().and_then(|stem| stem.to_str())
            && is_lrc
            && path.metadata().is_ok_and(|about| about.len() <= WORDS)
            && let Ok(words) = std::fs::read_to_string(&path)
        {
            let id = TrackId(id.into());
            if lyrics(connection, &id)?.text.is_none() && !put_words(connection, &id, Some(&words))?
            {
                // There is no room for more of them.
                break;
            }
        }
    }
    Ok(())
}

/// The objects in a list. Anything else in it is ignored.
fn rows<'a>(row: &'a Row, name: &str) -> impl Iterator<Item = &'a Row> {
    let list = row.get(name).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_object)
}

/// A text that is there and not blank.
fn text<'a>(row: &'a Row, name: &str) -> Option<&'a str> {
    let text = row.get(name)?.as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

fn length(track: &Track) -> i64 {
    track
        .duration
        .and_then(|length| i64::try_from(length.as_millis()).ok())
        .unwrap_or(0)
}

/// Reads a song. `None` when it has no id or no title.
fn track(row: &Row) -> Option<Track> {
    let id = text(row, "id").or_else(|| text(row, "videoId"))?;
    let title = text(row, "title")?;
    let source = Source::of(id);
    let remote = match source {
        Source::YouTube => text(row, "videoId").unwrap_or(id),
        Source::Local => text(row, "localPath")?,
        _ => {
            let rest = id.split_once('_').map_or(id, |(_, rest)| rest);
            text(row, "remoteId").unwrap_or(rest)
        }
    };
    let reference = |name| text(row, name).map(Into::into);
    let seconds = row
        .get("seconds")
        .and_then(Value::as_f64)
        .filter(|seconds| *seconds > 0.0)
        .or_else(|| clock(text(row, "duration")?));
    Some(Track {
        id: TrackId(id.into()),
        source,
        remote: remote.into(),
        title: title.into(),
        // The old app joined the names with commas, and some names have one. So the line stays
        // whole, with the main artist's page behind it.
        artists: text(row, "artist")
            .map(|name| ArtistRef {
                name: name.into(),
                id: reference("artistId"),
            })
            .into_iter()
            .collect(),
        album: text(row, "album").map(|title| AlbumRef {
            title: title.into(),
            id: reference("albumId"),
        }),
        duration: seconds
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
            .and_then(Track::length),
        art: text(row, "art").map(|art| Art(art.into())),
        explicit: row
            .get("explicit")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// "3:45" or "1:02:03" in seconds. Zero is "unknown".
fn clock(text: &str) -> Option<f64> {
    let mut seconds = 0_u32;
    for part in text.split(':') {
        seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    (seconds > 0).then_some(f64::from(seconds))
}
