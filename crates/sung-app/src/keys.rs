//! The keyboard, beyond what each control does with it.

use rune::{El, Key, KeyEvent, Mods, Tx, col, row};
use sung_model::Command;
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Look, dialog, line, paragraph, scrolls};

use crate::App;
use crate::actions::Acting;
use crate::app::{Face, Overlay, Side};
use crate::nav::{Destination, Page};

/// How far an arrow key goes in the song, and with Shift.
const STEP: f64 = 10.0;
pub(crate) const FINE_STEP: f64 = 0.1;

/// What the keys do, as the help shows it.
const HELP: [(&str, &str); 24] = [
    ("Play or pause", "Space"),
    ("Back or forward 10 seconds", "Left, Right"),
    ("Back or forward 0.1 seconds", "Shift+Left, Right"),
    ("Go to a tenth of the song", "0 to 9"),
    ("Previous or next song", "Ctrl+Left, Ctrl+Right"),
    ("Volume", "Ctrl+Up, Ctrl+Down"),
    ("Mute", "M"),
    ("Quick actions", "Ctrl+Shift+P"),
    ("Search", "Ctrl+K"),
    ("Home, Search, Library", "Ctrl+1, 2, 3"),
    ("Queue", "Ctrl+L"),
    ("Lyrics", "Ctrl+Y"),
    ("Now playing", "F11"),
    ("Visualiser, on the playing page", "V"),
    ("Mini player", "Ctrl+M"),
    ("Back", "Alt+Left"),
    ("Add to queue, play next", "Ctrl+Enter, Shift+Enter"),
    ("Move a song", "Alt+Up, Alt+Down"),
    ("Go to a title in a list", "Its first letters"),
    ("Choose songs", "Ctrl+Space, Shift+Up, Down"),
    ("Choose all songs", "Ctrl+A"),
    ("Undo", "Ctrl+Z"),
    ("Find a setting, in Settings", "Ctrl+F"),
    ("Interface size", "Ctrl+Plus, Minus, 0"),
];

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
    app.untuck();
    let mods = key.mods;
    match (&key.key, mods.ctrl, mods.shift, mods.alt) {
        (Key::Escape, false, false, false) => return app.close_top(tx),
        (Key::Left, false, false, true) => app.back(tx),
        (Key::Left, true, false, false) => app.send(Command::Previous),
        (Key::Right, true, false, false) => app.send(Command::Next),
        (Key::Up, true, false, false) => app.louder(1, tx),
        (Key::Down, true, false, false) => app.louder(-1, tx),
        (Key::Left, false, shift, false) => app.seek_by(if shift { -FINE_STEP } else { -STEP }, tx),
        (Key::Right, false, shift, false) => app.seek_by(if shift { FINE_STEP } else { STEP }, tx),
        (Key::Command(letter), _, shift, false) => return control(app, *letter, shift, tx),
        (Key::Text(text), false, _, false) => return plain(app, text, tx),
        (key, false, false, false) if is_function(key, 1) => app.overlay = Some(Overlay::Keys),
        (key, false, false, false) if is_function(key, 11) => {
            if app.full.is_some() {
                app.leave_full(tx);
            } else {
                app.show_full(Face::Cover, tx);
            }
        }
        _ => return false,
    }
    true
}

fn is_function(key: &Key, number: u8) -> bool {
    matches!(key, Key::Function(n) if *n == number)
}

/// Ctrl and a letter.
fn control(app: &mut App, letter: char, shift: bool, tx: &mut Tx) -> bool {
    match letter.to_ascii_lowercase() {
        'a' => {
            let Some(list) = app.list_shown().filter(|_| app.full.is_none()) else {
                return false;
            };
            app.choose_all(&list);
        }
        'f' if app.full.is_none() && *app.nav.page() == Page::Settings => {
            app.seek_setting("", tx);
        }
        'k' | 'f' => app.go_search(tx),
        '1' => app.go(Destination::Home, tx),
        '2' => app.go(Destination::Search, tx),
        '3' => app.go(Destination::Library, tx),
        ',' => app.open(Page::Settings, tx),
        'l' => app.toggle_side(Side::Queue, tx),
        'y' => app.toggle_side(Side::Lyrics, tx),
        'z' => app.send(Command::Undo),
        'm' => app.turn_mini(tx),
        'p' if shift => {
            app.overlay = Some(Overlay::Actions(Box::new(Acting::over(tx.focused()))));
        }
        'j' if app.full.is_none() => app.show_full(Face::Cover, tx),
        'q' => tx.close_window(),
        _ => return false,
    }
    true
}

/// A letter by itself.
fn plain(app: &mut App, text: &str, tx: &mut Tx) -> bool {
    match text {
        " " => app.send(Command::Toggle),
        "m" | "M" => app.send(Command::Mute(!app.now.player.muted)),
        "v" | "V" if app.full.is_some() => app.toggle_ring(),
        "/" => app.go_search(tx),
        "?" => app.overlay = Some(Overlay::Keys),
        _ => {
            let digit = text.chars().next().and_then(|c| c.to_digit(10));
            let Some(digit) = digit.filter(|_| text.len() == 1) else {
                return false;
            };
            let track = app.now.player.track.as_ref();
            let Some(all) = track.and_then(|track| track.duration) else {
                return false;
            };
            app.seek_to(all * digit / 10, tx);
        }
    }
    true
}

impl App {
    /// Goes to the search field, from wherever.
    fn go_search(&mut self, tx: &mut Tx) {
        if self.nav.at() == Destination::Search && !self.nav.can_go_back() {
            self.full = None;
            tx.focus_when_shown("search", false);
        } else {
            self.go(Destination::Search, tx);
        }
    }

    /// Closes the topmost thing that is open; with nothing open, goes back.
    fn close_top(&mut self, tx: &mut Tx) -> bool {
        if self.chosen.take().is_some() {
            // Whatever the keyboard is on stays where it is.
        } else if self.full.is_none() && (self.stop_finding(tx) || self.stop_seeking(tx)) {
            // The list or the page is whole again.
        } else if self.volume_open {
            self.volume_open = false;
            // Focus goes back to where it came from only if the keys had gone in there.
            if tx.focused().is_some() {
                tx.focus("bar volume", true);
            }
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

/// The dialog that lists the keys.
pub(crate) fn help(app: &App) -> El {
    let t = &app.theme();
    let most = app.layout.get().height - metrics::DIALOG_REST;
    let lines = HELP.map(|(what, keys)| {
        row()
            .w_full()
            // On a narrow window what a long pair of keys does takes two lines.
            .min_h(metrics::SEEK_TIME)
            .gap(space::L)
            .center_y()
            .role("listitem")
            .child(
                paragraph(what, type_scale::BODY_MEDIUM, t.on_surface)
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(line(keys, type_scale::LABEL_MEDIUM, t.on_surface_variant).shrink_by(0.0))
    });
    let list = col()
        .w_full()
        .max_h(most)
        .child(col().w_full().role("list").label("Keys").children(lines));
    let close = Button::new(t, "close keys", "Close", Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", "Keys", scrolls(list), vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}
