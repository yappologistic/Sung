//! A value set with a slider: what the slider shows, and what was asked for that the engine has
//! not said yet.

use rune::{Drag, LiveText, Phase};
use sung_ui::{Place, value_at};

/// One such value. Belongs to the window and outlives the views that show it.
#[derive(Debug)]
pub(crate) struct Dial {
    from: f32,
    to: f32,
    /// The values there are lie this far apart.
    step: f32,
    say: fn(f32) -> String,
    /// Where the handle is.
    pub place: Place,
    /// The value in words.
    pub words: LiveText,
    /// The value asked for here that the engine has not confirmed yet.
    asked: Option<f32>,
    /// What it was when a pointer took the handle, while it holds it.
    held: Option<f32>,
}

impl Dial {
    /// A dial from one value to another in steps, with its value in words.
    pub(crate) fn new([from, to]: [f32; 2], step: f32, say: fn(f32) -> String) -> Self {
        Self {
            from,
            to,
            step,
            say,
            place: Place::default(),
            words: LiveText::new(""),
            asked: None,
            held: None,
        }
    }

    /// The value now, if the engine's is `set`.
    pub(crate) fn value(&self, set: f32) -> f32 {
        self.asked.unwrap_or(set)
    }

    /// A value in words.
    pub(crate) fn say(&self, value: f32) -> String {
        (self.say)(value)
    }

    /// The value at a share of the way.
    pub(crate) fn at(&self, share: f32) -> f32 {
        self.nearest(self.from + (self.to - self.from) * share)
    }

    /// The value so many steps from `value`.
    pub(crate) fn steps(&self, value: f32, steps: i32) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "at most a hundred")]
        self.nearest(value + steps as f32 * self.step)
    }

    fn nearest(&self, value: f32) -> f32 {
        let value = (value / self.step).round() * self.step;
        value.clamp(self.from, self.to)
    }

    fn show(&self, value: f32) {
        self.place.set((value - self.from) / (self.to - self.from));
        self.words.set((self.say)(value));
    }

    /// Takes what the engine says. Not while the handle is held: that would be an answer to
    /// where it was a moment ago.
    pub(crate) fn settle(&mut self, set: f32) {
        if self.held.is_none() {
            self.asked = None;
            self.show(set);
        }
    }

    /// Lets go of everything and shows what the engine says.
    pub(crate) fn drop(&mut self, set: f32) {
        self.held = None;
        self.settle(set);
    }

    /// Shows a value that is being asked for. Returns whether it is another one than before.
    pub(crate) fn ask(&mut self, value: f32, set: f32) -> bool {
        let new = (value - self.value(set)).abs() > self.step * 0.5;
        if new {
            self.asked = Some(value);
        }
        self.show(value);
        new
    }

    /// The value a drag stands for, on a slider this wide. A drag that is taken back stands for
    /// what there was before it.
    pub(crate) fn drag(&mut self, drag: &Drag, width: f32, set: f32) -> f32 {
        let before = *self.held.get_or_insert(self.asked.unwrap_or(set));
        if drag.phase == Phase::Up {
            self.held = None;
            if drag.cancelled() {
                return before;
            }
        }
        self.at(value_at(drag, width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dial() -> Dial {
        Dial::new([50.0, 200.0], 5.0, |value| value.to_string())
    }

    #[test]
    fn it_knows_only_whole_steps_between_its_ends() {
        let dial = dial();
        for (share, value) in [(0.0, 50.0), (0.32, 100.0), (1.0, 200.0)] {
            assert!((dial.at(share) - value).abs() < 0.001, "{share}");
        }
        assert!((dial.steps(100.0, 1) - 105.0).abs() < 0.001);
        assert!((dial.steps(195.0, 10) - 200.0).abs() < 0.001);
        assert!((dial.steps(50.0, -1) - 50.0).abs() < 0.001);
    }

    #[test]
    fn an_answer_to_an_older_question_does_not_move_a_held_handle() {
        let mut dial = dial();
        dial.held = Some(100.0);
        assert!(dial.ask(150.0, 100.0));
        dial.settle(125.0);
        assert!((dial.value(125.0) - 150.0).abs() < 0.001);
        dial.held = None;
        dial.settle(150.0);
        assert!((dial.value(150.0) - 150.0).abs() < 0.001);
        assert!(!dial.ask(150.0, 150.0), "it is there already");
    }
}
