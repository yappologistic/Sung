//! The wheel over a control that has a value.

use rune::{GesturePhase, WheelEvent};

/// How far two fingers go for what one notch of a wheel does. A notch scrolls a page by 120, but
/// from silence to full is twenty steps, and that far no hand goes on a trackpad.
const NOTCH: f32 = 40.0;

/// Counts whole steps out of a wheel, whose notches may come in fractions, and out of fingers,
/// which know no notches.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    left: f32,
}

impl Wheel {
    /// How many steps this event completes: more for the wheel turned away, less for towards.
    pub fn steps(&mut self, event: &WheelEvent) -> i32 {
        if event.phase == GesturePhase::Began {
            self.left = 0.0;
        }
        // Shift turns the wheel sideways for what scrolls. Here it is still the same wheel.
        let points = event.unrouted_dy.unwrap_or(event.dy);
        let turned = event.ticks.unwrap_or(points / NOTCH);
        if !turned.is_finite() {
            return 0;
        }
        if turned * self.left < 0.0 {
            self.left = 0.0;
        }
        let all = (self.left + turned).clamp(-100.0, 100.0);
        self.left = all.fract();
        #[expect(clippy::cast_possible_truncation, reason = "at most a hundred")]
        let steps = all.trunc() as i32;
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notch(ticks: f32) -> WheelEvent {
        let mut event = WheelEvent::default();
        event.ticks = Some(ticks);
        event.dy = ticks * 120.0;
        event
    }

    fn fingers(dy: f32) -> WheelEvent {
        let mut event = WheelEvent::default();
        event.dy = dy;
        event.precise = true;
        event
    }

    #[test]
    fn a_notch_is_a_step_and_parts_of_one_add_up() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.steps(&notch(1.0)), 1);
        assert_eq!(wheel.steps(&notch(-2.0)), -2);
        let quarters = [0.25; 8].map(|part| wheel.steps(&notch(part)));
        assert_eq!(quarters, [0, 0, 0, 1, 0, 0, 0, 1]);
    }

    #[test]
    fn fingers_that_turn_round_do_not_pay_back_first() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.steps(&fingers(39.0)), 0);
        assert_eq!(wheel.steps(&fingers(-39.0)), 0);
        assert_eq!(wheel.steps(&fingers(-1.0)), -1);
    }

    #[test]
    fn nonsense_moves_nothing() {
        let mut wheel = Wheel::default();
        for dy in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wheel.steps(&fingers(dy)), 0);
        }
        assert_eq!(wheel.steps(&fingers(f32::MAX)), 100);
        assert_eq!(wheel.steps(&fingers(40.0)), 1);
    }
}
