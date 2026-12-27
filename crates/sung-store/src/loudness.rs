//! How loud songs are, and how they begin and end, so that each is measured once.

use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OptionalExtension as _, Transaction, params};
use sung_model::TrackId;

use crate::{Edges, Loudness, StoreError, millis};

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
    forget(&change, "loudness")?;
    change.commit()?;
    Ok(())
}

pub(crate) fn edges(connection: &Connection, id: &TrackId) -> Result<Option<Edges>, StoreError> {
    let time = |millis: u32| Duration::from_millis(millis.into());
    Ok(connection
        .prepare_cached("SELECT before, rises, fades, after FROM edges WHERE track_id = ?1")?
        .query_row([&*id.0], |row| {
            Ok(Edges {
                before: time(row.get(0)?),
                rises: time(row.get(1)?),
                fades: time(row.get(2)?),
                after: time(row.get(3)?),
            })
        })
        .optional()?)
}

pub(crate) fn write_edges(
    connection: &mut Connection,
    id: &TrackId,
    edges: Edges,
) -> Result<(), StoreError> {
    let time = |time: Duration| u32::try_from(time.as_millis()).unwrap_or(u32::MAX);
    let change = connection.transaction()?;
    change.execute(
        "INSERT OR REPLACE INTO edges (track_id, before, rises, fades, after, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            &*id.0,
            time(edges.before),
            time(edges.rises),
            time(edges.fades),
            time(edges.after),
            millis(SystemTime::now())
        ],
    )?;
    forget(&change, "edges")?;
    change.commit()?;
    Ok(())
}

/// Leaves out the songs measured longest ago if there are too many.
fn forget(change: &Transaction<'_>, table: &str) -> Result<(), StoreError> {
    let count = format!("SELECT count(*) FROM {table}");
    let songs: i64 = change.query_row(&count, [], |row| row.get(0))?;
    if songs > MOST {
        change.execute(
            &format!(
                "DELETE FROM {table} WHERE track_id IN
                 (SELECT track_id FROM {table} ORDER BY at LIMIT ?1)"
            ),
            [SURPLUS],
        )?;
    }
    Ok(())
}
