//! What was listened to, counted.
//!
//! A day is one by the clock on the wall, so `SQLite` turns times into dates, with the rules of
//! the time zone for that date. Days are then numbered from January 1, 1970, which makes the
//! one after another plus one.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{Connection, params};
use sung_model::{
    Calendar, Collection, CollectionId, CollectionKind, Date, Day, Heard, Span, Statistics, Track,
};

use crate::library::{COUNTED, album_key, artist_key, note, songs};
use crate::{StoreError, tracks};

/// How many songs, albums and artists are listed.
const TOP: usize = 10;
/// How many days the calendar has at least: a year.
const YEAR: i64 = 365;

/// The plays that count, with their day. Those from before the person cleared the statistics
/// do not.
const PLAYS: &str = "SELECT track_id, listened,
    CAST(julianday(date(at / 1000, 'unixepoch', 'localtime')) - 2440587.5 AS INTEGER) AS day
    FROM play WHERE at > ?1";

fn cleared(connection: &Connection) -> Result<i64, StoreError> {
    // A time of 0 is "some time ago". It counts in all of it, and on no day.
    Ok(note(connection, COUNTED)?.unwrap_or(-1))
}

fn today(connection: &Connection) -> Result<i64, StoreError> {
    Ok(connection.query_row(
        "SELECT CAST(julianday(date('now', 'localtime')) - 2440587.5 AS INTEGER)",
        [],
        |row| row.get(0),
    )?)
}

/// How long it is until the clock on the wall shows so many minutes past midnight the next time. In
/// the night in which the clock is set forward a time may be missing. Then the one it turns into
/// counts.
pub fn until(minute: u16) -> Option<Duration> {
    let minute = format!("+{} minutes", minute.min(24 * 60 - 1));
    // Nothing of the library is needed, only what `SQLite` knows of the time zone.
    let clock = Connection::open_in_memory().ok()?;
    let left = |day: &str| -> Option<Duration> {
        let left = clock.query_row(
            "SELECT 86400.0 * (julianday(date('now', 'localtime'), ?1, ?2, 'utc')
                 - julianday('now'))",
            [day, &minute],
            |row| row.get(0),
        );
        Duration::try_from_secs_f64(left.ok()?).ok()
    };
    let today = left("+0 days").filter(|left| !left.is_zero());
    today.or_else(|| left("+1 day"))
}

pub(crate) fn statistics(connection: &Connection, span: Span) -> Result<Statistics, StoreError> {
    let today = today(connection)?;
    let (first, last) = match span {
        Span::Week => (today - 6, today),
        Span::Month => (today - 29, today),
        Span::Year => (today - 364, today),
        Span::All => (i64::MIN, i64::MAX),
        Span::Day(date) => (number(date), number(date)),
    };
    let cleared = cleared(connection)?;
    let (mut time, mut plays): (i64, u32) = connection.query_row(
        "SELECT coalesce(sum(listened), 0), coalesce(sum(plays), 0) FROM play_day
         WHERE CAST(julianday(day) - 2440587.5 AS INTEGER) BETWEEN ?1 AND ?2",
        params![first, last],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT body, sum(listened), count(*) FROM ({PLAYS}) JOIN track ON track.id = track_id
         WHERE day BETWEEN ?2 AND ?3 GROUP BY track_id"
    ))?;
    let mut rows = statement.query(params![cleared, first, last])?;
    let mut heard: Vec<Heard<Arc<Track>>> = Vec::new();
    while let Some(row) = rows.next()? {
        let (listened, count): (i64, u32) = (row.get(1)?, row.get(2)?);
        time = time.saturating_add(listened);
        plays = plays.saturating_add(count);
        heard.push(Heard {
            what: Arc::new(tracks::from_row(row, 0)?),
            time: length(listened),
            plays: count,
        });
    }
    Ok(Statistics {
        time: length(time),
        plays,
        albums: groups(&heard, CollectionKind::Album, album_key, |track| {
            let title = track.album.as_ref().map(|album| Arc::clone(&album.title));
            (title.unwrap_or_default(), track.artist_line().into())
        })
        .into(),
        artists: groups(&heard, CollectionKind::Artist, artist_key, |track| {
            let name = track.artists.first().map(|artist| Arc::clone(&artist.name));
            (name.unwrap_or_default(), Arc::default())
        })
        .into(),
        songs: top(heard, |song| Arc::clone(&song.id.0)).into(),
    })
}

/// The longest heard, then the most played. `name` decides between equals, so that the list is
/// the same every time.
fn top<T>(mut heard: Vec<Heard<T>>, name: impl Fn(&T) -> Arc<str>) -> Vec<Heard<T>> {
    heard.sort_by_cached_key(|heard| {
        let most = std::cmp::Reverse((heard.time, heard.plays));
        (most, name(&heard.what))
    });
    heard.truncate(TOP);
    heard
}

/// Adds up the songs of one album or of one artist.
fn groups(
    heard: &[Heard<Arc<Track>>],
    kind: CollectionKind,
    key: fn(&Track) -> Option<Arc<str>>,
    name: fn(&Track) -> (Arc<str>, Arc<str>),
) -> Vec<Heard<Collection>> {
    let mut groups: HashMap<Arc<str>, (Heard<Collection>, u32)> = HashMap::new();
    for song in heard {
        let Some(id) = key(&song.what) else { continue };
        let (group, count) = groups.entry(Arc::clone(&id)).or_insert_with(|| {
            let (title, detail) = name(&song.what);
            let what = Collection {
                id: CollectionId { kind, id },
                title,
                detail,
                art: None,
            };
            let (time, plays) = (Duration::ZERO, 0);
            (Heard { what, time, plays }, 0)
        });
        group.time += song.time;
        group.plays = group.plays.saturating_add(song.plays);
        *count += 1;
        if group.what.art.is_none() {
            group.what.art.clone_from(&song.what.art);
        }
        let (title, _) = name(&song.what);
        // A guest makes the artist read "A, B" under A's id. The shortest name is A's own.
        if title.len() < group.what.title.len() {
            group.what.title = title;
        }
    }
    let groups = groups.into_values().map(|(mut group, count)| {
        if group.what.detail.is_empty() {
            group.what.detail = songs(count).into();
        }
        group
    });
    top(groups.collect(), |group| Arc::clone(&group.id.id))
}

pub(crate) fn calendar(connection: &Connection) -> Result<Calendar, StoreError> {
    let today = today(connection)?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT day, sum(listened), sum(plays) FROM (
             SELECT day, listened, 1 AS plays FROM ({PLAYS}) WHERE day > 0 UNION ALL
             SELECT CAST(julianday(day) - 2440587.5 AS INTEGER), listened, plays FROM play_day)
         GROUP BY day HAVING sum(listened) > 0 ORDER BY day"
    ))?;
    let days: Vec<(i64, i64, u32)> = statement
        .query_map([cleared(connection)?], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let (streak, longest) = streaks(days.iter().map(|(day, ..)| *day), today);
    let first = today - YEAR + 1;
    // Day 0 was a Thursday, three days after a Monday.
    let first = first - (first + 3).rem_euclid(7);
    let shown: HashMap<i64, (i64, u32)> = days
        .into_iter()
        .filter(|(day, ..)| (first..=today).contains(day))
        .map(|(day, listened, plays)| (day, (listened, plays)))
        .collect();
    let mut lengths: Vec<i64> = shown.values().map(|(listened, _)| *listened).collect();
    lengths.sort_unstable();
    let days = (first..=today).map(|day| {
        let (listened, plays) = shown.get(&day).copied().unwrap_or_default();
        // How many of the days with music had less, in quarters.
        let less = lengths.partition_point(|other| *other < listened);
        let quarter = u8::try_from(less * 4 / lengths.len().max(1)).unwrap_or(3);
        Day {
            date: date(day),
            time: length(listened),
            plays,
            strength: if listened == 0 { 0 } else { quarter + 1 },
        }
    });
    Ok(Calendar {
        days: days.collect(),
        streak,
        longest,
    })
}

/// How many days in a row there are until `today`, or until the day before while today has none
/// yet, and the most there ever were. The days come in order.
fn streaks(days: impl Iterator<Item = i64>, today: i64) -> (u32, u32) {
    let (mut run, mut longest, mut last) = (0, 0, i64::MIN);
    for day in days {
        run = if day.checked_sub(1) == Some(last) {
            run + 1
        } else {
            1
        };
        longest = longest.max(run);
        last = day;
    }
    // A clock that was ahead once leaves days in the future.
    let is_going = last >= today - 1;
    (if is_going { run } else { 0 }, longest)
}

fn length(millis: i64) -> Duration {
    Duration::from_millis(millis.max(0).cast_unsigned())
}

/// The day with this number in the Gregorian calendar. Years are counted from March, so that the
/// leap day is the last of one, and in blocks of 400, which all have 146,097 days.
fn date(day: i64) -> Date {
    let day = day + 719_468;
    let (block, in_block) = (day.div_euclid(146_097), day.rem_euclid(146_097));
    let year = (in_block - in_block / 1_460 + in_block / 36_524 - in_block / 146_096) / 365;
    let in_year = in_block - (365 * year + year / 4 - year / 100);
    // Five months from March on have 153 days, whichever five they are.
    let month = (5 * in_year + 2) / 153;
    let in_month = in_year - (153 * month + 2) / 5 + 1;
    let calendar_month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + 400 * block + i64::from(calendar_month <= 2);
    Date {
        year: i16::try_from(year).unwrap_or(i16::MAX),
        month: u8::try_from(calendar_month).unwrap_or(1),
        day: u8::try_from(in_month).unwrap_or(1),
    }
}

/// The other way round.
fn number(date: Date) -> i64 {
    let (month, day) = (i64::from(date.month), i64::from(date.day));
    let year = i64::from(date.year) - i64::from(month <= 2);
    let (block, in_block) = (year.div_euclid(400), year.rem_euclid(400));
    let month = if month > 2 { month - 3 } else { month + 9 };
    let in_year = (153 * month + 2) / 5 + day - 1;
    let days = in_block * 365 + in_block / 4 - in_block / 100 + in_year;
    block * 146_097 + days - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_day_has_one_date_and_dates_follow_each_other() {
        assert_eq!(
            date(0),
            Date {
                year: 1970,
                month: 1,
                day: 1
            }
        );
        let connection = Connection::open_in_memory().unwrap();
        // 1900 to 2100, with what SQLite says as the other opinion.
        for day in -25_567..=47_482 {
            let date = date(day);
            assert_eq!(number(date), day);
            if day % 11 == 0 {
                let text = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
                let other: String = connection
                    .query_row("SELECT date(?1 * 86400, 'unixepoch')", [day], |row| {
                        row.get(0)
                    })
                    .unwrap();
                assert_eq!(text, other);
            }
        }
    }

    #[test]
    fn a_streak_goes_on_until_a_day_is_over_without_music() {
        for (days, now, all) in [
            (vec![], 0, 0),
            (vec![10], 1, 1),
            (vec![9], 1, 1),
            (vec![8], 0, 1),
            (vec![7, 8, 9, 10], 4, 4),
            (vec![1, 2, 3, 4, 5, 9, 10], 2, 5),
            (vec![1, 2, 3, 5, 6], 0, 3),
        ] {
            assert_eq!(streaks(days.iter().copied(), 10), (now, all), "{days:?}");
        }
    }
}
