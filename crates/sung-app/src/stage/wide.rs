//! The cover from edge to edge. It melts into what lies behind the page on the side where words
//! stand, and at the bottom, where the title and the bar do.

use rune::{El, SurfaceFit, col, el};
use sung_model::Track;
use sung_theme::{Theme, metrics, motion, space, type_scale};
use sung_ui::line;

use crate::App;

/// The cover, and the title on it.
pub(super) fn view(app: &App, t: &Theme, track: &Track, beside: f32) -> El {
    let layout = app.layout.get();
    let large = layout.width.max(layout.height);
    let art = track.art.as_ref();
    // Small ones are there at once, and the large one comes over them.
    let small = art.map(|art| app.covers.get(&art.0, metrics::VIEW_FIRST, app.scale.get()));
    let whole = art.map(|art| app.covers.once(&art.0, large, app.scale.get()));
    let picture = |image: &sung_ui::Picture, name: &str| {
        el().key(format!(
            "{name} {}",
            track.art.as_ref().map_or("", |art| &art.0)
        ))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pixels_fit(image.pixels(), SurfaceFit::Fill)
    };
    let cover = el()
        .key("page cover")
        .absolute(0.0, 0.0)
        .size(layout.width, layout.height)
        .clip_rounded(0.0)
        .fill(t.surface_container_high)
        .a11y_hidden()
        .children(small.as_ref().map(|small| picture(small, "wide small")))
        // It is there from the beginning, or nothing would keep it while it is on its way.
        .children(whole.as_ref().map(|whole| {
            let ready = whole.is_here() && !app.travels();
            picture(whole, "wide")
                .opacity(if ready { 1.0 } else { 0.0 })
                .opacity_motion(motion::SLOW_EFFECTS)
        }))
        .children(app.film());
    // Where words are it is gone, and they are read on what lies behind the page as they are
    // elsewhere.
    let foot = layout.floating() + WORDS;
    let high = layout.height.max(1.0);
    let ends = 1.0 - (foot + space::S) / high;
    let cover = el()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .mask_linear(std::f32::consts::PI, super::melting(ends - MELTS, ends))
        .child(cover);
    let cover = super::melt(cover, &layout, beside, MELTS);
    let edge = if layout.compact() {
        layout.class.margin()
    } else {
        space::HUGE
    };
    let words = col()
        .key(format!("wide words {}", track.id.0))
        .transition(motion::through())
        .absolute(edge, layout.height - foot)
        .w((layout.width - 2.0 * edge - beside).max(0.0))
        .child(line(&*track.title, type_scale::DISPLAY_SMALL, t.on_surface))
        .child(line(
            track.artist_line(),
            type_scale::TITLE_LARGE,
            t.on_surface_variant,
        ));
    el().w_full().h_full().child(cover).child(words)
}

/// The title and the artist over the bar.
const WORDS: f32 = 104.0;
/// How long the cover melts, in shares of the window.
const MELTS: f32 = 0.3;
