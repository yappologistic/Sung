//! The loading indicator (M `/components/loading-indicator`, T `LoadingIndicatorTokens`).

use rune::{Color, El, LoopSpec, Shape, canvas, col};
use sung_language::tr;
use sung_theme::{Theme, metrics, motion, shape};

/// One turn, in seconds (S `LoadingIndicator.kt`, `GlobalRotationDurationMs`).
const TURN: f64 = 4.666;

/// The indicator for a page or a part of one. It stays out of sight for the first 200 ms, so
/// nothing flashes when the answer is quick.
pub fn loading(t: &Theme) -> El {
    col()
        .size(metrics::LOADING, metrics::LOADING)
        .center()
        .role("progressbar")
        .label(tr!("Loading"))
        .busy(true)
        .enter_delay(motion::LOADING_DELAY)
        .transition(motion::fade())
        .enter_in_instant()
        .child(loading_in(t.on_surface, metrics::LOADING_SHAPE))
}

/// The turning shape by itself, for inside a button.
///
/// Material morphs through seven shapes as it turns. This one keeps to the cookie that play
/// becomes, so waiting for a song and playing it look like the same thing.
pub fn loading_in(ink: Color, size: f32) -> El {
    canvas(Shape::new().fill_path(&shape::play(size, 1.6, 0.0), ink))
        .size(size, size)
        .a11y_hidden()
        .looping(LoopSpec::rotation(TURN))
}
