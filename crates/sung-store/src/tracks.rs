//! Songs in the database.

use std::sync::Arc;
use std::time::SystemTime;

use rusqlite::{Connection, OptionalExtension, Row, params};
use sung_model::{ArtistRef, Source, Track, TrackId};

use crate::{StoreError, millis};

/// Saves a song. Sources differ in how much they say: a search result may lack the length that
/// an album page had, and a line of history only names the artist. So what was known and is
/// missing now is kept.
pub(crate) fn put(connection: &Connection, track: &Track) -> Result<(), StoreError> {
    let old: Option<String> = connection
        .prepare_cached("SELECT body FROM track WHERE id = ?1")?
        .query_row([&*track.id.0], |row| row.get(0))
        .optional()?;
    // The file has said all there is with `replace`. Whoever has the song from before the file
    // was changed knows less.
    if old.is_some() && track.source == Source::Local {
        return Ok(());
    }
    let mut track = track.clone();
    if let Some(body) = &old
        && let Ok(old) = serde_json::from_str::<Track>(body)
    {
        track.duration = track.duration.or(old.duration);
        track.art = track.art.or(old.art);
        track.album = match (track.album, old.album) {
            (Some(new), Some(old)) if new.id.is_none() && new.title == old.title => Some(old),
            (new, old) => new.or(old),
        };
        let names = |artists: &[ArtistRef]| -> Vec<Arc<str>> {
            artists
                .iter()
                .map(|artist| Arc::clone(&artist.name))
                .collect()
        };
        let no_page = track.artists.iter().all(|artist| artist.id.is_none());
        if no_page && (track.artists.is_empty() || names(&track.artists) == names(&old.artists)) {
            track.artists = old.artists;
        }
        track.explicit |= old.explicit;
    }
    let body = serde_json::to_string(&track)?;
    if old.as_ref() != Some(&body) {
        write(connection, &track, &body)?;
    }
    Ok(())
}

/// Saves a song in place of what was known. For a source that always says all it knows.
pub(crate) fn replace(connection: &Connection, track: &Track) -> Result<(), StoreError> {
    write(connection, track, &serde_json::to_string(track)?)
}

fn write(connection: &Connection, track: &Track, body: &str) -> Result<(), StoreError> {
    connection
        .prepare_cached("INSERT OR REPLACE INTO track (id, body) VALUES (?1, ?2)")?
        .execute(params![&*track.id.0, body])?;
    Ok(())
}

/// Notes when a song came into the library, unless it was there already.
pub(crate) fn arrive(connection: &Connection, id: &TrackId) -> Result<(), StoreError> {
    connection
        .prepare_cached("INSERT OR IGNORE INTO arrived (track_id, at) VALUES (?1, ?2)")?
        .execute(params![&*id.0, millis(SystemTime::now())])?;
    Ok(())
}

/// The same for a song that comes by a like or a playlist. A file without a note was there before
/// any was made, and is as old as it says itself.
pub(crate) fn arrive_beside(connection: &Connection, id: &TrackId) -> Result<(), StoreError> {
    connection
        .prepare_cached(
            "INSERT OR IGNORE INTO arrived (track_id, at)
             SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM file WHERE track_id = ?1)",
        )?
        .execute(params![&*id.0, millis(SystemTime::now())])?;
    Ok(())
}

/// Reads the songs a query selects by their `body` column, in its order.
pub(crate) fn read(
    connection: &Connection,
    query: &str,
    values: impl rusqlite::Params,
) -> Result<Vec<Arc<Track>>, StoreError> {
    let mut statement = connection.prepare_cached(query)?;
    let mut rows = statement.query(values)?;
    let mut tracks = Vec::new();
    while let Some(row) = rows.next()? {
        tracks.push(Arc::new(from_row(row, 0)?));
    }
    Ok(tracks)
}

/// The song in a column.
pub(crate) fn from_row(row: &Row<'_>, column: usize) -> Result<Track, StoreError> {
    Ok(serde_json::from_str(
        row.get_ref(column)?.as_str().map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                column,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
    )?)
}

/// The song with this id, if it is known.
pub(crate) fn get(connection: &Connection, id: &str) -> Result<Option<Arc<Track>>, StoreError> {
    let mut statement = connection.prepare_cached("SELECT body FROM track WHERE id = ?1")?;
    let mut rows = statement.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(Arc::new(from_row(row, 0)?))),
        None => Ok(None),
    }
}
