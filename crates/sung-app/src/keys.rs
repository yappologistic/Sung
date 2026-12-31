//! The keyboard, beyond what each control does with it.

use rune::{Key, KeyEvent, Mods, Tx};
use sung_language::tr;
use sung_model::{ALT, CTRL, Chord, Command, Press, Shortcut};

use crate::App;
use crate::actions::Acting;
use crate::app::{Face, Overlay, Side};
use crate::nav::{Destination, Page};
use crate::rebinding::{Rebinding, chord_of};

const IS_MAC: bool = cfg!(target_os = "macos");
/// How far an arrow key goes in the song, and with Shift.
const STEP: f64 = 10.0;
pub(crate) const FINE_STEP: f64 = 0.1;

/// Whether the key is held that shortcuts go with: Cmd on a Mac, Ctrl elsewhere.
pub(crate) fn with_ctrl(mods: Mods) -> bool {
    mods.cmd || (mods.ctrl && !IS_MAC)
}

/// Whether the key is held that belongs to the system: Super, and on a Mac Ctrl.
pub(crate) fn with_super(mods: Mods) -> bool {
    if IS_MAC { mods.ctrl } else { mods.logo }
}

/// Whether a key takes something out of a list. The one a Mac calls delete is Backspace.
pub(crate) fn takes_out(key: &Key) -> bool {
    *key == Key::Delete || (IS_MAC && *key == Key::Backspace)
}

/// The keys of a line that is the same for everybody, by the names they have here. The line is written in
/// the language that is shown.
pub(crate) fn named(keys: &str) -> String {
    keys.replace("Ctrl", tr(CTRL)).replace("Alt", tr(ALT))
}

/// Handles a key that nothing in focus wanted. Returns whether it meant something.
pub(crate) fn press(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    if app.size_key(key) {
        return true;
    }
    if key.key == Key::Left && key.mods == Mods::NONE && app.is_inside() {
        return app.leave_menu(tx);
    }
    if let Some(over) = &app.overlay {
        return matches!(over, Overlay::Cover { .. }) && app.view_key(key);
    }
    if app.is_new() {
        if key.key == Key::Escape {
            app.step_back();
        }
        return key.key == Key::Escape;
    }
    // The music and the places keep their keys: nothing has to be answered there.
    if app.looks_inside() && app.inside_key(key, tx) {
        return true;
    }
    app.untuck();
    app.touch(tx);
    if app.record_key(key) {
        tx.request_poll();
        return true;
    }
    // What is copied everywhere with this is copied here too, and nothing else can have it.
    if key.key == Key::Command('c') && !key.mods.shift {
        return app.copy_marked(tx);
    }
    if key.key == Key::Escape && key.mods == Mods::NONE {
        return app.close_top(tx);
    }
    match meant(app, key) {
        Some(shortcut) => perform(app, shortcut, tx),
        None => tenth(app, key, tx),
    }
}

/// What a key does, by the keys the person has. A letter does with Shift what it does without,
/// unless something else has that.
pub(crate) fn meant(app: &App, key: &KeyEvent) -> Option<Shortcut> {
    let chord = chord_of(key)?;
    let keys = &app.now.settings.desk.keys;
    let bare = Chord {
        shift: false,
        ..chord
    };
    let is_letter = matches!(chord.key, Press::Sign(_) | Press::Space);
    keys.does(chord)
        .or_else(|| keys.does(bare).filter(|_| is_letter))
}

/// Does it. Returns whether there was something to do.
pub(crate) fn perform(app: &mut App, shortcut: Shortcut, tx: &mut Tx) -> bool {
    let player = &app.now.player;
    match shortcut {
        Shortcut::PlayPause => app.send(Command::Toggle),
        Shortcut::Previous => app.send(Command::Previous),
        Shortcut::Next => app.send(Command::Next),
        Shortcut::Backward => app.seek_by(-STEP, tx),
        Shortcut::Forward => app.seek_by(STEP, tx),
        Shortcut::FineBackward => app.seek_by(-FINE_STEP, tx),
        Shortcut::FineForward => app.seek_by(FINE_STEP, tx),
        Shortcut::Louder => app.louder(1, tx),
        Shortcut::Quieter => app.louder(-1, tx),
        Shortcut::Mute => app.send(Command::Mute(!player.muted)),
        Shortcut::Like => app.like(),
        Shortcut::Shuffle => app.send(Command::Shuffle(!player.shuffle)),
        Shortcut::Repeat => app.cycle_repeat(),
        Shortcut::NowPlaying if app.full.is_some() => app.leave_full(tx),
        Shortcut::NowPlaying => app.show_full(Face::Cover, tx),
        Shortcut::Queue => app.toggle_side(Side::Queue, tx),
        Shortcut::Lyrics => app.toggle_side(Side::Lyrics, tx),
        Shortcut::Visualiser if app.full.is_some() => app.toggle_ring(),
        Shortcut::Stage if app.full.is_some() => app.next_scene(),
        Shortcut::Backdrop if app.full.is_some() => app.next_backdrop(),
        Shortcut::FillScreen if app.full.is_some() => app.turn_filling(tx),
        Shortcut::Visualiser | Shortcut::Stage | Shortcut::Backdrop | Shortcut::FillScreen => {
            return false;
        }
        Shortcut::MiniPlayer => app.turn_mini(tx),
        Shortcut::QuickActions => {
            app.overlay = Some(Overlay::Actions(Box::new(Acting::over(tx.focused()))));
        }
        Shortcut::Find if app.full.is_none() && *app.nav.page() == Page::Settings => {
            app.seek_setting("", tx);
        }
        Shortcut::Search | Shortcut::Find => app.go_search(tx),
        Shortcut::Home => app.go(Destination::Home, tx),
        Shortcut::SearchPage => app.go(Destination::Search, tx),
        Shortcut::Library => app.go(Destination::Library, tx),
        Shortcut::Discover => app.go(Destination::Discover, tx),
        Shortcut::Settings => app.open(Page::Settings, tx),
        Shortcut::Back => app.back(tx),
        Shortcut::ChooseAll => {
            let is_covered = app.full.is_some() || app.looks_inside();
            let Some(list) = app.list_shown().filter(|_| !is_covered) else {
                return false;
            };
            app.choose_all(&list);
        }
        Shortcut::Undo => app.send(Command::Undo),
        Shortcut::Keys => app.overlay = Some(Overlay::Keys(Rebinding::default())),
        Shortcut::Quit => app.leave(tx),
    }
    true
}

/// A digit by itself goes to that tenth of the song.
fn tenth(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    let Key::Text(text) = &key.key else {
        return false;
    };
    if with_ctrl(key.mods) || key.mods.alt || text.len() != 1 {
        return false;
    }
    let Some(digit) = text.chars().next().and_then(|c| c.to_digit(10)) else {
        return false;
    };
    let track = app.now.player.track.as_ref();
    let Some(all) = track.and_then(|track| track.duration) else {
        return false;
    };
    app.seek_to(all * digit / 10, tx);
    true
}

impl App {
    /// Goes to the search field, from wherever.
    fn go_search(&mut self, tx: &mut Tx) {
        if self.nav.at() == Destination::Search && !self.nav.can_go_back() {
            self.full = None;
            self.leave_inside();
            tx.focus_when_shown("search", false);
        } else {
            self.go(Destination::Search, tx);
        }
    }

    /// Closes the topmost thing that is open; with nothing open, goes back.
    fn close_top(&mut self, tx: &mut Tx) -> bool {
        // Marks that are out of sight go too, but nobody means them.
        let marked = self.marked.take().is_some() && self.lyrics_shown();
        if self.chosen.take().is_some() || marked {
            // Whatever the keyboard is on stays where it is.
        } else if self.full.is_none() && (self.stop_finding(tx) || self.stop_seeking(tx)) {
            // The list or the page is whole again.
        } else if self.close_stages(tx) {
            // Only that goes.
        } else if self.volume_open {
            self.volume_open = false;
            // Focus goes back to where it came from only if the keys had gone in there.
            if tx.focused().is_some() {
                tx.focus("bar volume", true);
            }
        } else if self.stop_filling(tx) {
            // The page stays.
        } else if self.full.is_some() {
            self.leave_full(tx);
        } else if self.side_shown().is_some() {
            self.side = None;
        } else if self.nav.can_go_back() {
            self.back(tx);
        } else {
            return false;
        }
        true
    }
}
