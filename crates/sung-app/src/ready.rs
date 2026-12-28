//! Getting ready before anyone asks: the fonts.
//!
//! The first word set in a style has the widths of all its letters worked out. For a variable font
//! that takes one to five milliseconds a style, and a page that brings four new ones to the screen
//! would spend them in the frame that answers the press. So once the window is up, one word is set
//! in each style, one style at a time, while nothing moves. Nobody sees or hears it.
//!
//! The app's own font has Latin, Greek and Cyrillic letters. All others come from the system's
//! fonts, which the toolkit looks up when it meets the first letter of a script. It does not wait
//! for them: until they are there it draws an empty box for every letter. So [`Scripts`] looks
//! them up before there is a window, on a thread of its own, and the window waits for the ones a
//! library is most likely to hold.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rune::text::{TextSystem, measure, with_fonts};
use rune::{El, Tx, WakeKey, el, text};
use sung_assets::{FONT, FONT_FAMILY};
use sung_theme::type_scale;
use sung_ui::weighed;

use crate::App;

/// The wake of this module.
const READY: WakeKey = WakeKey::new(11);

/// How long the window has been up before it starts, in seconds: its first frames are its own.
const AFTER: f64 = 0.4;

/// How long one style waits for the next, in seconds.
const BETWEEN: f64 = 0.05;

/// How many scripts are set at a time. Their fonts have been looked up, and a word of two letters
/// takes much less than all letters of a style. Each time the whole page is drawn once more.
const TOGETHER: usize = 4;

/// All letters whose widths are kept together, and the marks that are kept beside them.
const LETTERS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`\
                       abcdefghijklmnopqrstuvwxyz{|}~ \u{2018}\u{2019}\u{201c}\u{201d}\u{2013}\u{2014}\u{2026}";

/// A word in each script the app's own font does not have, those a library is most likely
/// to hold first: the window waits for the first [`COMMON`].
const SCRIPTS: [&str; 24] = [
    "\u{6f22}\u{5b57}",
    "\u{304b}\u{306a}\u{30ab}\u{30ca}",
    "\u{d55c}\u{ae00}",
    "\u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}",
    "\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea}",
    "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}",
    "\u{e44}\u{e17}\u{e22}",
    "\u{1f600}",
    "\u{2665}\u{2605}\u{266b}",
    "\u{9ac}\u{9be}\u{982}\u{9b2}\u{9be}",
    "\u{ba4}\u{bae}\u{bbf}\u{bb4}\u{bcd}",
    "\u{c24}\u{c46}\u{c32}\u{c41}\u{c17}\u{c41}",
    "\u{d2e}\u{d32}\u{d2f}\u{d3e}\u{d33}\u{d02}",
    "\u{c95}\u{ca8}\u{ccd}\u{ca8}\u{ca1}",
    "\u{a2a}\u{a70}\u{a1c}\u{a3e}\u{a2c}\u{a40}",
    "\u{a97}\u{ac1}\u{a9c}\u{ab0}\u{abe}\u{aa4}\u{ac0}",
    "\u{dc3}\u{dd2}\u{d82}\u{dc4}\u{dbd}",
    "\u{10e5}\u{10d0}\u{10e0}",
    "\u{540}\u{561}\u{575}",
    "\u{12a0}\u{121b}\u{122d}\u{129b}",
    "\u{1781}\u{17d2}\u{1798}\u{17c2}\u{179a}",
    "\u{ea5}\u{eb2}\u{ea7}",
    "\u{1019}\u{103c}\u{1014}\u{103a}\u{1019}\u{102c}",
    "\u{1d504}\u{2211}",
];

/// How many of [`SCRIPTS`] the window waits for: Chinese, Japanese, Korean, Arabic, Hebrew,
/// Devanagari, Thai, faces and hearts. Together 100 ms, most of which the library takes anyway.
const COMMON: usize = 9;

/// The longest the window waits, for a system whose fonts are on a slow disk.
const PATIENCE: Duration = Duration::from_millis(600);

/// How long to wait for word from the toolkit before asking it once more.
const ASK_AGAIN: Duration = Duration::from_millis(20);

/// The system's fonts for other scripts, being looked up.
#[derive(Debug)]
pub struct Scripts(Receiver<()>);

impl Scripts {
    /// Starts to look them up. The first thing a program does, so that it goes on beside all else.
    pub fn look_up() -> Self {
        Self::look_up_within(PATIENCE)
    }

    fn look_up_within(patience: Duration) -> Self {
        let (common, receiver) = channel();
        let looking = std::thread::Builder::new()
            .name("scripts".into())
            .spawn(move || {
                let _fonts = with_fonts(&[FONT], (FONT_FAMILY, "ui-monospace"));
                let (first, rest) = SCRIPTS.split_at(COMMON);
                let look_up = |words: &[&str]| {
                    for word in words {
                        measure(word, &[], type_scale::BODY_MEDIUM, None);
                    }
                };
                look_up(first);
                // A window also asks which font has the faces, and that is found out when it
                // asks, not when a word is measured.
                ask_as_window(first, Instant::now() + patience);
                // Nobody listens any more once the window has lost its patience.
                let _ = common.send(());
                look_up(rest);
            });
        // Without the thread nobody ever sends, and the wait ends at once.
        drop(looking);
        Self(receiver)
    }

    /// Waits until the common ones are there. To be called right before the window opens.
    pub fn wait(self) {
        let _ = self.0.recv_timeout(PATIENCE);
    }
}

/// Sets `words` as a window does, and waits until it has all that it asked the system for.
///
/// What that finds is there for the next window. Linux keeps the answers, too. macOS and Windows
/// are asked again by each window, and only the fonts are there already.
fn ask_as_window(words: &[&str], deadline: Instant) {
    let (woken, wake) = channel();
    let mut window = like_window(move || {
        let _ = woken.send(());
    });
    loop {
        for word in words {
            window.measure(word, type_scale::BODY_MEDIUM, 1.0);
        }
        if !window.async_fallbacks_unresolved() || Instant::now() >= deadline {
            break;
        }
        let _ = wake.recv_timeout(ASK_AGAIN);
        window.follow_async_fallbacks();
    }
}

/// What a window sets its words with: it goes on without a font it does not have, and `woken` is
/// called when that has come.
fn like_window(woken: impl Fn() + Send + Sync + 'static) -> TextSystem {
    let mut window = TextSystem::new(&[FONT], (FONT_FAMILY, "ui-monospace"));
    window.set_async_fallback_waker(Some(Arc::new(woken)));
    window
}

/// How far the fonts are.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fonts {
    /// The style, and then the scripts, that are next, counted from one: none has been asked for before.
    style: usize,
    /// When it is its turn.
    due: Option<f64>,
}

impl Fonts {
    /// Whether every style and every script has been set.
    fn are_ready(self) -> bool {
        self.style > type_scale::ALL.len() + SCRIPTS.len().div_ceil(TOGETHER)
    }
}

impl App {
    /// Sets the next words when it is its turn. Returns whether it did.
    pub(crate) fn ready_fonts(&mut self, clock: f64, tx: &mut Tx) -> bool {
        if self.fonts.are_ready() {
            return false;
        }
        let due = *self.fonts.due.get_or_insert(clock + AFTER);
        let moves = self.travels() || self.flight.is_some() || self.moves();
        if clock < due || moves {
            tx.wake_at_key(READY, due.max(clock + BETWEEN));
            return false;
        }
        self.fonts = Fonts {
            style: self.fonts.style + 1,
            due: Some(clock + BETWEEN),
        };
        tx.wake_at_key(READY, clock + BETWEEN);
        true
    }

    /// The words, which take no room. After the styles come the scripts: once the window has set
    /// one it keeps the font, which would otherwise be let go when the program rests.
    pub(crate) fn sample(&self) -> Option<El> {
        let place = self.fonts.style.checked_sub(1)?;
        let (words, style) = if let Some(style) = type_scale::ALL.get(place) {
            (LETTERS.to_owned(), *style)
        } else {
            let mut scripts = SCRIPTS.chunks(TOGETHER);
            let words = scripts.nth(place - type_scale::ALL.len())?;
            (words.join(" "), type_scale::BODY_MEDIUM)
        };
        Some(
            el().key("letters")
                .absolute(0.0, 0.0)
                .size(0.0, 0.0)
                .a11y_hidden()
                .opacity(0.0)
                .child(text(words).font(weighed(style))),
        )
    }
}

#[cfg(test)]
mod tests {
    use rune::text::{TextLayout, resolved_family_of};

    use super::*;

    /// Whether `text` has letters for `word`, and not the boxes of the app's own font.
    fn has(mut text: TextSystem, word: &str) -> bool {
        let set = text.layout_live(word, type_scale::BODY_MEDIUM, 1.0);
        resolved_family_of(&TextLayout::Single(set)).is_some_and(|family| family != FONT_FAMILY)
    }

    /// The letters of a window do not wait for a font: what is not known when they are set comes
    /// later, and is an empty box until then.
    #[test]
    fn titles_in_other_scripts_have_their_letters_from_the_first_frame() {
        let in_window = |word| has(like_window(|| {}), word);
        // Windows has the usual fonts of its own there without asking.
        let nobody_looked = !in_window(SCRIPTS[COMMON]);
        assert!(cfg!(windows) || nobody_looked, "it is there already");
        // A busy computer may take longer than anybody waits for a window.
        let begun = Instant::now();
        let looking = Scripts::look_up_within(Duration::from_secs(60));
        looking.0.recv().expect("the thread runs");
        let took = begun.elapsed();
        let boxes = SCRIPTS.into_iter().take(COMMON);
        let boxes: Vec<&str> = boxes.filter(|word| !in_window(word)).collect();
        // This one waits for its fonts. What is a box here as well has none on this computer.
        let patient = || TextSystem::new(&[FONT], (FONT_FAMILY, "ui-monospace"));
        let boxes: Vec<&str> = boxes
            .into_iter()
            .filter(|word| has(patient(), word))
            .collect();
        assert!(boxes.is_empty(), "{boxes:?} are boxes after {took:?}");
        assert!(took < Duration::from_secs(30), "it waited {took:?}");
    }

    #[cfg(target_os = "macos")]
    mod facts {
        use std::fmt::Write as _;
        use std::path::Path;
        use std::process::Command;

        use super::*;
        use sung_testkit::Usage;

        const PINGFANG: &str = "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc";

        fn family(mut text: TextSystem, word: &str) -> Option<String> {
            let set = text.layout_live(word, type_scale::BODY_MEDIUM, 1.0);
            resolved_family_of(&TextLayout::Single(set))
        }

        fn memory() -> usize {
            Usage::now().memory
        }

        #[test]
        fn facts_files() {
            let mut code = String::from(
                "import CoreText\nimport Foundation\nlet ui = CTFontCreateUIFontForLanguage(.system, 14, nil)!\nfor w in [",
            );
            for word in SCRIPTS {
                write!(code, "\"{word}\",").unwrap();
            }
            code.push_str(
                "] {\n for c in Set(w.map { String($0) }) {\n let f = CTFontCreateForStringWithLanguage(ui, c as CFString, CFRange(location: 0, length: c.utf16.count), nil)\n let u = CTFontCopyAttribute(f, kCTFontURLAttribute) as? URL\n let n = u.flatten { try? FileManager.default.attributesOfItem(atPath: $0.path)[.size] as? Int }\n print(\"FACT\", c, CTFontCopyFamilyName(f), u?.path ?? \"-\", n ?? 0)\n }\n}\n",
            );
            let code = code.replace("u.flatten {", "u.flatMap {");
            let folder = tempfile::tempdir().unwrap();
            let file = folder.path().join("fonts.swift");
            std::fs::write(&file, code).unwrap();
            let said = Command::new("swift").arg(&file).output().unwrap();
            println!("{}", String::from_utf8_lossy(&said.stdout));
            println!("{}", String::from_utf8_lossy(&said.stderr));
            let found = Command::new("find")
                .args(["/System/Library", "-iname", "*pingfang*", "-size", "+100k"])
                .output()
                .unwrap();
            println!("FOUND {}", String::from_utf8_lossy(&found.stdout));
        }

        #[test]
        fn facts_memory_each() {
            let _fonts = with_fonts(&[FONT], (FONT_FAMILY, "ui-monospace"));
            measure("abc", &[], type_scale::BODY_MEDIUM, None);
            println!("FACT begin {} kB", memory());
            for word in SCRIPTS {
                let before = memory();
                let begun = Instant::now();
                measure(word, &[], type_scale::BODY_MEDIUM, None);
                let took = begun.elapsed();
                let now = memory();
                println!(
                    "FACT {word} {} kB more, {now} kB, {took:?}",
                    now - before.min(now)
                );
            }
            for word in SCRIPTS {
                println!("FACT {word} in {:?}", family(like_window(|| {}), word));
            }
        }

        #[test]
        fn facts_mapped() {
            let _fonts = with_fonts(&[FONT], (FONT_FAMILY, "ui-monospace"));
            measure("abc", &[], type_scale::BODY_MEDIUM, None);
            let before = memory();
            for word in &SCRIPTS[1..COMMON] {
                measure(word, &[], type_scale::BODY_MEDIUM, None);
            }
            println!("FACT others {before} to {} kB", memory());
            let begun = Instant::now();
            let bytes = sung_native::fonts::mapped(Path::new(PINGFANG)).unwrap();
            println!("FACT mapped {} bytes", bytes.len());
            let names = text::add_static_font(bytes);
            println!("FACT added {names:?} {:?} {} kB", begun.elapsed(), memory());
            for word in SCRIPTS {
                let mut window = like_window(|| {});
                window.measure(word, type_scale::BODY_MEDIUM, 1.0);
                let waits = window.async_fallbacks_unresolved();
                println!("FACT {word} waits {waits} in {:?}", family(window, word));
            }
            println!("FACT end {} kB", memory());
        }
    }
}
