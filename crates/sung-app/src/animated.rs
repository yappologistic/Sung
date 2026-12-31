//! Covers that move: a short film without sound in place of the picture, on the now playing page
//! and in the mini player.
//!
//! The engine finds it, reads it and says which picture is on. Here it is drawn over the cover that
//! stands still, which is there from the beginning and stays when the film does not come. As with
//! the ring, being asked is what makes it move, and it is asked only while the cover is seen and the
//! song plays. A pause leaves it at the picture it had. Only one of the two windows is on the screen
//! at a time, so there is one film and one picture of it for both.

use std::sync::Arc;

use rune::{El, Pixels, SurfaceFit, Tx, WakeKey, el};
use sung_language::tr;
use sung_model::{Command, Frame, Moving, MovingChoice, Status, Track, TrackId};
use sung_theme::motion;
use sung_ui::Item;

use crate::App;
use crate::app::Overlay;
use crate::files::Purpose;
use crate::menus;
use crate::overlays::Act;

/// How often it is asked for the picture that is on. A film has fewer, and the same one again
/// costs nothing.
const STEP: f64 = 1.0 / 60.0;

/// How often it is asked while the film is still looked for. Online that only begins when it is
/// asked for a picture, so that nothing is fetched for a cover that nobody sees.
const LOOK: f64 = 0.25;

/// The film on the page.
#[derive(Default)]
pub(crate) struct Animated {
    pixels: Pixels,
    /// Whose it is, and the number of the picture that is on.
    on: Option<(TrackId, u64)>,
    /// How it goes on, for what can wait for its next picture.
    pub(crate) runs: Runs,
}

/// Whether the film brings pictures of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Runs {
    /// There is none, or it stands.
    #[default]
    Not,
    /// It goes on, and its last picture is still on.
    On,
    /// It has just brought one.
    Next,
}

impl std::fmt::Debug for Animated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Animated")
            .field("on", &self.on)
            .finish_non_exhaustive()
    }
}

impl Animated {
    /// Takes the next picture if it is another one and whole.
    fn take(&mut self, of: &TrackId, frame: &Frame) -> bool {
        let same = self.on.as_ref();
        if same.is_some_and(|(whose, number)| whose == of && *number == frame.number) {
            return false;
        }
        let points = u64::from(frame.width) * u64::from(frame.height);
        if points == 0 || u64::try_from(frame.pixels.len()).ok() != points.checked_mul(4) {
            return false;
        }
        let first = same.is_none();
        self.pixels
            .set_shared(frame.width, frame.height, Arc::clone(&frame.pixels));
        self.on = Some((of.clone(), frame.number));
        first
    }
}

impl App {
    /// Goes on with the film, for the window that is on the screen. Returns whether it appears or
    /// goes.
    pub(crate) fn animate(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let player = &self.now.player;
        let of = player.track.as_ref().map(|track| track.id.clone());
        let settings = &self.now.settings;
        let here = !self.mini.open || settings.stage.mini_moves;
        let wanted = settings.moving_covers && here && !self.rests();
        self.animated.runs = Runs::Not;
        let looking = wanted && player.moving == Moving::Looking;
        let of = of.filter(|_| wanted && player.moving.is_there());
        let whose = self.animated.on.as_ref().map(|(whose, _)| whose);
        let other = whose.is_some() && whose != of.as_ref();
        if other {
            // The last song's, or one that is not wanted any more. Its picture is let go of too.
            self.animated = Animated::default();
        }
        let shown = if self.mini.open {
            self.mini.has_cover()
        } else {
            self.cover_shown() || self.is_cover_wide()
        };
        let seen = shown && tx.window_visible();
        let runs = seen && player.status == Status::Playing;
        if looking && runs {
            tx.wake_at_key(key, clock + LOOK);
            let _ = self.engine.frame();
        }
        let Some(of) = of.filter(|_| runs) else {
            return other;
        };
        tx.wake_at_key(key, clock + STEP);
        let frame = self.engine.frame();
        let number = |film: &Animated| film.on.as_ref().map(|(_, number)| *number);
        let was = number(&self.animated);
        let first = frame.is_some_and(|frame| self.animated.take(&of, &frame));
        let now = number(&self.animated);
        self.animated.runs = match now {
            None => Runs::Not,
            Some(_) if now == was => Runs::On,
            Some(_) => Runs::Next,
        };
        first | other
    }

    /// The film, to lie over the cover it belongs to.
    pub(crate) fn film(&self) -> Option<El> {
        self.animated.on.as_ref()?;
        Some(
            el().key("moving cover")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(&self.animated.pixels, SurfaceFit::Fill)
                .inert()
                .transition(motion::fade()),
        )
    }

    /// Says what moves the cover, in place of the menu it was asked for in.
    pub(crate) fn film_menu(&mut self, track: Arc<Track>, from: Option<Overlay>) {
        let at = menus::instead_of(from);
        self.overlay = Some(Overlay::Film { track, at });
    }
}

/// The line in the menu of the song that is on, while covers may move at all.
pub(crate) fn line(app: &App, track: &Arc<Track>) -> Option<(Item, Act)> {
    if !app.now.settings.moving_covers {
        return None;
    }
    let now = match app.now.player.moving {
        Moving::None => tr!("None"),
        Moving::Looking => tr!("Looking"),
        Moving::Beside | Moving::Online | Moving::Chosen => tr!("On"),
        Moving::Declined => tr!("Off"),
        Moving::Broken => tr!("File missing"),
    };
    let line = Item::new("menu film", &sung_assets::FILM, tr!("Moving cover"))
        .now(now)
        .leads();
    Some((line, Act::Film(Arc::clone(track))))
}

/// What there is to choose from.
pub(crate) fn lines(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let now = app.now.player.moving;
    let choice = |key: &str, label: &str, on: bool, said: Option<&str>| {
        let mut item = Item::bare(format!("film {key}"), label);
        if on {
            item.glyph = Some(&sung_assets::CHECK);
        }
        item.checked = on;
        item.now = said.map(ToOwned::to_owned);
        item
    };
    let found = match now {
        Moving::None => Some(tr!("None found")),
        Moving::Looking => Some(tr!("Looking")),
        Moving::Beside => Some(tr!("Beside the music")),
        Moving::Online => Some("Apple Music"),
        Moving::Chosen | Moving::Declined | Moving::Broken => None,
    };
    let own = matches!(now, Moving::Chosen | Moving::Broken);
    let missing = (now == Moving::Broken).then_some(tr!("Missing"));
    let send = |choice| Act::Send(Command::MoveCover(Arc::clone(track), choice));
    vec![
        (
            choice("found", tr!("Automatic"), found.is_some(), found),
            send(MovingChoice::Found),
        ),
        (
            choice("file", tr!("Choose a file"), own, missing),
            Act::File(Purpose::Film(Arc::clone(track))),
        ),
        (
            choice("still", tr!("Off"), now == Moving::Declined, None),
            send(MovingChoice::Still),
        ),
    ]
}
