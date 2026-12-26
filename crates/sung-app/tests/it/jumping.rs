//! Typing the beginning of a title to get to it.

use rune::Key;
use sung_model::{Command, fold};
use sung_testkit::State;

use crate::rig::{Rig, WIDE};

/// The title of the row the keyboard is on.
fn on(rig: &mut Rig) -> String {
    let focus = rig.focus().unwrap();
    let label = rig.find(&focus).label.unwrap();
    label.split(',').next().unwrap().to_owned()
}

/// Goes into the list with the keyboard.
fn enter(rig: &mut Rig, prefix: &str) {
    for _ in 0..60 {
        if rig.focus().is_some_and(|key| key.starts_with(prefix)) {
            rig.asked();
            return;
        }
        rig.key(Key::Tab);
    }
    panic!("no way into {prefix}");
}

#[test]
fn letters_go_to_the_title_that_begins_with_them() {
    for (typed, title) in [
        ("q", "Quiet Machinery"),
        ("Paper", "Paper Satellites"),
        // A slip is left out, and a space belongs to it by then.
        ("secx ond h", "Second Hand Moon"),
        // Without such a title, the first song of such an artist.
        ("tern", "Salt and Static"),
    ] {
        let mut rig = Rig::named("songs", WIDE);
        enter(&mut rig, "song ");
        rig.typed(typed);
        rig.wait(0.3);
        assert_eq!(on(&mut rig), title);
        assert_eq!(rig.asked(), [], "none of them was a shortcut");
    }
}

/// Far down a list of thousands, in a list whose rows are not even there yet.
#[test]
fn it_goes_as_far_as_it_has_to() {
    let mut rig = Rig::new(State::Large, WIDE);
    rig.ctrl(Key::Command('3'));
    rig.wait(0.5);
    rig.click("library tabs/1");
    rig.wait(0.5);
    enter(&mut rig, "song ");
    let mut last = String::new();
    rig.engine.change(|now| {
        let liked = &now.library.liked;
        last.clone_from(&liked[liked.len() - 1].title.to_string());
    });
    rig.typed(&last);
    rig.wait(1.0);
    assert!(fold(&on(&mut rig)).starts_with(&fold(&last)));
    let focus = rig.focus().unwrap();
    let [_, y, _, high] = rig.find(&focus).rect;
    assert!(y > 0.0 && y + high < WIDE.size.1, "{y}");
}

/// After a click the letters are what they are everywhere, and so are digits.
#[test]
fn a_shortcut_stays_one() {
    let mut rig = Rig::named("songs", WIDE);
    rig.click("song youtube:song3");
    rig.asked();
    rig.typed("m");
    assert_eq!(rig.asked(), [Command::Mute(true)]);
    enter(&mut rig, "song ");
    rig.typed("5");
    assert!(matches!(rig.asked()[..], [Command::Seek(_)]));
}
