//! Lines of text.

use rune::tooling::HeadlessStepperConfig;
use rune::{AppSpec, Color, Cx, El, el};
use sung_theme::type_scale;
use sung_ui::line;

/// The first and the last column with ink in it, when a line has the whole window.
fn ink(words: &'static str) -> (u32, u32) {
    let build = |words: &&'static str, _: &mut Cx<&'static str>| -> El {
        el().w_full()
            .h_full()
            .fill(Color::WHITE)
            .child(line(*words, type_scale::BODY_LARGE, Color::BLACK).w_full())
    };
    let spec = AppSpec::without_init("line", (400.0, 40.0), build).with_state(words);
    let config = HeadlessStepperConfig::default().scale(1.0).dark(false);
    let mut stepper = match spec.headless_stepper(config) {
        Ok(stepper) => stepper,
        Err(error) => panic!("no window: {error}"),
    };
    for _ in 0..3 {
        if let Err(error) = stepper.step_frame() {
            panic!("no frame: {error}");
        }
    }
    let picture = match stepper.read_rgba_buffer() {
        Ok(picture) => picture,
        Err(error) => panic!("no picture: {error}"),
    };
    let dark =
        |x: &u32| (0..picture.height).any(|y| picture.pixel(*x, y).is_some_and(|ink| ink[0] < 128));
    let mut inked = (0..picture.width).filter(dark);
    let Some(first) = inked.next() else {
        panic!("nothing is written for {words}");
    };
    (first, inked.next_back().unwrap_or(first))
}

/// A name stands beside its cover, whichever way it is read.
#[test]
fn every_line_begins_on_the_same_side() {
    for words in [
        "River",
        "\u{646}\u{647}\u{631}",
        "\u{5e9}\u{5d9}\u{5e8} (Live)",
        "1 \u{646}\u{647}\u{631}",
    ] {
        let (first, last) = ink(words);
        assert!(first < 6 && last < 200, "{words}: {first} to {last}");
    }
}
