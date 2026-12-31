//! `cargo xtask languages`: brings the words that are marked in the source into the catalogues of the
//! languages, and says what is wrong with those.
//!
//! What marks words is written down in `sung-language`. Here the source is only read, not compiled, so
//! that the words for every system are found on each.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, bail};
use sung_language::{Entry, Language, entries, forms, names};

/// Where the catalogues are.
const PLACE: &str = "crates/sung-language/languages";
/// The head of a new one. Whoever makes it puts the right rule in.
const HEAD: &str = "MIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\n\
                    Content-Transfer-Encoding: 8bit\nPlural-Forms: nplurals=2; plural=(n != 1);\n";

/// Words that are marked in the source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Marked {
    meant: Option<String>,
    text: String,
    many: Option<String>,
    /// What the source tells translators about them.
    notes: Vec<String>,
    /// The files they are in.
    files: Vec<String>,
}

impl Marked {
    fn key(&self) -> String {
        let (meant, text) = (self.meant.clone(), self.text.clone());
        let entry = Entry {
            meant,
            text,
            ..Entry::default()
        };
        entry.key()
    }
}

/// Everything that is marked in the crates at `root`, in the order of the files, and what is wrong
/// with it.
pub(crate) fn marked(root: &Path) -> anyhow::Result<(Vec<Marked>, Vec<String>)> {
    let mut files = Vec::new();
    crate::tidy::files_with("rs", &root.join("crates"), &mut files)?;
    let mut files: Vec<_> = files
        .iter()
        .map(|file| (crate::tidy::shown(root, file), file))
        .filter(|(name, _)| !is_test(name))
        .collect();
    files.sort();
    let (mut all, mut problems) = (Vec::new(), Vec::new());
    let mut places = HashMap::new();
    for (name, file) in files {
        let text =
            std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        for one in marks(&name, &text, &mut problems) {
            add(one, &name, &mut all, &mut places, &mut problems);
        }
    }
    Ok((all, problems))
}

fn is_test(name: &str) -> bool {
    let mut parts = name.split('/');
    parts.any(|part| matches!(part, "tests" | "tests.rs" | "examples" | "benches"))
}

/// Puts one to the others, or to itself if it was found before.
fn add(
    one: Marked,
    file: &str,
    all: &mut Vec<Marked>,
    places: &mut HashMap<String, usize>,
    problems: &mut Vec<String>,
) {
    let at = *places.entry(one.key()).or_insert_with(|| {
        all.push(Marked {
            meant: one.meant.clone(),
            text: one.text.clone(),
            ..Marked::default()
        });
        all.len() - 1
    });
    let Some(known) = all.get_mut(at) else { return };
    match (&known.many, one.many) {
        (Some(known), Some(many)) if *known != many => problems.push(format!(
            "{file}: “{}” is one of “{known}” elsewhere, and of “{many}” here",
            one.text
        )),
        (None, Some(many)) => known.many = Some(many),
        _ => {}
    }
    for note in one.notes {
        if !known.notes.contains(&note) {
            known.notes.push(note);
        }
    }
    if known.files.last().is_none_or(|last| last != file) {
        known.files.push(file.to_owned());
    }
}

// ---- The source ----------------------------------------------------------------------------

/// As much of Rust as is needed here.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Text(String),
    /// A remark for translators.
    Note(String),
    Sign(char),
}

/// The marked words of one file.
fn marks(name: &str, source: &str, problems: &mut Vec<String>) -> Vec<Marked> {
    let tokens = without_tests(&tokens(source));
    let mut found = Vec::new();
    let mut notes = Vec::new();
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        at += 1;
        let rest = tokens.get(at..).unwrap_or_default();
        let word = match token {
            Token::Note(note) => {
                notes.push(note.clone());
                continue;
            }
            // Where the macros themselves are written, `$text:literal` and the like follow.
            Token::Word(word) if matches!(rest, [Token::Sign('!'), Token::Sign('('), ..]) => word,
            _ => continue,
        };
        let inside = rest.get(2..).unwrap_or_default();
        let one = match (&**word, inside) {
            ("tr", [Token::Text(text), Token::Sign(';'), Token::Text(meant), ..]) => Marked {
                meant: Some(meant.clone()),
                text: text.clone(),
                ..Marked::default()
            },
            ("tr" | "mark", [Token::Text(text), ..]) => Marked {
                text: text.clone(),
                ..Marked::default()
            },
            ("trn", inside) => {
                let texts = after_comma(inside);
                let [Token::Text(one), Token::Sign(','), Token::Text(many), ..] = texts else {
                    problems.push(format!("{name}: a `trn!` without its two texts"));
                    continue;
                };
                Marked {
                    text: one.clone(),
                    many: Some(many.clone()),
                    ..Marked::default()
                }
            }
            ("tr" | "mark", _) => {
                problems.push(format!("{name}: a `{word}!` without a text"));
                continue;
            }
            _ => continue,
        };
        found.push(Marked {
            notes: std::mem::take(&mut notes),
            ..one
        });
    }
    found
}

/// What follows the first comma that is in no brackets.
fn after_comma(tokens: &[Token]) -> &[Token] {
    let mut deep = 0_usize;
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Token::Sign('(' | '[' | '{') => deep += 1,
            Token::Sign(')' | ']' | '}') => match deep.checked_sub(1) {
                Some(less) => deep = less,
                None => return &[],
            },
            Token::Sign(',') if deep == 0 => return tokens.get(at + 1..).unwrap_or_default(),
            _ => {}
        }
    }
    &[]
}

/// Leaves out every item that is only there for tests.
fn without_tests(tokens: &[Token]) -> Vec<Token> {
    let mut kept = Vec::with_capacity(tokens.len());
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        let rest = tokens.get(at..).unwrap_or_default();
        let is_test = matches!(
            rest,
            [Token::Sign('#'), Token::Sign('['), Token::Word(cfg), Token::Sign('('), Token::Word(test), Token::Sign(')'), ..]
                if cfg == "cfg" && test == "test"
        );
        if !is_test {
            kept.push(token.clone());
            at += 1;
            continue;
        }
        // Up to the end of its body, or of a line without one.
        let mut deep = 0_usize;
        at += 7;
        while let Some(token) = tokens.get(at) {
            at += 1;
            match token {
                Token::Sign('{') => deep += 1,
                Token::Sign('}') => {
                    deep = deep.saturating_sub(1);
                    if deep == 0 {
                        break;
                    }
                }
                Token::Sign(';') if deep == 0 => break,
                _ => {}
            }
        }
    }
    kept
}

fn tokens(source: &str) -> Vec<Token> {
    let mut all = Vec::new();
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let after = &rest[first.len_utf8()..];
        if let Some(line) = rest.strip_prefix("//") {
            let end = line.find('\n').unwrap_or(line.len());
            note(line[..end].trim(), &mut all);
            rest = &line[end..];
        } else if let Some(block) = rest.strip_prefix("/*") {
            rest = after_block(block);
        } else if first == '"' {
            let (text, end) = text(after);
            all.push(Token::Text(text));
            rest = end;
        } else if first == '\'' {
            rest = after_letter(after);
        } else if first.is_alphabetic() || first == '_' {
            let is_part = |c: char| c.is_alphanumeric() || c == '_';
            let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            let (word, more) = rest.split_at(end);
            let raw = matches!(word, "r" | "br").then(|| raw(more)).flatten();
            rest = if let Some((text, end)) = raw {
                all.push(Token::Text(text));
                end
            } else {
                all.push(Token::Word(word.to_owned()));
                more
            };
        } else {
            if !first.is_whitespace() {
                all.push(Token::Sign(first));
            }
            rest = after;
        }
    }
    all
}

/// A remark for translators begins with that word and goes on in the lines under it.
fn note(line: &str, all: &mut Vec<Token>) {
    if let Some(text) = line.strip_prefix("Translators:") {
        all.push(Token::Note(text.trim().to_owned()));
    } else if let Some(Token::Note(open)) = all.last_mut() {
        open.push(' ');
        open.push_str(line);
    }
}

/// What follows a remark in several lines, which may have others in it.
fn after_block(mut rest: &str) -> &str {
    let mut deep = 1;
    while deep > 0 {
        let Some(at) = rest.find(['*', '/']) else {
            return "";
        };
        rest = &rest[at..];
        let (step, more) = match rest.get(..2) {
            Some("*/") => (2, -1),
            Some("/*") => (2, 1),
            _ => (1, 0),
        };
        deep += more;
        rest = &rest[step..];
    }
    rest
}

/// What follows `'`: the end of a letter, or nothing of a lifetime.
fn after_letter(rest: &str) -> &str {
    if let Some(escaped) = rest.strip_prefix('\\') {
        // The first may be the sign itself.
        let from = escaped.chars().next().map_or(0, char::len_utf8);
        let end = escaped[from..].find('\'');
        return end.map_or("", |end| &escaped[from + end + 1..]);
    }
    let letter = rest.chars().next().map_or(0, char::len_utf8);
    rest[letter..].strip_prefix('\'').unwrap_or(rest)
}

/// The text after its first quote, and what follows it.
fn text(source: &str) -> (String, &str) {
    let mut out = String::new();
    let mut rest = source;
    while let Some(letter) = rest.chars().next() {
        rest = &rest[letter.len_utf8()..];
        match letter {
            '"' => return (out, rest),
            '\\' => {
                let next = rest.chars().next().unwrap_or_default();
                rest = &rest[next.len_utf8().min(rest.len())..];
                match next {
                    // It goes on with the next line.
                    '\n' => rest = rest.trim_start(),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'u' => {
                        let code = rest.strip_prefix('{').and_then(|rest| rest.split_once('}'));
                        if let Some((code, after)) = code {
                            let code = u32::from_str_radix(code, 16).ok();
                            out.extend(code.and_then(char::from_u32));
                            rest = after;
                        }
                    }
                    other => out.push(other),
                }
            }
            letter => out.push(letter),
        }
    }
    (out, rest)
}

/// The text of `r#"…"#`, from behind the `r`, and what follows it.
fn raw(source: &str) -> Option<(String, &str)> {
    let signs = source.len() - source.trim_start_matches('#').len();
    let inside = source[signs..].strip_prefix('"')?;
    let end = format!("\"{}", "#".repeat(signs));
    let (text, rest) = inside.split_once(&end)?;
    Some((text.to_owned(), rest))
}

// ---- The catalogues ------------------------------------------------------------------------

/// Rule 11 of `cargo xtask tidy`: every catalogue has all that is marked and nothing else, with the same
/// parts to fill in.
pub(crate) fn check(root: &Path, problems: &mut Vec<String>) -> anyhow::Result<()> {
    let place = root.join(PLACE);
    // A tree of a test has none.
    if !place.exists() {
        return Ok(());
    }
    let (marked, wrong) = marked(root)?;
    problems.extend(wrong);
    for (code, file) in catalogues(&place)? {
        let shown = format!("{PLACE}/{code}.po");
        if Language::of(&code).is_none_or(|language| language.catalogue().is_none()) {
            problems.push(format!(
                "{shown}: no language in `sung-language` is made of it"
            ));
        }
        let wrong = compare(&code, &file, &marked);
        problems.extend(wrong.into_iter().map(|wrong| format!("{shown}: {wrong}")));
    }
    Ok(())
}

/// The code and the text of each of them.
fn catalogues(place: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(place).with_context(|| format!("reading {}", place.display()))? {
        let path = entry?.path();
        let code = path.file_stem().and_then(|name| name.to_str());
        if let Some(code) = code.filter(|_| path.extension().is_some_and(|end| end == "po")) {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            all.insert(code.to_owned(), text);
        }
    }
    Ok(all)
}

/// What is wrong with one catalogue.
fn compare(code: &str, file: &str, marked: &[Marked]) -> Vec<String> {
    let entries = match entries(file) {
        Ok(entries) => entries,
        Err(error) => return vec![error],
    };
    let head = entries.first().filter(|head| head.text.is_empty());
    let head = head.and_then(|head| head.said.first());
    let mut problems = Vec::new();
    let is_named = head.is_some_and(|head| {
        let mut lines = head
            .lines()
            .filter_map(|line| line.strip_prefix("Language:"));
        lines.any(|said| said.trim() == code)
    });
    if !is_named {
        problems.push(format!("its head does not say `Language: {code}`"));
    }
    let Some((count, _)) = head.and_then(|head| forms(head)) else {
        problems.push("its head has no `Plural-Forms` that `sung-language` knows".to_owned());
        return problems;
    };
    let mut there = HashMap::new();
    for entry in entries.iter().filter(|entry| !entry.text.is_empty()) {
        if there.insert(entry.key(), entry).is_some() {
            problems.push(format!("“{}” is there twice", entry.text));
        }
    }
    let mut used = HashSet::new();
    for one in marked {
        let key = one.key();
        match there.get(&key) {
            Some(entry) => problems.extend(faults(one, entry, count)),
            None => problems.push(format!(
                "“{}” is missing. `cargo xtask languages` puts it in",
                one.text
            )),
        }
        used.insert(key);
    }
    for entry in entries.iter().filter(|entry| !entry.text.is_empty()) {
        if !used.contains(&entry.key()) {
            problems.push(format!(
                "“{}” is used nowhere. `cargo xtask languages` takes it out",
                entry.text
            ));
        }
    }
    problems
}

/// What is wrong with a translation, where a number asks for one of `count` forms.
fn faults(one: &Marked, entry: &Entry, count: usize) -> Vec<String> {
    let text = &one.text;
    let needed = if one.many.is_some() { count } else { 1 };
    if entry.said.len() != needed || entry.said.iter().any(String::is_empty) {
        return vec![format!("“{text}” is not translated")];
    }
    if entry.is_unsure {
        return vec![format!("“{text}” is marked as fuzzy, so it is not used")];
    }
    if entry.many != one.many {
        return vec![format!("“{text}” is there with another plural")];
    }
    let parts = |text: &str| -> HashSet<String> {
        names(text).into_iter().map(ToOwned::to_owned).collect()
    };
    let wanted = parts(one.many.as_ref().unwrap_or(text));
    let mut problems = Vec::new();
    for said in &entry.said {
        let has = parts(said);
        for name in has.difference(&wanted) {
            problems.push(format!("“{text}” has no `{{{name}}}`, but “{said}” has"));
        }
        for name in wanted.difference(&has) {
            // A form for one can say the number in a word.
            if one.many.is_none() || name != "count" {
                problems.push(format!("“{said}” lacks the `{{{name}}}` of “{text}”"));
            }
        }
        // What is put together with something else has a space at one end.
        let ends = |text: &str| [text.starts_with(' '), text.ends_with(' ')];
        if ends(text) != ends(said) {
            problems.push(format!("“{said}” does not begin and end as “{text}” does"));
        }
    }
    problems
}

/// Brings the catalogues up to date, or makes the one for `code`. Returns what there is to translate.
pub(crate) fn update(root: &Path, code: Option<&str>) -> anyhow::Result<Vec<String>> {
    let (marked, problems) = marked(root)?;
    if let Some(problem) = problems.first() {
        bail!("{problem}");
    }
    let place = root.join(PLACE);
    let mut catalogues = catalogues(&place)?;
    if let Some(code) = code {
        let is_code = |c: char| c.is_ascii_alphabetic();
        if code.is_empty() || !code.chars().all(is_code) {
            bail!("a language is named by its code, as in `es`");
        }
        catalogues.entry(code.to_owned()).or_default();
        catalogues.retain(|other, _| other == code);
    }
    let mut told = Vec::new();
    for (code, file) in catalogues {
        let old = entries(&file).map_err(|error| anyhow::anyhow!("{code}.po: {error}"))?;
        let (text, open) = written(&code, &old, &marked);
        let path = place.join(format!("{code}.po"));
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        told.push(format!(
            "{code}: {} texts, {open} to translate",
            marked.len()
        ));
    }
    Ok(told)
}

/// The text of a catalogue with everything that is marked, and how much of it is not translated yet.
fn written(code: &str, old: &[Entry], marked: &[Marked]) -> (String, usize) {
    let known: HashMap<String, &Entry> = old.iter().map(|entry| (entry.key(), entry)).collect();
    let mut out = String::new();
    let head = known.get("").copied();
    for remark in head.iter().flat_map(|head| &head.remarks) {
        line(&mut out, &format!("# {remark}"));
    }
    let new = format!("Language: {code}\n{HEAD}");
    let said = head.and_then(|head| head.said.first()).unwrap_or(&new);
    line(&mut out, "msgid \"\"\nmsgstr \"\"");
    for one in said.lines() {
        line(&mut out, &format!("\"{}\\n\"", escaped(one)));
    }
    let count = forms(said).map_or(2, |(count, _)| count);
    let mut open = 0;
    for one in marked {
        let entry = known.get(&one.key()).copied();
        out.push('\n');
        for remark in entry.iter().flat_map(|entry| &entry.remarks) {
            line(&mut out, &format!("# {remark}"));
        }
        for note in &one.notes {
            line(&mut out, &format!("#. {note}"));
        }
        for file in &one.files {
            line(&mut out, &format!("#: {file}"));
        }
        if entry.is_some_and(|entry| entry.is_unsure) {
            line(&mut out, "#, fuzzy");
        }
        if let Some(meant) = &one.meant {
            line(&mut out, &format!("msgctxt \"{}\"", escaped(meant)));
        }
        line(&mut out, &format!("msgid \"{}\"", escaped(&one.text)));
        let said = |at: usize| entry.and_then(|entry| entry.said.get(at)).cloned();
        if let Some(many) = &one.many {
            line(&mut out, &format!("msgid_plural \"{}\"", escaped(many)));
            for at in 0..count {
                let said = said(at).unwrap_or_default();
                line(&mut out, &format!("msgstr[{at}] \"{}\"", escaped(&said)));
            }
        } else {
            let said = said(0).unwrap_or_default();
            line(&mut out, &format!("msgstr \"{}\"", escaped(&said)));
        }
        let is_done = entry.is_some_and(|entry| faults(one, entry, count).is_empty());
        open += usize::from(!is_done);
    }
    (out, open)
}

fn line(out: &mut String, text: &str) {
    // Writing to a string cannot fail.
    let _ = writeln!(out, "{text}");
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = r##"
//! `tr!("not this")`
/* nor /* tr!("this") */ */
fn a<'a>(it: &'a str) -> char {
    // Translators: Said of a door,
    // and of a window.
    let one = tr!("Open"; "a door");
    let quote = '"';
    tr!(
        "Deleted \u{201c}{title}\u{201d}, \
         and \"more\"",
        title = it.get("x"),
    );
    trn!(count(it, [1, 2]), "1 song", "{count} songs", count = grouped(3));
    let raw = r#"tr!("nor in a text")"#;
    let key = mark!("Theme");
    str!("another macro");
    '\''
}
#[cfg(test)]
mod tests {
    fn b() { tr!("nor in a test"); }
}
const AFTER: &str = mark!("After");
"##;

    fn found() -> Vec<Marked> {
        let mut problems = Vec::new();
        let (mut all, mut places) = (Vec::new(), HashMap::new());
        for one in marks("a.rs", SOURCE, &mut problems) {
            add(one, "a.rs", &mut all, &mut places, &mut problems);
        }
        assert_eq!(problems, [""; 0]);
        all
    }

    #[test]
    fn marked_words_are_found_and_nothing_else() {
        let found = found();
        let texts: Vec<&str> = found.iter().map(|one| &*one.text).collect();
        let deleted = "Deleted “{title}”, and \"more\"";
        assert_eq!(texts, ["Open", deleted, "1 song", "Theme", "After"]);
        assert_eq!(found[0].meant.as_deref(), Some("a door"));
        assert_eq!(found[0].notes, ["Said of a door, and of a window."]);
        assert_eq!(found[1].notes, [""; 0]);
        assert_eq!(found[2].many.as_deref(), Some("{count} songs"));
    }

    /// What a new catalogue needs, filled in as a translator would.
    fn whole() -> String {
        let (text, open) = written("es", &[], &found());
        assert_eq!(open, 5);
        text.replace(
            "msgid \"Open\"\nmsgstr \"\"",
            "msgid \"Open\"\nmsgstr \"Abierta\"",
        )
        .replace(
            "more\\\"\"\nmsgstr \"\"",
            "more\\\"\"\nmsgstr \"«{title}»\"",
        )
        .replace("msgstr[0] \"\"", "msgstr[0] \"una canción\"")
        .replace("msgstr[1] \"\"", "msgstr[1] \"{count} canciones\"")
        .replace("\"Theme\"\nmsgstr \"\"", "\"Theme\"\nmsgstr \"Tema\"")
        .replace("\"After\"\nmsgstr \"\"", "\"After\"\nmsgstr \"Después\"")
    }

    #[test]
    fn a_whole_catalogue_is_right_and_stays_as_it_is() {
        let file = whole();
        assert_eq!(compare("es", &file, &found()), [""; 0]);
        let again = written("es", &entries(&file).unwrap(), &found());
        assert_eq!(again, (file, 0));
    }

    #[test]
    fn what_is_wrong_with_a_catalogue_is_told() {
        let file = whole();
        for (from, to, said) in [
            (
                "msgstr \"Tema\"",
                "msgstr \"\"",
                "“Theme” is not translated",
            ),
            ("«{title}»", "«{titulo}»", "lacks the `{title}`"),
            ("«{title}»", "«{title}» {more}", "has no `{more}`"),
            ("\"Tema\"", "\"Tema \"", "does not begin and end"),
            ("msgid \"After\"", "msgid \"Before\"", "“After” is missing"),
            (
                "msgid \"After\"",
                "msgid \"Before\"",
                "“Before” is used nowhere",
            ),
            ("msgid \"After\"", "#, fuzzy\nmsgid \"After\"", "fuzzy"),
            ("msgid \"After\"", "msgid \"Theme\"", "is there twice"),
            ("Language: es", "Language: fr", "`Language: es`"),
            ("plural=(n != 1)", "plural=n", "`Plural-Forms`"),
        ] {
            let wrong = compare("es", &file.replace(from, to), &found());
            assert!(
                wrong.iter().any(|wrong| wrong.contains(said)),
                "{to}: {wrong:?}"
            );
        }
    }

    #[test]
    fn one_text_has_one_plural() {
        let source = r#"trn!(a, "1 song", "{count} songs"); trn!(b, "1 song", "{count} pieces");"#;
        let mut problems = Vec::new();
        let (mut all, mut places) = (Vec::new(), HashMap::new());
        for one in marks("a.rs", source, &mut problems) {
            add(one, "a.rs", &mut all, &mut places, &mut problems);
        }
        assert_eq!(problems.len(), 1, "{problems:?}");
    }
}
