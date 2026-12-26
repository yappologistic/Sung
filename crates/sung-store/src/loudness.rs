//! How loud songs are, so that each is measured once.

use std::time::SystemTime;

use rusqlite::{Connection, OptionalExtension as _, params};
use sung_model::TrackId;

use crate::{Loudness, StoreError, millis};

/// The most songs to remember, and how many go when there are more: those measured longest ago.
const MOST: i64 = 20_000;
const SURPLUS: i64 = 1_000;

pub(crate) fn read(connection: &Connection, id: &TrackId) -> Result<Option<Loudness>, StoreError> {
    Ok(connection
        .prepare_cached("SELECT integrated, peak FROM loudness WHERE track_id = ?1")?
        .query_row([&*id.0], |row| {
            Ok(Loudness {
                integrated: row.get(0)?,
                peak: row.get(1)?,
            })
        })
        .optional()?)
}

pub(crate) fn write(
    connection: &mut Connection,
    id: &TrackId,
    loudness: Loudness,
) -> Result<(), StoreError> {
    let change = connection.transaction()?;
    change.execute(
        "INSERT OR REPLACE INTO loudness (track_id, integrated, peak, at) VALUES (?1, ?2, ?3, ?4)",
        params![
            &*id.0,
            loudness.integrated,
            loudness.peak,
            millis(SystemTime::now())
        ],
    )?;
    let songs: i64 = change.query_row("SELECT count(*) FROM loudness", [], |row| row.get(0))?;
    if songs > MOST {
        change.execute(
            "DELETE FROM loudness WHERE track_id IN
             (SELECT track_id FROM loudness ORDER BY at LIMIT ?1)",
            [SURPLUS],
        )?;
    }
    change.commit()?;
    Ok(())
}
