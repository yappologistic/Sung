//! What the window gets ready before anyone asks for it.

use sung_testkit::State;
use sung_theme::type_scale;

use crate::rig::{FRAME, Rig, WIDE};
use crate::scenes::Scene;

const PLAIN: Scene = Scene {
    name: "",
    state: State::Playing,
    set: |_| {},
    steps: &[],
};

/// The words that are set within some frames, each time one is.
fn set(rig: &mut Rig, frames: usize) -> Vec<String> {
    let (mut words, mut before) = (Vec::new(), None);
    for _ in 0..frames {
        let now = letters(rig);
        if let Some((word, _)) = now.as_ref().filter(|_| now != before) {
            words.push(word.clone());
        }
        before = now;
        rig.wait(FRAME);
    }
    words
}

/// The word that is set now and its size: no two styles that follow one another in the list have
/// the same width.
fn letters(rig: &mut Rig) -> Option<(String, u32)> {
    let all = rig.elements();
    let sample = all
        .iter()
        .position(|el| el.key.as_deref() == Some("letters"))?;
    all.get(sample + 1)
        .map(|el| (el.text.clone().unwrap_or_default(), el.target[2].to_bits()))
}

/// A page that is the first to show a style would work out its letters in the frame that answers
/// the press.
#[test]
fn every_style_is_set_once_soon_after_the_window_opens() {
    let mut rig = Rig::opening(&PLAIN, WIDE);
    let words = set(&mut rig, 480);
    let own = words.iter().filter(|word| word.contains("ABC")).count();
    assert_eq!(own, type_scale::ALL.len());
    assert!(letters(&mut rig).is_none(), "the last of them stays");
}

/// The window lets go of a font it has not used when it rests, and the next title in that script
/// would be boxes again.
#[test]
fn every_script_is_set_once_after_the_styles() {
    let mut rig = Rig::opening(&PLAIN, WIDE);
    let words = set(&mut rig, 480);
    let others = words.get(type_scale::ALL.len()..).unwrap_or_default();
    for letter in [
        '\u{6f22}', '\u{30ab}', '\u{d55c}', '\u{639}', '\u{5d1}', '\u{e17}',
    ] {
        let times = others.iter().filter(|word| word.contains(letter)).count();
        assert_eq!(times, 1, "{letter} in {others:?}");
    }
}

/// It takes room in a frame, and a movement has none to give.
#[test]
fn no_style_is_set_while_something_moves() {
    let mut rig = Rig::opening(&PLAIN, WIDE);
    rig.wait(0.35);
    rig.click("bar queue");
    let before = letters(&mut rig);
    for frame in 0..12 {
        assert_eq!(letters(&mut rig), before, "in frame {frame}");
        rig.wait(FRAME);
    }
    assert!(!set(&mut rig, 240).is_empty(), "it goes on afterwards");
}
