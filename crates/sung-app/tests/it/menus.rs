//! Menus open, answer once and go back.

use rune::Key;
use sung_model::Command;
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};
use crate::scenes::SCENES;

/// Presses somewhere, whatever is there.
fn press(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.runtime().pointer_up(x, y);
}

#[test]
fn a_menu_that_goes_back_is_seen_and_answers_nothing() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("song-menu", screen);
        let line = rig.place("menu queue");
        rig.asked();
        press(&mut rig, line);
        rig.wait(0.05);
        assert!(matches!(rig.asked().as_slice(), [Command::Enqueue { .. }]));
        assert!(rig.has("menu window 1"), "it is on its way");
        assert!(
            !rig.find("menu queue").focusable,
            "nor may the keys go there"
        );
        // A second press at once is not one on the line that leaves.
        press(&mut rig, line);
        rig.wait(0.05);
        let asked = rig.asked();
        let queued = |command: &Command| matches!(command, Command::Enqueue { .. });
        assert!(!asked.iter().any(queued), "{asked:?}");
        rig.wait(0.4);
        assert!(!rig.has("menu window 1"), "it is gone");
    }
}

/// A line that is taken for another one fades in a second time, somewhere else, while the menu goes.
#[test]
fn a_menu_goes_back_as_it_stood() {
    for name in [
        "song-menu",
        "page-menu",
        "playing-menu",
        "sort-menu",
        "sleep",
        "rating",
        "library-menu",
        "albums-menu",
        "film-menu",
        "files-menu",
    ] {
        for screen in [WIDE, NARROW] {
            let mut rig = Rig::named(name, screen);
            let written = |rig: &mut Rig| {
                let mut all = rig.runtime().elements();
                all.retain(|element| element.path.contains("menu glass") && element.text.is_some());
                let words = all.into_iter().map(|element| (element.path, element.text));
                words.collect::<Vec<_>>()
            };
            let stood = written(&mut rig);
            assert!(stood.len() > 1, "{name}: {stood:?}");
            // Escape would only lead out of one that was opened from another.
            press(&mut rig, (20.0, 60.0));
            for frame in 0..6 {
                assert_eq!(written(&mut rig), stood, "{name}, frame {frame}");
                rig.wait(FRAME);
            }
        }
    }
}

#[test]
fn the_keyboard_comes_back_to_the_button_of_a_menu() {
    let mut rig = Rig::named("playlist", WIDE);
    for _ in 0..60 {
        if rig.focus().as_deref() == Some("page more") {
            break;
        }
        rig.key(Key::Tab);
    }
    rig.key(Key::Enter);
    rig.wait(0.3);
    assert_eq!(rig.focus().as_deref(), Some("menu play"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(!rig.has("menu"));
    assert_eq!(rig.focus().as_deref(), Some("page more"));

    // After a click too, or the next Tab would begin at the top of the window.
    let mut rig = Rig::named("playlist", WIDE);
    rig.click("page more");
    rig.wait(0.3);
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("page more"));
}

/// What does not fit is a turn of the wheel or a few arrows away.
#[test]
fn every_line_of_a_sheet_can_be_reached_by_the_keys() {
    let mut rig = Rig::named("song-menu-playing", NARROW);
    let menu = rig.find("menu").rect;
    let bottom = menu[1] + menu[3];
    rig.key(Key::Tab);
    rig.key(Key::End);
    rig.wait(0.6);
    assert_eq!(rig.focus().as_deref(), Some("menu sleep"));
    let last = rig.find("menu sleep").rect;
    assert!(last[1] + last[3] <= bottom.min(760.0) + 0.5, "{last:?}");
}

/// Nobody should have to look for what a menu has: it is all there in a window of the usual size,
/// also for the song that is on, about which there is most to say.
#[test]
fn the_menu_of_the_song_that_is_on_fits_the_window() {
    for scene in ["playing-menu", "song-menu-playing"] {
        let mut rig = Rig::named(scene, WIDE);
        let [_, top, _, high] = rig.find("menu glass").rect;
        for line in ["menu play next", "menu sleep"] {
            let [_, y, _, h] = rig.find(line).rect;
            assert!(y >= top && y + h <= top + high, "{line} of {scene}");
        }
        // Where there is room for it, there is one line more.
        let mut tall = Rig::named(scene, Screen::new(1200.0, 860.0));
        let [_, top, _, high] = tall.find("menu glass").rect;
        for line in ["menu unwanted", "menu sleep"] {
            let [_, y, _, h] = tall.find(line).rect;
            assert!(y >= top && y + h <= top + high, "{line} of a tall {scene}");
        }
        // It is not offered to be played instead of itself.
        assert!(!rig.has("menu play now"), "{scene}");
        for (line, first) in [("menu sound", "menu speed"), ("menu view", "menu film")] {
            let mut rig = Rig::named(scene, WIDE);
            rig.click(line);
            rig.wait(0.5);
            assert!(rig.has(first) && !rig.has("menu play next"), "{line}");
        }
    }
}

/// A song can be played without losing the queue, but not from the queue itself, where a press
/// does that. Without a queue there is nothing to lose.
#[test]
fn play_now_is_offered_where_it_means_something() {
    let mut rig = Rig::named("songs", WIDE);
    rig.click("song youtube:song3/more");
    rig.wait(0.5);
    rig.asked();
    rig.click("menu play now");
    rig.wait(0.1);
    assert_eq!(rig.asked(), [Command::PlayNow(sung_testkit::track(3))]);
    for (scene, state) in [("queue-menu", State::Playing), ("songs", State::Idle)] {
        let mut rig = if scene == "songs" {
            let mut rig = Rig::new(state, WIDE);
            rig.ctrl(Key::Command('3'));
            rig.wait(0.5);
            rig.click("library tabs/1");
            rig.wait(0.5);
            rig.click("song youtube:song3/more");
            rig.wait(0.5);
            rig
        } else {
            let mut rig = Rig::named("queue", WIDE);
            let row = rig
                .keys()
                .into_iter()
                // Not the first one: that song is on.
                .filter(|key| key.starts_with("queue ") && key.ends_with("/more"))
                .nth(1);
            rig.click(&row.unwrap());
            rig.wait(0.5);
            rig
        };
        assert!(rig.has("menu play next"), "{scene}");
        assert!(!rig.has("menu play now"), "{scene}");
    }
}

#[test]
fn an_address_is_copied_from_the_menu() {
    let clipboard = rune::clipboard::memory();
    let mut rig = Rig::named("songs", Screen::new(1200.0, 1600.0));
    rig.runtime().use_clipboard(&clipboard);
    rig.click("song youtube:song3/more");
    rig.wait(0.5);
    rig.click("menu link");
    rig.wait(0.1);
    let track = sung_testkit::track(3);
    assert_eq!(clipboard.text().map(|text| text.to_string()), track.link());
}

/// Escape and Left go back to the menu that one was opened from, on the line that led there, and
/// from the first one out. A press beside it closes them all.
#[test]
fn a_menu_within_a_menu_leads_back() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("playing-menu", screen);
        for back in [Key::Escape, Key::Left] {
            rig.key(Key::End);
            rig.wait(0.3);
            assert_eq!(rig.focus().as_deref(), Some("menu sleep"));
            rig.key(Key::Enter);
            rig.wait(0.4);
            assert!(rig.has("sleep off") && !rig.has("menu sleep"));
            rig.key(back.clone());
            rig.wait(0.4);
            assert!(!rig.has("sleep off"), "{back:?} at {:?}", screen.size);
            assert_eq!(rig.focus().as_deref(), Some("menu sleep"));
        }
        rig.key(Key::Left);
        rig.wait(0.3);
        assert!(rig.has("menu sleep"));
        rig.key(Key::Enter);
        rig.wait(0.4);
        press(&mut rig, (20.0, 60.0));
        rig.wait(0.5);
        assert!(!rig.has("menu"));
        // And nothing of it is left for the next one.
        rig.click("playing more");
        rig.wait(0.4);
        rig.key(Key::Escape);
        rig.wait(0.5);
        assert!(!rig.has("menu"));
        assert_eq!(rig.focus().as_deref(), Some("playing more"));
    }
}

/// A line without a glyph among lines that have one looks like a part of the one above it.
#[test]
fn every_line_that_does_something_has_a_glyph() {
    fn check(rig: &mut Rig, scene: &str) -> usize {
        let all = rig.elements();
        let lines: Vec<_> = all.iter().filter(|el| el.role == "menuitem").collect();
        for line in &lines {
            let first = format!("{}/#0", line.path);
            let glyph = all.iter().any(|el| el.role == "icon" && el.path == first);
            assert!(glyph, "{:?} of {scene}", line.key);
        }
        lines.len()
    }
    let menus = SCENES.iter().filter(|scene| scene.name.contains("menu"));
    let seen: usize = menus
        .map(|scene| check(&mut Rig::scene(scene, WIDE), scene.name))
        .sum();
    assert!(seen > 100, "{seen} lines");
    for within in ["menu sound", "menu lyrics", "menu view"] {
        let mut rig = Rig::named("song-menu-playing", WIDE);
        rig.click(within);
        rig.wait(0.5);
        assert!(check(&mut rig, within) > 1, "{within}");
    }
}
