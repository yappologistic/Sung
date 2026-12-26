//! What stands above the page, in the first frames after it was asked for.

use rune::{El, col, text};
use sung_theme::Theme;
use sung_ui::{Button, Look, dialog};

use crate::rig::{Rig, State};

/// One frame of a screen with 165 in a second.
const FRAME: f64 = 1.0 / 165.0;

fn opener(t: &Theme) -> El {
    Button::new(t, "open", "Open", Look::Tonal)
        .build()
        .on_press(|state: &mut State| state.said.push("open".into()))
}

fn with_dialog(state: &State, t: &Theme) -> El {
    let open = !state.said.is_empty();
    col().w_full().h_full().child(opener(t)).children(
        open.then(|| {
            dialog(t, "dialog", "Title", text("Words").key("words"), Vec::new()).key("above")
        }),
    )
}

#[test]
fn a_dialog_is_solid_before_it_is_read_and_can_be_read_after_a_tenth_of_a_second() {
    let mut rig = Rig::new(with_dialog);
    rig.tap("open");
    let mut at = 0.0;
    let (mut solid, mut read) = (None, None);
    for _ in 0..60 {
        rig.frames(1, FRAME);
        at += FRAME;
        if solid.is_none() && rig.opacity("dialog") > 0.9 {
            solid = Some(at);
        }
        if read.is_none() && rig.opacity("words") > 0.75 {
            read = Some(at);
        }
        // Two texts are never read through each other.
        assert!(
            rig.opacity("words") < 0.35 || rig.opacity("dialog") > 0.75,
            "words at {} on a panel at {}",
            rig.opacity("words"),
            rig.opacity("dialog"),
        );
    }
    assert!(solid.is_some_and(|at| at < 0.08), "solid after {solid:?}");
    assert!(read.is_some_and(|at| at < 0.12), "read after {read:?}");
}
