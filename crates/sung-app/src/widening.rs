//! The pane of the queue and the words, made wider and narrower by the handle beside it.

use rune::{Drag, El, Phase, Tx};
use sung_language::tr;
use sung_model::{Command, Setting};
use sung_theme::metrics;
use sung_ui::pane_handle;

use crate::App;
use crate::app::Side;
use crate::layout::Layout;

/// The width the pane is given by hand, until the engine has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Widening {
    /// As in the settings: 0 is as wide as it is by itself.
    width: u16,
    /// How wide it was when the pointer took the handle, while it has it.
    held: Option<f32>,
}

/// What a width is in the settings. Near the one the pane has by itself, which is `usual`, it is
/// that one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to a few hundred points"
)]
fn kept(width: f32, usual: f32, [least, most]: [f32; 2]) -> u16 {
    let width = width.clamp(least, most);
    if (width - usual).abs() < metrics::PANE_SNAP {
        0
    } else {
        width.round() as u16
    }
}

impl App {
    /// How wide the pane was made, or 0.
    pub(crate) fn side_width(&self) -> u16 {
        let set = self.now.settings.side_width;
        self.widening.map_or(set, |now| now.width)
    }

    /// Whether the pointer has the handle. The edges are where it is then, and do not follow it on
    /// a spring.
    pub(crate) fn is_widening(&self) -> bool {
        self.widening.is_some_and(|now| now.held.is_some())
    }

    /// Forgets the width given by hand once the engine has it. While a key is held the engine is
    /// some widths behind, and those are not shown again.
    pub(crate) fn settle_width(&mut self) {
        let set = self.now.settings.side_width;
        let is_set = |now: &Widening| now.held.is_none() && now.width == set;
        if self.widening.as_ref().is_some_and(is_set) {
            self.widening = None;
        }
    }

    fn drag_side(&mut self, drag: &Drag, tx: &mut Tx) {
        let layout = self.layout.get();
        let Some(side) = layout.side else {
            self.widening = None;
            return;
        };
        let held = self.widening.and_then(|now| now.held);
        let from = held
            .filter(|_| drag.phase != Phase::Down)
            .unwrap_or(side.width);
        let mut width = self.side_width();
        if drag.phase == Phase::Move {
            width = kept(from - drag.dx, layout.class.side_pane(), layout.side_room);
        }
        if drag.phase != Phase::Up {
            self.widening = Some(Widening {
                width,
                held: Some(from),
            });
        } else if drag.cancelled() || width == self.now.settings.side_width {
            self.widening = None;
            tx.animated();
        } else {
            self.make_wide(width);
        }
    }

    /// Gives the pane a width that stays.
    fn make_wide(&mut self, width: u16) {
        let is_new = width != self.now.settings.side_width;
        self.widening = is_new.then_some(Widening { width, held: None });
        self.send(Command::Set(Setting::SideWidth(width)));
    }

    /// Makes the pane as wide as `width` says of what it was asked to be last, which is not drawn
    /// yet when a key comes twice in one frame.
    fn widen(&mut self, width: impl Fn(f32) -> f32) {
        let layout = self.layout.get();
        let now = layout.wide(self.side_width());
        let width = kept(width(now), layout.class.side_pane(), layout.side_room);
        self.make_wide(width);
    }
}

/// The handle before the pane that shows `side`.
pub(crate) fn handle(app: &App, layout: &Layout, side: Side) -> Option<El> {
    let pane = layout.side?;
    let label = match side {
        Side::Lyrics => tr!("Width of the lyrics"),
        Side::Queue => tr!("Width of the queue"),
    };
    let main = layout.main.width;
    let both = main + pane.width;
    let [least, most] = layout.side_room;
    // Its value is the width of the pane before it, as for every separator (W3C, window splitter
    // pattern): the right arrow moves it to the right.
    let handle = pane_handle(&app.theme(), "side handle", label, app.is_widening())
        .range_value(main.into(), (both - most).into(), (both - least).into())
        .range_step(metrics::PANE_STEP.into())
        .a11y_value(tr!("{count} points", count = format!("{:.0}", pane.width)))
        .on_drag(|app: &mut App, drag: &mut Drag, tx: &mut Tx| app.drag_side(drag, tx))
        .on_double_press(|app: &mut App| app.make_wide(0))
        .on_step(|app: &mut App, steps, _: &mut Tx| {
            #[expect(clippy::cast_precision_loss, reason = "ten at most")]
            let by = steps as f32 * metrics::PANE_STEP;
            app.widen(|now| now - by);
        })
        .on_step_limit(move |app: &mut App, end, _: &mut Tx| {
            app.widen(|_| if end { least } else { most });
        })
        .on_set_value(move |app: &mut App, wide, _: &mut Tx| {
            #[expect(clippy::cast_possible_truncation, reason = "a width")]
            app.widen(|_| both - wide as f32);
        });
    Some(handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_the_usual_width_it_is_the_usual_one() {
        let kept = |width| kept(width, 360.0, [320.0, 640.0]);
        assert_eq!([353.0, 360.0, 367.9].map(kept), [0; 3]);
        assert_eq!([352.0, 368.0, 500.4].map(kept), [352, 368, 500]);
        assert_eq!([-1e9, 1e9].map(kept), [320, 640]);
    }
}
