//! Lists that fill themselves: by rules, and the mixes.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sung_model::{Edit, PageBody, Rules, Source, Tags, Track, TrackId, Unheard};
use sung_store::{Play, Store};

use crate::{next_library, open, song, titles};

const DAY: u64 = 86_400;

fn play(store: &Store, track: &Arc<Track>, days_ago: u64) {
    store.played(Play {
        track: Arc::clone(track),
        at: SystemTime::now() - Duration::from_secs(days_ago * DAY),
        listened: Duration::from_secs(100),
        finished: true,
    });
}

fn lasting(track: &Arc<Track>, seconds: Option<u64>) -> Arc<Track> {
    Arc::new(Track {
        duration: seconds.map(Duration::from_secs),
        ..(**track).clone()
    })
}

#[test]
fn every_rule_has_to_hold() {
    let home = tempfile::tempdir().unwrap();
    let (store, ..) = open(home.path());
    let night = song("night", "Café del Mar, Night", "Björk", Some("Sea"));
    let day = lasting(&song("day", "A day", "Ann", Some("Sea")), Some(240));
    let long = lasting(&song("long", "Long night", "Ann", None), Some(900));
    let unknown = lasting(&song("unknown", "Unknown", "Zoe", None), None);
    let local = Arc::new(Track {
        source: Source::Local,
        ..(*song("local", "File", "Ann", None)).clone()
    });
    // Not of the library: only heard.
    let foreign = song("foreign", "Night of others", "Ann", None);
    let all = [&night, &day, &long, &unknown, &local].map(Arc::clone);
    store.edit(Edit::CreatePlaylist {
        title: "All".into(),
        tracks: all.to_vec(),
    });
    store.edit(Edit::LikeAll(vec![day.clone(), long], true));
    play(&store, &night, 3);
    play(&store, &day, 40);
    play(&store, &day, 400);
    play(&store, &foreign, 1);
    let out = |year| Tags {
        year: Some(year),
        ..Tags::default()
    };
    store.keep_tags(vec![
        (TrackId("night".into()), out(1998)),
        (TrackId("day".into()), out(2004)),
    ]);
    let any = Rules::default;
    let cases = [
        (
            any(),
            vec![
                "A day",
                "Café del Mar, Night",
                "File",
                "Long night",
                "Unknown",
            ],
        ),
        (
            Rules {
                title: "NIGHT cafe".into(),
                ..any()
            },
            vec!["Café del Mar, Night"],
        ),
        (
            Rules {
                artist: "bjork".into(),
                ..any()
            },
            vec!["Café del Mar, Night"],
        ),
        (
            Rules {
                album: "sea".into(),
                ..any()
            },
            vec!["A day", "Café del Mar, Night"],
        ),
        (
            Rules {
                source: Some(Source::Local),
                ..any()
            },
            vec!["File"],
        ),
        (
            Rules {
                from_year: Some(1998),
                ..any()
            },
            vec!["A day", "Café del Mar, Night"],
        ),
        (
            Rules {
                from_year: Some(1999),
                to_year: Some(2004),
                ..any()
            },
            vec!["A day"],
        ),
        (
            Rules {
                to_year: Some(2003),
                ..any()
            },
            vec!["Café del Mar, Night"],
        ),
        // The second bound is before the first, so it does not count.
        (
            Rules {
                from_year: Some(2000),
                to_year: Some(1990),
                ..any()
            },
            vec!["A day"],
        ),
        (
            Rules {
                shortest: Some(240),
                ..any()
            },
            vec!["A day", "Long night"],
        ),
        (
            Rules {
                longest: Some(240),
                ..any()
            },
            vec!["A day", "Café del Mar, Night", "File"],
        ),
        (
            Rules {
                shortest: Some(300),
                longest: Some(100),
                ..any()
            },
            vec!["Long night"],
        ),
        (
            Rules {
                liked: true,
                ..any()
            },
            vec!["A day", "Long night"],
        ),
        (
            Rules {
                unheard: Unheard::Never,
                ..any()
            },
            vec!["File", "Long night", "Unknown"],
        ),
        (
            Rules {
                unheard: Unheard::Days(30),
                ..any()
            },
            vec!["A day", "File", "Long night", "Unknown"],
        ),
        (
            Rules {
                unheard: Unheard::Days(90),
                liked: true,
                ..any()
            },
            vec!["Long night"],
        ),
    ];
    for (n, (rules, _)) in cases.iter().enumerate() {
        store.edit(Edit::SaveSmart {
            id: None,
            title: format!("{n}").into(),
            rules: rules.clone(),
        });
    }
    drop(store);
    let (store, saved, _) = open(home.path());
    for (n, (rules, wanted)) in cases.iter().enumerate() {
        let mut lists = saved.library.playlists.iter();
        let list = lists.find(|list| *list.title == n.to_string()).unwrap();
        let Some(PageBody::Playlist(page)) = store.collection(&list.id).unwrap() else {
            panic!("{rules:?}");
        };
        assert_eq!(titles(&page.tracks), *wanted, "{rules:?}");
        assert_eq!(page.summary, *list);
        assert!(!page.editable);
    }
}

#[test]
fn mixes_are_of_what_was_liked_forgotten_or_never_heard() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, inbox) = open(home.path());
    assert!(saved.library.mixes.is_empty());
    let songs: Vec<_> = (0..60)
        .map(|n| song(&format!("s{n}"), &format!("{n}"), "Ann", None))
        .collect();
    store.edit(Edit::LikeAll(songs.clone(), true));
    let library = next_library(&inbox);
    let about = |library: &sung_model::Library| -> Vec<(String, String)> {
        let mixes = library.mixes.iter();
        mixes
            .map(|mix| (mix.title.to_string(), mix.detail.to_string()))
            .collect()
    };
    let named = |title: &str, songs: &str| (title.to_owned(), songs.to_owned());
    assert_eq!(
        about(&library),
        [
            named("Recently liked", "50 songs"),
            named("Not played yet", "50 songs")
        ]
    );
    for (n, song) in songs.iter().enumerate().skip(2) {
        // Songs 2 to 11 were heard long ago, the last of them longest ago.
        play(&store, song, if n < 12 { 30 + n as u64 } else { 29 });
    }
    drop(store);
    let (store, saved, _) = open(home.path());
    assert_eq!(
        about(&saved.library),
        [
            named("Recently liked", "50 songs"),
            named("Rediscover", "10 songs"),
            named("Not played yet", "2 songs")
        ]
    );
    let page = |n: usize| {
        let mix = &saved.library.mixes[n];
        assert!(mix.id.is_mix());
        let Some(PageBody::Playlist(page)) = store.collection(&mix.id).unwrap() else {
            panic!();
        };
        page.tracks
    };
    assert_eq!(titles(&page(0))[..3], ["0", "1", "2"]);
    assert_eq!(titles(&page(1))[..3], ["11", "10", "9"]);
    assert_eq!(titles(&page(2)), ["0", "1"]);
}
