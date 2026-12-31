//! Texts with parts that are filled in, `{title}`. They are found by name, so a translation may put them
//! in another order, or name one twice.

use std::fmt::{Display, Write as _};

/// A number that decides between forms.
pub trait Many: Copy {
    /// The number.
    fn many(self) -> u64;
}

macro_rules! many {
    ($($number:ty),+) => {
        $(impl Many for $number {
            fn many(self) -> u64 {
                u64::from(self)
            }
        })+
    };
}

many!(u8, u16, u32);

impl Many for u64 {
    fn many(self) -> u64 {
        self
    }
}

impl Many for usize {
    fn many(self) -> u64 {
        u64::try_from(self).unwrap_or(u64::MAX)
    }
}

/// `text` with its parts filled in. A name that is not among them stays as it stands.
pub fn fill(text: &str, parts: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, name, after)) = next(rest) {
        out.push_str(before);
        match parts.iter().find(|(known, _)| *known == name) {
            // Writing to a string cannot fail.
            Some((_, value)) => drop(write!(out, "{value}")),
            None => drop(write!(out, "{{{name}}}")),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The names of the parts of `text`, in their order.
pub fn names(text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some((_, name, after)) = next(rest) {
        names.push(name);
        rest = after;
    }
    names
}

/// The first part of `text`: what is before it, its name and what is after it.
fn next(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once('{')?;
    let (name, after) = rest.split_once('}')?;
    Some((before, name, after))
}

/// Whether every part of `text` is one of `names`. For the macros, which ask while they are compiled.
#[doc(hidden)]
pub const fn fits(text: &str, names: &[&str]) -> bool {
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        if *first == b'{' && !begins_with_any(rest, names) {
            return false;
        }
    }
    true
}

/// Whether every one of `names` is a part of `text`. For the macros.
#[doc(hidden)]
pub const fn all_used(text: &str, names: &[&str]) -> bool {
    let mut names = names;
    while let [name, others @ ..] = names {
        names = others;
        let mut rest = text.as_bytes();
        let mut found = false;
        while let [first, after @ ..] = rest {
            rest = after;
            if *first == b'{' && begins_with(rest, name.as_bytes()) {
                found = true;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

const fn begins_with_any(text: &[u8], names: &[&str]) -> bool {
    let mut names = names;
    while let [name, others @ ..] = names {
        if begins_with(text, name.as_bytes()) {
            return true;
        }
        names = others;
    }
    false
}

/// Whether `text` goes on with `name` and the end of a part.
const fn begins_with(text: &[u8], name: &[u8]) -> bool {
    let (mut text, mut name) = (text, name);
    loop {
        match (text, name) {
            ([b'}', ..], []) => return true,
            ([a, text_after @ ..], [b, name_after @ ..]) if *a == *b => {
                text = text_after;
                name = name_after;
            }
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_filled_in_by_name() {
        let (a, b) = (1, "{a}");
        let parts: [(&str, &dyn Display); 2] = [("a", &a), ("b", &b)];
        for (text, filled) in [
            ("", ""),
            ("nothing", "nothing"),
            ("{a}", "1"),
            ("{b} von {a}, {b}", "{a} von 1, {a}"),
            ("“{a}”", "“1”"),
            // Nothing is lost if a catalogue has a mistake.
            ("{c} {a", "{c} {a"),
        ] {
            assert_eq!(fill(text, &parts), filled, "{text}");
        }
        assert_eq!(names("{b} von {a}, {b}"), ["b", "a", "b"]);
    }

    #[test]
    fn parts_and_values_belong_together() {
        for (text, names, all_named, all_there) in [
            ("a", &[][..], true, true),
            ("{a}", &["a"], true, true),
            ("{a} {b}", &["b", "a"], true, true),
            ("{ab}", &["a"], false, false),
            ("{a}", &["ab"], false, false),
            ("{a}", &["a", "b"], true, false),
            ("{", &["a"], false, false),
        ] {
            assert_eq!(fits(text, names), all_named, "{text} {names:?}");
            assert_eq!(all_used(text, names), all_there, "{text} {names:?}");
        }
    }
}
