//! Searches: what is asked of the site while words are typed, and what is on the page meanwhile.
//! Questions are counted. The only times are those that a person sets by typing.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use sung_catalog::{Catalog, Error, Part, Ticket};
use sung_model::{More, SearchFilter, SearchResults};

use crate::site::{Ask, Reply, Site, hint, list, more};
use crate::{Answer, PATIENCE, all, begin, modules, open_at, wait};

fn ids(kind: &str, from: usize, to: usize) -> Vec<String> {
    let start = match kind {
        "songs" => "song",
        "albums" => "MPRE",
        "artists" => "UC",
        _ => "VL",
    };
    (from..to)
        .map(|number| format!("{start}{number}"))
        .collect()
}

/// A site that knows every word, and what begins with "mil" best as "miles davis".
fn miles(ask: &Ask) -> Reply {
    let (kind, about) = ask.name.split_once(' ').unwrap_or((&ask.name, ""));
    let artist = Some(("UCbest", "Miles Davis"));
    Reply::Json(match kind {
        "hint" if about.len() >= 3 && "miles davis".starts_with(about) => {
            hint(&["miles davis", "miles away"], artist)
        }
        "hint" => hint(&[], None),
        "best" => "{}".into(),
        "more" => {
            let kind = about.split('-').next().unwrap_or_default();
            more(&ids(kind, 19, 40), None)
        }
        kind => list(kind, &ids(kind, 0, 20), Some(&format!("{kind}-20"))),
    })
}

/// Four lists for these words.
fn four(words: &str) -> Vec<String> {
    let kinds = ["albums", "artists", "playlists", "songs"];
    kinds.map(|kind| format!("{kind} {words}")).to_vec()
}

type Parts = (Ticket, Receiver<Answer<Part<SearchResults>>>);

fn put_in(catalog: &Catalog, words: &str) -> Parts {
    begin(|each| catalog.search(words, SearchFilter::All, None, each))
}

/// The last letter of these words is typed.
fn type_in(catalog: &Catalog, words: &str) -> Parts {
    drop(put_in(catalog, &words[..words.len() - 1]));
    put_in(catalog, words)
}

fn next(parts: &Parts) -> Part<SearchResults> {
    parts.1.recv_timeout(PATIENCE).unwrap().unwrap()
}

/// How much of each kind is there, and whether more is on its way.
fn sizes(found: &SearchResults) -> ([usize; 4], More) {
    let SearchResults {
        tracks,
        albums,
        artists,
        playlists,
        more,
        ..
    } = found;
    let sizes = [tracks.len(), albums.len(), artists.len(), playlists.len()];
    (sizes, *more)
}

#[test]
fn the_best_match_is_there_with_the_letters_and_the_lists_with_the_last_one() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    let parts = type_in(&catalog, "mil");
    let first = next(&parts);
    assert_eq!(&*first.what.top.as_ref().unwrap().title, "Miles Davis");
    assert_eq!(sizes(&first.what), ([0; 4], More::Coming));
    assert!(!first.is_last);
    drop(parts);
    let parts = type_in(&catalog, "mile");
    next(&parts);
    // The likely words are searched for although they are not typed.
    for question in four("miles davis") {
        site.wait_for(&question);
    }
    drop(parts);
    site.take();
    let parts = type_in(&catalog, "Miles  Davis ");
    let mut last = next(&parts);
    while last.what.more == More::Coming {
        last = next(&parts);
    }
    assert_eq!(sizes(&last.what), ([20; 4], More::There));
    // Nothing of it was asked again.
    let seen = site.take();
    assert!(
        seen.iter().all(|name| name == "hint miles davis"),
        "{seen:?}"
    );
}

/// The site counts what one computer asks and refuses it if that is too much. The helper asked nine
/// questions for each search: two for each kind and one for the best match.
#[test]
fn a_typed_search_costs_a_question_a_letter_and_eight() {
    let odd = |ask: &Ask| {
        let (kind, about) = ask.name.split_once(' ').unwrap_or((&ask.name, ""));
        match kind {
            // The letters could become something else with each of them.
            "hint" if about.starts_with('x') => {
                let likely = format!("{about}{}", about.len());
                Reply::Json(hint(&[likely.as_str()], Some(("UCbest", "Best"))))
            }
            _ => miles(ask),
        }
    };
    for (words, letters) in [("miles davis", 10), ("xylophones", 10)] {
        let dir = tempfile::tempdir().unwrap();
        let site = Site::new(odd);
        let catalog = open_at(&site, dir.path(), None);
        let mut parts = put_in(&catalog, &words[..1]);
        for end in 1..=words.len() {
            parts = put_in(&catalog, &words[..end]);
            // Everybody sees what the letter brings before the next one, as when it is typed slowly.
            site.wait_for(&format!("hint {}", words[..end].trim_end()));
            if end > 2 {
                next(&parts);
            }
        }
        while !next(&parts).is_last {}
        let seen = site.seen();
        let hints = seen.iter().filter(|name| name.starts_with("hint")).count();
        assert_eq!(hints, letters, "{seen:?}");
        let lists = seen.len() - hints;
        // Two steps of four kinds. Where nothing said what is best while the words were short,
        // that is asked as well.
        assert!(lists <= 9, "{lists}: {seen:?}");
    }
}

#[test]
fn letters_that_come_at_once_are_one_question() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    let begun = Instant::now();
    for letters in ["m", "mi", "mil", "mile", "miles"] {
        drop(type_in(&catalog, letters));
    }
    let is_at_once = begun.elapsed() < Duration::from_millis(30);
    let parts = type_in(&catalog, "miles davis");
    next(&parts);
    let hints = site
        .seen()
        .into_iter()
        .filter(|name| name.starts_with("hint"));
    let hints: Vec<_> = hints.collect();
    assert!(!is_at_once || hints == ["hint miles davis"], "{hints:?}");
}

/// Questions bring more questions, and the end comes between any two of them.
#[test]
fn a_search_that_is_ended_anywhere_leaves_no_connection_open() {
    for _ in 0..30 {
        let dir = tempfile::tempdir().unwrap();
        let site = Site::new(miles);
        let catalog = open_at(&site, dir.path(), None);
        for letters in ["m", "mi", "mil", "mile", "miles"] {
            drop(type_in(&catalog, letters));
        }
        next(&type_in(&catalog, "miles davis"));
        drop(catalog);
        site.wait_until_left();
    }
}

#[test]
fn words_that_nobody_expects_are_searched_for_after_a_pause() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    let begun = Instant::now();
    let parts = type_in(&catalog, "xyz");
    site.wait_for("songs xyz");
    assert!(begun.elapsed() >= Duration::from_millis(200));
    drop(parts);
    site.take();
    // One that is typed over within the pause is never searched for.
    drop({
        let parts = type_in(&catalog, "abc");
        site.wait_for("hint abc");
        parts
    });
    let parts = type_in(&catalog, "abcd");
    site.wait_for("songs abcd");
    drop(parts);
    let seen = site.take();
    assert!(!seen.contains(&"songs abc".to_owned()), "{seen:?}");
}

/// Pasted, or one of the searches from before.
#[test]
fn words_that_are_put_in_are_searched_for_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    // Nothing is known of what they may become, and nobody waits for that.
    site.hold("hint so what");
    let parts = put_in(&catalog, "so what");
    for question in four("so what") {
        site.wait_for(&question);
    }
    // Only the letters may still say what the best match is, and they do not.
    assert!(!site.seen().contains(&"best so what".to_owned()));
    site.let_go("hint so what");
    site.wait_for("best so what");
    assert_eq!(sizes(&next(&parts).what).0[0], 20);
}

#[test]
fn a_page_fills_in_its_own_order_and_then_gets_longer() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    for name in four("miles davis") {
        site.hold(&name);
    }
    let catalog = open_at(&site, dir.path(), None);
    let parts = type_in(&catalog, "miles davis");
    assert_eq!(sizes(&next(&parts).what).0, [0; 4]);
    // Albums stand under songs, so they wait for them.
    site.let_go("albums miles davis");
    assert!(parts.1.recv_timeout(Duration::from_millis(50)).is_err());
    site.let_go("songs miles davis");
    let mut there = next(&parts);
    if sizes(&there.what).0 == [20, 0, 0, 0] {
        there = next(&parts);
    }
    assert_eq!(sizes(&there.what), ([20, 20, 0, 0], More::Coming));
    site.let_go("artists miles davis");
    assert_eq!(sizes(&next(&parts).what), ([20, 20, 20, 0], More::Coming));
    site.let_go("playlists miles davis");
    let whole = next(&parts);
    assert_eq!(sizes(&whole.what), ([20; 4], More::There));
    // Later the rest comes, without the row that both steps have.
    let mut last = next(&parts);
    while !last.is_last {
        last = next(&parts);
    }
    assert_eq!(sizes(&last.what), ([40; 4], More::End));
    assert_eq!(last.what.tracks[..20], whole.what.tracks[..]);
}

#[test]
fn a_search_shares_its_answers_with_the_page_of_one_kind() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    all(|each| catalog.search("miles davis", SearchFilter::All, None, each));
    site.take();
    let songs = |after: Option<&str>| {
        wait(|done| catalog.search("miles davis", SearchFilter::Songs, after, done)).unwrap()
    };
    let first = songs(None);
    assert_eq!(sizes(&first.what), ([20, 0, 0, 0], More::There));
    let rest = songs(first.next.as_deref());
    assert_eq!((rest.what.tracks.len(), rest.next), (21, None));
    assert_eq!(site.take(), [""; 0]);
}

/// What was asked in the last minutes costs nothing, and there is an end to how much that is.
#[test]
fn only_the_latest_answers_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    let look = |number: usize| {
        let words = format!("words {number}");
        wait(|done| catalog.search(&words, SearchFilter::Songs, None, done)).unwrap();
    };
    (0..80).for_each(look);
    site.take();
    (10..80).for_each(look);
    assert_eq!(site.take(), [""; 0]);
    look(0);
    assert_eq!(site.take(), ["songs words 0"]);
}

#[test]
fn the_same_question_is_asked_once_and_ends_with_the_last_who_wants_it() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    site.hold("songs miles");
    let ask = || begin(|each| catalog.search("miles", SearchFilter::Songs, None, each));
    let (first, second) = (ask(), ask());
    site.wait_for("songs miles");
    drop(first.0);
    site.let_go("songs miles");
    assert_eq!(sizes(&next(&second).what).0, [20, 0, 0, 0]);
    assert!(first.1.recv().is_err());
    assert_eq!(site.take(), ["songs miles"]);
}

#[test]
fn connections_are_kept_and_a_closed_one_costs_no_answer() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    let look = |number: usize| {
        let words = format!("words {number}");
        let parts = type_in(&catalog, &words);
        while next(&parts).what.more == More::Coming {}
    };
    for number in 0..10 {
        look(number);
    }
    let opened = site.connections();
    // Six for the questions of a search and the letter after it.
    assert!(opened <= 8, "{opened}");
    site.hang_up();
    look(10);
}

/// What the site thinks is meant, what was typed among it.
const MEANT: [&str; 10] = [
    "words",
    "Words",
    "words of love",
    "words fail",
    "words on a wire",
    "wordsmith",
    "words and wine",
    "words for snow",
    "words for rain",
    "words for wind",
];

/// What may be meant is there with the letters, also where the site knows no best match, and says
/// nothing that is typed already.
#[test]
fn likely_words_are_there_before_anything_is_found() {
    let odd = |ask: &Ask| match &*ask.name {
        "hint words" => Reply::Json(hint(&MEANT, None)),
        _ => miles(ask),
    };
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(odd);
    let catalog = open_at(&site, dir.path(), None);
    let parts = type_in(&catalog, "words");
    let first = next(&parts).what;
    assert!(first.is_awaited());
    let offered: Vec<&str> = first.words.iter().map(|words| &**words).collect();
    assert_eq!(
        offered,
        MEANT[2..8],
        "not what was typed, and no more than six"
    );
    let mut last = first.clone();
    while last.more == More::Coming {
        last = next(&parts).what;
    }
    assert!(!last.is_awaited());
    assert_eq!(last.words, first.words, "they stay");
}

/// The first letter finds the way open, and asks for no more of it.
#[test]
fn the_connections_are_open_before_the_first_letter() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let catalog = open_at(&site, dir.path(), None);
    // A connection whose greeting is answered already is there for the next one to use.
    site.hold("greet");
    catalog.expect_search();
    catalog.expect_search();
    let begun = Instant::now();
    while site.connections() < 6 {
        assert!(begun.elapsed() < PATIENCE, "{} came", site.connections());
        std::thread::park_timeout(Duration::from_millis(5));
    }
    site.let_go("greet");
    assert_eq!(site.take(), [""; 0], "nothing is asked yet");
    let parts = type_in(&catalog, "miles");
    while next(&parts).what.more == More::Coming {}
    assert!(site.connections() <= 8, "{}", site.connections());
}

#[test]
fn an_answer_that_is_not_understood_is_asked_of_the_helper() {
    let odd = |ask: &Ask| match &*ask.name {
        "artists miles" | "albums odd" | "browse MPREodd" => {
            Reply::Json(r#"{"contents":{"new":[]}}"#.into())
        }
        "browse VLPLcut" => Reply::Json("{".into()),
        "browse FEmusic_home" => Reply::Status(400),
        _ => miles(ask),
    };
    let (dir, site) = (tempfile::tempdir().unwrap(), Site::new(odd));
    let catalog = open_at(&site, dir.path(), Some(modules()));
    // The helper's catalogue is a small invented one.
    let parts = all(|each| catalog.search("miles", SearchFilter::All, None, each));
    assert_eq!(&*parts.last().unwrap().what.tracks[0].title, "So What");
    let home = wait(|done| catalog.home(done)).unwrap();
    assert_ne!(home, []);
    // Without a helper it is this program that is too old.
    let catalog = open_at(&site, dir.path(), None);
    let old = Error::Old("Sung".to_owned());
    let album = wait(|done| catalog.album("MPREodd", done));
    assert_eq!(album.unwrap_err(), old);
    let list = wait(|done| catalog.playlist("PLcut", None, done));
    assert_eq!(list.unwrap_err(), old);
    let found = wait(|done| catalog.search("odd", SearchFilter::Albums, None, done));
    assert_eq!(found.unwrap_err(), old);
}

#[test]
fn a_no_is_said_and_not_asked_again() {
    let (dir, site) = (
        tempfile::tempdir().unwrap(),
        Site::new(|_| Reply::Status(429)),
    );
    let catalog = open_at(&site, dir.path(), Some(modules()));
    let album = wait(|done| catalog.album("MPREx", done));
    assert_eq!(album.unwrap_err(), Error::Busy);
    let songs = wait(|done| catalog.search("miles", SearchFilter::Songs, None, done));
    assert_eq!(songs.unwrap_err(), Error::Busy);
    assert_eq!(site.take(), ["browse MPREx", "songs miles"]);
    let found = wait(|done| catalog.search("miles", SearchFilter::All, None, done));
    assert_eq!(found.unwrap_err(), Error::Busy);
}

#[test]
fn without_a_connection_that_is_said() {
    let (dir, site) = (tempfile::tempdir().unwrap(), Site::new(|_| Reply::Cut));
    let catalog = open_at(&site, dir.path(), Some(modules()));
    let found = wait(|done| catalog.search("miles", SearchFilter::All, None, done));
    assert_eq!(found.unwrap_err(), Error::Offline);
    let album = wait(|done| catalog.album("MPREx", done));
    assert_eq!(album.unwrap_err(), Error::Offline);
    // Once more at most: a connection may have been closed in that moment.
    let asked = site.take();
    let album = asked.iter().filter(|name| *name == "browse MPREx");
    assert_eq!(album.count(), 2);
}

#[test]
fn the_visitor_the_site_makes_of_us_is_said_again() {
    let visitors = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
    let heard = std::sync::Arc::clone(&visitors);
    let site = Site::new(move |ask| {
        heard.lock().push(ask.visitor.clone());
        let Reply::Json(answer) = miles(ask) else {
            return Reply::Cut;
        };
        let context = r#"{"responseContext":{"visitorData":"number one"},"#;
        Reply::Json(answer.replacen('{', context, 1))
    });
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    for words in ["one", "two"] {
        wait(|done| catalog.search(words, SearchFilter::Songs, None, done)).unwrap();
    }
    assert_eq!(*visitors.lock(), [None, Some("number one".to_owned())]);
}

/// Threads and memory after many searches are those after a few, and dropping the catalogue in
/// the middle of one ends it.
#[test]
fn soak_searches_leave_nothing_behind() {
    if !sung_testkit::alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let site = Site::new(miles);
    let round = |number: usize| {
        let catalog = open_at(&site, dir.path(), None);
        for word in 0..30 {
            // Typed over at once, given up in the middle, and looked at.
            drop(type_in(&catalog, &format!("over {number} {word}")));
        }
        let parts = type_in(&catalog, &format!("half {number}"));
        next(&parts);
        drop(parts);
        wait(|done| catalog.search("miles", SearchFilter::Songs, None, done)).unwrap();
        // Dropped before its ticket, while the page is being filled.
        let late = type_in(&catalog, &format!("late {number}"));
        drop(catalog);
        drop(late);
        site.hang_up();
        site.take();
    };
    for number in 0..5 {
        round(number);
    }
    let before = crate::soak::settled();
    for number in 5..25 {
        round(number);
    }
    let after = crate::soak::settled();
    // A connection of the stand-in may still be ending.
    assert!(after.threads <= before.threads + 1, "{before:?} {after:?}");
}
