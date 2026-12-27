//! Lists that fill themselves: by rules, and the mixes.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sung_model::{Edit, PageBody, Rules, SmartOrder, Source, Tags, Track, TrackId, Unheard};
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

/// The songs of a list that fills itself with these rules.
fn filled(
    store: &Store,
    inbox: &std::sync::mpsc::Receiver<sung_store::Event>,
    rules: Rules,
) -> Vec<String> {
    let lists = |library: &sung_model::Library| library.smart.first().map(|smart| smart.id.clone());
    store.edit(Edit::SaveSmart {
        id: None,
        title: "Now".into(),
        rules,
    });
    let library = next_library(inbox);
    let id = lists(&library).unwrap();
    let Some(PageBody::Playlist(page)) = store.collection(&id).unwrap() else {
        panic!("no page");
    };
    // What the tile says is what is in it.
    let list = library.playlists.iter().find(|list| list.id == id).unwrap();
    assert_eq!(page.summary, *list);
    store.edit(Edit::DeletePlaylist(id));
    next_library(inbox);
    page.tracks
        .iter()
        .map(|song| song.id.0.to_string())
        .collect()
}

/// A few songs: what was played how often, stars, and genres.
fn some(store: &Store, inbox: &std::sync::mpsc::Receiver<sung_store::Event>) {
    let all: Vec<_> = ["a", "b", "c", "d", "e", "f"]
        .into_iter()
        .map(|id| song(id, id, if id < "d" { "Ann" } else { "Zoe" }, None))
        .collect();
    let genres = [
        ("a", "Free Jazz", 1960),
        ("b", "Jazz", 1999),
        ("c", "Dub", 1980),
    ];
    store.keep_tags(
        genres
            .map(|(id, genre, year)| {
                let tags = Tags {
                    genre: Some(genre.into()),
                    year: Some(year),
                    ..Tags::default()
                };
                (TrackId(id.into()), tags)
            })
            .into(),
    );
    store.edit(Edit::CreatePlaylist {
        title: "All".into(),
        tracks: all.clone(),
    });
    for (first, (song, plays)) in (1..).zip(all.iter().zip([0, 5, 1, 3, 0, 2])) {
        for day in 0..plays {
            play(store, song, 10 * day + first);
        }
    }
    for (song, stars) in all.iter().zip([5, 0, 3, 4, 1, 0]) {
        store.edit(Edit::Rate(Arc::clone(song), stars));
    }
    // The second and the fifth.
    let liked = all.iter().skip(1).step_by(3).cloned().collect();
    store.edit(Edit::LikeAll(liked, true));
    while next_library(inbox).liked.len() < 2 {}
}

#[test]
fn a_list_asks_for_plays_stars_genre_and_age_and_has_an_order_and_an_end() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    some(&store, &inbox);
    let any = Rules::default;
    for (rules, wanted) in [
        (
            Rules {
                genre: "jazz".into(),
                ..any()
            },
            "ab",
        ),
        (
            Rules {
                plays_least: Some(2),
                ..any()
            },
            "bdf",
        ),
        (
            Rules {
                plays_most: Some(1),
                ..any()
            },
            "ace",
        ),
        (
            Rules {
                plays_least: Some(1),
                plays_most: Some(3),
                ..any()
            },
            "cdf",
        ),
        // The second bound is below the first, so it does not count.
        (
            Rules {
                plays_least: Some(3),
                plays_most: Some(1),
                ..any()
            },
            "bd",
        ),
        (
            Rules {
                stars: Some(4),
                ..any()
            },
            "ad",
        ),
        (
            Rules {
                added: Some(7),
                ..any()
            },
            "abcdef",
        ),
        (
            Rules {
                any: true,
                stars: Some(5),
                genre: "dub".into(),
                ..any()
            },
            "ac",
        ),
        // Without a rule every one is as good as all.
        (Rules { any: true, ..any() }, "abcdef"),
        (
            Rules {
                any: true,
                liked: true,
                artist: "zoe".into(),
                ..any()
            },
            "bdef",
        ),
        (
            Rules {
                most: Some(2),
                ..any()
            },
            "ab",
        ),
        (
            Rules {
                order: SmartOrder::MostPlayed,
                most: Some(3),
                ..any()
            },
            "bdf",
        ),
        (
            Rules {
                order: SmartOrder::Stars,
                ..any()
            },
            "adcebf",
        ),
        (
            Rules {
                order: SmartOrder::LastHeard,
                ..any()
            },
            "bcdfae",
        ),
        (
            Rules {
                order: SmartOrder::LongestUnheard,
                ..any()
            },
            "aefdcb",
        ),
        (
            Rules {
                order: SmartOrder::Newest,
                ..any()
            },
            "bcadef",
        ),
    ] {
        let said = format!("{rules:?}");
        // Heard for the last time 2, 3, 4 and 6 days ago: b, c, d and f.
        let found = filled(&store, &inbox, rules).concat();
        assert_eq!(found, wanted, "{said}");
    }
}

/// All rules together find what each of them finds, and any of them what one of them finds.
#[test]
fn rules_together_are_what_each_is_alone() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    some(&store, &inbox);
    let singles: Vec<fn(&mut Rules)> = vec![
        |rules| rules.liked = true,
        |rules| rules.genre = "jazz".into(),
        |rules| rules.stars = Some(3),
        |rules| rules.plays_least = Some(2),
        |rules| rules.artist = "ann".into(),
        |rules| rules.unheard = Unheard::Days(3),
        |rules| rules.from_year = Some(1970),
        |rules| rules.source = Some(Source::YouTube),
        |rules| rules.title = "a".into(),
    ];
    let alone: Vec<Vec<String>> = singles
        .iter()
        .map(|set| {
            let mut rules = Rules::default();
            set(&mut rules);
            filled(&store, &inbox, rules)
        })
        .collect();
    let mut seed = 21_u64;
    for _ in 0..25 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let which: Vec<usize> = (0..singles.len())
            .filter(|n| (seed >> (40 + n)) & 1 == 1)
            .collect();
        if which.is_empty() {
            continue;
        }
        for any in [false, true] {
            let mut rules = Rules {
                any,
                ..Rules::default()
            };
            for n in &which {
                singles[*n](&mut rules);
            }
            let found = filled(&store, &inbox, rules);
            let holds = |id: &str| {
                let mut each = which.iter().map(|n| alone[*n].iter().any(|one| one == id));
                if any {
                    each.any(|holds| holds)
                } else {
                    each.all(|holds| holds)
                }
            };
            let wanted: Vec<_> = ["a", "b", "c", "d", "e", "f"]
                .into_iter()
                .filter(|id| holds(id))
                .collect();
            assert_eq!(found, wanted, "{which:?} {any}");
        }
    }
}

/// A list is another one as soon as what it asks for is.
#[test]
fn a_list_follows_plays_and_stars() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    some(&store, &inbox);
    for (title, rules) in [
        (
            "Stars",
            Rules {
                stars: Some(4),
                ..Rules::default()
            },
        ),
        (
            "Plays",
            Rules {
                plays_least: Some(3),
                ..Rules::default()
            },
        ),
    ] {
        store.edit(Edit::SaveSmart {
            id: None,
            title: title.into(),
            rules,
        });
        next_library(&inbox);
    }
    let detail = |library: &sung_model::Library, title: &str| {
        let list = library.playlists.iter().find(|list| *list.title == *title);
        list.unwrap().detail.to_string()
    };
    let f = song("f", "f", "Zoe", None);
    store.edit(Edit::Rate(f.clone(), 5));
    let library = next_library(&inbox);
    assert_eq!(detail(&library, "Stars"), "3 songs");
    assert_eq!(library.stars.get(&f.id), Some(&5));
    play(&store, &f, 0);
    assert_eq!(detail(&next_library(&inbox), "Plays"), "3 songs");
    store.edit(Edit::Rate(f.clone(), 0));
    let library = next_library(&inbox);
    assert_eq!(detail(&library, "Stars"), "2 songs");
    assert_eq!(library.stars.get(&f.id), None);
}

/// Another mixture each day, but not each time somebody looks.
#[test]
fn by_chance_is_the_same_all_day() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let tracks: Vec<_> = (0..40)
        .map(|n| song(&format!("s{n:02}"), &format!("{n:02}"), "Ann", None))
        .collect();
    store.edit(Edit::CreatePlaylist {
        title: "All".into(),
        tracks,
    });
    next_library(&inbox);
    let rules = Rules {
        order: SmartOrder::Chance,
        most: Some(20),
        ..Rules::default()
    };
    let first = filled(&store, &inbox, rules.clone());
    assert_eq!(first.len(), 20);
    assert!(!first.is_sorted());
    assert_eq!(filled(&store, &inbox, rules), first);
}

/// Rules that were written before there were so many mean what they did.
#[test]
fn rules_from_before_stay_as_they_are() {
    let text = r#"{"title":"rain","artist":"","album":"","source":null,"from_year":1990,
        "to_year":null,"shortest":null,"longest":240,"liked":true,"unheard":{"Days":30}}"#;
    let rules: Rules = serde_json::from_str(text).unwrap();
    let wanted = Rules {
        title: "rain".into(),
        from_year: Some(1990),
        longest: Some(240),
        liked: true,
        unheard: Unheard::Days(30),
        ..Rules::default()
    };
    assert_eq!(rules, wanted);
}
