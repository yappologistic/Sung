//! What sources say about songs beyond the songs themselves.

use rusqlite::{Connection, OptionalExtension, params};
use sung_model::{Tags, TrackId};

use crate::playlists::time;
use crate::{About, StoreError, loudness, tracks};

/// Keeps what is said about songs. What an earlier answer knew and this one does not say stays.
pub(crate) fn put(connection: &Connection, all: &[(TrackId, Tags)]) -> Result<(), StoreError> {
    for (id, tags) in all {
        let before = get(connection, id)?;
        let tags = Tags {
            album_artist: tags.album_artist.clone().or(before.album_artist),
            composer: tags.composer.clone().or(before.composer),
            genre: tags.genre.clone().or(before.genre),
            year: tags.year.or(before.year),
            number: tags.number.or(before.number),
            disc: tags.disc.or(before.disc),
        };
        replace(connection, id, &tags)?;
    }
    Ok(())
}

/// Keeps what is said about a song in place of what was known.
pub(crate) fn replace(
    connection: &Connection,
    id: &TrackId,
    tags: &Tags,
) -> Result<(), StoreError> {
    connection
        .prepare_cached("INSERT OR REPLACE INTO fact (track_id, year, tags) VALUES (?1, ?2, ?3)")?
        .execute(params![&*id.0, tags.year, serde_json::to_string(tags)?])?;
    Ok(())
}

fn get(connection: &Connection, id: &TrackId) -> Result<Tags, StoreError> {
    let tags: Option<String> = connection
        .prepare_cached("SELECT tags FROM fact WHERE track_id = ?1")?
        .query_row([&*id.0], |row| row.get(0))
        .optional()?;
    Ok(tags
        .map(|tags| serde_json::from_str(&tags))
        .transpose()?
        .unwrap_or_default())
}

/// See [`crate::Store::about`].
pub(crate) fn about(connection: &Connection, id: &TrackId) -> Result<Option<About>, StoreError> {
    let Some(track) = tracks::get(connection, &id.0)? else {
        return Ok(None);
    };
    let (plays, last): (u32, Option<i64>) = connection.query_row(
        "SELECT count(*), max(at) FROM play WHERE track_id = ?1",
        [&*id.0],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(Some(About {
        track,
        tags: get(connection, id)?,
        loudness: loudness::read(connection, id)?,
        plays,
        // 0 is "some time ago".
        last_played: last.filter(|at| *at > 0).map(time),
    }))
}
