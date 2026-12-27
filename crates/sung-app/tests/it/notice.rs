//! The message at the bottom: where it stands, what answers it, and when it leaves.

use std::sync::Arc;

use rune::ElementInfo;
use sung_model::{Command, Edit, Notice, NoticeKind};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, Screen, WIDE};

fn bottom(el: &ElementInfo) -> f32 {
    el.rect[1] + el.rect[3]
}

fn middle(el: &ElementInfo) -> f32 {
    el.rect[0] + el.rect[2] * 0.5
}

#[test]
fn it_stands_over_the_middle_of_the_player() {
    for (state, screen, width) in [
        (State::Undo, WIDE, 360.0),
        (State::Offer, WIDE, 560.0),
        // The sides of the bar, 16 from the window's.
        (State::Undo, NARROW, 388.0),
        (State::Offer, NARROW, 388.0),
    ] {
        let mut rig = Rig::new(state, screen);
        let (note, bar) = (rig.find("snackbar"), rig.find("player"));
        assert!((note.rect[2] - width).abs() < 0.6, "{:?}", note.rect);
        assert!((middle(&note) - middle(&bar)).abs() < 1.0);
        assert!((bar.rect[1] - bottom(&note) - 8.0).abs() < 0.6);
    }
}

#[test]
fn it_makes_way_for_the_volume() {
    for (width, moves) in [(1200.0, false), (840.0, true)] {
        let mut rig = Rig::new(State::Undo, Screen::new(width, 800.0));
        let before = rig.find("snackbar").rect[1];
        rig.click("bar volume");
        rig.wait(1.0);
        let (note, volume) = (rig.find("snackbar"), rig.find("volume panel"));
        assert_eq!(note.rect[1] < before - 1.0, moves, "{width}");
        let beside = note.rect[0] + note.rect[2] + 8.0 <= volume.rect[0];
        assert!(beside || bottom(&note) + 7.0 < volume.rect[1], "{width}");
    }
}

#[test]
fn it_covers_no_control_of_the_wide_page() {
    let mut rig = Rig::new(State::Undo, WIDE);
    rig.key(rune::Key::Function(11));
    rig.wait(0.8);
    let (note, output) = (rig.find("snackbar"), rig.find("page outputs"));
    assert!(output.rect[0] + output.rect[2] < note.rect[0]);
    // There is no player to stand on.
    assert!((WIDE.size.1 - bottom(&note) - 24.0).abs() < 0.6);
}

#[test]
fn it_is_answered() {
    let mut rig = Rig::new(State::Undo, WIDE);
    rig.click("undo");
    assert_eq!(rig.asked(), [Command::Undo]);
    rig.click("dismiss");
    assert_eq!(rig.asked(), [Command::Dismiss(1)]);

    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::Offer, screen);
        assert!(!rig.has("undo"), "one thing at a time");
        rig.click("offer");
        let asked = rig.asked();
        assert!(matches!(&asked[..], [Command::Edit(Edit::AddAgain { .. })]));
    }
}

#[test]
fn only_one_without_an_answer_leaves_by_itself() {
    for (state, leaves) in [
        (State::Notice, true),
        (State::Undo, false),
        (State::Offer, false),
    ] {
        let mut rig = Rig::new(state, WIDE);
        // An offer is an answer of its own, with nothing to undo.
        rig.engine.change(|now| {
            let mut notices = now.notices.to_vec();
            for notice in notices.iter_mut().filter(|notice| notice.offer.is_some()) {
                notice.kind = NoticeKind::Done;
            }
            now.notices = notices.into();
        });
        rig.asked();
        rig.wait(3.0);
        assert_eq!(rig.asked(), [], "too soon to have read it");
        rig.wait(1.5);
        let gone = !rig.asked().is_empty();
        assert_eq!(gone, leaves, "{state:?}");
    }
}

/// The glass that goes back into the player takes what it says along, and answers nothing on the
/// way.
#[test]
fn it_is_there_until_it_has_gone_back() {
    let mut rig = Rig::new(State::Undo, WIDE);
    assert!(rig.offers("undo"));
    rig.engine.change(|now| now.notices = Arc::default());
    rig.wait(0.05);
    assert!(rig.reads("snackbar"));
    let place = rig.place("undo");
    rig.asked();
    rig.runtime().pointer_down(place.0, place.1);
    rig.runtime().pointer_up(place.0, place.1);
    rig.wait(0.05);
    assert!(!rig.asked().contains(&Command::Undo));
    rig.wait(0.5);
    assert!(!rig.reads("snackbar"));

    rig.engine.change(|now| {
        now.notices = Arc::new([Notice {
            id: 7,
            text: "Another one".into(),
            kind: NoticeKind::Done,
            offer: None,
        }]);
    });
    rig.wait(0.5);
    assert!(rig.reads("snackbar"));
    assert!(!rig.has("undo"));
}

/// What a list ends with can be scrolled clear of it.
#[test]
fn a_list_leaves_room_for_it() {
    let end = |state: State| {
        let mut rig = Rig::new(state, WIDE);
        let (x, y) = rig.place("main");
        rig.runtime().wheel(x, y, -9000.0);
        rig.wait(1.5);
        let all = rig.elements();
        let inside = all.iter().filter(|el| {
            el.key
                .as_deref()
                .is_some_and(|key| key.starts_with("home "))
        });
        let end = inside.map(bottom).fold(0.0, f32::max);
        let top = if rig.has("snackbar") {
            "snackbar"
        } else {
            "player"
        };
        (end, rig.find(top).rect[1])
    };
    let (end, note) = end(State::Undo);
    assert!(end > 0.0 && end <= note, "{end} and {note}");
}

/// Its time begins when it comes, and not when the one before it came.
#[test]
fn one_that_follows_another_can_be_read_as_long() {
    let mut rig = Rig::new(State::Notice, WIDE);
    rig.wait(3.0);
    rig.engine.change(|now| {
        now.notices = Arc::new([Notice {
            id: 70,
            text: "Another one".into(),
            kind: NoticeKind::Done,
            offer: None,
        }]);
    });
    rig.asked();
    rig.wait(3.0);
    assert_eq!(rig.asked(), [], "too soon to have read it");
    rig.wait(1.5);
    // This engine never takes it away, so it is asked again.
    assert_eq!(rig.asked()[0], Command::Dismiss(70));
}

/// Sung says at the start where it put a file that it could not read. The end of that, which is
/// why, may be cut, and nothing before it.
#[test]
fn two_lines_have_room_for_where_a_file_went() {
    let mut rig = Rig::new(State::Notice, WIDE);
    for (id, said) in [
        "Unreadable settings are kept as settings.toml.broken. The proxy stays.",
        "The damaged library is kept as library.db.broken-2. 10234 entries were saved.",
        "Damaged entries left out: 1234. The library with them is kept as library.db.broken-2.",
    ]
    .into_iter()
    .enumerate()
    {
        rig.engine.change(|now| {
            now.notices = Arc::new([Notice {
                id: 80 + id as u64,
                text: said.into(),
                kind: NoticeKind::Done,
                offer: None,
            }]);
        });
        rig.wait(1.0);
        let all = rig.elements();
        let text = all.iter().find(|el| el.text.as_deref() == Some(said));
        assert!(!text.unwrap().text_cut, "{said}");
    }
}
