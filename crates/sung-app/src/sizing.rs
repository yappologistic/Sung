//! How large the interface is drawn: as the desktop asks for its text, or as the person chose, as
//! far as the window has room for it.
//!
//! All of it grows, not the text alone, as a page does in a browser. So every size in the theme
//! keeps its meaning, and a window that is drawn twice as large is laid out as one half as wide.

use std::cell::Cell;

use rune::{Cx, HasPopup, Key, KeyEvent};
use sung_language::{mark, tr};
use sung_model::{Command, Setting, Settings};
use sung_theme::metrics;
use sung_ui::{Button, Item, Look};

use crate::App;
use crate::app::{At, Overlay};
use crate::keys::named;
use crate::overlays::Act;
use crate::settings::{Entry, entry};

/// What the setting is called.
pub(crate) const NAME: &str = mark!("Interface size");
/// The button in Settings.
const BUTTON: &str = "set Interface size";

/// A window that lacks less than this, in points, has the room. Dividing and multiplying by a
/// size again is off by less.
const NEARLY: f32 = 0.01;

/// The size of what is on the screen, 1 being as designed.
#[derive(Debug)]
pub(crate) struct Sizing {
    /// What the desktop asks for its text.
    desktop: Cell<f32>,
    /// What the window was last drawn at.
    drawn: Cell<f32>,
    /// What was in effect when that was drawn, and the pixels to a point there were with it.
    then: Cell<(f32, f32)>,
}

impl Default for Sizing {
    fn default() -> Self {
        Self {
            desktop: Cell::new(1.0),
            drawn: Cell::new(1.0),
            then: Cell::new((1.0, 1.0)),
        }
    }
}

impl Sizing {
    /// What the desktop asks for, as far as there are sizes.
    fn system(&self) -> f32 {
        let [least, .., most] = Settings::SIZES;
        self.desktop.get().clamp(part(least), part(most))
    }

    /// The size in effect while a view is built that sees `scale` pixels to a point.
    ///
    /// A new size counts from the moment Rune has taken it, and a view may be built more than once
    /// before that. Rune does not say which it is, but the scale follows the size.
    fn in_effect(&self, scale: f32) -> f32 {
        let (drawn, (had, before)) = (self.drawn.get(), self.then.get());
        let taken = (scale - before * drawn / had).abs() <= (scale - before).abs();
        let size = if taken { drawn } else { had };
        self.then.set((size, scale));
        size
    }
}

/// A size of the interface in percent as one of 1.
pub(crate) fn part(percent: u8) -> f32 {
    f32::from(percent) / 100.0
}

/// A part of 1 as people read it.
fn words(size: f32) -> String {
    format!("{:.0}%", size * 100.0)
}

/// The size to draw at in a window that is `window` points large while it is drawn at `now`: the
/// one that is `asked` for, or else the largest step under it that leaves the least the interface
/// needs. A window that is too small at any size is not drawn smaller than designed for that.
///
/// It goes in steps, so that a window that is pulled larger draws its letters anew a few times and
/// not in every frame.
fn fitting(asked: f32, now: f32, window: (f32, f32)) -> f32 {
    let (wide, high) = metrics::WINDOW_MIN;
    let fits = |size: f32| {
        // The size it has is held a little longer than another is taken. On the very edge a
        // rounding would turn it back and forth for ever.
        let nearly = if size.to_bits() == now.to_bits() {
            2.0 * NEARLY
        } else {
            NEARLY
        };
        window.0 * now / size >= wide - nearly && window.1 * now / size >= high - nearly
    };
    if asked <= 1.0 || fits(asked) {
        return asked;
    }
    let steps = Settings::SIZES.into_iter().rev().map(part);
    let mut steps = steps.filter(|step| *step > 1.0 && *step < asked);
    steps.find(|step| fits(*step)).unwrap_or(1.0)
}

/// The step after a size, or before it.
fn step(from: f32, up: bool) -> Option<u8> {
    // In whole percent, for the desktop may ask for anything.
    let far = |percent: u8| f32::from(percent) - from * 100.0;
    let mut steps = Settings::SIZES.into_iter();
    if up {
        steps.find(|percent| far(*percent) > 0.5)
    } else {
        steps.rev().find(|percent| far(*percent) < -0.5)
    }
}

/// What a key does to a size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meant {
    Larger,
    Smaller,
    /// The one there is by itself.
    Usual,
}

/// What a key asks for. `None` if it is about something else.
fn meant(key: &KeyEvent) -> Option<Meant> {
    match key.key {
        Key::Command('0') => Some(Meant::Usual),
        _ if key.mods.alt => None,
        // The plus is the shifted equals sign on some keyboards and a key of its own on others.
        Key::Command('+' | '=') => Some(Meant::Larger),
        Key::Command('-' | '_') => Some(Meant::Smaller),
        _ => None,
    }
}

/// The size a key asks for where all is drawn at `now`, in percent, 0 being the one there is by
/// itself. `None` if the key asks for no size, or if there is no further one.
pub(crate) fn asked_by(key: &KeyEvent, now: f32) -> Option<u8> {
    match meant(key)? {
        Meant::Usual => Some(0),
        Meant::Larger => step(now, true),
        Meant::Smaller => step(now, false),
    }
}

impl App {
    /// The size that is asked for, whether the window has room for it or not.
    pub(crate) fn asked_size(&self) -> f32 {
        let chosen = self.now.settings.interface_size;
        chosen.map_or_else(|| self.sizing.system(), part)
    }

    /// Sets the size of the window that is about to be drawn, and returns how large that window
    /// is in points of this size.
    pub(crate) fn size_window(&self, cx: &mut Cx<Self>) -> (f32, f32) {
        self.sizing.desktop.set(cx.system_text_scale());
        let scale = cx.env().scale;
        let (window, now) = (cx.window_size(), self.sizing.in_effect(scale));
        let size = fitting(self.asked_size(), now, window);
        cx.zoom(size);
        let was = self.sizing.drawn.replace(size);
        if size.to_bits() != was.to_bits() {
            self.menus.rescaled(was / size);
        }
        // Rune builds the view again once it has taken the size. What this one asks for on the
        // way, covers above all, is to be what that one wants.
        let part = now / size;
        self.scale.set(self.first.scale(scale / part));
        (window.0 * part, window.1 * part)
    }

    /// One of the keys that make the interface larger or smaller, in effect wherever the keyboard
    /// is: who cannot read a dialog has to be able to do so there too. Returns whether it was one.
    pub(crate) fn size_key(&self, key: &KeyEvent) -> bool {
        match meant(key) {
            Some(Meant::Larger) => self.resize(true),
            Some(Meant::Smaller) => self.resize(false),
            Some(Meant::Usual) => self.send(Command::Set(Setting::InterfaceSize(None))),
            None => return false,
        }
        true
    }

    /// Goes a step up or down from the size that is seen. A step the window has no room for is
    /// not taken: nothing would be seen of it until the window is another one.
    pub(crate) fn resize(&self, up: bool) {
        let (seen, layout) = (self.sizing.drawn.get(), self.layout.get());
        let Some(percent) = step(seen, up) else {
            return;
        };
        let size = part(percent);
        let there = fitting(size, seen, (layout.width, layout.height));
        if there.to_bits() == size.to_bits() {
            self.send(Command::Set(Setting::InterfaceSize(Some(percent))));
        }
    }
}

/// The row in Settings.
pub(crate) fn row_of(app: &App) -> Entry {
    let t = &app.theme();
    let (asked, drawn) = (app.asked_size(), app.sizing.drawn.get());
    let chosen = app.now.settings.interface_size;
    let detail = if drawn < asked {
        Some(tr!("This window has room for {size}", size = words(drawn)))
    } else if chosen.is_none() && asked.to_bits() != 1.0_f32.to_bits() {
        Some(tr!("The system asks for {size}", size = words(asked)))
    } else {
        None
    };
    let name = chosen.map_or_else(|| tr!("System").to_owned(), |percent| words(part(percent)));
    let button = Button::new(t, BUTTON, name.as_str(), Look::Tonal)
        .build()
        .label(format!("{}, {name}", tr(NAME)))
        .has_popup(HasPopup::Menu)
        .on_press(|app: &mut App| {
            app.overlay = Some(Overlay::Size(At::Control(BUTTON.to_owned())));
        });
    entry(t, NAME, detail.as_deref(), button)
}

/// The sizes there are to choose from.
pub(crate) fn lines(app: &App) -> Vec<(Item, Act)> {
    let chosen = app.now.settings.interface_size;
    let line = |key: String, words: String, to: Option<u8>| {
        let mut item = Item::bare(key, words);
        if to == chosen {
            item.glyph = Some(&sung_assets::CHECK);
            item.checked = true;
        }
        (item, Act::Send(Command::Set(Setting::InterfaceSize(to))))
    };
    let (system, act) = line("size system".to_owned(), tr!("System").to_owned(), None);
    let steps = Settings::SIZES.map(|percent| {
        line(
            format!("size {percent}"),
            words(part(percent)),
            Some(percent),
        )
    });
    std::iter::once((system.now(words(app.sizing.system())), act))
        .chain(steps)
        .collect()
}

/// The keys in quick actions.
pub(crate) fn actions() -> [(Item, Act); 3] {
    let usual = Act::Send(Command::Set(Setting::InterfaceSize(None)));
    let larger = Item::new("act larger", &sung_assets::PLUS, tr!("Larger interface"));
    let smaller = Item::new("act smaller", &sung_assets::MINUS, tr!("Smaller interface"));
    [
        (larger.now(named(tr!("Ctrl+Plus"))), Act::Resize(true)),
        (smaller.now(named(tr!("Ctrl+Minus"))), Act::Resize(false)),
        (
            Item::new(
                "act usual size",
                &sung_assets::UNDO,
                tr!("Usual interface size"),
            )
            .now(named(tr!("Ctrl+0"))),
            usual,
        ),
    ]
}
