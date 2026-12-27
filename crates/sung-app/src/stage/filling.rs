//! The now playing page over the whole screen, with nothing on it but itself.
//!
//! The person asks for it with a button on the page, with F or in quick actions. The desktop has the
//! last word on what a window fills: it may refuse, and it may end it. So nothing here goes by what
//! was asked for, only by how the window is.
//!
//! While a song plays and nobody does anything, the controls rest: they dissolve, the pointer goes,
//! and the page stands alone. Whatever a person does brings them back, and a press that finds none of
//! them does nothing else. One wake says when they rest, and none is asked for after that.

use std::cell::Cell;

use rune::{Cursor, Drag, El, Phase, PointerEvent, Tx, WakeKey, WheelEvent, col, el};
use sung_model::{Scene, Status, TrackId};
use sung_theme::{metrics, motion, space, type_scale};
use sung_ui::line;

use crate::App;
use crate::app::Face;

/// How long nobody does anything before the controls rest, in seconds.
const RESTS: f64 = 3.0;
/// How long a new song says its name while they do, in seconds.
const TELLS: f64 = 4.0;

/// Whether the page fills the screen, and what of it rests.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing that is or is not so by itself"
)]
#[derive(Debug, Default)]
pub(crate) struct Filling {
    /// It was asked for.
    on: bool,
    /// It was this that had the window fill the screen, so it is this that gives it back.
    own: bool,
    /// The window has filled the screen since.
    seen: bool,
    /// How the window is, as last drawn.
    whole: Cell<bool>,
    /// Whether the page was open when last looked at.
    open: bool,
    /// When somebody did something last.
    touched: Option<f64>,
    /// Where the pointer was: it is told of again when something else comes beneath it.
    pointer: [f32; 2],
    /// Whether a hand is on a slider.
    held: bool,
    rests: bool,
    /// The song that is on, and until when it says its name.
    song: Option<TrackId>,
    tells: Option<f64>,
}

impl App {
    /// Whether the page fills the screen because the person wants it to.
    pub(crate) fn fills(&self) -> bool {
        self.filling.on && self.filling.whole.get()
    }

    /// Whether the controls are out: they always are, but for a page that fills the screen.
    pub(crate) fn has_controls(&self) -> bool {
        !(self.filling.rests && self.fills())
    }

    /// Takes how the window is from the desktop.
    pub(crate) fn see_window(&self, whole: bool) {
        self.filling.whole.set(whole);
    }

    /// Has the page fill the screen, or gives the screen back.
    pub(crate) fn turn_filling(&mut self, tx: &mut Tx) {
        if self.fills() {
            self.unfill(tx);
        } else if self.full.is_some() {
            self.fill(tx);
        }
        tx.animated();
    }

    fn fill(&mut self, tx: &mut Tx) {
        let whole = self.filling.whole.get();
        self.filling.on = true;
        // A window that filled the screen before is the desktop's, and stays so afterwards.
        self.filling.own |= !whole;
        self.filling.seen = whole;
        self.filling.touched = Some(tx.clock());
        self.filling.rests = false;
        if !whole {
            tx.set_full_screen(true);
        }
    }

    /// Gives the screen back. The page stays.
    pub(super) fn unfill(&mut self, tx: &mut Tx) {
        if self.filling.own {
            tx.set_full_screen(false);
        }
        let filling = &mut self.filling;
        (filling.on, filling.own, filling.rests) = (false, false, false);
        filling.tells = None;
    }

    /// Escape gives the screen back before it closes the page. Returns whether it did.
    pub(crate) fn stop_filling(&mut self, tx: &mut Tx) -> bool {
        let fills = self.fills();
        if fills {
            self.unfill(tx);
        }
        fills
    }

    /// Somebody did something, which holds the controls or brings them back. Returns whether they
    /// were away.
    pub(crate) fn touch(&mut self, tx: &mut Tx) -> bool {
        let filling = &mut self.filling;
        if filling.on {
            filling.touched = Some(tx.clock());
            if filling.rests {
                tx.request_poll();
            }
        }
        filling.rests
    }

    /// A hand is on a slider for as long as it holds it.
    pub(crate) fn hold(&mut self, drag: &Drag, tx: &mut Tx) {
        self.filling.held = drag.phase != Phase::Up;
        self.touch(tx);
    }

    /// The pointer goes somewhere on a page that fills the screen.
    pub(crate) fn follow_pointer(&mut self, at: &PointerEvent, tx: &mut Tx) {
        let place = [at.window_x, at.window_y];
        let before = std::mem::replace(&mut self.filling.pointer, place);
        if before.map(f32::to_bits) == place.map(f32::to_bits) || !self.touch(tx) {
            tx.live_only();
        }
    }

    /// Whether the controls have to stay, whatever the time.
    fn is_busy(&self, tx: &Tx) -> bool {
        let plays = matches!(self.now.player.status, Status::Playing | Status::Loading);
        // Whoever reads the page with a screen reader or goes through it with the keyboard has no
        // pointer to bring them back with, and would lose what they are on.
        // The records are no control: they are what the page shows, and stay.
        let focused = tx.focused().filter(|_| tx.focus_visible());
        let on_one = focused.is_some_and(|key| key != "records");
        !plays
            || on_one
            || self.scenery.sheet
            || self.volume_open
            || self.overlay.is_some()
            || self.now.settings.stage.focus_ring
            || self.filling.held
            || tx.assistive_technology()
    }

    /// Follows the window and the time. Returns whether something looks different now.
    pub(crate) fn rest_controls(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let open = self.full.is_some() && !self.mini.open;
        let opened = open && !std::mem::replace(&mut self.filling.open, open);
        self.filling.open = open;
        if opened && !self.filling.on && self.now.settings.stage.fill {
            self.fill(tx);
        }
        if !self.filling.on {
            return false;
        }
        let ended = self.filling.seen && !self.filling.whole.get();
        if !open || ended {
            // Closed in whatever way, or the desktop took the window back.
            self.filling.own &= !ended;
            self.unfill(tx);
            return true;
        }
        if !self.filling.whole.get() {
            return false;
        }
        self.filling.seen = true;
        let song = self.now.player.track.as_ref().map(|track| track.id.clone());
        let another = song != self.filling.song;
        if another {
            self.filling.song = song;
        }
        let busy = self.is_busy(tx);
        if busy {
            self.filling.touched = Some(clock);
        }
        let due = *self.filling.touched.get_or_insert(clock) + RESTS;
        let rests = clock >= due;
        if !rests && !busy {
            // While they are in use there is nothing to wait for: what ends that is heard of.
            tx.wake_at_key(key, due);
        }
        if std::mem::replace(&mut self.filling.rests, rests) != rests {
            // They dissolve and form, whatever else asked for this picture.
            tx.animated();
            self.filling.tells = None;
            return true;
        }
        if !rests {
            return false;
        }
        if another {
            self.filling.tells = Some(clock + TELLS);
        }
        match self.filling.tells {
            Some(until) if clock < until => {
                tx.wake_at_key(key, until);
                another
            }
            told => {
                self.filling.tells = None;
                told.is_some()
            }
        }
    }

    /// Whether the page itself says what plays, so that nothing has to say it for the bar.
    fn says_song(&self) -> bool {
        let wide = self.layout.get().class.panes() > 1;
        let shown = wide || self.full == Some(Face::Cover);
        shown
            && match self.scene() {
                // One line at a time has the title until the first of them is sung.
                Scene::Words => self.line.is_none(),
                Scene::Film => false,
                _ => true,
            }
    }
}

/// `window`, which hears of whatever a hand does anywhere in it while the page fills the screen.
pub(crate) fn listens(app: &App, window: El) -> El {
    if !app.fills() {
        return window;
    }
    window.on_wheel(|app: &mut App, _: WheelEvent, tx: &mut Tx| {
        app.touch(tx);
        false
    })
}

/// What lies over the page while its controls rest: nothing to be seen, and no pointer either. The
/// first press brings them back and does nothing else.
pub(crate) fn veil(app: &App) -> Option<El> {
    if app.has_controls() {
        return None;
    }
    let back = |app: &mut App, tx: &mut Tx| {
        app.touch(tx);
    };
    Some(
        el().key("resting")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .cursor(Cursor::Hidden)
            .a11y_hidden()
            .on_press(back)
            .on_secondary_press(move |app: &mut App, _: rune::PointerPress, tx: &mut Tx| {
                back(app, tx);
            })
            // Whoever scrolls means the words, and `listens` hears of it.
            .wheel_passes_below(),
    )
}

/// The name of a new song, where the bar stood, if the page does not say it.
pub(crate) fn told(app: &App) -> Option<El> {
    let until = app.filling.tells.filter(|_| !app.has_controls());
    let track = app.now.player.track.as_ref();
    let (track, layout) = (track.filter(|_| until.is_some())?, app.layout.get());
    if app.says_song() {
        return None;
    }
    let t = &app.theme();
    let edge = if layout.compact() {
        layout.class.margin()
    } else {
        space::HUGE
    };
    Some(
        col()
            .key(format!("told {}", track.id.0))
            .pin(Some(edge), None, Some(edge), Some(space::XL))
            .h(metrics::PLAYER)
            .justify_center()
            .inert()
            .a11y_hidden()
            .transition(motion::fade())
            .child(line(&*track.title, type_scale::TITLE_LARGE, t.on_surface))
            .child(line(
                track.artist_line(),
                type_scale::BODY_LARGE,
                t.on_surface_variant,
            )),
    )
}
