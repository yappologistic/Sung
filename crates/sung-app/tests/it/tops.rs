//! What stands over the top of a page.

use rune::Key;
use sung_testkit::State;

use crate::rig::{NARROW, Rig, Screen, WIDE};

pub(crate) fn scroll(rig: &mut Rig, pane: &str, by: f32) {
    let (x, y) = rig.place(pane);
    rig.runtime().wheel(x, y, -by);
    rig.wait(0.8);
}

/// Every page has its own buttons up there, and none of another page.
#[test]
fn each_page_has_its_own_controls() {
    const ALL: [&str; 12] = [
        "back",
        "open settings",
        "library more",
        "page shuffle liked",
        "page new playlist",
        "page more",
        "list more",
        "clear statistics",
        "save queue",
        "library tabs/0",
        "search",
        "search kinds/0",
    ];
    let pages: [(&str, Screen, &[&str]); 9] = [
        ("home", WIDE, &[]),
        ("home", NARROW, &["open settings"]),
        ("search", NARROW, &["search", "search kinds/0"]),
        (
            "songs",
            NARROW,
            &[
                "library more",
                "page shuffle liked",
                "page new playlist",
                "library tabs/0",
            ],
        ),
        ("album", NARROW, &["back", "page more"]),
        ("statistics", NARROW, &["back", "clear statistics"]),
        ("sessions", NARROW, &["back", "save queue"]),
        // The library beside one of its playlists.
        (
            "library-menu",
            WIDE,
            &["page more", "list more", "library tabs/0"],
        ),
        ("settings", NARROW, &["back"]),
    ];
    for (scene, screen, wanted) in pages {
        let mut rig = Rig::named(scene, screen);
        if scene == "library-menu" {
            rig.key(Key::Escape);
            rig.wait(0.5);
        }
        let there: Vec<&str> = ALL.into_iter().filter(|key| rig.offers(key)).collect();
        let mut wanted = wanted.to_vec();
        wanted.sort_by_key(|key| ALL.iter().position(|other| other == key));
        assert_eq!(there, wanted, "{scene} {screen:?}");
    }
}

/// The name is written in the page. When that has gone the glass says it, and it stops a little
/// before the name is back, so that it does not flicker on the line.
#[test]
fn the_glass_says_the_name_that_has_gone() {
    for scene in ["settings", "album", "artist", "playlist"] {
        for screen in [WIDE, NARROW] {
            let mut rig = Rig::named(scene, screen);
            assert!(!rig.reads("top title"), "{scene}");
            let mut gone = None;
            for step in 0..60 {
                scroll(&mut rig, "main", 10.0);
                if rig.reads("top title") {
                    gone = Some(step);
                    break;
                }
            }
            let gone = gone.unwrap_or_else(|| panic!("{scene}: never"));
            assert!(gone >= 3, "{scene}: the name is still there");
            // One step back is less than the line is wide.
            let (x, y) = rig.place("main");
            rig.runtime().wheel(x, y, 4.0);
            rig.wait(0.8);
            assert!(rig.reads("top title"), "{scene} flickers");
            scroll(&mut rig, "main", -30.0);
            assert!(!rig.reads("top title"), "{scene}");
        }
    }
}

/// The choice of a kind goes from the pane it stands in to the other one, and there is one.
#[test]
fn there_is_one_choice_in_the_library() {
    let mut rig = Rig::named("library-menu", WIDE);
    rig.key(Key::Escape);
    rig.wait(0.5);
    let (list, choice) = (rig.find("list").rect, rig.find("library choice").rect);
    assert!(choice[0] >= list[0] && choice[0] + choice[2] <= list[0] + list[2]);
    rig.click("library tabs/1");
    rig.wait(0.8);
    assert!(!rig.keys().contains(&"list".to_owned()));
    let main = rig.find("main").rect;
    let choice = rig.find("library choice").rect;
    assert!(choice[0] >= main[0] && choice[0] + choice[2] <= main[0] + main[2]);
    assert!(rig.offers("library tabs/0"));
}

/// Another kind of thing is shown at once, not after the playlist has been left by hand.
#[test]
fn a_kind_chosen_beside_an_open_playlist_is_shown() {
    let mut rig = Rig::named("playlist", WIDE);
    rig.click("library tabs/2");
    rig.wait(0.8);
    assert!(!rig.offers("page more"), "the playlist still stands there");
    assert!(!rig.keys().contains(&"list".to_owned()));
    assert_eq!(rig.is_on("library tabs/2"), Some(true));
}

/// A genre is not one of the playlists, so they do not stand beside it.
#[test]
fn no_playlists_stand_beside_a_genre() {
    let mut rig = Rig::named("genres", WIDE);
    rig.click("genres OnlinePlaylist local_genre:Jazz");
    rig.wait(0.8);
    assert!(rig.offers("play page"), "it did not open");
    assert!(!rig.keys().contains(&"list".to_owned()));
    rig.click("back");
    rig.wait(0.8);
    assert_eq!(rig.is_on("library tabs/4"), Some(true));
}

/// Nothing is drawn over a page that lies at its beginning.
#[test]
fn a_page_fades_only_beneath_something() {
    for (scene, screen, pane, shade) in [
        ("home", NARROW, "main", "top edge"),
        ("songs", WIDE, "main", "top edge"),
        ("results", NARROW, "main", "top edge"),
        ("library", Screen::new(1200.0, 420.0), "list", "list shade"),
    ] {
        let mut rig = Rig::named(scene, screen);
        let is = |rig: &mut Rig| rig.find(shade).opacity;
        assert!(is(&mut rig) < 0.01, "{scene}");
        scroll(&mut rig, pane, 60.0);
        assert!(is(&mut rig) > 0.99, "{scene}");
        scroll(&mut rig, pane, -60.0);
        assert!(is(&mut rig) < 0.01, "{scene}");
    }
}

/// The row the keyboard is on is never beneath the glass, above or below.
#[test]
fn the_keyboard_keeps_its_row_in_sight() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("songs-many", screen);
        let on_song = |rig: &mut Rig| rig.focus().is_some_and(|key| key.starts_with("song "));
        for _ in 0..60 {
            if on_song(&mut rig) {
                break;
            }
            rig.key(Key::Tab);
        }
        assert!(on_song(&mut rig));
        for (key, times) in [(Key::Down, 24), (Key::Up, 20)] {
            for _ in 0..times {
                rig.key(key.clone());
                rig.wait(0.05);
            }
            rig.wait(0.8);
            let on = rig.focus().unwrap();
            let row = rig.find(&on).rect;
            let above = if screen.size.0 > 600.0 {
                "page actions"
            } else {
                "library choice"
            };
            let above = rig.find(above).rect;
            let below = rig.find("player").rect;
            assert!(row[1] >= above[1] + above[3], "{on} {row:?} {above:?}");
            assert!(row[1] + row[3] <= below[1], "{on} {row:?} {below:?}");
        }
    }
}

/// An old window has no page to go back from, and the button that leaves answers no press.
#[test]
fn a_way_back_that_leaves_is_not_pressed_twice() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("tile");
    rig.wait(0.6);
    let place = rig.place("back");
    for _ in 0..2 {
        rig.runtime().pointer_down(place.0, place.1);
        rig.runtime().pointer_up(place.0, place.1);
        rig.wait(0.02);
    }
    rig.wait(0.6);
    assert!(!rig.offers("back"));
    assert!(rig.has("home New in your library"));
}
