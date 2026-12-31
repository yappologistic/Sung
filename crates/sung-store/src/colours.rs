//! `colours.toml`, which a person writes and Sung only reads.
//!
//! ```toml
//! [dark]
//! accent = "#e0a458"
//! surface = "#1b1d23"
//! text = "#f2ecdf"
//!
//! [light]
//! accent = "#8a4b08"
//! ```

use serde::Deserialize;
use sung_language::tr;
use sung_model::{OwnColours, Shades};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct File {
    light: Part,
    dark: Part,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Part {
    accent: Option<Shade>,
    surface: Option<Shade>,
    text: Option<Shade>,
}

#[derive(Deserialize)]
#[serde(try_from = "String")]
struct Shade(u32);

impl TryFrom<String> for Shade {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let digits = text.strip_prefix('#').unwrap_or(&text);
        let whole = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        let value = whole.then(|| u32::from_str_radix(digits, 16).ok());
        value.flatten().map(Self).ok_or_else(|| {
            tr!(
                "\"{text}\" is not a colour such as \"{example}\"",
                text,
                example = "#7a2f3b"
            )
        })
    }
}

impl From<Part> for Shades {
    fn from(part: Part) -> Self {
        let [accent, surface, text] =
            [part.accent, part.surface, part.text].map(|one| one.map(|Shade(rgb)| rgb));
        Self {
            accent,
            surface,
            text,
        }
    }
}

/// Reads the text of the file. What is wrong with one that cannot be read is said in a line, with
/// the number of the line it is in.
pub fn read_colours(text: &str) -> Result<OwnColours, String> {
    let read = toml_edit::de::from_str::<File>(text);
    read.map(|file| OwnColours {
        light: file.light.into(),
        dark: file.dark.into(),
    })
    .map_err(|error| {
        let before = error.span().and_then(|span| text.get(..span.start));
        let line = before.map(|before| before.matches('\n').count() + 1);
        // Only the first line of it: the rest draws the place in the file.
        let why = error.message().lines().next().unwrap_or_default();
        match line {
            Some(line) => tr!("line {number}: {why}", number = line, why),
            None => why.to_owned(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_named_is_taken_and_the_rest_left() {
        let text = "# mine\n[dark]\naccent = \"#E0a458\"\ntext = \"f2ecdf\"\n";
        let read = read_colours(text).unwrap();
        assert_eq!(read.light, Shades::default());
        assert_eq!(read.dark.accent, Some(0x00e0_a458));
        assert_eq!(read.dark.text, Some(0x00f2_ecdf));
        assert_eq!(read.dark.surface, None);
        assert_eq!(read_colours("").unwrap(), OwnColours::default());
    }

    #[test]
    fn what_is_wrong_is_said_with_its_line() {
        for (text, line, word) in [
            ("[dark]\naccent = \"red\"\n", "line 2", "red"),
            ("[dark]\n\naccent = \"#12345\"\n", "line 3", "#12345"),
            ("[dark]\naccnt = \"#123456\"\n", "line 2", "accnt"),
            ("[dusk]\naccent = \"#123456\"\n", "line 1", "dusk"),
            ("[dark\n", "line 1", ""),
        ] {
            let why = read_colours(text).unwrap_err();
            assert!(why.starts_with(line) && why.contains(word), "{why}");
            assert!(!why.contains('\n'), "{why}");
        }
    }
}
