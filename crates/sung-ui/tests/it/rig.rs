//! A window with one piece in it.

use rune::{AppSpec, Cx, El, ElementInfo, Env, Key, KeyEvent, Mods, Runtime, col};
use sung_theme::Theme;

/// Everything the pieces under test say happened.
pub(crate) struct State {
    view: fn(&State, &Theme) -> El,
    pub(crate) said: Vec<String>,
    pub(crate) place: sung_ui::Place,
}

fn build(state: &State, cx: &mut Cx<State>) -> El {
    cx.press_on_return();
    let piece = (state.view)(state, &Theme::neutral(false, false));
    col().w_full().h_full().items_start().child(piece)
}

pub(crate) struct Rig(Runtime<State>);

impl Rig {
    pub(crate) fn new(view: fn(&State, &Theme) -> El) -> Self {
        let state = State {
            view,
            said: Vec::new(),
            place: sung_ui::Place::default(),
        };
        let size = (600.0, 400.0);
        let app = AppSpec::without_init("Piece", size, build).with_state(state);
        let mut rig = Self(app.headless_runtime(size, Env::new(false, 1.0)));
        rig.wait(0.5);
        rig
    }

    pub(crate) fn wait(&mut self, seconds: f64) {
        let mut left = seconds;
        while left > 0.0 {
            self.0.frame(1.0 / 60.0);
            left -= 1.0 / 60.0;
        }
    }

    /// Draws so many frames, `apart` seconds from each other.
    pub(crate) fn frames(&mut self, count: usize, apart: f64) {
        for _ in 0..count {
            self.0.frame(apart);
        }
    }

    /// Presses and lets go, and draws nothing yet.
    pub(crate) fn tap(&mut self, key: &str) {
        let [x, y, w, h] = self.find(key).rect;
        let (x, y) = (x + w * 0.5, y + h * 0.5);
        self.0.pointer_move(x, y);
        self.0.pointer_down(x, y);
        self.0.pointer_up(x, y);
    }

    /// How much of an element is seen, given everything it stands in.
    pub(crate) fn opacity(&self, key: &str) -> f32 {
        let path = self.find(key).path;
        let around =
            |all: &ElementInfo| path == all.path || path.starts_with(&format!("{}/", all.path));
        let all = self.0.elements();
        all.iter()
            .filter(|el| around(el))
            .map(|el| el.opacity)
            .product()
    }

    pub(crate) fn find(&self, key: &str) -> ElementInfo {
        let mut all = self.0.elements();
        all.retain(|element| element.key.as_deref() == Some(key));
        all.pop().unwrap_or_else(|| panic!("no {key}"))
    }

    /// A control and everything in it.
    pub(crate) fn inside(&self, key: &str) -> Vec<ElementInfo> {
        let whole = self.find(key).path;
        let mut all = self.0.elements();
        all.retain(|element| element.path.starts_with(&whole));
        all
    }

    /// Presses a control and keeps it down.
    pub(crate) fn press(&mut self, key: &str) {
        let [x, y, w, h] = self.find(key).rect;
        self.0.pointer_move(x + w * 0.5, y + h * 0.5);
        self.0.pointer_down(x + w * 0.5, y + h * 0.5);
    }

    pub(crate) fn focus(&self) -> Option<String> {
        self.0
            .elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key)
    }

    /// Presses at a share of the control's width and lets go at another.
    pub(crate) fn drag(&mut self, key: &str, from: f32, to: f32) {
        let [x, y, w, h] = self.find(key).rect;
        let y = y + h * 0.5;
        self.0.pointer_move(x + w * from, y);
        self.0.pointer_down(x + w * from, y);
        self.wait(0.05);
        self.0.pointer_move(x + w * to, y);
        self.wait(0.05);
        self.0.pointer_up(x + w * to, y);
        self.wait(0.05);
    }

    pub(crate) fn click(&mut self, key: &str) {
        self.drag(key, 0.5, 0.5);
    }

    pub(crate) fn key(&mut self, key: Key) {
        let mods = Mods::default();
        self.0.key(KeyEvent { key, mods });
        self.wait(0.05);
    }

    pub(crate) fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.0.state.said)
    }

    pub(crate) fn state(&self) -> &State {
        &self.0.state
    }
}
