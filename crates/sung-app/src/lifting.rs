//! Covers that grow a very little under the pointer and give way when they are pressed.
//!
//! Both are done to the picture as it is drawn. Nothing is laid out for them and no view is built,
//! and Rune holds everything still where the person wants less motion.

use rune::{El, el};
use sung_language::mark;
use sung_model::{Find, Setting};
use sung_theme::motion;

use crate::App;
use crate::settings::{Entry, toggle};

/// What the setting is called.
pub(crate) const NAME: &str = mark!("Lift covers under the pointer");

/// By how much one grows. The largest there is, 200 wide, takes 3 points more on either side,
/// which the space between two of them has.
const GROWS: f32 = 1.03;
/// What is left of that under a finger: a little less than its own size.
const GIVES: f32 = 0.95;

/// The picture on a card, in a place that stays as large as it is. It grows from its upper edge,
/// because a shelf cuts off what is over that. What floats over it goes into the place and not
/// into the picture: glass is not drawn larger with what it lies in.
pub(crate) fn lifts(app: &App, picture: El, size: f32) -> El {
    if !app.now.settings.finds.lift {
        return picture;
    }
    let moves = motion::FAST_SPATIAL;
    let picture = picture
        .origin(0.5, 0.0)
        .group_scale(GROWS)
        .group_press_scale(GIVES)
        .group_motion(moves, moves)
        .press_motion(moves, moves);
    el().size(size, size).child(picture)
}

/// The card that is all of it under the pointer.
pub(crate) fn lifting(app: &App, card: El) -> El {
    if app.now.settings.finds.lift {
        card.hover_group()
    } else {
        card
    }
}

/// The setting for it.
pub(crate) fn setting(app: &App) -> Entry {
    toggle(app, NAME, None, app.now.settings.finds.lift, |on| {
        Setting::Finds(Find::Lift(on))
    })
}
