//! On or off.

use std::fmt;
use std::rc::Rc;

use rune::{Direction, Drag, DragHandler, El, IntoPressHandler, Phase, TxHandler};

use super::{Ground, RING, TARGET};
use crate::Stage;
use crate::grip::Grip;
use crate::material3::{MotionScheme, state};

/// `SwitchTokens.kt`.
const TRACK: [f32; 2] = [52.0, 32.0];
const OUTLINE: f32 = 2.0;
const HANDLE: [f32; 2] = [16.0, 24.0];
const PRESSED: f32 = 28.0;
/// How far the middle of the handle goes from one side to the other.
const WAY: f32 = TRACK[0] - TRACK[1];
/// A hand that lets go faster than this, in points a second, throws the handle to the side it goes
/// to. A slower one leaves it to the nearer side. `AnchoredDraggableMinFlingVelocity` and
/// `PositionalThreshold`, which `Switch.kt` uses:
/// <https://github.com/androidx/androidx/blob/androidx-main/compose/foundation/foundation/src/commonMain/kotlin/androidx/compose/foundation/gestures/AnchoredDraggable.kt>.
const FLING: f32 = 125.0;

/// A switch that lies on glass (`SwitchTokens.kt`).
///
/// Switched on, its track is opaque. Switched off, it lets the glass through, and its outline is an
/// ink of the glass. So both can be seen whatever moves behind.
///
/// A press turns it over, and a hand can take the handle along to the other side. What it does then
/// is what a press does, and only where the hand lets go on the other side.
///
/// ```
/// use rune::{Color, El, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Switch, Toolbar};
/// use rusty_glass::material3::Seed;
///
/// struct Camera { glass: Stage, grid: bool }
///
/// fn options(camera: &Camera) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(true);
///     let mut group = camera.glass.group("options");
///     let grid = Switch::new("grid", "Grid", camera.grid)
///         .on_press(|camera: &mut Camera| camera.grid = !camera.grid);
///     let bar = Toolbar::new(&scheme, "options", "Options")
///         .child(|ground| grid.on(ground))
///         .el(&mut group);
///     group.el(row().child(bar))
/// }
/// # let _ = options(&Camera { glass: Stage::new(), grid: true });
/// ```
pub struct Switch {
    key: String,
    label: String,
    on: bool,
    disabled: bool,
    press: Option<TxHandler>,
}

impl fmt::Debug for Switch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Switch")
            .field("key", &self.key)
            .field("on", &self.on)
            .finish_non_exhaustive()
    }
}

impl Switch {
    /// A switch named `label`, which is `on` or not. `key` tells it from the other switches of its
    /// group, or of the window where it is on no piece of glass.
    pub fn new(key: &str, label: impl Into<String>, on: bool) -> Self {
        Self {
            key: key.to_owned(),
            label: label.into(),
            on,
            disabled: false,
            press: None,
        }
    }

    /// Greys it out and stops it from answering.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// What a press does. Any handler that [`El::on_press`](rune::El::on_press) takes.
    #[must_use]
    pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.press = Some(handler.into_tx_handler());
        self
    }

    /// The switch on its ground.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(self, ground: &Ground<'_>) -> El {
        let scheme = ground.scheme();
        let [width, height] = TRACK;
        let [small, large] = HANDLE;
        let quiet = ground.quiet();
        let (track, outline, side) = if self.on {
            // `DisabledSelectedTrackColor`: one that cannot be used has no colour.
            let track = if self.disabled {
                ground.line()
            } else {
                ground.accent(scheme.primary)
            };
            (track, track, large)
        } else {
            (ground.hovered(), quiet, small)
        };
        // At rest, and under the pointer or with the keyboard: `SelectedHoverHandleColor` and
        // `UnselectedHoverHandleColor`, which are those of focus and press as well.
        let [handle, met] = if self.on {
            [scheme.on_primary, scheme.primary_container].map(|ink| Ground::over(track, ink))
        } else {
            [quiet, ground.line()]
        };
        // It is laid out as large as a hand has it, and drawn as large as it is.
        let at = if self.on { WAY } else { 0.0 };
        let calm = ground.env().reduced_motion;
        let known = ground.scoped(&self.key);
        let (lives, alive) = ground
            .stage()
            .grip(&known, |grip| grip.hold(at, [side, PRESSED], calm));
        let face_of = |color| {
            let face = rune::el()
                .radius(PRESSED * 0.5)
                .motion(MotionScheme::EXPRESSIVE.fast_effects);
            if self.on {
                ground.filled_over(face, color, track)
            } else {
                ground.filled(face, color)
            }
        };
        let grip = face_of(handle)
            .size(PRESSED, PRESSED)
            .shrink_by(0.0)
            .pixel_snap(false)
            .live_scale(&lives.scale)
            // A colour of its own under the pointer. As a `group_fill` it would change at once with
            // the side, and not with the handle.
            .children((!self.disabled).then(|| {
                let over = face_of(met).w_full().h_full();
                over.group_opacity(0.0, 1.0)
            }));
        // What is before the handle has a length and not the handle a place, because that turns
        // with the direction everything is laid out in.
        let before = rune::el().shrink_by(0.0).live_width(&lives.at);
        let from = (height - PRESSED) * 0.5;
        let grip = rune::row()
            .absolute(from, from)
            .w(width - 2.0 * from)
            .instant_changes()
            .child(before)
            .child(grip);
        let mut face = rune::el()
            .size(width, height)
            .radius(height * 0.5)
            .motion(MotionScheme::EXPRESSIVE.fast_effects)
            .focus_ring(RING[0], RING[0], ground.line())
            .child(grip);
        face = ground.edged(face, OUTLINE, outline);
        face = if self.on {
            ground.filled(face, track)
        } else {
            face.fill(track)
        };
        if self.disabled {
            face = face.layer_opacity(state::DISABLED);
        }
        let switch = rune::row()
            .key(&*self.key)
            .size(width, TARGET)
            .center()
            .role("switch")
            .label(self.label)
            .checked(self.on)
            .disabled(self.disabled)
            .focusable(true)
            .press_on_return()
            .no_focus_ring()
            .hover_group()
            .child(ground.paced(face));
        let hand = Hand {
            stage: ground.stage().clone(),
            key: known,
            on: self.on,
        };
        let holder = hand.clone();
        let switch = switch
            .pressing_tracks_bounds()
            .on_pressing_change_any(move |down, _| {
                // The stage keeps the handle for as long as somebody has this.
                let _: &Rc<()> = &alive;
                holder.grip(|grip| grip.press(down));
            });
        match self.press {
            Some(press) if !self.disabled => hand.on(switch, press),
            _ => switch,
        }
    }
}

/// What a hand does with the handle.
#[derive(Clone)]
struct Hand {
    stage: Stage,
    key: String,
    on: bool,
}

impl Hand {
    fn grip<T>(&self, f: impl FnOnce(&mut Grip) -> T) -> T {
        self.stage.grip(&self.key, f)
    }

    fn on(self, switch: El, press: TxHandler) -> El {
        let (presses, dragged) = (self.clone(), press.clone());
        switch
            // A finger that goes across it moves the page.
            .touch_drag_axis(true)
            .on_drag_handler(DragHandler::from_erased(move |state, drag, tx| {
                if self.drag(drag) {
                    dragged.call(state, tx);
                }
            }))
            // A key, or what reads the window aloud. A hand has had its answer already.
            .on_press(TxHandler::from_erased(move |state, tx| {
                if tx.press_clicks() == 0 || !presses.grip(|grip| grip.answered()) {
                    press.call(state, tx);
                }
            }))
    }

    /// One event of a hand. Returns whether it turned the switch over.
    fn drag(&self, drag: &mut Drag) -> bool {
        // Toward the side where it is on.
        let onward = |points: f32| match drag.direction() {
            Direction::Rtl => -points,
            _ => points,
        };
        let (x, speed) = (onward(drag.x), onward(drag.velocity()[0]));
        let inside = (0.0..=drag.w).contains(&drag.x) && (0.0..=drag.h).contains(&drag.y);
        self.grip(|grip| match drag.phase {
            // Not held yet: of a press that a dialog takes away Rune can tell the end first, and a
            // handle held from here would never be let go.
            Phase::Down => {
                drag.data = x;
                false
            }
            Phase::Move => {
                grip.take();
                grip.lead(x - drag.data, WAY);
                false
            }
            Phase::Up => {
                let on = match grip.let_go(speed, WAY) {
                    _ if drag.cancelled() => self.on,
                    // It stayed where it was, and is a press like any other.
                    None => self.on != inside,
                    Some(_) if speed.abs() >= FLING => speed > 0.0,
                    Some(at) => at > WAY * 0.5,
                };
                on != self.on
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::event;

    /// A dialog that opens in the moment of a press takes the press away, and then the end of it can
    /// come before its beginning. The handle is not held for good by a hand that is not there, and
    /// the next hand has it as ever.
    #[test]
    fn a_press_that_was_taken_away_holds_no_handle() {
        let stage = Stage::new();
        let hand = |on| Hand {
            stage: stage.clone(),
            key: "switch".to_owned(),
            on,
        };
        let hold = |at| stage.grip("switch", |grip| grip.hold(at, [16.0, 28.0], false));
        let (lives, _alive) = hold(0.0);
        let mut end = event(Phase::Up, 10.0, 10.0);
        end.cancelled = true;
        assert!(!hand(false).drag(&mut end));
        assert!(!hand(false).drag(&mut event(Phase::Down, 10.0, 10.0)));
        let _again = hold(WAY);
        while stage.grip("switch", |grip| grip.step(1.0 / 60.0)) {}
        assert!((lives.at.get() - WAY).abs() < 0.01, "{}", lives.at.get());
        let mut drag = event(Phase::Down, 40.0, 40.0);
        hand(true).drag(&mut drag);
        for x in [37.0, 32.0] {
            (drag.phase, drag.x) = (Phase::Move, x);
            hand(true).drag(&mut drag);
            assert!((lives.at.get() - (WAY + x - 40.0)).abs() < 0.01);
        }
        drag.phase = Phase::Up;
        assert!(!hand(true).drag(&mut drag), "not half way yet");
        // A press after that is no drag.
        let mut press = event(Phase::Down, 40.0, 40.0);
        hand(true).drag(&mut press);
        press.phase = Phase::Up;
        assert!(hand(true).drag(&mut press));
    }
}
