//! What was listened to: added up another way and compared.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use sung_model::{AlbumRef, ArtistRef, Date, Span, Track};
use sung_store::{Play, Store};

use crate::{next_library, open, song, titles};

const DAY: u64 = 86_400;

fn play(store: &Store, track: &Arc<Track>, days_ago: u64, seconds: u64) {
    store.played(Play {
        track: Arc::clone(track),
        // Seconds apart, or the same song twice on a day would be one play.
        at: SystemTime::now() - Duration::from_secs(days_ago * DAY + seconds),
        listened: Duration::from_secs(seconds),
        finished: false,
    });
}

#[test]
fn statistics_and_the_calendar_agree_with_each_play() {
    let home = tempfile::tempdir().unwrap();
    let (store, ..) = open(home.path());
    let songs: Vec<Arc<Track>> = (0..36)
        .map(|n| {
            let mut track = (*song(&format!("s{n:02}"), &format!("Song {n}"), "", None)).clone();
            let artist = n % 12;
            let guest = if n < 12 { ", Guest" } else { "" };
            track.artists = vec![ArtistRef {
                name: format!("Artist {artist}{guest}").into(),
                id: Some(format!("a{artist:02}").into()),
            }];
            track.album = (n % 2 == 0).then(|| AlbumRef {
                title: format!("Album {}", n % 18).into(),
                id: None,
            });
            Arc::new(track)
        })
        .collect();
    let mut plays = Vec::new();
    for n in 0..400_u64 {
        let track = &songs[usize::try_from(n * 5 % 36).unwrap()];
        // Nothing near a bound that a minute passing by would move.
        let (days, seconds) = (n * 7 % 380, 10 + n % 90);
        play(&store, track, days, seconds);
        plays.push((track, days, seconds));
    }
    drop(store);
    let (store, ..) = open(home.path());
    for (span, days) in [
        (Span::Week, 7),
        (Span::Month, 30),
        (Span::Year, 365),
        (Span::All, 1_000),
    ] {
        let within: Vec<_> = plays.iter().filter(|(_, ago, _)| *ago < days).collect();
        let mut by_song = BTreeMap::<&str, u64>::new();
        let mut by_artist = BTreeMap::<&str, u64>::new();
        for (track, _, seconds) in &within {
            *by_song.entry(&track.id.0).or_default() += seconds;
            let artist = track.artists[0].id.as_ref().unwrap();
            *by_artist.entry(artist).or_default() += seconds;
        }
        let most = |all: BTreeMap<&str, u64>| {
            let mut all: Vec<u64> = all.into_values().collect();
            all.sort_unstable_by(|a, b| b.cmp(a));
            all.truncate(10);
            all
        };
        let found = store.statistics(span).unwrap();
        let sum: u64 = within.iter().map(|(_, _, seconds)| seconds).sum();
        assert_eq!(found.time, Duration::from_secs(sum), "{span:?}");
        assert_eq!(found.plays as usize, within.len(), "{span:?}");
        let songs: Vec<_> = found
            .songs
            .iter()
            .map(|heard| heard.time.as_secs())
            .collect();
        assert_eq!(songs, most(by_song), "{span:?}");
        let artists: Vec<_> = found
            .artists
            .iter()
            .map(|heard| heard.time.as_secs())
            .collect();
        assert_eq!(artists, most(by_artist), "{span:?}");
        assert!(found.albums.len() <= 10);
        // Under the id of one artist stands their own name, without a guest's, once there is a
        // song of theirs without one.
        let mut names = found.artists.iter().map(|heard| &heard.what.title);
        assert!(span != Span::All || names.all(|name| !name.contains("Guest")));
    }

    let calendar = store.calendar().unwrap();
    let days = &calendar.days;
    assert!((365..=371).contains(&days.len()));
    let mut by_day = BTreeMap::<usize, (u64, u32)>::new();
    for (_, ago, seconds) in &plays {
        let day = by_day.entry(usize::try_from(*ago).unwrap()).or_default();
        *day = (day.0 + seconds, day.1 + 1);
    }
    for (ago, day) in days.iter().rev().enumerate() {
        let (seconds, plays) = by_day.get(&ago).copied().unwrap_or_default();
        assert_eq!(
            (day.time.as_secs(), day.plays),
            (seconds, plays),
            "{ago} days ago"
        );
        assert_eq!(day.strength == 0, seconds == 0);
        assert!(day.strength <= 4);
        let of_day = store.statistics(Span::Day(day.date)).unwrap();
        assert_eq!((of_day.time, of_day.plays), (day.time, day.plays));
    }
    // More time is never drawn weaker, and all four strengths are there.
    let mut drawn: Vec<_> = days.iter().map(|day| (day.time, day.strength)).collect();
    drawn.sort_unstable();
    assert!(drawn.is_sorted_by_key(|(_, strength)| *strength));
    assert_eq!(drawn.last().unwrap().1, 4);
}

#[test]
fn history_and_statistics_are_cleared_each_for_itself() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let [a, b, c] = ["a", "b", "c"].map(|id| song(id, id, "Ann", None));
    play(&store, &a, 1, 60);
    assert_eq!(next_library(&inbox).history.len(), 1);
    store.clear_history();
    assert_eq!(next_library(&inbox).history.len(), 0);
    assert_eq!(store.statistics(Span::All).unwrap().plays, 1);
    // A clock that stands still for a millisecond must not hide the next play.
    std::thread::park_timeout(Duration::from_millis(5));
    play(&store, &b, 0, 0);
    let library = next_library(&inbox);
    assert_eq!(titles(&library.history), ["b"]);
    store.clear_statistics();
    std::thread::park_timeout(Duration::from_millis(5));
    play(&store, &c, 0, 0);
    let library = next_library(&inbox);
    assert_eq!(titles(&library.history), ["c", "b"]);
    assert_eq!(store.statistics(Span::All).unwrap().plays, 1);
    let today = store.calendar().unwrap().days.last().unwrap().date;
    assert!(
        today
            > Date {
                year: 2026,
                month: 1,
                day: 1
            }
    );
}

#[test]
fn searches_go_one_by_one_or_all_at_once() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    for n in 0..20 {
        store.searched(format!("words {n}").into());
    }
    drop(store);
    drop(inbox);
    let (store, saved, inbox) = open(home.path());
    assert_eq!(saved.library.searches.len(), 12);
    let gone = &saved.library.searches[3];
    store.forget_search(gone.clone());
    let library = next_library(&inbox);
    assert!(!library.searches.contains(gone));
    store.clear_searches();
    assert!(next_library(&inbox).searches.is_empty());
}

/// The clock was ahead for a while and was put right. What was played then has a date that is still
/// to come, and must not be left when everything is cleared, nor hide what is played after.
#[test]
fn what_a_clock_that_was_ahead_dated_can_be_cleared() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let songs: Vec<_> = (0..5)
        .map(|n| song(&format!("s{n}"), &format!("Song {n}"), "Ann", None))
        .collect();
    for (track, ahead) in songs.iter().zip([0, 1, 40, 4000, 400_000]) {
        store.played(Play {
            track: Arc::clone(track),
            at: SystemTime::now() + Duration::from_secs(ahead * DAY),
            listened: Duration::from_secs(60),
            finished: true,
        });
        next_library(&inbox);
    }
    store.clear_history();
    assert_eq!(titles(&next_library(&inbox).history), Vec::<&str>::new());
    // They are still counted until that is cleared as well.
    assert_eq!(store.statistics(Span::All).unwrap().plays, 5);
    store.clear_statistics();
    let end = Instant::now() + Duration::from_secs(10);
    while store.statistics(Span::All).unwrap().plays > 0 {
        assert!(Instant::now() < end, "something is still counted");
        std::thread::yield_now();
    }
    // The next millisecond, or it would be of the same moment as the clearing.
    let cleared = SystemTime::now();
    while cleared.elapsed().unwrap() < Duration::from_millis(5) {
        std::thread::yield_now();
    }
    play(&store, &songs[0], 0, 0);
    assert_eq!(titles(&next_library(&inbox).history), ["Song 0"]);
    assert_eq!(store.statistics(Span::All).unwrap().plays, 1);
}
