//! A song that is liked or queued goes to where it will be found.

use std::sync::Arc;

use rune::{Key, Mods};
use sung_model::{Command, Setting, Staged};

use crate::rig::{FRAME, MINI_KEYS, NARROW, Rig, Screen, WIDE};

/// The first song of a playlist has the keyboard.
fn list(screen: Screen) -> (Rig, String) {
    let mut rig = Rig::named("playlist", screen);
    rig.rest(5.0);
    for _ in 0..40 {
        if rig.focus().is_some_and(|key| key.starts_with("song ")) {
            break;
        }
        rig.key(Key::Tab);
    }
    let row = rig.focus().unwrap();
    assert!(row.starts_with("song "), "{row}");
    rig.asked();
    (rig, row)
}

fn flights(rig: &mut Rig) -> Vec<String> {
    let mut keys = rig.keys();
    keys.retain(|key| key.starts_with("flight "));
    keys
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w * 0.5, y + h * 0.5)
}

/// It sets out from the cover of its row, arrives at the button, and leaves nothing behind that
/// moves.
#[test]
fn a_queued_song_goes_to_the_queue() {
    let (mut rig, row) = list(WIDE);
    let begin = rig.find(&row).rect;
    rig.ctrl(Key::Enter);
    assert!(matches!(rig.asked().as_slice(), [Command::Enqueue(one)] if one.len() == 1));
    rig.runtime().frame(FRAME);
    let [first] = flights(&mut rig).try_into().unwrap();
    let (x, y) = middle(rig.find(&first).rect);
    assert!((y - middle(begin).1).abs() < 16.0, "{y} beside {begin:?}");
    assert!(x > begin[0] && x < begin[0] + 100.0, "{x} beside {begin:?}");
    let button = middle(rig.find("bar queue").rect);
    let far = |(x, y): (f32, f32)| (x - button.0).hypot(y - button.1);
    let mut last = far((x, y));
    let mut nearest = last;
    for _ in 0..90 {
        rig.runtime().frame(FRAME);
        let Some(key) = flights(&mut rig).pop() else {
            break;
        };
        last = far(middle(rig.find(&key).rect));
        nearest = nearest.min(last);
    }
    assert!(
        nearest < 60.0 && last < 60.0,
        "it stops {last} from the button"
    );
    rig.wait(1.0);
    assert_eq!(flights(&mut rig), Vec::<String>::new());
    assert!(!rig.runtime().frame(FRAME), "nothing moves any more");
}

/// Not for who switched it off, not with less motion, and not where the button is not there.
#[test]
fn it_stays_where_nobody_wants_it_or_would_see_it() {
    type Set = fn(&mut sung_model::Settings);
    let ways: [(Screen, Set, bool); 4] = [
        (WIDE, |_| {}, true),
        (
            WIDE,
            |now| now.apply(Setting::Stage(Staged::Flights(false))),
            false,
        ),
        (WIDE, |now| now.reduce_motion = true, false),
        (NARROW, |_| {}, true),
    ];
    for (at, (screen, set, flies)) in ways.into_iter().enumerate() {
        let (mut rig, _) = list(screen);
        rig.engine
            .change(|now| set(Arc::make_mut(&mut now.settings)));
        rig.wait(0.2);
        rig.ctrl(Key::Enter);
        rig.runtime().frame(FRAME);
        assert_eq!(!flights(&mut rig).is_empty(), flies, "way {at}");
    }
}

/// Several at once would be a swarm, so none of them flies.
#[test]
fn a_list_of_songs_does_not_fly() {
    let (mut rig, _) = list(WIDE);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    rig.chord(Key::Down, shift);
    rig.chord(Key::Down, shift);
    rig.ctrl(Key::Enter);
    assert!(matches!(rig.asked().as_slice(), [Command::Enqueue(all)] if all.len() > 1));
    rig.runtime().frame(FRAME);
    assert_eq!(flights(&mut rig), Vec::<String>::new());
}

/// What is queued or liked while the mini player is there does not set out behind it, nor later
/// when the window is back.
#[test]
fn nothing_sets_out_behind_the_mini_player() {
    let (mut rig, _) = list(WIDE);
    rig.chord(Key::Command('m'), MINI_KEYS);
    assert!(rig.runtime().state.is_mini());
    rig.ctrl(Key::Enter);
    assert!(matches!(rig.asked().as_slice(), [Command::Enqueue(_)]));
    for _ in 0..20 {
        rig.runtime().frame(FRAME);
        assert_eq!(flights(&mut rig), Vec::<String>::new());
    }
}
