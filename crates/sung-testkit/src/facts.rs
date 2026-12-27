//! Answers to every question about the library, and what the person made of it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sung_model::{
    Answer, ArtistRef, Calendar, Collection, CollectionId, CollectionKind, Date, Day, Details,
    Fact, Fault, Heard, Known, Loadable, Need, NotForMe, Question, Rules, Session, Smart, Sound,
    Span, Statistics, Storage, Table, Tags, TrackId, Unheard, Untidy, Unwanted, Version,
};

use crate::songs::{collection, track};

/// Thursday, December 24, 2026, in the evening. Everything here is counted from then, so a
/// picture is the same every day.
const NOW: u64 = 1_798_138_800;
const DAY: u64 = 86_400;

pub(crate) fn before(days: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(NOW - days * DAY)
}

fn mine(id: &str) -> CollectionId {
    CollectionId {
        kind: CollectionKind::Playlist,
        id: id.into(),
    }
}

/// The one playlist that fills itself.
pub(crate) fn smart() -> Smart {
    Smart {
        id: mine("smart:1"),
        title: "Short and forgotten".into(),
        rules: Rules {
            longest: Some(240),
            liked: true,
            unheard: Unheard::Days(90),
            ..Rules::default()
        },
    }
}

/// How it stands among the others.
pub(crate) fn smart_summary() -> Collection {
    let Smart { id, title, .. } = smart();
    Collection {
        id,
        title,
        detail: "18 songs".into(),
        ..collection(CollectionKind::Playlist, 5)
    }
}

/// The three mixes.
pub(crate) fn mixes() -> Arc<[Collection]> {
    [
        ("mix:liked", "Recently liked", 4),
        ("mix:rediscover", "Rediscover", 6),
        ("mix:unplayed", "Not played yet", 7),
    ]
    .map(|(id, title, n)| Collection {
        id: mine(id),
        title: title.into(),
        detail: "18 songs".into(),
        ..collection(CollectionKind::Playlist, n)
    })
    .into()
}

/// Three queues that were put away.
pub(crate) fn sessions() -> Arc<[Session]> {
    [
        ("Friday cooking", 42, 1),
        ("The long drive north, second half", 311, 9),
        ("Work", 87, 30),
    ]
    .iter()
    .zip(1..)
    .map(|((name, songs, days), id)| Session {
        id,
        name: (*name).into(),
        songs: *songs,
        track: Some(track(usize::try_from(id).unwrap_or_default())),
        at: Duration::from_secs(47 * id),
        saved: before(*days),
    })
    .collect()
}

fn hours(tenths: u64) -> Duration {
    Duration::from_secs(tenths * 360)
}

/// Some rows of "the ten heard longest", each two thirds of the one before.
fn heard<T>(of: Span, what: impl Fn(usize) -> T) -> Arc<[Heard<T>]> {
    let mut time = most(of);
    let row = |n| {
        let row = Heard {
            what: what(n),
            time: hours(time),
            plays: u32::try_from(time * 2).unwrap_or(u32::MAX),
        };
        time = (time * 2 / 3).max(1);
        row
    };
    (0..10).map(row).collect()
}

/// Tenths of an hour for the first of them.
fn most(of: Span) -> u64 {
    match of {
        Span::Day(_) => 6,
        Span::Week => 31,
        Span::Month => 120,
        Span::Year => 940,
        Span::All => 2_310,
    }
}

fn statistics(of: Span) -> Statistics {
    Statistics {
        time: hours(most(of) * 5),
        plays: u32::try_from(most(of) * 9).unwrap_or(u32::MAX),
        songs: heard(of, track),
        albums: heard(of, |n| collection(CollectionKind::Album, n)),
        artists: heard(of, |n| collection(CollectionKind::Artist, n)),
    }
}

/// The day after another.
fn next(date: Date) -> Date {
    let leap = date.year % 4 == 0 && (date.year % 100 != 0 || date.year % 400 == 0);
    let days = match date.month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    match (date.day < days, date.month < 12) {
        (true, _) => Date {
            day: date.day + 1,
            ..date
        },
        (false, true) => Date {
            month: date.month + 1,
            day: 1,
            ..date
        },
        (false, false) => Date {
            year: date.year + 1,
            month: 1,
            day: 1,
        },
    }
}

/// A year in which every seventh day or so was quiet, and one week was.
fn calendar() -> Calendar {
    // A Monday, 53 weeks before the Monday of the week of the last day.
    let mut date = Date {
        year: 2025,
        month: 12,
        day: 22,
    };
    let days = (0..368_u64).map(|n| {
        let quiet = n % 7 == 3 && n < 340 || (200..207).contains(&n);
        let strength = if quiet { 0 } else { 1 + (n * n / 5 % 4) };
        let day = Day {
            date,
            time: hours(strength * 9),
            plays: u32::try_from(strength * 14).unwrap_or_default(),
            strength: u8::try_from(strength).unwrap_or_default(),
        };
        date = next(date);
        day
    });
    Calendar {
        days: days.collect(),
        streak: 28,
        longest: 28,
    }
}

fn details() -> Details {
    Details {
        track: track(0),
        tags: Tags {
            album_artist: Some("Marble Coast".into()),
            composer: Some("I. Sandvik, M. Oduya".into()),
            genre: Some("Dream pop".into()),
            year: Some(2026),
            number: Some(3),
            disc: Some(1),
        },
        sound: Sound {
            codec: Some("Opus".into()),
            bit_rate: Some(141_000),
            sample_rate: Some(48_000),
            depth: None,
            channels: Some(2),
        },
        file: None,
        size: Some(4_018_112),
        loudness: Some(-9.4),
        trim: 0.0,
        plays: 37,
        rating: None,
        last_played: Some(before(1)),
    }
}

/// Every question that the scenes ask, with its answer.
fn answers() -> Vec<(Question, Fact)> {
    let playlist = collection(CollectionKind::Playlist, 0).id;
    let version = |(id, songs, days)| Version {
        id,
        at: before(days),
        songs,
        title: collection(CollectionKind::Playlist, 0).title,
    };
    let untidy = |(index, fault)| Untidy {
        index,
        track: track(index),
        fault,
    };
    let spans = [Span::Week, Span::Month, Span::Year, Span::All];
    let mut answers: Vec<_> = spans
        .map(|span| {
            (
                Question::Statistics(span),
                Fact::Statistics(statistics(span)),
            )
        })
        .into();
    answers.extend([
        (Question::Calendar, Fact::Calendar(calendar())),
        (Question::Table, Fact::Table(Arc::new(table()))),
        (
            Question::Versions(playlist.clone()),
            Fact::Versions([(3, 24, 0), (2, 21, 2), (1, 3, 40)].map(version).into()),
        ),
        (
            Question::Untidy(playlist),
            Fact::Untidy(
                [(4, Fault::Twice), (9, Fault::Gone), (17, Fault::Twice)]
                    .map(untidy)
                    .into(),
            ),
        ),
        (
            Question::Details(track(0).id.clone()),
            Fact::Details(Box::new(details())),
        ),
        (
            Question::Storage,
            Fact::Storage(Storage {
                songs: 812_400_000,
                song_count: 203,
                pictures: 41_300_000,
            }),
        ),
        (Question::Needs, Fact::Needs(Arc::default())),
        (
            Question::Words(track(0).id.clone()),
            Fact::Words(crate::finds::other_words()),
        ),
    ]);
    answers
}

/// What is known about the first songs. Of every fifth nothing is, and every third was not heard.
/// The stars some songs have.
pub(crate) fn stars_of(n: usize) -> Option<(TrackId, u8)> {
    let stars = u8::try_from(n * 3 % 7).unwrap_or(0);
    (1..=5)
        .contains(&stars)
        .then(|| (track(n).id.clone(), stars))
}

/// What does not play by itself.
pub(crate) fn unwanted() -> NotForMe {
    let artist = ArtistRef {
        name: "The Loud Neighbours".into(),
        id: None,
    };
    NotForMe::new(vec![
        Unwanted::Song(track(6)),
        Unwanted::Artist(artist),
        Unwanted::Song(track(11)),
    ])
}

fn table() -> Table {
    const GENRES: [&str; 4] = ["Dream pop", "Jazz", "Ambient", "Folk"];
    let at = |days: usize| {
        let since = before(days as u64).duration_since(UNIX_EPOCH);
        u64::try_from(since.unwrap_or_default().as_millis()).unwrap_or_default()
    };
    let known = |n: usize| Known {
        year: u16::try_from(1_990 + n * 7 % 36).ok(),
        genre: GENRES.get(n % GENRES.len()).map(|name| (*name).into()),
        added: Some(at(3 + n * 11 % 400)),
        plays: if n.is_multiple_of(3) {
            0
        } else {
            u32::try_from(n * 37 % 90).unwrap_or(0) + 1
        },
        heard: (!n.is_multiple_of(3)).then(|| at(1 + n * 5 % 60)),
        stars: stars_of(n).map_or(0, |(_, stars)| stars),
    };
    let songs = (0..64).filter(|n| n % 5 != 4);
    Table::new(songs.map(|n| (track(n).id.clone(), known(n))).collect())
}

pub(crate) fn facts() -> HashMap<Question, Answer> {
    let answers = answers().into_iter();
    answers
        .map(|(question, fact)| (question, Arc::new(Loadable::Ready(fact))))
        .collect()
}

/// The same questions, all of them answered with `body`.
pub(crate) fn all(body: &Loadable<Fact>) -> HashMap<Question, Answer> {
    let answers = answers().into_iter();
    answers
        .map(|(question, _)| (question, Arc::new(body.clone())))
        .collect()
}

/// What is not there on a computer that has nothing yet.
pub(crate) fn everything_missing() -> (Question, Answer) {
    let all = [Need::Ffmpeg, Need::Python, Need::Catalogue, Need::Addresses];
    let answer = Loadable::Ready(Fact::Needs(all.into()));
    (Question::Needs, Arc::new(answer))
}

/// The answers for somebody who never played anything.
pub(crate) fn nothing() -> HashMap<Question, Answer> {
    let quiet = |fact| match fact {
        Fact::Statistics(_) => Fact::Statistics(Statistics::default()),
        Fact::Calendar(calendar) => Fact::Calendar(Calendar {
            days: calendar
                .days
                .iter()
                .map(|day| Day {
                    date: day.date,
                    time: Duration::ZERO,
                    plays: 0,
                    strength: 0,
                })
                .collect(),
            ..Calendar::default()
        }),
        Fact::Versions(_) => Fact::Versions(Arc::default()),
        Fact::Untidy(_) => Fact::Untidy(Arc::default()),
        Fact::Words(_) => Fact::Words(Arc::default()),
        Fact::Storage(_) => Fact::Storage(Storage::default()),
        Fact::Table(_) => Fact::Table(Arc::default()),
        same @ (Fact::Details(_) | Fact::Needs(_)) => same,
    };
    let answers = answers().into_iter();
    answers
        .map(|(question, fact)| (question, Arc::new(Loadable::Ready(quiet(fact)))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_invented_year_keeps_what_the_contract_promises() {
        let Calendar { days, streak, .. } = calendar();
        let last = Date {
            year: 2026,
            month: 12,
            day: 24,
        };
        assert_eq!(days.last().map(|day| day.date), Some(last));
        assert!(days.windows(2).all(|two| next(two[0].date) == two[1].date));
        let sounds = |day: &&Day| day.strength > 0;
        let row = days.iter().rev().take_while(sounds).count();
        assert_eq!(row, usize::try_from(streak).unwrap());
    }
}
