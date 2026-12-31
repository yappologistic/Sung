//! The cover, the title and the words over the colours of the cover, which flow. Nothing stands
//! around them, and with the controls at rest nothing else is on the screen.

use rune::{El, col, el};
use sung_model::Track;
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::line;

use crate::App;

/// How much of the room the cover has: of its width, and of its height beside the title.
const SHARE: [f32; 2] = [0.72, 0.86];
/// The title and the artist beneath the cover, with the room over them.
const TITLE: f32 = 104.0;

/// The cover and the title in the middle of what the words leave free.
pub(super) fn view(app: &App, t: &Theme, track: &Track, beside: f32) -> El {
    let layout = app.layout.get();
    let taken = if beside > 0.0 {
        beside + space::HUGE
    } else {
        0.0
    };
    let wide = layout.width - taken;
    let high = layout.height - metrics::HEADER - layout.floating();
    let side = (wide * SHARE[0])
        .min((high - TITLE) * SHARE[1])
        .max(metrics::TARGET)
        .round();
    let left = ((wide - side) * 0.5).round();
    let top = metrics::HEADER + ((high - TITLE - side) * 0.5).max(0.0).round();
    // A long title may go on past the cover on both sides.
    let edge = layout.class.margin().min(left);
    let words = col()
        .key(format!("flow title {}", track.id.0))
        .absolute(edge, top + side + space::XL)
        .w((wide - 2.0 * edge).max(0.0))
        .items_center()
        .transition(motion::through())
        .child(line(
            &*track.title,
            type_scale::HEADLINE_MEDIUM,
            t.on_surface,
        ))
        .child(line(
            track.artist_line(),
            type_scale::TITLE_LARGE,
            t.on_surface_variant,
        ));
    let cover = el()
        .absolute(left, top)
        .frame_motion(motion::DEFAULT_SPATIAL)
        .children((!app.travels()).then(|| super::flying(app, track, side, shape::LARGE)));
    el().w_full().h_full().child(cover).child(words)
}
