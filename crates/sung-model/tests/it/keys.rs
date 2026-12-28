//! The keys a person chose: that each does one thing, and that they come back from the file.

use std::collections::{BTreeMap, HashMap};

use sung_model::{CTRL, Chord, DeskChoice, Keys, Press, Refusal, Setting, Settings, Shortcut};

/// Numbers by chance, the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % most
    }

    fn chord(&mut self) -> Chord {
        let signs: Vec<char> = "abcklmpyz059,/?+-é".chars().collect();
        let key = match self.below(9) {
            0 => Press::Space,
            1 => Press::Left,
            2 => Press::Right,
            3 => Press::Up,
            4 => Press::Down,
            5 => Press::Function(u8::try_from(self.below(12)).unwrap() + 1),
            _ => Press::Sign(*signs.get(self.below(signs.len())).unwrap()),
        };
        let held = self.below(8);
        Chord::new(held & 1 > 0, held & 2 > 0, held & 4 > 0, key).unwrap()
    }
}

fn chord(words: &str) -> Chord {
    words.parse().unwrap()
}

/// Every chord there is does one thing at most, and no more are kept than there may be.
fn assert_sound(keys: &Keys) {
    let mut owners: HashMap<Chord, Shortcut> = HashMap::new();
    for shortcut in Shortcut::ALL {
        let chords = keys.of(*shortcut);
        assert!(chords.len() <= Keys::EACH);
        for chord in chords {
            assert_eq!(owners.insert(*chord, *shortcut), None, "{chord}: {keys:?}");
            assert_eq!(keys.does(*chord), Some(*shortcut));
            assert_eq!(shortcut.may_have(*chord), Ok(()), "{chord}");
        }
        assert_eq!(keys.is_changed(*shortcut), chords != shortcut.usual());
    }
}

#[test]
fn the_usual_keys_do_one_thing_each() {
    let keys = Keys::default();
    assert_sound(&keys);
    let words: Vec<&str> = Shortcut::ALL.iter().map(|one| one.word()).collect();
    let mut once = words.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), words.len());
}

#[test]
fn whatever_is_chosen_a_key_does_one_thing_and_comes_back_from_the_file() {
    let mut dice = Dice(7);
    for _ in 0..200 {
        let mut settings = Settings::default();
        for _ in 0..12 {
            let shortcut = Shortcut::ALL[dice.below(Shortcut::ALL.len())];
            let choice = match dice.below(8) {
                0 => DeskChoice::UsualKeys(Some(shortcut)),
                count => {
                    let chords: Vec<Chord> = (0..count % 4).map(|_| dice.chord()).collect();
                    DeskChoice::Keys(shortcut, chords)
                }
            };
            settings.apply(Setting::Desk(choice.clone()));
            let keys = &settings.desk.keys;
            assert_sound(keys);
            match &choice {
                DeskChoice::UsualKeys(Some(shortcut)) => {
                    assert_eq!(keys.of(*shortcut), shortcut.usual());
                }
                DeskChoice::Keys(shortcut, chords) => {
                    let mut wanted: Vec<Chord> = Vec::new();
                    for chord in chords {
                        if shortcut.may_have(*chord).is_ok() && !wanted.contains(chord) {
                            wanted.push(*chord);
                        }
                    }
                    wanted.truncate(Keys::EACH);
                    assert_eq!(keys.of(*shortcut), wanted);
                }
                _ => {}
            }
            let text = serde_json::to_string(&settings).unwrap();
            let read: Settings = serde_json::from_str(&text).unwrap();
            assert_eq!(read.bounded(), settings, "{text}");
        }
        settings.apply(Setting::Desk(DeskChoice::UsualKeys(None)));
        assert_eq!(settings, Settings::default());
    }
}

/// A file somebody wrote by hand may hold anything.
#[test]
fn what_is_no_key_is_left_out_of_a_file() {
    let mut dice = Dice(3);
    for _ in 0..300 {
        let mut written = BTreeMap::new();
        for _ in 0..6 {
            let shortcut = Shortcut::ALL[dice.below(Shortcut::ALL.len())];
            let mut chords: Vec<String> = (0..3).map(|_| dice.chord().to_string()).collect();
            chords.push("Ctrl+Bogus".to_owned());
            chords.rotate_right(dice.below(4));
            written.insert(shortcut.word().to_owned(), chords);
        }
        written.insert("fly".to_owned(), vec!["Ctrl+B".to_owned()]);
        assert_sound(&Keys::from(written));
    }
    // What was chosen goes before what is usual.
    let written = BTreeMap::from([("mute".to_owned(), vec!["ctrl+l".to_owned()])]);
    let keys = Keys::from(written);
    assert_eq!(keys.does(chord("Ctrl+L")), Some(Shortcut::Mute));
    assert_eq!(keys.of(Shortcut::Queue), []);
}

#[test]
fn a_chord_is_read_as_it_is_written() {
    let mut dice = Dice(1);
    for _ in 0..2_000 {
        let chord = dice.chord();
        assert_eq!(chord.to_string().parse(), Ok(chord), "{chord}");
    }
    for (words, told) in [
        ("shift + ctrl+ p", "Ctrl+Shift+P"),
        ("Ctrl+plus", "Ctrl+Plus"),
        ("-", "Minus"),
        ("f11", "F11"),
        ("Shift+?", "?"),
    ] {
        assert_eq!(chord(words).to_string(), told.replace("Ctrl", CTRL));
    }
    for wrong in [
        "",
        "+",
        "Ctrl+",
        "F0",
        "F25",
        "Super+A",
        "Ctrl+Enter",
        "\u{7}",
    ] {
        assert!(wrong.parse::<Chord>().is_err(), "{wrong}");
    }
}

#[test]
fn keys_that_something_else_needs_are_refused() {
    let refused = |words: &str| chord(words).refusal();
    for desktop in [
        "Ctrl+Alt+T",
        "Alt+F4",
        "Alt+Space",
        "Ctrl+F2",
        "Ctrl+Alt+Left",
    ] {
        assert_eq!(refused(desktop), Some(Refusal::Desktop), "{desktop}");
    }
    for writing in [
        "Ctrl+C",
        "Ctrl+V",
        "Ctrl+Shift+Z",
        "Ctrl+Shift+Left",
        "Ctrl+Up",
    ] {
        assert_eq!(refused(writing), Some(Refusal::Writing), "{writing}");
    }
    for taken in [
        "5",
        "Up",
        "Shift+Down",
        "Alt+Up",
        "Ctrl+0",
        "Ctrl+Plus",
        "Ctrl+Space",
    ] {
        assert_eq!(refused(taken), Some(Refusal::Taken), "{taken}");
    }
    for free in [
        "M",
        "Shift+Space",
        "F5",
        "Ctrl+Shift+M",
        "Alt+Right",
        "Shift+Left",
        ".",
    ] {
        assert_eq!(refused(free), None, "{free}");
    }
    // One that is usual can always be had back, and by nobody else.
    assert_eq!(Shortcut::Undo.may_have(chord("Ctrl+Z")), Ok(()));
    assert!(Shortcut::Next.may_have(chord("Ctrl+Z")).is_err());
}
