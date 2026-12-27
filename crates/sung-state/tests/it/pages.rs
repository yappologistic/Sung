//! Pages and lyrics.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use sung_model::{
    Command, Loadable, LyricsSource, PageBody, PageRequest, Problem, SearchFilter, Setting, Shelf,
    Snapshot, StartPage,
};
use sung_store::{Dirs, SavedHome, Store};

use crate::rig::{PATIENCE, Rig, album, queued, texts};
use crate::server::{GREETED, greetings};

fn search(query: &str) -> PageRequest {
    PageRequest::Search {
        query: query.into(),
        filter: SearchFilter::Songs,
    }
}

fn is_ready(now: &Snapshot, request: &PageRequest) -> bool {
    matches!(now.page(request), Some(Loadable::Ready(_)))
}

fn home_title(now: &Snapshot) -> String {
    match now.page(&PageRequest::Home) {
        Some(Loadable::Ready(PageBody::Home(shelves))) => shelves[0].title.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_closed_page_comes_back_at_once() {
    let mut rig = Rig::new();
    rig.send(Command::Open(PageRequest::Home));
    let now = rig.until(|now| is_ready(now, &PageRequest::Home));
    assert_eq!(home_title(&now), "Home 1");
    rig.send(Command::Close(PageRequest::Home));
    rig.until(|now| now.pages.is_empty());
    rig.send(Command::Open(PageRequest::Home));
    let now = rig.until(|now| !now.pages.is_empty());
    assert_eq!(home_title(&now), "Home 1");
    // Twelve other pages later it has to be fetched.
    for number in 0..13 {
        let request = PageRequest::Collection(album(&format!("MPREb_{number}")));
        rig.send(Command::Open(request.clone()));
        rig.until(|now| is_ready(now, &request));
        rig.send(Command::Close(request));
        if number == 0 {
            rig.send(Command::Close(PageRequest::Home));
        }
    }
    rig.send(Command::Open(PageRequest::Home));
    let now = rig.until(|now| is_ready(now, &PageRequest::Home));
    assert_eq!(home_title(&now), "Home 2");
}

#[test]
fn home_as_it_was_is_there_from_the_first_moment() {
    let mut rig = Rig::new();
    rig.send(Command::Open(PageRequest::Home));
    rig.until(|now| is_ready(now, &PageRequest::Home));
    let hold = rig.home.join("modules/hold-home");
    fs::write(&hold, "").unwrap();
    // Before anybody has asked for anything, and before anybody has answered.
    rig.open_with(|_| {});
    assert_eq!(home_title(&rig.now()), "Home 1");
    // It is fetched behind that, also when it is not old by the clock.
    let calls = rig.home.join("modules/homes");
    let before = fs::read(&calls).unwrap().len();
    rig.send(Command::Open(PageRequest::Home));
    let begin = Instant::now();
    while fs::read(&calls).unwrap().len() == before {
        assert!(begin.elapsed() < PATIENCE);
        assert_eq!(home_title(&rig.now()), "Home 1");
        rig.pass(Duration::from_millis(5));
    }
    // Something else is kept only if somebody may know.
    rig.send(Command::Private(true));
    fs::write(rig.home.join("modules/name-home"), "Other").unwrap();
    fs::remove_file(&hold).unwrap();
    rig.until(|now| home_title(now) == "Other");
    // Whoever begins elsewhere finds it as fast.
    rig.send(Command::Set(Setting::Start(StartPage::Liked)));
    rig.close();
    fs::write(&hold, "").unwrap();
    rig.open();
    assert!(rig.now().pages.is_empty());
    rig.send(Command::Open(PageRequest::Home));
    let now = rig.until(|now| !now.pages.is_empty());
    assert_eq!(home_title(&now), "Home 1");
}

#[test]
fn a_home_without_anything_on_it_does_not_take_the_place_of_one_with() {
    let mut rig = Rig::new();
    rig.send(Command::Open(PageRequest::Home));
    rig.until(|now| is_ready(now, &PageRequest::Home));
    fs::write(rig.home.join("modules/name-home"), "").unwrap();
    rig.open_with(|_| {});
    let calls = rig.home.join("modules/homes");
    let before = fs::read(&calls).unwrap().len();
    rig.send(Command::Open(PageRequest::Home));
    let begin = Instant::now();
    while fs::read(&calls).unwrap().len() == before {
        assert!(begin.elapsed() < PATIENCE);
        rig.pass(Duration::from_millis(5));
    }
    // What is asked for after it comes after it.
    let after = search("tone-1");
    rig.send(Command::Open(after.clone()));
    rig.until(|now| is_ready(now, &after));
    rig.pass(Duration::from_millis(100));
    assert_eq!(home_title(&rig.now()), "Home 1");
}

#[test]
fn a_home_with_much_less_on_it_is_filled_up_with_what_was_there() {
    let titles = |now: &Snapshot| match now.page(&PageRequest::Home) {
        Some(Loadable::Ready(PageBody::Home(shelves))) => {
            let titles = shelves.iter().map(|shelf| shelf.title.to_string());
            titles.collect::<Vec<_>>().join(" ")
        }
        _ => String::new(),
    };
    let mut rig = Rig::new();
    let name = rig.home.join("modules/name-home");
    // What the site sends, and what is shown then and at the next start.
    for (sent, shown) in [
        ("A\nB\nC\nD\nE", "A B C D E"),
        // Half of it is no accident.
        ("C\nB\nA", "C B A"),
        ("F\nB\nA\nE\nD", "F B A E D"),
        // One shelf is. What it says is right, and no more than was there is kept.
        ("G", "G F B A E"),
        ("A", "A G F B E"),
        ("H\nI\nJ\nK\nL\nM\nN", "H I J K L M N"),
    ] {
        fs::write(&name, sent).unwrap();
        rig.open_with(|_| {});
        rig.send(Command::Open(PageRequest::Home));
        rig.until(|now| titles(now) == shown);
        rig.close();
        let hold = rig.home.join("modules/hold-home");
        fs::write(&hold, "").unwrap();
        rig.open();
        assert_eq!(titles(&rig.now()), shown);
        rig.close();
        fs::remove_file(&hold).unwrap();
    }
}

#[test]
fn a_home_that_is_filled_up_keeps_its_age() {
    let day = 24 * 60 * 60;
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut rig = Rig::new();
    rig.close();
    let dirs = Dirs {
        config: rig.paths().config,
        data: rig.paths().data,
        old: None,
    };
    let shelves = ["A", "B", "C"].map(|title| Shelf {
        title: title.into(),
        items: Arc::default(),
    });
    let kept = SavedHome {
        at: now - 13 * day,
        shelves: shelves.into(),
    };
    let (store, _) = Store::open(&dirs, |_| {}).unwrap();
    store.save_home(&kept);
    drop(store);
    rig.open();
    rig.send(Command::Open(PageRequest::Home));
    rig.until(|now| home_title(now) == "Home 1");
    rig.close();
    let (_store, saved) = Store::open(&dirs, |_| {}).unwrap();
    let after = saved.home.unwrap();
    assert_eq!(after.shelves.len(), 3);
    assert_eq!(after.at, kept.at);
}

#[test]
fn a_home_that_is_too_old_or_makes_no_sense_is_not_shown() {
    let shelf = Shelf {
        title: "Kept".into(),
        items: Arc::default(),
    };
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let day = 24 * 60 * 60;
    // The last one is out of a damaged file.
    for (at, is_shown) in [
        (now - 13 * day, true),
        (now - 15 * day, false),
        (u64::MAX, false),
    ] {
        let mut rig = Rig::new();
        rig.close();
        let dirs = Dirs {
            config: rig.paths().config,
            data: rig.paths().data,
            old: None,
        };
        let (store, _) = Store::open(&dirs, |_| {}).unwrap();
        store.save_home(&SavedHome {
            at,
            shelves: [shelf.clone()].into(),
        });
        drop(store);
        rig.open();
        assert_eq!(!rig.now().pages.is_empty(), is_shown);
    }
}

#[test]
fn a_newer_search_does_not_wait_for_older_ones() {
    let mut rig = Rig::new();
    // More than the helper answers at the same time. Each would take 20 s.
    for number in 0..3 {
        rig.send(Command::Open(search(&format!("slow {number}"))));
    }
    let wanted = search("tone-1");
    rig.send(Command::Open(wanted.clone()));
    let start = Instant::now();
    let now = rig.until(|now| is_ready(now, &wanted));
    assert!(start.elapsed() < Duration::from_secs(8));
    assert_eq!(now.pages.len(), 1);
    // It was typed and led to nothing.
    assert!(now.library.searches.is_empty());
}

#[test]
fn a_page_that_failed_is_tried_again_when_asked() {
    let mut rig = Rig::new();
    let request = PageRequest::Collection(album("MPREb_second"));
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| matches!(now.page(&request), Some(Loadable::Failed(_))));
    let failed = Some(&Loadable::Failed(Problem::Unavailable));
    assert_eq!(now.page(&request), failed);
    rig.send(Command::Retry(request.clone()));
    rig.until(|now| is_ready(now, &request));
}

#[test]
fn an_album_is_played_without_being_opened() {
    let mut rig = Rig::new();
    rig.send(Command::PlayCollection {
        id: album("MPREb_x"),
        shuffle: false,
    });
    let now = rig.until_playing("x-0");
    assert_eq!(queued(&now).len(), 8);
    let now = rig.until(|now| !now.library.recent.is_empty());
    assert_eq!(&*now.library.recent[0].id.id, "MPREb_x");
    rig.send(Command::PlayCollection {
        id: album("MPREb_y"),
        shuffle: true,
    });
    let now = rig.until(|now| now.player.shuffle);
    let mut all = queued(&now);
    all.sort_unstable();
    assert_eq!(
        all,
        ["y-0", "y-1", "y-2", "y-3", "y-4", "y-5", "y-6", "y-7"]
    );
    rig.send(Command::PlayCollection {
        id: album("MPREb_second"),
        shuffle: false,
    });
    let now = rig.until(|now| !now.notices.is_empty());
    assert_eq!(texts(&now), ["Could not play it: it is not available"]);
}

fn words(now: &Snapshot) -> Option<(LyricsSource, bool)> {
    match &*now.lyrics {
        Loadable::Ready(Some(lyrics)) => Some((lyrics.source, lyrics.timed())),
        _ => None,
    }
}

#[test]
fn words_come_from_the_best_source() {
    let mut rig = Rig::new();
    // Nobody but lrclib.net has them.
    rig.play(&["lrc-1"]);
    let now = rig.until(|now| words(now).is_some());
    assert_eq!(words(&now), Some((LyricsSource::Lrclib, true)));
    // lrclib.net does not have them, the catalogue has them without times.
    rig.play(&["sung-1"]);
    let now = rig.until(|now| words(now).is_some_and(|found| !found.1));
    assert_eq!(words(&now), Some((LyricsSource::YouTube, false)));
    // Nobody has them.
    rig.play(&["tone-1"]);
    rig.until(|now| *now.lyrics == Loadable::Ready(None));
    // Asked not to, nobody else is asked.
    rig.send(Command::Set(Setting::OnlineLyrics(false)));
    let asked = || {
        let requests = rig.requests.lock();
        requests
            .iter()
            .filter(|path| path.starts_with("/api"))
            .count()
    };
    let before = asked();
    rig.play(&["lrc-1"]);
    let mut rig = rig;
    rig.until_playing("lrc-1");
    rig.until(|now| *now.lyrics == Loadable::Ready(None));
    let requests = rig.requests.lock();
    let after = requests.iter().filter(|path| path.starts_with("/api"));
    assert_eq!(after.count(), before);
}

#[test]
fn home_is_shown_at_once_and_fetched_again_when_it_is_old() {
    let mut rig = Rig::new();
    let age = Duration::from_secs(2);
    rig.open_with(|parts| parts.home_age = age);
    let visit = |rig: &mut Rig| {
        rig.send(Command::Open(PageRequest::Home));
        let now = rig.until(|now| is_ready(now, &PageRequest::Home));
        home_title(&now)
    };
    let leave = |rig: &mut Rig| {
        rig.send(Command::Close(PageRequest::Home));
        rig.until(|now| now.pages.is_empty());
    };
    assert_eq!(visit(&mut rig), "Home 1");
    leave(&mut rig);
    // Young enough: nobody is asked.
    assert_eq!(visit(&mut rig), "Home 1");
    rig.pass(Duration::from_millis(300));
    assert_eq!(home_title(&rig.now()), "Home 1");
    leave(&mut rig);
    rig.pass(age);
    // The old one first, without a moment of nothing, then the new one by itself.
    let hold = rig.home.join("modules/hold-home");
    fs::write(&hold, "").unwrap();
    assert_eq!(visit(&mut rig), "Home 1");
    fs::remove_file(hold).unwrap();
    rig.until(|now| home_title(now) == "Home 2");
}

/// Opening a connection takes three times as long as fetching a small cover over an open one, and
/// the covers of a search are asked for within a second of its first letter.
#[test]
fn the_connections_for_covers_are_open_before_a_search_finds_any() {
    // The field is on screen and nothing is typed, or somebody comes with a letter at once.
    for first in [Command::ExpectSearch, Command::Open(search("g"))] {
        let mut rig = Rig::new();
        rig.send(Command::Open(PageRequest::Home));
        rig.until(|now| now.page(&PageRequest::Home).is_some());
        assert_eq!(greetings(&rig.requests), 0, "nobody searches");
        rig.send(first);
        let begun = Instant::now();
        while greetings(&rig.requests) < GREETED {
            assert!(
                begun.elapsed() < PATIENCE,
                "{} came",
                greetings(&rig.requests)
            );
            rig.pass(Duration::from_millis(10));
        }
        for query in ["gl", "gla"] {
            rig.send(Command::Open(search(query)));
        }
        rig.pass(Duration::from_millis(100));
        assert_eq!(greetings(&rig.requests), GREETED, "once is enough");
    }
}
