//! The page of keys: what each does, and the place to give it another. A press on a row has it
//! listen, and what is pressed then is its key.
//!
//! While a row listens every key goes to it before anything else hears of it, except those that
//! lead round the dialog: Tab, Return and Escape cannot be chosen, so they mean what they always do.

use rune::{El, Key, KeyEvent, Tx, col, el, row};
use sung_model::{Chord, Command, DeskChoice, Keys, Press, Refusal, Setting, Shortcut};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{Button, Look, dialog, heading, line, paragraph, ring, scrolls};

use crate::App;
use crate::app::Overlay;
use crate::keys::{named, with_ctrl, with_super};
use crate::settings::{Entry, entry};

/// What the page remembers.
#[derive(Debug, Default)]
pub(crate) struct Rebinding {
    /// What listens for another key.
    listening: Option<Listening>,
}

#[derive(Debug)]
struct Listening {
    shortcut: Shortcut,
    /// Which of its keys the next one replaces.
    place: usize,
    told: Told,
}

/// What came of the last key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Told {
    #[default]
    Nothing,
    /// It is needed for something else.
    Refused(Refusal),
    /// It is none that can be told apart from others.
    Unknown,
    /// It belongs to another, and can be taken from it.
    Taken(Chord, Shortcut),
}

/// Cmd with Space opens the search of a Mac.
const CHOOSES: &str = if cfg!(target_os = "macos") {
    "Shift+Space, Shift+Up, Down"
} else {
    "Ctrl+Space, Shift+Up, Down"
};

/// What always means the same, because it belongs to a list or is a row of keys.
const FIXED: [(&str, &str); 10] = [
    ("Go to a tenth of the song", "0 to 9"),
    ("Interface size", "Ctrl+Plus, Minus, 0"),
    ("Go through the records, play one", "Left, Right, Enter"),
    ("Go to a title in a list", "Its first letters"),
    ("Look inside an album or a playlist", "Space"),
    ("Choose songs", CHOOSES),
    ("Move a song", "Alt+Up, Alt+Down"),
    ("Add to queue", "Ctrl+Enter"),
    ("Play next", "Shift+Enter"),
    ("Mark lines of lyrics, copy them", "Shift+Click, Ctrl+C"),
];

/// Where a new heading begins.
const HEADS: [(Shortcut, &str); 3] = [
    (Shortcut::PlayPause, "Music"),
    (Shortcut::NowPlaying, "Views"),
    (Shortcut::ChooseAll, "Everything else"),
];

/// The chord somebody pressed. `None` for a key that has no name here or is held with a key of the system.
pub(crate) fn chord_of(event: &KeyEvent) -> Option<Chord> {
    let mods = event.mods;
    if with_super(mods) {
        return None;
    }
    let only = |text: &str| {
        let mut letters = text.chars();
        letters.next().filter(|_| letters.next().is_none())
    };
    let held = with_ctrl(mods);
    let (ctrl, key) = match &event.key {
        Key::Command(letter) => (true, Press::Sign(*letter)),
        // An input method may hand on several letters at once, which are a word and not a key.
        Key::Text(text) => (held, Press::Sign(only(text)?)),
        Key::Left => (held, Press::Left),
        Key::Right => (held, Press::Right),
        Key::Up => (held, Press::Up),
        Key::Down => (held, Press::Down),
        Key::Function(number) => (held, Press::Function(*number)),
        _ => return None,
    };
    Chord::new(ctrl, mods.shift, mods.alt, key)
}

/// Hears every key while a row listens. Returns whether it was for that.
pub(crate) fn capture(app: &mut App, event: &KeyEvent, _: &mut Tx) -> bool {
    let keys = std::sync::Arc::clone(&app.now.settings.desk.keys);
    let Some(Overlay::Keys(page)) = &mut app.overlay else {
        return false;
    };
    let Some(listening) = &mut page.listening else {
        return false;
    };
    let is_plain = !(event.mods.ctrl || event.mods.alt || event.mods.logo);
    match event.key {
        Key::Tab | Key::Enter | Key::Modifier { .. } if is_plain => return false,
        Key::Escape if is_plain => {
            page.listening = None;
            return true;
        }
        Key::Backspace | Key::Delete if is_plain => {
            app.drop_key();
            return true;
        }
        _ => {}
    }
    let shortcut = listening.shortcut;
    let Some(chord) = chord_of(event) else {
        listening.told = if with_super(event.mods) {
            Told::Refused(Refusal::Desktop)
        } else {
            Told::Unknown
        };
        return true;
    };
    match (shortcut.may_have(chord), keys.does(chord)) {
        (Err(why), _) => listening.told = Told::Refused(why),
        (Ok(()), Some(other)) if other != shortcut => {
            listening.told = Told::Taken(chord, other);
        }
        _ => app.take_key(chord),
    }
    true
}

impl App {
    /// Gives what listens this key, in the place it listens for.
    fn take_key(&mut self, chord: Chord) {
        let Some(Overlay::Keys(page)) = &mut self.overlay else {
            return;
        };
        let Some(Listening {
            shortcut, place, ..
        }) = page.listening.take()
        else {
            return;
        };
        let mut chords = self.now.settings.desk.keys.of(shortcut).to_vec();
        // One it has already only moves.
        chords.retain(|other| *other != chord);
        if place < chords.len() {
            chords.remove(place);
        }
        chords.insert(place.min(chords.len()), chord);
        self.choose_keys(DeskChoice::Keys(shortcut, chords));
    }

    /// Takes the key away for which it listens.
    fn drop_key(&mut self) {
        let Some(Overlay::Keys(page)) = &mut self.overlay else {
            return;
        };
        let Some(listening) = page.listening.take() else {
            return;
        };
        let shortcut = listening.shortcut;
        let mut chords = self.now.settings.desk.keys.of(shortcut).to_vec();
        if listening.place < chords.len() {
            chords.remove(listening.place);
            self.choose_keys(DeskChoice::Keys(shortcut, chords));
        }
    }

    fn choose_keys(&self, choice: DeskChoice) {
        self.send(Command::Set(Setting::Desk(choice)));
    }

    /// Has a row listen, or no longer.
    fn turn_row(&mut self, shortcut: Shortcut) {
        if let Some(Overlay::Keys(page)) = &mut self.overlay {
            let was = page.listening.take();
            page.listening = was
                .is_none_or(|was| was.shortcut != shortcut)
                .then_some(Listening {
                    shortcut,
                    place: 0,
                    told: Told::Nothing,
                });
        }
    }

    /// Has it listen for its first key or its second.
    fn turn_place(&mut self, place: usize) {
        if let Some(Overlay::Keys(page)) = &mut self.overlay
            && let Some(listening) = &mut page.listening
        {
            (listening.place, listening.told) = (place, Told::Nothing);
        }
    }
}

/// A key as it is drawn: words on a small plate.
fn cap(t: &Theme, words: &str) -> El {
    row()
        .shrink_by(0.0)
        .px(space::S)
        .py(space::XS)
        .radius(shape::SMALL)
        .fill(t.surface_container_highest)
        .child(line(words, type_scale::LABEL_MEDIUM, t.on_surface))
}

/// The keys of a row, or that it has none.
fn caps(t: &Theme, chords: &[Chord]) -> El {
    let none = chords
        .is_empty()
        .then(|| line("No key", type_scale::LABEL_MEDIUM, t.on_surface_variant));
    row()
        .shrink_by(0.0)
        .gap(space::XS)
        .center_y()
        .children(chords.iter().map(|chord| cap(t, &chord.to_string())))
        .children(none)
}

fn spoken(chords: &[Chord]) -> String {
    if chords.is_empty() {
        return "No key".to_owned();
    }
    let words: Vec<String> = chords.iter().map(ToString::to_string).collect();
    words.join(" or ")
}

/// A row that does nothing when it is pressed.
fn fixed(t: &Theme, title: &str, keys: &str) -> El {
    row()
        .w_full()
        .min_h(metrics::TARGET)
        .px(space::S)
        .gap(space::L)
        .center_y()
        .role("listitem")
        .child(
            paragraph(title, type_scale::BODY_MEDIUM, t.on_surface)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(line(keys, type_scale::LABEL_MEDIUM, t.on_surface_variant).shrink_by(0.0))
}

fn row_of(app: &App, t: &Theme, page: &Rebinding, shortcut: Shortcut) -> El {
    let chords = app.now.settings.desk.keys.of(shortcut);
    let title = shortcut.title();
    let listening = page
        .listening
        .as_ref()
        .filter(|now| now.shortcut == shortcut);
    let key = format!("key {}", shortcut.word());
    let face = row()
        .key(&key)
        .w_full()
        // On a narrow window what a long pair of keys does takes two lines.
        .min_h(metrics::TARGET)
        .px(space::S)
        .gap(space::L)
        .center_y()
        .radius(shape::SMALL)
        .role("button")
        .label(format!("{title}, {}", spoken(chords)))
        .expanded(listening.is_some())
        .focusable(true)
        .hover_fill(state::hover(t.on_surface))
        .press_fill(state::press(t.on_surface))
        .child(
            paragraph(title, type_scale::BODY_MEDIUM, t.on_surface)
                .grow(1.0)
                .min_w(0.0),
        )
        .children(listening.is_none().then(|| caps(t, chords)))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.turn_row(shortcut);
            tx.animated();
        });
    let row = col()
        .key(format!("{key} row"))
        .w_full()
        .role("listitem")
        .child(ring(t, face));
    match listening {
        Some(listening) => row
            .radius(shape::MEDIUM)
            .fill(t.surface_container)
            .pb(space::M)
            .child(panel(app, t, listening, chords)),
        None => row,
    }
}

/// What is under a row that listens: its places, what came of the last key, and what else can be
/// done.
fn panel(app: &App, t: &Theme, listening: &Listening, chords: &[Chord]) -> El {
    let shortcut = listening.shortcut;
    // One place more than there are keys, up to as many as there may be.
    let count = (chords.len() + 1).clamp(1, Keys::EACH);
    let places = (0..count).map(|place| {
        let on = place == listening.place;
        let had = chords.get(place).map(ToString::to_string);
        let (fill, ink) = if on {
            (t.secondary_container, t.on_secondary_container)
        } else {
            (t.surface_container_highest, t.on_surface_variant)
        };
        let words = match had {
            _ if on => "Press the keys".to_owned(),
            Some(had) => had,
            None => "Add a second".to_owned(),
        };
        let name = format!("key place {place}");
        let face = row()
            .h(metrics::BUTTON)
            .px(space::L)
            .center()
            // The one that waits is round, as what is chosen is in a group of buttons.
            .radius(if on {
                shape::full(metrics::BUTTON)
            } else {
                shape::SMALL
            })
            .motion(motion::FAST_SPATIAL)
            .fill(fill)
            .group_fill(state::hovered(fill, ink))
            .group_press()
            .press_fill(state::pressed(fill, ink))
            .child(line(&words, type_scale::LABEL_LARGE, ink))
            .child(sung_ui::ring_on(t, &name, shape::SMALL));
        row()
            .key(&name)
            .h(metrics::TARGET)
            .center_y()
            .role("radio")
            .checked(on)
            .label(words)
            .focusable(true)
            .no_focus_ring()
            .hover_group()
            .press_group()
            .child(face)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.turn_place(place);
                tx.animated();
            })
    });
    let (said, take) = match listening.told {
        Told::Nothing => {
            let now = chords.get(listening.place).filter(|_| chords.len() > 1);
            (now.map(|now| format!("In place of {now}")), None)
        }
        Told::Refused(why) => (Some(refused(why).to_owned()), None),
        Told::Unknown => (Some("That key cannot be used".to_owned()), None),
        Told::Taken(chord, other) => (
            Some(format!("{chord} is the key for “{}”", other.title())),
            Some(chord),
        ),
    };
    let mut buttons = Vec::new();
    if let Some(chord) = take {
        buttons.push(
            Button::new(t, "take key", "Use it here", Look::Tonal)
                .build()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.take_key(chord);
                    tx.animated();
                }),
        );
    }
    if listening.place < chords.len() {
        buttons.push(
            Button::new(t, "drop key", "Remove", Look::Text)
                .build()
                .on_press(|app: &mut App, tx: &mut Tx| {
                    app.drop_key();
                    tx.animated();
                }),
        );
    }
    if app.now.settings.desk.keys.is_changed(shortcut) {
        buttons.push(
            Button::new(t, "usual key", "Usual key", Look::Text)
                .build()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.turn_row(shortcut);
                    app.choose_keys(DeskChoice::UsualKeys(Some(shortcut)));
                    tx.animated();
                }),
        );
    }
    col()
        .key("key panel")
        .w_full()
        .px(space::S)
        .gap(space::S)
        .transition(motion::through())
        .child(
            row()
                .key("key places")
                .w_full()
                .flex_wrap()
                .gap(space::S)
                .role("radiogroup")
                .label("Keys")
                .children(places),
        )
        .children(said.map(|words| {
            paragraph(words, type_scale::BODY_MEDIUM, t.on_surface_variant)
                .key("key said")
                .role("status")
        }))
        .children((!buttons.is_empty()).then(|| {
            row()
                .key("key buttons")
                .w_full()
                .flex_wrap()
                .gap(space::S)
                .children(buttons)
        }))
}

fn refused(why: Refusal) -> &'static str {
    match why {
        Refusal::Desktop => "The desktop may keep that for itself",
        Refusal::Writing => "That is needed for writing",
        Refusal::Taken => "That does something else already",
    }
}

/// The dialog.
pub(crate) fn draw(app: &App, page: &Rebinding) -> El {
    let t = &app.theme();
    let most = app.layout.get().height - metrics::DIALOG_REST;
    let head = |words: &str| {
        el().w_full()
            .px(space::S)
            .pt(space::M)
            .pb(space::XS)
            .child(heading(words, type_scale::TITLE_SMALL, 3, t))
    };
    let mut list = Vec::new();
    for shortcut in Shortcut::ALL {
        if let Some((_, words)) = HEADS.iter().find(|(first, _)| first == shortcut) {
            list.push(head(words));
        }
        list.push(row_of(app, t, page, *shortcut));
    }
    list.push(head("Always the same"));
    list.extend(FIXED.map(|(title, keys)| fixed(t, title, &named(keys))));
    let list = col()
        .key("key list")
        .mx(-space::S)
        .self_stretch()
        .max_h(most)
        .child(col().w_full().role("list").label("Keys").children(list));
    let usual = (!app.now.settings.desk.keys.is_usual()).then(|| {
        Button::new(t, "usual keys", "All usual keys", Look::Text)
            .build()
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.overlay = Some(Overlay::Keys(Rebinding::default()));
                app.choose_keys(DeskChoice::UsualKeys(None));
                tx.animated();
            })
    });
    let close = Button::new(t, "close keys", "Close", Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    let buttons = usual.into_iter().chain([close]).collect();
    dialog(t, "dialog", "Keys", scrolls(list), buttons)
        .modal(true, |app: &mut App| app.overlay = None)
}

/// The row in Settings that leads here.
pub(crate) fn setting(app: &App) -> Entry {
    let t = &app.theme();
    let open = Button::new(t, "settings keys", "Change", Look::Tonal)
        .build()
        .label("Change keys")
        .on_press(|app: &mut App| app.overlay = Some(Overlay::Keys(Rebinding::default())));
    entry(t, "Keys", None, open)
}
