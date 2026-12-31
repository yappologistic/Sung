//! The words of the interface in the languages Sung speaks.
//!
//! English is the source, and the English words themselves are what a translation is found by, as in
//! gettext. What is in no catalogue stays English. There is one catalogue for each other language in
//! `languages`, a PO file, which is part of the program.
//!
//! Words are marked where they stand in the source:
//!
//! - [`tr!`] for what is shown: `tr!("Next song")`, or with parts that have names, because their order
//!   is another one in other languages: `tr!("Deleted “{title}”", title)`.
//! - [`trn!`] where a number decides between the forms: `trn!(count, "1 song", "{count} songs")`.
//! - [`mark!`] for words that are needed in English first, as the name of an element or in a table.
//!   They are shown through the function [`tr()`].
//!
//! `cargo xtask languages` brings the marked words into the catalogues, and `cargo xtask tidy` sees to it
//! that none is missing there.
//!
//! What a person or the network named is never looked up: a song called “Home” is called so everywhere.
//! So only what is known to be a word of the interface goes through [`tr()`].
//!
//! There is one language for the whole process. The thread of the engine says things too, and it says
//! them in the language of the window.

mod catalogue;
mod filling;
mod numbers;

use std::fmt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use catalogue::Table;
pub use catalogue::{CONTEXT, Entry, Said, entries, forms};
pub use filling::{Many, all_used, fill, fits, names};
pub use numbers::{decimal, grouped};

/// Makes [`Language`] out of one line for each.
macro_rules! languages {
    ($($(#[$doc:meta])* $language:ident = $code:literal, $name:literal, $catalogue:expr;)+) => {
        /// What the interface speaks.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum Language {
            /// What the system speaks, or English if there is nothing in that.
            #[default]
            System,
            $($(#[$doc])* $language,)+
        }

        impl Language {
            /// All of them, in the order they are offered.
            pub const ALL: &[Self] = &[Self::System, $(Self::$language),+];

            /// How it is kept in a file. For a real one it is its tag (BCP 47).
            pub const fn code(self) -> &'static str {
                match self {
                    Self::System => "system",
                    $(Self::$language => $code,)+
                }
            }

            /// What it calls itself. Empty for [`Language::System`], which is no name.
            pub const fn name(self) -> &'static str {
                match self {
                    Self::System => "",
                    $(Self::$language => $name,)+
                }
            }

            /// The text of its catalogue. English needs none.
            pub const fn catalogue(self) -> Option<&'static str> {
                match self {
                    Self::System => None,
                    $(Self::$language => $catalogue,)+
                }
            }
        }
    };
}

languages! {
    /// The language of the source.
    English = "en", "English", None;
    /// Spanish that is understood on both sides of the ocean.
    Spanish = "es", "Español", Some(include_str!("../languages/es.po"));
}

impl Language {
    /// The one with this code. `None` for what nobody here speaks.
    pub fn of(code: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|one| one.code().eq_ignore_ascii_case(code))
    }

    /// The first of what a person prefers, as tags such as `es-MX`, that is spoken here.
    fn preferred(tags: &[impl AsRef<str>]) -> Self {
        let spoken = |tag: &str| {
            let language = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
            Self::of(language).filter(|one| *one != Self::System)
        };
        let mut tags = tags.iter();
        tags.find_map(|tag| spoken(tag.as_ref()))
            .unwrap_or(Self::English)
    }

    /// Its place in [`Language::ALL`].
    fn place(self) -> u8 {
        let place = Self::ALL.iter().position(|one| *one == self);
        place
            .and_then(|place| u8::try_from(place).ok())
            .unwrap_or_default()
    }

    /// What is spoken when this is chosen.
    fn spoken(self) -> Self {
        match self {
            Self::System => at(&SYSTEM),
            language => language,
        }
    }

    /// Its words. Read when they are needed first, which takes about a millisecond.
    fn table(self) -> Option<&'static Table> {
        static TABLES: [OnceLock<Table>; Language::ALL.len()] =
            [const { OnceLock::new() }; Language::ALL.len()];
        let catalogue = self.catalogue()?;
        let table = TABLES.get(usize::from(self.place()))?;
        Some(table.get_or_init(|| Table::read(catalogue)))
    }
}

impl Serialize for Language {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

/// One that this version does not know is what the system speaks.
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = std::borrow::Cow::<str>::deserialize(deserializer)?;
        Ok(Self::of(&code).unwrap_or_default())
    }
}

/// The language that was chosen.
static CHOSEN: AtomicU8 = AtomicU8::new(0);
/// What [`Language::System`] means: English until somebody has looked, as in every test.
static SYSTEM: AtomicU8 = AtomicU8::new(1);

fn at(place: &AtomicU8) -> Language {
    let place = usize::from(place.load(Ordering::Relaxed));
    Language::ALL
        .get(place)
        .copied()
        .unwrap_or(Language::English)
}

/// Tells what the system speaks, the most preferred first. Until then it is English.
pub fn follow_system(tags: &[impl AsRef<str>]) {
    SYSTEM.store(Language::preferred(tags).place(), Ordering::Relaxed);
}

/// Speaks another language from now on.
pub fn choose(language: Language) {
    CHOSEN.store(language.place(), Ordering::Relaxed);
}

/// The language that is spoken now. Never [`Language::System`].
pub fn now() -> Language {
    at(&CHOSEN).spoken()
}

/// Known words of the interface in the language that is spoken now. What is in no catalogue is given
/// back as it is. In English this is one look at a number, and it never allocates.
pub fn tr(text: &str) -> &str {
    match now().table() {
        Some(table) => table.one(text).unwrap_or(text),
        None => text,
    }
}

/// The same of a text that means more than one thing. `key` is [`CONTEXT`] between what tells them apart
/// and the text. For [`tr!`].
#[doc(hidden)]
pub fn tr_in(key: &'static str, text: &'static str) -> &'static str {
    let table = now().table();
    table.and_then(|table| table.one(key)).unwrap_or(text)
}

/// The form for a number of something. For [`trn!`].
#[doc(hidden)]
pub fn trn(count: u64, one: &'static str, many: &'static str) -> &'static str {
    let form = now().table().and_then(|table| table.form(one, count));
    form.unwrap_or(if count == 1 { one } else { many })
}

/// Words of the interface in the language that is spoken now.
///
/// ```
/// use sung_language::tr;
///
/// assert_eq!(tr!("Next song"), "Next song");
/// let title = "Home";
/// assert_eq!(tr!("Deleted “{title}”", title), "Deleted “Home”");
/// assert_eq!(tr!("{done} of {all}", done = 1, all = 2 + 2), "1 of 4");
/// ```
///
/// Words that mean two things in English say which after a semicolon: `tr!("Words"; "of a song")`.
///
/// A part without a value, and a value without its part, do not compile:
///
/// ```compile_fail
/// let title = "Home";
/// sung_language::tr!("Deleted “{name}”", title);
/// ```
#[macro_export]
macro_rules! tr {
    ($text:literal $(,)?) => {{
        const { assert!($crate::fits($text, &[]), "a part without a value") };
        $crate::tr($text)
    }};
    ($text:literal; $meant:literal $(,)?) => {
        $crate::tr_in(concat!($meant, "\u{4}", $text), $text)
    };
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {{
        const NAMES: &[&str] = &[$(stringify!($name)),+];
        const { assert!($crate::fits($text, NAMES), "a part without a value") };
        const { assert!($crate::all_used($text, NAMES), "a value without its part") };
        $crate::fill(
            $crate::tr($text),
            &[$((stringify!($name), &$crate::value!($name $(= $value)?))),+],
        )
    }};
}

/// The words for a number of something: the form for one, and the form for many. `{count}` is the
/// number, unless it is given another way of writing it.
///
/// ```
/// use sung_language::{grouped, trn};
///
/// let songs = |count: usize| trn!(count, "1 song", "{count} songs", count = grouped(count));
/// assert_eq!(songs(1), "1 song");
/// assert_eq!(songs(1200), "1,200 songs");
/// ```
#[macro_export]
macro_rules! trn {
    ($count:expr, $one:literal, $many:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {{
        const NAMES: &[&str] = &["count" $(, stringify!($name))*];
        const { assert!($crate::fits($one, NAMES), "a part without a value") };
        const { assert!($crate::fits($many, NAMES), "a part without a value") };
        const { assert!($crate::all_used($many, NAMES), "a value without its part") };
        let count = $crate::Many::many($count);
        $crate::fill(
            $crate::trn(count, $one, $many),
            // The first of a name is the one that counts.
            &[$((stringify!($name), &$crate::value!($name $(= $value)?)),)* ("count", &count)],
        )
    }};
}

/// Marks words of the interface that are not shown where they stand. They stay English here, and are
/// shown through the function [`tr()`].
///
/// ```
/// use sung_language::{mark, tr};
///
/// const TITLE: &str = mark!("Theme");
/// assert_eq!(format!("row {TITLE}"), "row Theme");
/// assert_eq!(tr(TITLE), "Theme");
/// ```
#[macro_export]
macro_rules! mark {
    ($text:literal $(,)?) => {
        $text
    };
}

/// The value of one part of a text.
#[doc(hidden)]
#[macro_export]
macro_rules! value {
    ($name:ident) => {
        $name
    };
    ($name:ident = $value:expr) => {
        $value
    };
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
