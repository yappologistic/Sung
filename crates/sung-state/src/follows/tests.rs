use std::sync::mpsc::channel;

use sung_catalog::{Config, IDLE};
use sung_model::{More, Note, Shelf, Show, Source};
use sung_net::Client;

use super::*;
use crate::random::Random;

/// Late in the evening of 25 December 2026.
const NOW: u64 = 1_798_239_600;

fn group(kind: CollectionKind, id: &str, title: &str, detail: &str) -> Collection {
    Collection {
        id: CollectionId {
            kind,
            id: id.into(),
        },
        title: title.into(),
        detail: detail.into(),
        art: None,
    }
}

fn follow(group: Collection) -> Followed {
    Followed {
        group,
        looked: 0,
        known: Vec::new(),
        news: Vec::new(),
    }
}

fn artist() -> Followed {
    follow(group(CollectionKind::Artist, "UCone", "Marble Coast", ""))
}

fn show() -> Followed {
    let kind = CollectionKind::OnlinePlaylist;
    follow(group(kind, "MPSPone", "Slow Harbours", "Radio"))
}

fn albums(ids: &[(&str, &str)]) -> Seen {
    let album = |(id, detail): &(&str, &str)| group(CollectionKind::Album, id, id, detail);
    Seen::Albums(ids.iter().map(album).collect())
}

fn episodes(ids: &[(&str, &str)]) -> Seen {
    let episode = |(id, when): &(&str, &str)| (track(id), Arc::from(*when));
    Seen::Episodes(ids.iter().map(episode).collect())
}

fn track(id: &str) -> Arc<Track> {
    Arc::new(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: id.into(),
        artists: Vec::new(),
        album: None,
        duration: Some(Duration::from_mins(50)),
        art: None,
        explicit: false,
    })
}

fn news(row: &Followed) -> Vec<&str> {
    row.news.iter().map(|news| &*news.id).collect()
}

/// Follows these, with a catalogue that has nobody to ask.
fn follows(rows: Vec<Followed>) -> (Follows, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::new(Config {
        client: Client::new("test"),
        python: "there-is-no-such-program".into(),
        directory: dir.path().into(),
        modules: None,
        renewed: None,
        idle: IDLE,
        site: None,
        sound_site: None,
    });
    let saved = SavedFollows {
        rows,
        heard: Vec::new(),
    };
    let follows = Follows::new(saved, Arc::new(catalog.unwrap()), channel().0);
    (follows, dir)
}

/// Asks for the first that is due, and says for whom.
fn ask(follows: &mut Follows) -> (u64, CollectionId) {
    follows.not_before = Instant::now();
    follows.tend();
    let (number, id, _) = follows.asked.as_ref().unwrap();
    (*number, id.clone())
}

#[test]
fn times_are_read_and_dates_are_not() {
    assert_eq!(ago("5h ago"), Some(5 * 60 * 60));
    assert_eq!(ago("3d ago"), Some(3 * DAY));
    assert_eq!(ago("40m ago"), Some(40 * 60));
    for words in [
        "Dec 12",
        "Mar 6, 2024",
        "",
        " ago",
        "ago",
        "h ago",
        "5 weeks ago",
        "é ago",
    ] {
        assert_eq!(ago(words), None, "{words}");
    }
    assert_eq!(ago("99999999999999999999d ago"), None);
    assert_eq!(ago("18446744073709551615d ago"), None);
}

#[test]
fn what_was_there_before_is_no_news_of_an_artist() {
    let mut row = artist();
    take(
        &mut row,
        &albums(&[("a", "Album • 2026"), ("b", "Single • 2026")]),
        NOW,
    );
    assert_eq!(news(&row), [] as [&str; 0]);

    let next = albums(&[
        ("c", "Single • 2026"),
        ("a", "Album • 2026"),
        ("b", "Single • 2026"),
    ]);
    take(&mut row, &next, NOW + EVERY);
    assert_eq!(news(&row), ["c"]);
    // And it is news once.
    take(&mut row, &next, NOW + 2 * EVERY);
    assert_eq!(news(&row), ["c"]);
}

#[test]
fn an_old_album_that_comes_into_sight_is_no_news() {
    let mut row = artist();
    take(&mut row, &albums(&[("a", "2026")]), NOW);
    let next = albums(&[
        ("old", "Album • 1999"),
        ("late", "Album • 2025"),
        ("bare", "Album"),
    ]);
    take(&mut row, &next, NOW + EVERY);
    assert_eq!(news(&row), ["late", "bare"]);
}

#[test]
fn a_podcast_brings_the_episodes_of_its_last_week() {
    let mut row = show();
    let seen = episodes(&[
        ("a", "5h ago"),
        ("b", "6d ago"),
        ("c", "Dec 12"),
        ("d", "Dec 5"),
    ]);
    take(&mut row, &seen, NOW);
    assert_eq!(news(&row), ["a", "b"]);
    let at: Vec<u64> = row.news.iter().map(|news| news.at).collect();
    assert_eq!(at, [NOW - 5 * 60 * 60, NOW - 6 * DAY]);
    // The card leads to the podcast and is called by the episode.
    let shown = &row.news[0].shown;
    assert_eq!(shown.id, row.group.id);
    assert_eq!((&*shown.title, &*shown.detail), ("a", "Slow Harbours"));
}

#[test]
fn an_episode_that_moved_up_is_no_news() {
    let mut row = show();
    take(&mut row, &episodes(&[("b", "Dec 12"), ("c", "Dec 5")]), NOW);
    // "c" was taken away, so an older one is on the page now. "a" came after weeks without a look.
    let next = episodes(&[("a", "Dec 19"), ("b", "Dec 12"), ("z", "Nov 28")]);
    take(&mut row, &next, NOW + 14 * DAY);
    assert_eq!(news(&row), ["a"]);
}

#[test]
fn news_grows_old() {
    let mut row = show();
    take(&mut row, &episodes(&[("a", "5h ago")]), NOW);
    take(&mut row, &episodes(&[("a", "Dec 25")]), NOW + 29 * DAY);
    assert_eq!(news(&row), ["a"]);
    take(&mut row, &episodes(&[("a", "Dec 25")]), NOW + 31 * DAY);
    assert_eq!(news(&row), [] as [&str; 0]);
}

#[test]
fn nobody_followed_wakes_nothing() {
    let (mut follows, _dir) = follows(Vec::new());
    assert_eq!(follows.wake_at(), None);
    follows.not_before = Instant::now();
    follows.tend();
    assert!(follows.asked.is_none());
}

#[test]
fn a_look_is_due_twice_a_day_and_the_oldest_comes_first() {
    let looked = |id: &str, looked| Followed {
        looked,
        ..follow(group(CollectionKind::Artist, id, id, ""))
    };
    let (follows, _dir) = follows(vec![
        looked("a", NOW - 60),
        looked("b", NOW - 7200),
        // A clock that was wrong once.
        looked("c", NOW + 90 * DAY),
    ]);
    assert_eq!(follows.next(NOW), Some((2, 0)));
    let (mut follows, _dir) = self::follows(vec![looked("a", NOW - 60), looked("b", NOW - 7200)]);
    assert_eq!(follows.next(NOW), Some((1, EVERY - 7200)));
    follows.rows[1].looked = NOW;
    assert_eq!(follows.next(NOW), Some((0, EVERY - 60)));
}

#[test]
fn there_is_an_end_to_whom_one_can_follow() {
    let (mut follows, _dir) = follows(Vec::new());
    for n in 0..MOST {
        let artist = group(CollectionKind::Artist, &format!("UC{n}"), "", "");
        assert!(!follows.follow(artist, true));
    }
    let one_more = group(CollectionKind::Artist, "UCmore", "", "");
    assert!(follows.follow(one_more.clone(), true));
    assert_eq!(follows.rows.len(), MOST);
    let first = follows.rows[0].group.clone();
    // Twice is once.
    assert!(!follows.follow(first.clone(), true));
    assert!(!follows.follow(first, false));
    assert!(!follows.follow(one_more, true));
    assert_eq!(follows.rows.len(), MOST);
}

#[test]
fn an_answer_for_somebody_who_is_followed_no_more_is_dropped() {
    let (mut follows, _dir) = follows(vec![artist(), show()]);
    let (number, id) = ask(&mut follows);
    let artist = follows.rows[0].group.clone();
    assert_eq!(id, artist.id);
    follows.follow(artist, false);
    assert!(!follows.arrived(number, Ok(albums(&[("a", "2026")]))));
    assert_eq!(follows.rows[0].looked, 0);
}

#[test]
fn without_a_network_the_look_is_made_later() {
    let (mut follows, _dir) = follows(vec![artist()]);
    let (number, _) = ask(&mut follows);
    assert_eq!(follows.wake_at(), None, "one question at a time");
    assert!(!follows.arrived(number, Err(Error::Offline)));
    assert_eq!(follows.rows[0].looked, 0, "it is still due");
    let wait = follows.wake_at().map(|at| at - Instant::now());
    let nearly = OFFLINE.saturating_sub(Duration::from_secs(5));
    assert!(wait > Some(nearly), "{wait:?}");
}

#[test]
fn what_was_there_when_the_first_look_failed_is_no_news() {
    let (mut follows, _dir) = follows(vec![artist()]);
    let (number, _) = ask(&mut follows);
    assert!(follows.arrived(number, Err(Error::Unavailable)));
    let row = &mut follows.rows[0];
    let year = (1970 + now() / YEAR).to_string();
    take(row, &albums(&[("a", &year)]), now());
    assert_eq!(news(row), [] as [&str; 0]);
    take(row, &albums(&[("b", &year), ("a", &year)]), now());
    assert_eq!(news(row), ["b"]);
}

#[test]
fn an_episode_that_was_heard_makes_room_for_the_next() {
    let mut row = show();
    let at = now();
    take(&mut row, &episodes(&[("a", "5h ago"), ("b", "3d ago")]), at);
    let (mut follows, _dir) = follows(vec![row]);
    follows.renew(Vec::new());
    assert_eq!(&*follows.view().episodes[0].title, "a");
    assert_eq!(follows.view().episodes.len(), 1);
    // One that was begun is still to be heard.
    follows.renew(vec![(TrackId("a".into()), Duration::from_mins(3))]);
    assert_eq!(&*follows.view().episodes[0].title, "a");
    assert!(follows.heard(&TrackId("a".into())));
    assert!(!follows.heard(&TrackId("a".into())));
    follows.renew(Vec::new());
    assert_eq!(&*follows.view().episodes[0].title, "b");
}

#[test]
fn a_look_takes_the_albums_of_an_artist_and_the_dates_of_a_podcast() {
    let page = Artist {
        summary: artist().group,
        popular: Arc::default(),
        shelves: [
            Shelf {
                title: "Albums".into(),
                items: [group(CollectionKind::Album, "a", "a", "2026")].into(),
            },
            Shelf {
                title: "Fans might also like".into(),
                items: [group(CollectionKind::Artist, "UCtwo", "Two", "")].into(),
            },
        ]
        .into(),
        extra: Arc::default(),
    };
    assert_eq!(Seen::artist(&page), albums(&[("a", "2026")]));
    let list = Playlist {
        summary: show().group,
        editable: false,
        tracks: [track("a"), track("b")].into(),
        more: More::End,
        show: Some(Arc::new(Show {
            about: "".into(),
            notes: ["5h ago", "Dec 5"]
                .map(|when| Note {
                    when: when.into(),
                    text: "".into(),
                })
                .into(),
        })),
    };
    assert_eq!(
        Seen::show(&list),
        episodes(&[("a", "5h ago"), ("b", "Dec 5")])
    );
}

/// Whatever the looks find, in whatever order: nothing is news twice, nothing known is news, and
/// nothing grows without end.
#[test]
fn every_order_of_looks_is_told_once() {
    for seed in 0..300 {
        let mut random = Random::seeded(seed);
        let mut row = artist();
        let mut told: Vec<Arc<str>> = Vec::new();
        for n in 0..12 {
            let now = NOW + n * EVERY;
            // Ids of a small and of a large world, so that some are forgotten again.
            let world = if seed % 2 == 0 { 80 } else { 900 };
            let look: Vec<_> = (0..random.below(60))
                .map(|_| random.below(world).to_string())
                .collect();
            let seen: Vec<_> = look.iter().map(|id| (id.as_str(), "2026")).collect();
            let known = row.known.clone();
            take(&mut row, &albums(&seen), now);
            let mut ids = news(&row);
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), row.news.len(), "{seed}: one is there twice");
            for news in row.news.iter().filter(|news| news.at == now) {
                assert!(n > 0, "{seed}: nothing is new at first");
                assert!(!known.contains(&news.id), "{seed}: {} was known", news.id);
                if world < KNOWN {
                    assert!(!told.contains(&news.id), "{seed}: {} twice", news.id);
                }
                told.push(Arc::clone(&news.id));
            }
            assert!(row.known.len() <= KNOWN && row.news.len() <= NEWS);
            assert!(
                look.iter()
                    .all(|id| row.known.iter().any(|known| **known == **id))
            );
        }
    }
}
