//! The mini player: a small window with the song and its controls, in place of the large one.
//!
//! It is a window of its own, not the large one made small. A tiling desktop gives a window its
//! place when it appears, and lets one float that cannot change its size. Both draw the same
//! state, and only one of them is on the screen.

mod shapes;

use std::fmt;
use std::sync::{Arc, OnceLock};

use rune::{
    AppHandle, Cx, El, Key, KeyEvent, SharedWindowSpec, Tx, WindowHandle, WindowOptions, col, el,
    icon, row,
};
use rusty_glass::{GlassCompositor, Stage};
use sung_assets::EXPAND;
use sung_language::tr;
use sung_model::{Loadable, MiniShape, Shortcut, Status, Track};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::{line, message, runs_left, weighed};

use crate::App;
use crate::parts::{Slot, song_cover};
use crate::player::{self, Buttons, seek};
use crate::sweep::{Place, Setting, Which};
use crate::window::TITLE;
use crate::words;

/// Shows and hides the windows from inside them.
#[derive(Clone, Default)]
pub(crate) struct Desk {
    /// Filled in once there is one.
    large: Arc<OnceLock<AppHandle<App>>>,
    /// The last one there was, which may be closed.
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

    /// Brings the window to the front, with the token of the desktop that allows it.
    pub(crate) fn come(&self, token: Option<String>) {
        match (self.large.get(), token) {
            (Some(handle), Some(token)) => handle.activate(token),
            (Some(handle), None) => handle.open(),
            (None, _) => {}
        }
    }

    /// Tells the keys in the menu bar.
    #[cfg(target_os = "macos")]
    pub(crate) fn name_keys(&self, keys: &sung_model::Keys) {
        if let Some(handle) = self.large.get() {
            // It only refuses two items with one name, and those are written in `bar`.
            let _ = handle.set_menu(crate::bar::items(keys));
        }
    }

    /// Whether a small window is there yet, while [`Mini::open`] says that none is wanted. Rune
    /// opens no second one beside it and tells nobody, which would leave no window at all.
    fn is_leaving(&self) -> bool {
        self.small.as_ref().is_some_and(|small| !small.is_closed())
    }

    /// Closes the large window, which is hidden while there is a small one.
    pub(crate) fn close(&self) {
        if let Some(handle) = self.large.get() {
            handle.close();
        }
    }
}

/// What the mini player keeps.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing that is or is not so by itself"
)]
#[derive(Debug)]
pub(crate) struct Mini {
    /// Whether it is there and the large window is not.
    pub(crate) open: bool,
    /// How large it is drawn, 1 being as designed. The window has its size for as long as it is
    /// there, so this has one too.
    pub(crate) size: f32,
    /// Whether that was chosen for this shape alone.
    sized: bool,
    /// The shape its window was last made for.
    shape: MiniShape,
    /// Whether the pointer is over it, or has yet to be there for the first time.
    near: bool,
    /// Whether the choice of shapes lies over it.
    choosing: bool,
    pub(crate) desk: Desk,
    /// Its glass. A stage belongs to one window.
    stage: Stage,
}

impl Default for Mini {
    fn default() -> Self {
        Self {
            open: false,
            size: 1.0,
            sized: false,
            shape: MiniShape::Card,
            near: true,
            choosing: false,
            desk: Desk::default(),
            stage: Stage::default(),
        }
    }
}

impl Mini {
    /// Whether the shape it has shows the cover of the song.
    pub(crate) fn has_cover(&self) -> bool {
        matches!(self.shape, MiniShape::Card | MiniShape::Square)
    }
}

impl App {
    /// The mini player in place of the window, or the other way round.
    ///
    /// Each window still has the keyboard for a moment after it was told to go, so the one that
    /// this is called from is not always the one to close.
    pub(crate) fn turn_mini(&mut self, tx: &mut Tx) {
        if self.mini.open {
            self.leave_mini();
        } else if self.now.player.track.is_some() && !self.mini.desk.is_leaving() {
            self.overlay = None;
            self.volume_open = false;
            self.mini.open = true;
            (self.mini.near, self.mini.choosing) = (true, false);
            let window = spec(self.size_mini());
            self.mini.desk.small = Some(tx.open_shared_window(window));
            self.hides();
            self.mini.desk.show(false);
        }
    }

    /// Takes the size and the shape the mini player is to have now, and returns how large its
    /// window is with that.
    pub(crate) fn size_mini(&mut self) -> (f32, f32) {
        self.mini.shape = self.mini_shape();
        self.mini.size = self.mini_asked();
        self.mini.sized = self.now.settings.stage.mini_size(self.mini.shape).is_some();
        window_of(self.mini.shape, self.mini.size)
    }

    /// The size that was chosen for this shape, or the one of the interface.
    fn mini_asked(&self) -> f32 {
        let chosen = self.now.settings.stage.mini_size(self.mini_shape());
        chosen.map_or_else(|| self.asked_size(), crate::sizing::part)
    }

    /// Another shape or size was chosen: the window becomes that large. Returns whether it does.
    fn reshape_mini(&mut self, tx: &mut Tx) -> bool {
        let same = self.mini.shape == self.mini_shape()
            && self.mini.size.to_bits() == self.mini_asked().to_bits();
        // What the large one is drawn at belongs to the large one, unless a size was chosen here.
        let chosen = self
            .now
            .settings
            .stage
            .mini_size(self.mini_shape())
            .is_some();
        let sized = chosen || self.mini.sized;
        if same || (self.mini.shape == self.mini_shape() && !sized) {
            return false;
        }
        let size = self.size_mini();
        tx.set_window_size_limits(Some(size), Some(size));
        tx.resize_window_instant(size);
        true
    }

    /// Brings the large window back from wherever this is called, for something only it can show.
    pub(crate) fn leave_mini(&mut self) {
        if !std::mem::take(&mut self.mini.open) {
            return;
        }
        self.mini.desk.show(true);
        if let Some(small) = &self.mini.desk.small {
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

/// How large the window of a `shape` is where that is drawn at `size`.
fn window_of(shape: MiniShape, size: f32) -> (f32, f32) {
    let (wide, high) = shapes::size_of(shape);
    // A window has whole points, and one too few would cut the edge. A hundredth is a rounding.
    let whole = |side: f32| (side * size - 0.01).ceil();
    (whole(wide), whole(high))
}

/// The window's description, `size` large.
fn spec(size: (f32, f32)) -> SharedWindowSpec<App> {
    let spec = SharedWindowSpec::new("mini", TITLE, size, view);
    #[cfg(target_os = "macos")]
    let spec = spec.chrome(crate::window::TITLED);
    spec
        // What cannot change its size floats on a tiling desktop. The limits alone say that: Rune
        // holds a window that is not `resizable` at its first size, and another shape needs another.
        .options(WindowOptions::default().min_size(size).max_size(size))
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
pub(crate) fn poll(app: &mut App, clock: f64, tx: &mut Tx) -> bool {
    app.reshape_mini(tx) | app.poll_mini(clock, tx)
}

/// The desktop closed it. That closes Sung, as closing the large window does.
fn closed(app: &mut App, tx: &mut Tx) {
    if std::mem::take(&mut app.mini.open) {
        app.close_mini(tx);
    }
}

/// The keys that mean something here. The others are about what is not on the screen.
pub(crate) fn press(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    if app.mini.choosing && key.key == Key::Escape {
        app.turn_shapes(false, tx);
        return true;
    }
    if key.key == Key::Tab && !app.mini.near {
        // What was away for the pointer comes back for the keyboard.
        app.mini.near = true;
        tx.animated();
        tx.focus_when_shown("bar play", true);
        return true;
    }
    if app.mini_size_key(key) {
        return true;
    }
    if key.key == Key::Escape && !key.mods.ctrl && !key.mods.alt {
        app.leave_mini();
        return true;
    }
    match crate::keys::meant(app, key) {
        Some(Shortcut::Quit) => app.leave(tx),
        Some(Shortcut::Stage) => app.set_mini_shape(app.mini_shape().next()),
        Some(
            Shortcut::MiniPlayer
            | Shortcut::PlayPause
            | Shortcut::Previous
            | Shortcut::Next
            | Shortcut::Backward
            | Shortcut::Forward
            | Shortcut::FineBackward
            | Shortcut::FineForward
            | Shortcut::Louder
            | Shortcut::Quieter
            | Shortcut::Mute
            | Shortcut::Like
            | Shortcut::Shuffle
            | Shortcut::Repeat,
        ) => return crate::keys::press(app, key, tx),
        // A digit is a place in the song.
        None if matches!(key.key, Key::Text(_)) => return crate::keys::press(app, key, tx),
        _ => return false,
    }
    true
}

/// Draws it in the shape that was chosen.
pub(crate) fn view(app: &App, cx: &mut Cx<App>) -> El {
    cx.zoom(app.mini.size);
    app.scale.set(cx.env().scale);
    crate::view::dress(app, cx);
    #[cfg(target_os = "macos")]
    sung_native::title::blend();
    app.mini.stage.set_env(app.glass.env());
    let t = &app.theme();
    let size = shapes::size_of(app.mini.shape);
    let ground = el()
        .key("mini")
        .size(size.0, size.1)
        .fill(t.surface)
        .role("region")
        .label(tr!("Mini player"))
        // It has no title bar to be moved by.
        .window_drag_only()
        .on_hover_change(|app: &mut App, over: bool, tx: &mut Tx| {
            app.mini.near = over;
            tx.animated();
        })
        .on_secondary_press(|app: &mut App, _: rune::PointerPress, tx: &mut Tx| {
            app.turn_shapes(true, tx);
        });
    let Some(track) = app.now.player.track.as_ref() else {
        return ground
            .center()
            .child(message(t, tr!("Nothing is playing"), None, None));
    };
    let content = match app.mini.shape {
        MiniShape::Card => card(app, t, track),
        MiniShape::Square => shapes::square(app, t, track),
        MiniShape::Strip => shapes::strip(app, t, track),
        MiniShape::Words => shapes::sung(app, t, track),
    };
    let choice = app.mini.choosing.then(|| shapes::choice(app, t, size));
    ground
        // In a place of its own, or all that follows would move up by one when it comes, and fly
        // from where the next one stands.
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .inert()
                .children(crate::playing::wash(app)),
        )
        .child(
            el().key(app.mini.shape.name())
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .child(content),
        )
        .children(choice)
        .motion(motion::DEFAULT_EFFECTS)
}

/// The cover, beside it the words over the buttons, and the slider under all of it.
fn card(app: &App, t: &Theme, track: &Track) -> El {
    let (width, _) = metrics::MINI;
    let side = metrics::MINI_COVER;
    let cover = song_cover(app, track.art.as_ref(), side, Slot::Page)
        .radius(shape::LARGE)
        .build()
        .key("mini cover")
        .children(app.film());
    let (second, ink) = match &app.now.player.status {
        Status::Failed(problem) => (words::song_problem(problem), t.on_surface),
        _ => (track.artist_line(), t.on_surface_variant),
    };
    let beside = width - side - 3.0 * space::L;
    let room = beside - metrics::TARGET - space::S;
    // The place of the sung line is kept, so nothing moves when it comes and goes.
    let sung = sung_line(app).map(|(at, words)| {
        // Light runs through it here as well. A line that runs left ends at the other side, where
        // it is cut.
        let sung = line(words, type_scale::BODY_MEDIUM, t.on_surface);
        let sung = if app.is_swept(at) && !runs_left(words) {
            let which = Which {
                place: Place::Stage,
                line: at,
                voice: None,
            };
            let style = weighed(type_scale::BODY_MEDIUM);
            let setting = Setting::whole(words, style, false).unwrapped();
            let inks = [t.on_surface, t.on_surface_variant];
            app.swept(which, words, setting, inks, sung.w(beside))
        } else {
            sung
        };
        el().child(sung)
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
                .label(tr!("Player"))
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
        .label(tr!("Show the whole window"))
        .on_press(App::leave_mini)
        .inked(icon(EXPAND.at(metrics::GLYPH), metrics::GLYPH).color(on_glass.on_surface))
        .el();
    let left = 2.0 * space::L + side;
    el().w_full()
        .h_full()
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
        .child(
            seek(app, t, track, width - 2.0 * space::L, false)
                .absolute(space::L, space::L + side + space::M),
        )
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

    /// It has one size at a time, or a tiling desktop would not let it float. It must still be one
    /// that can change: Rune held it at its first size as long as it was not `resizable`, and
    /// every other shape was cut off.
    #[test]
    fn its_window_can_take_the_size_of_another_shape() {
        let options = spec(metrics::MINI).options;
        assert_eq!(options.min_size, Some(metrics::MINI));
        assert_eq!(options.max_size, Some(metrics::MINI));
        assert!(options.resizable);
    }

    /// At every size the window holds all of it, and less than a point more.
    #[test]
    fn its_window_is_as_large_as_it_is() {
        for shape in MiniShape::ALL {
            let (across, tall) = shapes::size_of(*shape);
            assert_eq!(window_of(*shape, 1.0), (across, tall));
            for percent in 90..=200_u8 {
                let size = f32::from(percent) / 100.0;
                let (wide, high) = window_of(*shape, size);
                for (window, side) in [(wide, across), (high, tall)] {
                    let over = window - side * size;
                    assert!((-0.01..1.0).contains(&over), "{over} at {percent}");
                    assert_eq!(window.fract(), 0.0);
                }
            }
        }
    }
}
