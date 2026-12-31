//! Reads a catalogue: a PO file of GNU gettext, as every program for translators writes it.
//! <https://www.gnu.org/software/gettext/manual/html_node/PO-Files.html>

use std::collections::HashMap;

/// Between what tells two meanings of a text apart and the text, as in gettext's own files.
pub const CONTEXT: char = '\u{4}';

/// One text and what it is in another language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// What tells it apart from the same text elsewhere. `msgctxt`.
    pub meant: Option<String>,
    /// The English text. `msgid`. The head of a file has none.
    pub text: String,
    /// The English text for many. `msgid_plural`.
    pub many: Option<String>,
    /// What it is in the other language, one for each form a number asks for. `msgstr`.
    pub said: Vec<String>,
    /// Whether somebody is not sure of it. Such an entry is not used, as with gettext.
    pub is_unsure: bool,
    /// The remarks of whoever translated it, without the sign before them.
    pub remarks: Vec<String>,
}

impl Entry {
    /// What it is found by.
    pub fn key(&self) -> String {
        match &self.meant {
            Some(meant) => format!("{meant}{CONTEXT}{}", self.text),
            None => self.text.clone(),
        }
    }
}

/// The entries of a file, its head first. An error names the line.
pub fn entries(file: &str) -> Result<Vec<Entry>, String> {
    let mut all = Vec::new();
    let mut entry = Entry::default();
    // Where a line that is only a text goes on.
    let mut open = Open::Nothing;
    let mut has_text = false;
    for (number, line) in file.lines().enumerate() {
        let line = line.trim();
        let wrong = |why: &str| format!("line {}: {why}", number + 1);
        if line.starts_with('"') {
            let more = quoted(line).ok_or_else(|| wrong("a text does not end"))?;
            let end = match open {
                Open::Nothing => return Err(wrong("a text that belongs to nothing")),
                Open::Meant => entry.meant.as_mut(),
                Open::Text => Some(&mut entry.text),
                Open::Many => entry.many.as_mut(),
                Open::Said => entry.said.last_mut(),
            };
            if let Some(end) = end {
                end.push_str(&more);
            }
            continue;
        }
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        // Whatever comes after a translation belongs to the next entry.
        let is_next =
            line.is_empty() || line.starts_with('#') || matches!(word, "msgctxt" | "msgid");
        if is_next && has_text && open == Open::Said {
            all.push(std::mem::take(&mut entry));
            (open, has_text) = (Open::Nothing, false);
        }
        if line.is_empty() {
            continue;
        }
        if let Some(remark) = line.strip_prefix('#') {
            if remark.starts_with(',') {
                entry.is_unsure |= remark.contains("fuzzy");
            } else if remark.is_empty() || remark.starts_with(' ') {
                entry.remarks.push(remark.trim().to_owned());
            }
            continue;
        }
        let text = quoted(rest.trim()).ok_or_else(|| wrong("a text does not end"))?;
        match word {
            "msgctxt" => {
                entry.meant = Some(text);
                open = Open::Meant;
            }
            "msgid" => {
                entry.text = text;
                (open, has_text) = (Open::Text, true);
            }
            "msgid_plural" if has_text => {
                entry.many = Some(text);
                open = Open::Many;
            }
            _ if has_text && is_form(word, entry.said.len()) => {
                entry.said.push(text);
                open = Open::Said;
            }
            _ => return Err(wrong("it is not known what this is")),
        }
    }
    if has_text {
        all.push(entry);
    }
    Ok(all)
}

/// What the last line was about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    Nothing,
    Meant,
    Text,
    Many,
    Said,
}

/// Whether this is `msgstr`, or the one with this number of several.
fn is_form(word: &str, at: usize) -> bool {
    let Some(rest) = word.strip_prefix("msgstr") else {
        return false;
    };
    let number = rest
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'));
    (rest.is_empty() && at == 0) || number.is_some_and(|number| number == at.to_string())
}

/// The text between two quotes.
fn quoted(text: &str) -> Option<String> {
    let inside = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inside.len());
    let mut letters = inside.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => out.push(match letters.next()? {
                'n' => '\n',
                't' => '\t',
                other => other,
            }),
            '"' => return None,
            letter => out.push(letter),
        }
    }
    Some(out)
}

/// Which form a number asks for.
type Rule = fn(u64) -> usize;

/// How many forms a language has and which one a number asks for, from the head of its file. These are the
/// rules that nearly all languages have; the others are to be written here first.
/// <https://www.gnu.org/software/gettext/manual/html_node/Plural-forms.html>
pub fn forms(head: &str) -> Option<(usize, Rule)> {
    let line = head
        .lines()
        .find_map(|line| line.strip_prefix("Plural-Forms:"))?;
    let rule: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    let rule = rule.trim_end_matches(';').replace(['(', ')'], "");
    Some(match &*rule {
        "nplurals=1;plural=0" => (1, |_| 0),
        "nplurals=2;plural=n!=1" => (2, |n| usize::from(n != 1)),
        "nplurals=2;plural=n>1" => (2, |n| usize::from(n > 1)),
        // Czech and Slovak.
        "nplurals=3;plural=n==1?0:n>=2&&n<=4?1:2" => (3, |n| match n {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        }),
        // Polish.
        "nplurals=3;plural=n==1?0:n%10>=2&&n%10<=4&&n%100<10||n%100>=20?1:2" => {
            (3, |n| if n == 1 { 0 } else { few_or_many(n) })
        }
        // Russian, Ukrainian and their neighbours.
        "nplurals=3;plural=n%10==1&&n%100!=11?0:n%10>=2&&n%10<=4&&n%100<10||n%100>=20?1:2" => {
            (3, |n| {
                if n % 10 == 1 && n % 100 != 11 {
                    0
                } else {
                    few_or_many(n)
                }
            })
        }
        _ => return None,
    })
}

fn few_or_many(n: u64) -> usize {
    let is_few = (2..=4).contains(&(n % 10)) && !(10..20).contains(&(n % 100));
    if is_few { 1 } else { 2 }
}

/// What one text is in another language, in each of its forms.
pub type Said = Box<[Box<str>]>;

/// A catalogue, ready to be asked.
#[derive(Debug)]
pub(crate) struct Table {
    said: HashMap<Box<str>, Said>,
    rule: Rule,
}

impl Table {
    /// Reads one. What cannot be read is left out, and stays English. A test sees to it that nothing is.
    pub(crate) fn read(file: &str) -> Self {
        let entries = entries(file).unwrap_or_default();
        let head = entries.first().and_then(|head| head.said.first());
        let rule = head.and_then(|head| forms(head));
        let is_done = |entry: &Entry| {
            !entry.text.is_empty()
                && !entry.is_unsure
                && !entry.said.is_empty()
                && entry.said.iter().all(|said| !said.is_empty())
        };
        let said = entries.into_iter().filter(is_done).map(|entry| {
            let key = entry.key().into_boxed_str();
            (key, entry.said.into_iter().map(Into::into).collect())
        });
        Self {
            said: said.collect(),
            rule: rule.map_or(|n| usize::from(n != 1), |(_, rule)| rule),
        }
    }

    /// The text for this key, for one if there are more.
    pub(crate) fn one(&self, key: &str) -> Option<&str> {
        self.said.get(key)?.first().map(|said| &**said)
    }

    /// The form of this text for a number.
    pub(crate) fn form(&self, key: &str, count: u64) -> Option<&str> {
        self.said
            .get(key)?
            .get((self.rule)(count))
            .map(|said| &**said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
# Somebody's remark about the file.
msgid ""
msgstr ""
"Language: xx\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

#. Of a door.
#: a.rs
# It creaks.
msgctxt "a door"
msgid "Open"
msgstr "Auf"
msgid "Say \"%\"\n"
msgstr "Sag "
"\"%\"\n"

#, fuzzy
msgid "Unsure"
msgstr "Vielleicht"

msgid "1 song"
msgid_plural "{count} songs"
msgstr[0] "1 Lied"
msgstr[1] "{count} Lieder"

msgid "Nothing yet"
msgstr ""

#~ msgid "Gone"
#~ msgstr "Weg"
"#;

    #[test]
    fn a_file_is_read_as_gettext_reads_it() {
        let all = entries(FILE).unwrap();
        assert_eq!(all.len(), 6);
        assert_eq!(all[1].key(), "a door\u{4}Open");
        assert_eq!(all[1].remarks, ["It creaks."]);
        let table = Table::read(FILE);
        for (key, said) in [
            ("a door\u{4}Open", Some("Auf")),
            ("Open", None),
            ("Say \"%\"\n", Some("Sag \"%\"\n")),
            ("Unsure", None),
            ("Nothing yet", None),
            ("Gone", None),
            ("", None),
            ("1 song", Some("1 Lied")),
        ] {
            assert_eq!(table.one(key), said, "{key}");
        }
        for (count, said) in [(0, "{count} Lieder"), (1, "1 Lied"), (2, "{count} Lieder")] {
            assert_eq!(table.form("1 song", count), Some(said), "{count}");
        }
    }

    #[test]
    fn a_mistake_is_told_with_its_line() {
        for (file, line) in [
            ("msgid \"a\nmsgstr \"b\"", "line 1"),
            ("\"a\"", "line 1"),
            ("msgid \"a\"\nmsgstr[1] \"b\"", "line 2"),
            ("msgid \"a\"\nmsg \"b\"", "line 2"),
        ] {
            let error = entries(file).unwrap_err();
            assert!(error.starts_with(line), "{file}: {error}");
        }
    }

    #[test]
    fn numbers_ask_for_their_form() {
        let rule = |rule: &str| forms(&format!("Language: xx\nPlural-Forms: {rule}\n")).unwrap();
        let (count, russian) = rule(
            "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || \
             n%100>=20) ? 1 : 2);",
        );
        assert_eq!(count, 3);
        let asked = [1, 2, 5, 11, 12, 21, 22, 112, 0].map(russian);
        assert_eq!(asked, [0, 1, 2, 2, 2, 0, 1, 2, 2]);
        let (_, french) = rule("nplurals=2; plural=(n > 1);");
        assert_eq!([0, 1, 2].map(french), [0, 0, 1]);
        assert!(forms("Plural-Forms: nplurals=9; plural=n;").is_none());
    }
}
