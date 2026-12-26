//! The mini player: a small window with the song and its controls, in place of the large one.
//!
//! It is a window of its own, not the large one made small. A tiling desktop gives a window its
//! place when it appears, and lets one float that cannot change its size. Both draw the same
//! state, and only one of them is on the screen.

use std::fmt;
use std::sync::{Arc, OnceLock};

use rune::{
    AppHandle, Cx, El, Key, KeyEvent, SharedWindowSpec, Tx, WindowHandle, WindowOptions, col, el,
    icon, row,
};
use rusty_glass::{GlassCompositor, Stage};
use sung_assets::EXPAND;
use sung_model::{Loadable, Status};
use sung_theme::{metrics, motion, shape, space, type_scale};
use sung_ui::{line, message};

use crate::App;
use crate::parts::{Slot, song_cover};
use crate::player::{self, Buttons, seek};
use crate::window::TITLE;
use crate::words;

/// Shows and hides the windows from inside them.
#[derive(Clone, Default)]
pub(crate) struct Desk {
    /// Filled in once there is one.
    large: Arc<OnceLock<AppHandle<App>>>,
    small: Option<WindowHandle>,
}

impl fmt::Debug for Desk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Desk")
            .field(&self.large.get().is_some())
            .finish()
    }
}

impl Desk {
    pub(crate) fn hang(&self, handle: AppHandle<App>) {
        // A program opens its window once.
        let _ = self.large.set(handle);
    }

    fn show(&self, large: bool) {
        match self.large.get() {
            Some(handle) if large => handle.open(),
            Some(handle) => handle.hide(),
            None => {}
        }
    }
}

/// What the mini player keeps.
#[derive(Debug)]
pub(crate) struct Mini {
    /// Whether it is there and the large window is not.
    pub(crate) open: bool,
    /// How large it is drawn, 1 being as designed. The window has its size for as long as it is
    /// there, so this has one too.
    pub(crate) size: f32,
    pub(crate) desk: Desk,
    /// Its glass. A stage belongs to one window.
    stage: Stage,
}

impl Default for Mini {
    fn default() -> Self {
        Self {
            open: false,
            size: 1.0,
            desk: Desk::default(),
            stage: Stage::default(),
        }
    }
}

impl App {
    /// The mini player in place of the window, or the other way round.
    pub(crate) fn turn_mini(&mut self, tx: &mut Tx) {
        if self.mini.open {
            self.mini.open = false;
            self.mini.desk.show(true);
            tx.close_window();
        } else if self.now.player.track.is_some() {
            self.overlay = None;
            self.volume_open = false;
            self.mini.open = true;
            let window = spec(self.size_mini());
            self.mini.desk.small = Some(tx.open_shared_window(window));
            self.mini.desk.show(false);
        }
    }

    /// Takes the size the interface is to have for the mini player that opens now, and returns how
    /// large its window is with that.
    pub(crate) fn size_mini(&mut self) -> (f32, f32) {
        self.mini.size = self.asked_size();
        window_of(self.mini.size)
    }

    /// Brings the large window back from wherever this is called, for something only it can show.
    pub(crate) fn leave_mini(&mut self) {
        if !std::mem::take(&mut self.mini.open) {
            return;
        }
        self.mini.desk.show(true);
        if let Some(small) = self.mini.desk.small.take() {
            small.close();
        }
    }

    /// Whether the mini player is there and the window is not.
    pub fn is_mini(&self) -> bool {
        self.mini.open
    }

    /// Where the glass of the mini player lives. See [`App::glass`].
    pub(crate) fn mini_glass(&self) -> &Stage {
        &self.mini.stage
    }
}

/// How large the window is where the interface is drawn at `size`.
fn window_of(size: f32) -> (f32, f32) {
    let (wide, high) = metrics::MINI;
    // A window has whole points, and one too few would cut the edge. A hundredth is a rounding.
    let whole = |side: f32| (side * size - 0.01).ceil();
    (whole(wide), whole(high))
}

/// The window's description, `size` large.
fn spec(size: (f32, f32)) -> SharedWindowSpec<App> {
    SharedWindowSpec::new("mini", TITLE, size, view)
        // What cannot change its size floats on a tiling desktop.
        .options(
            WindowOptions::default()
                .min_size(size)
                .max_size(size)
                .resizable(false),
        )
        .compositor(GlassCompositor::new(App::mini_glass))
        .poll(poll)
        .on_key(press)
        .on_close(closed)
        .on_open_failed(|app: &mut App, _, _| {
            app.mini.open = false;
            app.mini.desk.show(true);
        })
}

/// The large window is hidden, and what is hidden does not look at the clock.
pub(crate) fn poll(app: &mut App, _: f64, tx: &mut Tx) -> bool {
    app.poll_mini(tx)
}

/// The desktop closed it. That closes Sung, as closing the large window does.
fn closed(app: &mut App, tx: &mut Tx) {
    if app.mini.open {
        tx.quit();
    }
}

/// The keys that mean something here. The others are about what is not on the screen.
pub(crate) fn press(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    match (&key.key, key.mods.ctrl, key.mods.alt) {
        (Key::Escape, false, false) | (Key::Command('m' | 'M'), true, false) => app.turn_mini(tx),
        (Key::Command('q' | 'Q'), true, false) => tx.quit(),
        (Key::Left | Key::Right | Key::Up | Key::Down, _, false) | (Key::Text(_), false, false) => {
            // The slash and the question mark open something in the large window.
            if matches!(&key.key, Key::Text(text) if text == "/" || text == "?") {
                return false;
            }
            return crate::keys::press(app, key, tx);
        }
        _ => return false,
    }
    true
}

/// Draws it: the cover, beside it the words over the buttons, and the slider under all of it.
pub(crate) fn view(app: &App, cx: &mut Cx<App>) -> El {
    cx.zoom(app.mini.size);
    app.scale.set(cx.env().scale);
    crate::view::dress(app, cx);
    app.mini.stage.set_env(app.glass.env());
    let t = &app.theme();
    let (width, height) = metrics::MINI;
    let ground = el()
        .key("mini")
        .size(width, height)
        .fill(t.surface)
        .role("region")
        .label("Mini player")
        // It has no title bar to be moved by.
        .window_drag_only();
    let Some(track) = app.now.player.track.as_ref() else {
        return ground
            .center()
            .child(message(t, "Nothing is playing", None, None));
    };
    let side = metrics::MINI_COVER;
    let cover = song_cover(app, track.art.as_ref(), side, Slot::Page)
        .radius(shape::LARGE)
        .build()
        .key("mini cover");
    let (second, ink) = match &app.now.player.status {
        Status::Failed(problem) => (words::song_problem(problem), t.on_surface),
        _ => (track.artist_line(), t.on_surface_variant),
    };
    let beside = width - side - 3.0 * space::L;
    let room = beside - metrics::TARGET - space::S;
    // The place of the sung line is kept, so nothing moves when it comes and goes.
    let sung = sung_line(app).map(|(at, words)| {
        line(words, type_scale::BODY_MEDIUM, t.on_surface)
            .key(format!("mini line {at}"))
            .absolute(0.0, 0.0)
            .w(beside)
            .transition(motion::through())
    });
    let names = col()
        .key(format!("mini words {}", track.id.0))
        .transition(motion::through())
        .absolute(0.0, 0.0)
        .w(room)
        .child(line(&*track.title, type_scale::TITLE_MEDIUM, t.on_surface))
        .child(player::unseen(
            app,
            t,
            line(second, type_scale::BODY_MEDIUM, ink),
        ));
    let buttons = Buttons {
        app,
        t: &player::glass(app).1,
        page: false,
    };
    let mut group = app.mini.stage.group("mini");
    let (glass, on_glass) = player::glass(app);
    let controls = group
        .piece("mini controls", glass)
        .size(beside, metrics::MINI_CONTROLS)
        .pill()
        .child(
            row()
                .size(beside, metrics::MINI_CONTROLS)
                .center_y()
                .justify_between()
                .px(space::S)
                .role("toolbar")
                .label("Player")
                .child(buttons.like(track))
                .child(buttons.previous())
                .child(buttons.play())
                .child(buttons.next())
                .child(buttons.mute()),
        )
        .el();
    let large = group
        .piece("mini large", glass)
        .size(metrics::TARGET, metrics::TARGET)
        .pill()
        .label("Show the whole window")
        .on_press(|app: &mut App, tx: &mut Tx| app.turn_mini(tx))
        .inked(icon(EXPAND.at(metrics::GLYPH), metrics::GLYPH).color(on_glass.on_surface))
        .el();
    let left = 2.0 * space::L + side;
    let slider = width - 2.0 * space::L - 2.0 * metrics::SEEK_TIME;
    ground
        // In a place of its own, or all that follows would move up by one when it comes, and fly
        // from where the next one stands.
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .inert()
                .children(crate::playing::background(app)),
        )
        .child(cover.absolute(space::L, space::L))
        .child(
            el().absolute(left, space::L)
                .size(beside, 3.0 * space::XL)
                .child(names)
                .children(
                    sung.map(|line| el().absolute(0.0, metrics::MINI_LINE).w(beside).child(line)),
                ),
        )
        .child(
            group.el(el()
                .w_full()
                .h_full()
                .child(large.absolute(width - space::S - metrics::TARGET, space::S))
                .child(controls.absolute(left, space::L + side - metrics::MINI_CONTROLS))),
        )
        .child(seek(app, t, track, slider, false).absolute(space::L, space::L + side + space::M))
        .motion(motion::DEFAULT_EFFECTS)
}

/// The line being sung, and its number.
fn sung_line(app: &App) -> Option<(usize, &str)> {
    let at = app.line?;
    let Loadable::Ready(Some(lyrics)) = &*app.now.lyrics else {
        return None;
    };
    let words = &*lyrics.lines.get(at)?.text;
    (!words.is_empty()).then_some((at, words))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its time stood still once, because only the large window had a poll.
    #[test]
    fn its_window_looks_at_the_clock_itself() {
        assert!(spec(metrics::MINI).poll.is_some());
    }

    /// At every size the window holds all of it, and less than a point more.
    #[test]
    fn its_window_is_as_large_as_it_is() {
        assert_eq!(window_of(1.0), metrics::MINI);
        for percent in 90..=200_u8 {
            let size = f32::from(percent) / 100.0;
            let (wide, high) = window_of(size);
            for (window, side) in [(wide, metrics::MINI.0), (high, metrics::MINI.1)] {
                let over = window - side * size;
                assert!((-0.01..1.0).contains(&over), "{over} at {percent}");
                assert_eq!(window.fract(), 0.0);
            }
        }
    }
}
