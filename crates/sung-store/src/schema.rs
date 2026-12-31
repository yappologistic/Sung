//! The database: opening it, its tables, and moving it to a newer shape.

use std::fs::File;
use std::io::{BufReader, Read as _};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode, OpenFlags};
use sung_language::{tr, trn};

use crate::{StoreError, mend};

/// The shape this version writes, kept in SQLite's `user_version`.
#[expect(
    clippy::cast_possible_wrap,
    reason = "the number of changes is a small number"
)]
const VERSION: i64 = 1 + CHANGES.len() as i64;

/// Songs are stored whole, as JSON, because they are only ever read whole. Everything that is
/// searched or sorted by has its own column.
const TABLES: &str = "
CREATE TABLE track (id TEXT PRIMARY KEY, body TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE liked (track_id TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE playlist (
    id TEXT PRIMARY KEY, title TEXT NOT NULL, art TEXT,
    changed INTEGER NOT NULL, deleted INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;
CREATE TABLE playlist_item (
    playlist_id TEXT NOT NULL, rank INTEGER NOT NULL, track_id TEXT NOT NULL,
    PRIMARY KEY (playlist_id, rank)
) WITHOUT ROWID;
CREATE TABLE play (
    track_id TEXT NOT NULL, at INTEGER NOT NULL, listened INTEGER NOT NULL,
    finished INTEGER NOT NULL, estimated INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (track_id, at)
) WITHOUT ROWID;
CREATE TABLE play_day (day TEXT PRIMARY KEY, listened INTEGER NOT NULL, plays INTEGER NOT NULL)
    WITHOUT ROWID;
CREATE TABLE recent (id TEXT PRIMARY KEY, at INTEGER NOT NULL, body TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE search (query TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE queue_item (
    rank INTEGER PRIMARY KEY, item_key INTEGER NOT NULL, track_id TEXT NOT NULL,
    origin TEXT NOT NULL
);
CREATE TABLE lyrics (track_id TEXT PRIMARY KEY, text TEXT, shift INTEGER NOT NULL DEFAULT 0)
    WITHOUT ROWID;
CREATE TABLE note (name TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
";

/// What each later version added to [`TABLES`], in order. Never changed once it was released: a
/// library of version `n` still needs all from the `n`th on.
const CHANGES: [&str; 3] = [
    "
CREATE TABLE loudness (
    track_id TEXT PRIMARY KEY, integrated REAL NOT NULL, peak REAL NOT NULL, at INTEGER NOT NULL
) WITHOUT ROWID;
",
    "
CREATE TABLE fact (track_id TEXT PRIMARY KEY, year INTEGER, tags TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE pin (id TEXT PRIMARY KEY, rank INTEGER NOT NULL, body TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE smart (
    id TEXT PRIMARY KEY, title TEXT NOT NULL, rules TEXT NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;
CREATE TABLE session (
    id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, at INTEGER NOT NULL,
    body TEXT NOT NULL
);
CREATE TABLE version (
    id INTEGER PRIMARY KEY AUTOINCREMENT, playlist_id TEXT NOT NULL, at INTEGER NOT NULL,
    title TEXT NOT NULL, art TEXT, songs INTEGER NOT NULL, tracks TEXT NOT NULL
);
CREATE INDEX version_of ON version (playlist_id, id);
CREATE INDEX play_at ON play (at);
",
    "
CREATE TABLE folder (
    path TEXT PRIMARY KEY, rank INTEGER NOT NULL, is_there INTEGER NOT NULL DEFAULT 1
) WITHOUT ROWID;
CREATE TABLE file (
    track_id TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, folder TEXT NOT NULL,
    stamp TEXT NOT NULL, album TEXT, artist TEXT, genre TEXT, disc INTEGER, number INTEGER,
    alone INTEGER NOT NULL, gone INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;
CREATE INDEX file_album ON file (album);
CREATE INDEX file_artist ON file (artist);
CREATE INDEX file_genre ON file (genre);
CREATE INDEX file_folder ON file (folder);
",
];

/// Tables that every version may be without: one that does not know them leaves them alone, and
/// one that misses them makes them. So they need no newer number, which would shut out the
/// versions before.
///
/// `arrived` is when a song came into the library, `stars` what a person gives it, `avoided` what is
/// not to play by itself, and `edges` how long a song is silent at either end.
const BESIDE: &str = "
CREATE TABLE IF NOT EXISTS arrived (track_id TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS stars (track_id TEXT PRIMARY KEY, stars INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS avoided (id TEXT PRIMARY KEY, at INTEGER NOT NULL, body TEXT NOT NULL)
    WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS edges (
    track_id TEXT PRIMARY KEY, before INTEGER NOT NULL, rises INTEGER NOT NULL,
    fades INTEGER NOT NULL, after INTEGER NOT NULL, at INTEGER NOT NULL
) WITHOUT ROWID;
";

/// Opens the library for writing. A file that is not a database is renamed, another one takes its
/// place, and `trouble` says so.
pub(crate) fn open(path: &Path, trouble: &mut Vec<String>) -> Result<Connection, StoreError> {
    read_ahead(path);
    match prepare(path) {
        Err(error) if is_damage(&error) => begin_anew(path, trouble),
        other => other,
    }
}

/// The most of a library that is read ahead. The rest of a larger one is read as SQLite asks for it.
const AHEAD: u64 = 32 * 1024 * 1024;

/// How much of it is asked for at once.
const PIECE: usize = 256 * 1024;

/// Has the system read the library into its memory, from one end to the other. SQLite asks for one
/// page of 4 KiB after the other, all over the file, and a disk that is busy lets each of them wait:
/// a hundred times a tenth of a second instead of a few times.
///
/// Only for a file that this process has not opened yet: closing it here would take away the locks
/// SQLite holds on it.
fn read_ahead(path: &Path) {
    for ending in ["", LOGS[0]] {
        // What cannot be read is said when it is opened.
        let Ok(file) = File::open(named(path, ending)) else {
            continue;
        };
        let mut pieces = BufReader::with_capacity(PIECE, file.take(AHEAD));
        let _ = std::io::copy(&mut pieces, &mut std::io::sink());
    }
}

/// Puts the library aside and begins another with what can still be read of it.
///
/// The new one is made beside it and takes its place when it is whole and on the disk. If there is
/// no room for it, or the power goes, the next start finds the library where it was and does this
/// again.
pub(crate) fn begin_anew(path: &Path, trouble: &mut Vec<String>) -> Result<Connection, StoreError> {
    let new = named(path, ".new");
    drop_all(&new);
    let saved = match rescued(path, &new) {
        Ok(saved) => saved,
        Err(error) => {
            drop_all(&new);
            return Err(error);
        }
    };
    let aside = beside(path);
    // With two names for the old one there is no moment without a library. A file system that
    // cannot do this has a short one.
    std::fs::hard_link(path, &aside).or_else(|_| std::fs::rename(path, &aside))?;
    let log = named(path, LOGS[0]);
    if log.metadata().is_ok_and(|about| about.len() > 0) {
        std::fs::rename(&log, named(&aside, LOGS[0]))?;
    }
    // SQLite would put what is in the log of another file into this one.
    for end in LOGS {
        let _ = std::fs::remove_file(named(path, end));
    }
    std::fs::rename(&new, path)?;
    let file = name_of(&aside);
    trouble.push(match saved {
        0 => tr!(
            "The damaged library is kept as {file}. A new one was started.",
            file
        ),
        rows => trn!(
            rows,
            "The damaged library is kept as {file}. 1 entry was saved.",
            "The damaged library is kept as {file}. {count} entries were saved.",
            file
        ),
    });
    prepare(path)
}

/// Makes a library at `new` with what can be read of the one at `path`, and says how many rows
/// that is. It is all in the one file when this comes back.
fn rescued(path: &Path, new: &Path) -> Result<usize, StoreError> {
    let connection = prepare(new)?;
    let saved = mend::rescue(&connection, path)?;
    connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    Ok(saved)
}

/// The files SQLite keeps beside a library while it is open.
const LOGS: [&str; 2] = ["-wal", "-shm"];

/// The path with something after the name.
fn named(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// Removes a library that was never used, whatever there is of it.
fn drop_all(path: &Path) {
    for end in ["", LOGS[0], LOGS[1]] {
        let _ = std::fs::remove_file(named(path, end));
    }
}

/// Whether the file itself is at fault. Anything else, such as a full disk, goes away by itself,
/// and the library is as good as it was.
pub(crate) fn is_damage(error: &StoreError) -> bool {
    let StoreError::Database(error) = error else {
        return matches!(error, StoreError::Row(_));
    };
    // Without a code it is a value of another kind than its column has.
    matches!(
        error.sqlite_error_code(),
        None | Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

fn prepare(path: &Path) -> Result<Connection, StoreError> {
    let mut connection = Connection::open(path)?;
    // With a write-ahead log, readers and the writer do not wait for each other, and NORMAL
    // cannot damage the file when the power goes: at worst the last moments are missing.
    // https://www.sqlite.org/wal.html, https://www.sqlite.org/pragma.html#pragma_synchronous
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > VERSION {
        return Err(StoreError::Newer);
    }
    if version < VERSION {
        let change = connection.transaction()?;
        if version == 0 {
            change.execute_batch(TABLES)?;
        }
        for (from, sql) in (1..).zip(CHANGES) {
            if version <= from {
                change.execute_batch(sql)?;
            }
        }
        change.pragma_update(None, "user_version", VERSION)?;
        change.commit()?;
    }
    connection.execute_batch(BESIDE)?;
    Ok(connection)
}

/// Run by the writer at each start, before anything else. Playlists deleted last time can no longer be brought back, songs nothing
/// names are of no use, and lists that only ever grow lose their oldest rows. 200,000 plays are
/// more than ten years of music all day, in about 20 MB.
pub(crate) const TIDY: &str = "
DELETE FROM version WHERE NOT json_valid(tracks);
DELETE FROM playlist WHERE deleted;
DELETE FROM smart WHERE deleted;
DELETE FROM playlist_item WHERE playlist_id NOT IN (SELECT id FROM playlist);
DELETE FROM version WHERE playlist_id NOT IN (SELECT id FROM playlist);
DELETE FROM play WHERE at < (SELECT at FROM play ORDER BY at DESC LIMIT 1 OFFSET 200000);
DELETE FROM recent WHERE at < (SELECT at FROM recent ORDER BY at DESC LIMIT 1 OFFSET 100);
DELETE FROM search WHERE at < (SELECT at FROM search ORDER BY at DESC LIMIT 1 OFFSET 100);
DELETE FROM file WHERE hidden AND alone;
DELETE FROM track WHERE id NOT IN (
    SELECT track_id FROM liked UNION SELECT track_id FROM playlist_item
    UNION SELECT track_id FROM file UNION SELECT track_id FROM play UNION SELECT track_id FROM queue_item
    UNION SELECT track_id FROM stars
    UNION SELECT value FROM version, json_each(version.tracks)
    UNION SELECT json_extract(value, '$.track') FROM session, json_each(session.body, '$.rows'));
DELETE FROM fact WHERE track_id NOT IN (SELECT id FROM track);
DELETE FROM arrived WHERE track_id NOT IN (SELECT id FROM track);
";

/// A second connection that cannot write.
pub(crate) fn reader(path: &Path) -> Result<Connection, StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(Connection::open_with_flags(path, flags)?)
}

/// Renames a file to the first free `name.broken`, `name.broken-2` and so on.
pub(crate) fn set_aside(path: &Path) -> Result<PathBuf, std::io::Error> {
    let aside = beside(path);
    std::fs::rename(path, &aside)?;
    Ok(aside)
}

/// What a file that was put aside is called in a message. It lies beside the one it was, and its
/// whole path fills the two lines of a notice.
pub(crate) fn name_of(aside: &Path) -> String {
    let name = aside.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The name for that.
pub(crate) fn beside(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut aside = path.with_file_name(format!("{name}.broken"));
    let mut number = 2;
    while aside.exists() {
        aside = path.with_file_name(format!("{name}.broken-{number}"));
        number += 1;
    }
    aside
}

#[cfg(test)]
mod tests {
    use rusqlite::ffi;

    use super::*;

    /// Whoever goes back to 1.0.0 still has their library: that version opens no library with a
    /// newer number than its own. A change that has to raise it is one that version cannot read.
    #[test]
    fn the_first_version_can_still_open_a_library() {
        assert_eq!(VERSION, 4);
    }

    /// A library that cannot be read for the moment is not put aside for that.
    #[test]
    fn only_a_damaged_file_counts_as_damaged() {
        let failure = |code| {
            let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
            is_damage(&StoreError::Database(error))
        };
        for code in [ffi::SQLITE_CORRUPT, ffi::SQLITE_NOTADB] {
            assert!(failure(code), "{code}");
        }
        for code in [
            ffi::SQLITE_BUSY,
            ffi::SQLITE_LOCKED,
            ffi::SQLITE_FULL,
            ffi::SQLITE_IOERR,
            ffi::SQLITE_NOMEM,
            ffi::SQLITE_READONLY,
            ffi::SQLITE_CANTOPEN,
        ] {
            assert!(!failure(code), "{code}");
        }
        assert!(!is_damage(&StoreError::Newer));
    }
}
