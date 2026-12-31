//! Keys that do something wherever they are pressed, and the ones a person chose in their place.
//!
//! A [`Chord`] is written the way people write it, "Ctrl+Shift+P", in `settings.toml` and on
//! screen alike. [`Keys`] holds only what differs from the usual ones, so a key that a later
//! version adds reaches everybody who did not choose another.
//!
//! On a Mac the key for this is Cmd, and Alt is called Option. A chord is written so there, and
//! read in either way, so that settings can go from one computer to another.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use Press::{Down, Function, Left, Right, Sign, Space, Up};
use sung_language::{mark, tr};

/// Whether this is a Mac, which has other keys.
const IS_MAC: bool = cfg!(target_os = "macos");
/// What people call the key of [`Chord::ctrl`](field@Chord::ctrl).
pub const CTRL: &str = if IS_MAC { mark!("Cmd") } else { mark!("Ctrl") };
/// What people call the key of [`Chord::alt`].
pub const ALT: &str = if IS_MAC {
    mark!("Option")
} else {
    mark!("Alt")
};

/// The key of a [`Chord`], without what is held down with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Press {
    /// A letter, large, or a sign.
    Sign(char),
    /// The space bar.
    Space,
    /// An arrow.
    Left,
    /// An arrow.
    Right,
    /// An arrow.
    Up,
    /// An arrow.
    Down,
    /// F1 to F24.
    Function(u8),
}

/// A key and what is held down with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    /// With Ctrl, or Cmd on a Mac.
    pub ctrl: bool,
    /// With Shift. Never with a sign that is no letter: Shift is how some keyboards type it.
    pub shift: bool,
    /// With Alt, which is Option on a Mac.
    pub alt: bool,
    /// The key.
    pub key: Press,
}

/// Why a chord cannot be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The desktop may keep it for itself, and then it never gets here.
    Desktop,
    /// Whoever writes needs it.
    Writing,
    /// It does something in a list, or at a place in the song.
    Taken,
}

impl Chord {
    const fn plain(key: Press) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
        }
    }

    const fn ctrl(key: Press) -> Self {
        Self {
            ctrl: true,
            ..Self::plain(key)
        }
    }

    /// A chord as it is compared: letters are large, and a sign has no Shift. `None` for what is
    /// no key that can be written down.
    pub fn new(ctrl: bool, shift: bool, alt: bool, key: Press) -> Option<Self> {
        let key = match key {
            Sign(' ') => Space,
            Sign(sign) if sign.is_whitespace() || sign.is_control() => return None,
            Sign(sign) => {
                // One that has more than one large letter, or none, stays as it is.
                let mut large = sign.to_uppercase();
                match (large.next(), large.next()) {
                    (Some(large), None) => Sign(large),
                    _ => Sign(sign),
                }
            }
            Function(number) if !(1..=24).contains(&number) => return None,
            other => other,
        };
        let types_shift = matches!(key, Sign(sign) if !sign.is_alphabetic());
        Some(Self {
            ctrl,
            shift: shift && !types_shift,
            alt,
            key,
        })
    }

    /// Whether it is kept for something else, whatever a person chose.
    pub fn refusal(self) -> Option<Refusal> {
        let Self {
            ctrl,
            shift,
            alt,
            key,
        } = self;
        let arrow = matches!(key, Left | Right | Up | Down);
        let function = matches!(key, Function(_));
        if alt && (ctrl || function || key == Space) || ctrl && function {
            return Some(Refusal::Desktop);
        }
        // They hide, minimise and close the window of every program there.
        if IS_MAC && ctrl && !shift && matches!(key, Sign('H' | 'M' | 'W')) {
            return Some(Refusal::Desktop);
        }
        if ctrl && (arrow || matches!(key, Sign('A' | 'C' | 'V' | 'X' | 'Y' | 'Z'))) {
            return Some(Refusal::Writing);
        }
        let digit = matches!(key, Sign('0'..='9'));
        let sizes = matches!(key, Sign('+' | '=' | '-' | '_' | '0'));
        let taken = (ctrl && (key == Space || sizes))
            || (alt && matches!(key, Up | Down))
            || (!ctrl && !alt && (digit || matches!(key, Up | Down)))
            || (shift && key == Function(10));
        taken.then_some(Refusal::Taken)
    }
}

impl Chord {
    /// It in words for whoever is to press it: "Ctrl+Shift+P", with the names the keys have in the
    /// language that is shown. In a file it is as [`Display`](fmt::Display) writes it.
    pub fn name(self) -> String {
        let words = self.to_string();
        let mut parts = words.split('+').map(tr);
        let first = parts.next().unwrap_or_default().to_owned();
        parts.fold(first, |before, part| format!("{before}+{part}"))
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, CTRL),
            (self.shift, mark!("Shift")),
            (self.alt, ALT),
        ] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            // They would be taken for what joins the others.
            Sign('+') => f.write_str(mark!("Plus")),
            Sign('-') => f.write_str(mark!("Minus")),
            Sign(sign) => write!(f, "{sign}"),
            Space => f.write_str(mark!("Space")),
            Left => f.write_str(mark!("Left")),
            Right => f.write_str(mark!("Right")),
            Up => f.write_str(mark!("Up")),
            Down => f.write_str(mark!("Down")),
            Function(number) => write!(f, "F{number}"),
        }
    }
}

/// What is written is no key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoChord;

impl FromStr for Chord {
    type Err = NoChord;

    fn from_str(words: &str) -> Result<Self, NoChord> {
        let mut parts: Vec<&str> = words.split('+').map(str::trim).collect();
        let last = parts.pop().ok_or(NoChord)?;
        let [mut ctrl, mut shift, mut alt] = [false; 3];
        for part in parts {
            let held = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "cmd" => &mut ctrl,
                "shift" => &mut shift,
                "alt" | "option" => &mut alt,
                _ => return Err(NoChord),
            };
            *held = true;
        }
        let mut letters = last.chars();
        let key = match (letters.next(), letters.next()) {
            (Some(sign), None) => Sign(sign),
            _ => match last.to_ascii_lowercase().as_str() {
                "space" => Space,
                "plus" => Sign('+'),
                "minus" => Sign('-'),
                "left" => Left,
                "right" => Right,
                "up" => Up,
                "down" => Down,
                other => {
                    let number = other.strip_prefix('f').and_then(|n| n.parse().ok());
                    Function(number.ok_or(NoChord)?)
                }
            },
        };
        Self::new(ctrl, shift, alt, key).ok_or(NoChord)
    }
}

macro_rules! shortcuts {
    ($($(#[$doc:meta])* $name:ident, $word:literal, $title:expr, [$($chord:expr),*];)*) => {
        /// What a key can do from anywhere.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Shortcut { $($(#[$doc])* $name,)* }

        impl Shortcut {
            /// All of them, in the order they are listed.
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// The word for it in `settings.toml`.
            pub fn word(self) -> &'static str {
                match self { $(Self::$name => $word,)* }
            }

            /// What it does, in English words.
            pub fn title(self) -> &'static str {
                match self { $(Self::$name => $title,)* }
            }

            /// The keys it has if nobody chose others.
            pub fn usual(self) -> &'static [Chord] {
                if let Some(own) = self.on_a_mac().filter(|_| IS_MAC) {
                    return own;
                }
                match self { $(Self::$name => const { &[$($chord),*] },)* }
            }
        }
    };
}

shortcuts! {
    /// Plays, or pauses.
    PlayPause, "play-pause", mark!("Play or pause"), [Chord::plain(Space)];
    /// Goes to the song before.
    Previous, "previous", mark!("Previous song"), [Chord::ctrl(Left)];
    /// Goes to the next song.
    Next, "next", mark!("Next song"), [Chord::ctrl(Right)];
    /// Goes back in the song.
    Backward, "backward", mark!("Back 10 seconds"), [Chord::plain(Left)];
    /// Goes on in the song.
    Forward, "forward", mark!("Forward 10 seconds"), [Chord::plain(Right)];
    /// Goes back a tenth of a second.
    FineBackward, "fine-backward", mark!("Back 0.1 seconds"),
        [Chord { shift: true, ..Chord::plain(Left) }];
    /// Goes on a tenth of a second.
    FineForward, "fine-forward", mark!("Forward 0.1 seconds"),
        [Chord { shift: true, ..Chord::plain(Right) }];
    /// More volume.
    Louder, "louder", mark!("Louder"), [Chord::ctrl(Up)];
    /// Less volume.
    Quieter, "quieter", mark!("Quieter"), [Chord::ctrl(Down)];
    /// Silences, or undoes it.
    Mute, "mute", mark!("Mute"), [Chord::plain(Sign('M'))];
    /// Likes the song that is on, or no longer.
    Like, "like", mark!("Like the song"), [];
    /// Turns shuffle on or off.
    Shuffle, "shuffle", mark!("Shuffle"), [];
    /// Goes round what happens at the end.
    Repeat, "repeat", mark!("Repeat"), [];
    /// Opens the now playing page, or closes it.
    NowPlaying, "now-playing", mark!("Now playing"),
        [Chord::plain(Function(11)), Chord::ctrl(Sign('J'))];
    /// Shows the queue, or hides it.
    Queue, "queue", mark!("Queue"), [Chord::ctrl(Sign('L'))];
    /// Shows the words, or hides them.
    Lyrics, "lyrics", mark!("Lyrics"), [Chord::ctrl(Sign('Y'))];
    /// Shows the sound on the now playing page.
    Visualiser, "visualiser", mark!("Visualiser, on the playing page"), [Chord::plain(Sign('V'))];
    /// Sets the now playing page up in the next way, and the mini player in its next shape.
    Stage, "stage", mark!("Next stage, or shape of the mini player"), [Chord::plain(Sign('S'))];
    /// Puts something else behind the now playing page.
    Backdrop, "backdrop", mark!("Next backdrop, on the playing page"), [Chord::plain(Sign('B'))];
    /// Has the now playing page fill the screen, or no longer.
    FillScreen, "fill-screen", mark!("Fill the screen, on the playing page"), [Chord::plain(Sign('F'))];
    /// Goes to the mini player and back.
    MiniPlayer, "mini-player", mark!("Mini player"), [Chord::ctrl(Sign('M'))];
    /// Opens the list of everything there is to do.
    QuickActions, "quick-actions", mark!("Quick actions"),
        [Chord { shift: true, ..Chord::ctrl(Sign('P')) }];
    /// Goes to the search field.
    Search, "search", mark!("Search"), [Chord::ctrl(Sign('K')), Chord::plain(Sign('/'))];
    /// Goes to the field of the page that finds something on it, or to the search.
    Find, "find", mark!("Find a setting, in Settings"), [Chord::ctrl(Sign('F'))];
    /// Goes to Home.
    Home, "home", mark!("Go to Home"), [Chord::ctrl(Sign('1'))];
    /// Goes to the page of the search.
    SearchPage, "search-page", mark!("Go to Search"), [Chord::ctrl(Sign('2'))];
    /// Goes to the library.
    Library, "library", mark!("Go to Library"), [Chord::ctrl(Sign('3'))];
    /// Goes to Discover.
    Discover, "discover", mark!("Go to Discover"), [Chord::ctrl(Sign('4'))];
    /// Goes to Settings.
    Settings, "settings", mark!("Go to Settings"), [Chord::ctrl(Sign(','))];
    /// Goes to the page before.
    Back, "back", mark!("Back"), [Chord { alt: true, ..Chord::plain(Left) }];
    /// Chooses all songs of the list.
    ChooseAll, "choose-all", mark!("Choose all songs"), [Chord::ctrl(Sign('A'))];
    /// Takes the last change back.
    Undo, "undo", mark!("Undo"), [Chord::ctrl(Sign('Z'))];
    /// Shows the keys.
    Keys, "keys", mark!("All keys"), [Chord::plain(Function(1)), Chord::plain(Sign('?'))];
    /// Ends the application.
    Quit, "quit", mark!("Quit"), [Chord::ctrl(Sign('Q'))];
}

impl Shortcut {
    /// The keys it has on a Mac if the system there keeps the first of the others for itself, or
    /// people know another one.
    /// <https://support.apple.com/102650>
    fn on_a_mac(self) -> Option<&'static [Chord]> {
        const MINI: Chord = Chord {
            shift: true,
            ..Chord::ctrl(Sign('M'))
        };
        const BACK: Chord = Chord {
            alt: true,
            ..Chord::plain(Left)
        };
        match self {
            Self::NowPlaying => {
                Some(const { &[Chord::ctrl(Sign('J')), Chord::plain(Function(11))] })
            }
            Self::MiniPlayer => Some(const { &[MINI] }),
            Self::Back => Some(const { &[Chord::ctrl(Sign('[')), BACK] }),
            Self::Keys => Some(const { &[Chord::plain(Sign('?')), Chord::plain(Function(1))] }),
            _ => None,
        }
    }
}

/// The keys that differ from the usual ones.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub struct Keys(BTreeMap<Shortcut, Vec<Chord>>);

/// As they are in `settings.toml`.
type Written = BTreeMap<String, Vec<String>>;

impl From<Written> for Keys {
    /// What is no key, is kept for something else or is there twice is left out.
    fn from(written: Written) -> Self {
        let mut keys = Self::default();
        for shortcut in Shortcut::ALL {
            let Some(chords) = written.get(shortcut.word()) else {
                continue;
            };
            let mut kept: Vec<Chord> = Vec::new();
            for chord in chords.iter().filter_map(|chord| chord.parse().ok()) {
                let is_free = shortcut.may_have(chord).is_ok()
                    && !kept.contains(&chord)
                    && !keys.0.values().flatten().any(|other| *other == chord);
                if is_free && kept.len() < Self::EACH {
                    kept.push(chord);
                }
            }
            keys.0.insert(*shortcut, kept);
        }
        keys.settle();
        keys
    }
}

impl From<Keys> for Written {
    fn from(keys: Keys) -> Self {
        let words = |chords: Vec<Chord>| chords.iter().map(ToString::to_string).collect();
        let all = keys.0.into_iter();
        all.map(|(shortcut, chords)| (shortcut.word().to_owned(), words(chords)))
            .collect()
    }
}

impl Shortcut {
    /// Whether it may be done with this chord. Its usual ones it may always have back.
    pub fn may_have(self, chord: Chord) -> Result<(), Refusal> {
        match chord.refusal() {
            Some(why) if !self.usual().contains(&chord) => Err(why),
            _ => Ok(()),
        }
    }
}

impl Keys {
    /// The most chords one shortcut has.
    pub const EACH: usize = 2;

    /// The chords of a shortcut, the first being the one to tell.
    pub fn of(&self, shortcut: Shortcut) -> &[Chord] {
        self.0
            .get(&shortcut)
            .map_or_else(|| shortcut.usual(), Vec::as_slice)
    }

    /// The first of them in words, or nothing.
    pub fn told(&self, shortcut: Shortcut) -> String {
        let first = self.of(shortcut).first();
        first.map_or_else(String::new, |chord| chord.name())
    }

    /// What a chord does.
    pub fn does(&self, chord: Chord) -> Option<Shortcut> {
        let mut all = Shortcut::ALL.iter().copied();
        all.find(|shortcut| self.of(*shortcut).contains(&chord))
    }

    /// Whether a shortcut has other chords than usual.
    pub fn is_changed(&self, shortcut: Shortcut) -> bool {
        self.0.contains_key(&shortcut)
    }

    /// Whether any has.
    pub fn is_usual(&self) -> bool {
        self.0.is_empty()
    }

    /// Gives a shortcut these chords, as many as it may have. Whoever had one of them loses it.
    pub fn choose(&mut self, shortcut: Shortcut, chords: &[Chord]) {
        let mut kept: Vec<Chord> = Vec::new();
        for chord in chords {
            let fits = kept.len() < Self::EACH && !kept.contains(chord);
            if fits && shortcut.may_have(*chord).is_ok() {
                kept.push(*chord);
            }
        }
        for other in Shortcut::ALL.iter().filter(|other| **other != shortcut) {
            if self.of(*other).iter().any(|chord| kept.contains(chord)) {
                let mut left = self.of(*other).to_vec();
                left.retain(|chord| !kept.contains(chord));
                self.0.insert(*other, left);
            }
        }
        self.0.insert(shortcut, kept);
        self.settle();
    }

    /// Gives one its usual chords back, or all of them theirs. One that somebody has by now is
    /// taken from there.
    pub fn restore(&mut self, shortcut: Option<Shortcut>) {
        match shortcut {
            Some(shortcut) => self.choose(shortcut, shortcut.usual()),
            None => self.0.clear(),
        }
    }

    /// Each chord does one thing: what was chosen goes before what is usual. What is as usual is
    /// not kept.
    fn settle(&mut self) {
        let chosen: Vec<Chord> = self.0.values().flatten().copied().collect();
        for shortcut in Shortcut::ALL {
            if self.0.contains_key(shortcut) {
                continue;
            }
            let usual = shortcut.usual();
            if usual.iter().any(|chord| chosen.contains(chord)) {
                let left = usual.iter().filter(|chord| !chosen.contains(chord));
                self.0.insert(*shortcut, left.copied().collect());
            }
        }
        self.0
            .retain(|shortcut, chords| chords.as_slice() != shortcut.usual());
    }
}
