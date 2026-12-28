//! What the program is started with. Links are the toolkit's affair, see [`App::visit`]; the
//! rest is one of a few words. The desktop entry uses them for its actions, a person can bind them
//! to keys, and a bar or a script steers the player with them and reads what it plays.
//!
//! [`App::visit`]: crate::App::visit

use std::ffi::OsString;
use std::fmt::Write as _;

use sung_desktop::{Order, Step, Switch};
use sung_model::Repeat;

/// What a start is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Launch {
    /// To see the window, and whatever a link leads to.
    Open,
    /// To steer the music. The player that runs already does it, or else this one once it has
    /// opened, if it can.
    Do(Order),
    /// To read what plays.
    Status,
    /// To read it again whenever it changes.
    Follow,
    /// To have the player end, and to begin none.
    Quit,
    /// To read what can be asked.
    Help,
    /// To read which version this is.
    Version,
}

/// The words, what may follow them, and what they do, as the help has them.
const WORDS: [(&str, &str, &str); 17] = [
    ("--play-pause", "", "Play, or pause"),
    ("--next", "", "Go to the next song"),
    ("--previous", "", "Go to the previous song"),
    (
        "--play",
        "[WORDS or LINK]",
        "Play a song, or what a link leads to, or go on",
    ),
    ("--queue", "WORDS or LINK", "Put it at the end of the queue"),
    ("--volume", "40, +5 or -5", "Set the volume, in percent"),
    ("--seek", "1:30, +10 or -10", "Go to a place in the song"),
    ("--like", "[on|off]", "Like the song, or no longer"),
    (
        "--shuffle",
        "[on|off]",
        "Play in a random order, or no longer",
    ),
    (
        "--repeat",
        "[off|all|one]",
        "Choose what happens at the end",
    ),
    ("--status", "", "Say what plays, as a line of JSON"),
    ("--follow", "", "Say it again whenever it changes"),
    ("--show", "", "Bring the window to the front"),
    ("--quit", "", "End the one that is open, and wait for that"),
    ("--version", "", "Say which version this is"),
    ("--help", "", "Say this"),
    // The addresses that a desktop hands over stand by themselves.
    ("LINK", "", "Open Sung with what a link leads to"),
];

/// The longest song there is to go to a place in, in seconds.
const LONGEST: f64 = 100.0 * 3600.0;

impl Launch {
    /// Reads the arguments after the program's name. An error is a sentence for the terminal.
    pub fn read(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let words = arguments.into_iter();
        let mut words = words.map(|word| word.to_string_lossy().into_owned());
        let mut launch = None;
        let mut rest = Vec::new();
        while let Some(word) = rest.pop().or_else(|| words.next()) {
            let next = match &*word {
                "--play-pause" => Self::Do(Order::Toggle),
                "--next" => Self::Do(Order::Next),
                "--previous" => Self::Do(Order::Previous),
                "--play" => Self::Do(match all(&mut words) {
                    said if said.is_empty() => Order::Resume,
                    said => Order::Play(said),
                }),
                "--queue" => match all(&mut words) {
                    said if said.is_empty() => {
                        return Err(format!("{word} needs a name or a link. See --help."));
                    }
                    said => Self::Do(Order::Queue(said)),
                },
                "--volume" => {
                    let said = words.next().unwrap_or_default();
                    let step = volume(&said).ok_or_else(|| wrong(&word, &said))?;
                    Self::Do(Order::Volume(step))
                }
                "--seek" => {
                    let said = words.next().unwrap_or_default();
                    let step = place(&said).ok_or_else(|| wrong(&word, &said))?;
                    Self::Do(Order::Seek(step))
                }
                "--like" => Self::Do(Order::Like(switch(&mut words, &mut rest))),
                "--shuffle" => Self::Do(Order::Shuffle(switch(&mut words, &mut rest))),
                "--repeat" => {
                    let said = words.next();
                    let repeat = match said.as_deref() {
                        Some("off") => Some(Repeat::Off),
                        Some("all") => Some(Repeat::All),
                        Some("one") => Some(Repeat::One),
                        _ => {
                            rest.extend(said);
                            None
                        }
                    };
                    Self::Do(Order::Repeat(repeat))
                }
                "--status" => Self::Status,
                "--follow" => Self::Follow,
                "--show" => Self::Open,
                "--quit" => Self::Quit,
                "--version" | "-V" => Self::Version,
                "--help" | "-h" => Self::Help,
                link if link.contains("://") => continue,
                other => return Err(format!("`{other}` means nothing here. See --help.")),
            };
            if launch.replace(next).is_some() {
                return Err("only one thing at a time. See --help.".to_owned());
            }
        }
        Ok(launch.unwrap_or(Self::Open))
    }

    /// The help, for a program that goes by `name`.
    pub fn help(name: &str) -> String {
        let mut help =
            format!("Usage: {name} [WORD]\n\nOpens Sung, or the one that is open already.\n\n");
        for (word, what, does) in WORDS {
            let word = format!("{word} {what}");
            // Writing to a string cannot fail.
            let _ = writeln!(help, "  {word:<26}{does}");
        }
        help
    }
}

fn wrong(word: &str, said: &str) -> String {
    format!("`{said}` is nothing for {word}. See --help.")
}

/// All that follows, so that a name of several words needs no quotes.
fn all(words: &mut impl Iterator<Item = String>) -> String {
    let said = words.collect::<Vec<_>>().join(" ");
    said.trim().to_owned()
}

/// On, off, or neither, and then the word is another one.
fn switch(words: &mut impl Iterator<Item = String>, rest: &mut Vec<String>) -> Switch {
    let said = words.next();
    match said.as_deref() {
        Some("on") => Switch::On,
        Some("off") => Switch::Off,
        _ => {
            rest.extend(said);
            Switch::Turn
        }
    }
}

/// A number, or with a sign in front how much more or less. At most `most`.
fn step(said: &str, most: f64, read: impl Fn(&str) -> Option<f64>) -> Option<Step> {
    let (sign, digits) = match said.as_bytes().first()? {
        b'+' => (Some(1.0), &said[1..]),
        b'-' => (Some(-1.0), &said[1..]),
        _ => (None, said),
    };
    let number = read(digits).filter(|number| (0.0..=most).contains(number))?;
    Some(sign.map_or(Step::To(number), |sign| Step::By(sign * number)))
}

/// Digits, perhaps with a point among them, and nothing else that could be read as a number.
fn number(said: &str) -> Option<f64> {
    let fits = said.len() <= 12 && said.starts_with(|c: char| c.is_ascii_digit());
    let plain = said
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    said.parse().ok().filter(|_| fits && plain)
}

fn volume(said: &str) -> Option<Step> {
    step(said, 100.0, |said| {
        number(said.strip_suffix('%').unwrap_or(said))
    })
}

/// Seconds, or minutes and seconds, or hours too.
fn place(said: &str) -> Option<Step> {
    step(said, LONGEST, |said| {
        let parts: Vec<&str> = said.split(':').collect();
        if parts.len() > 3 {
            return None;
        }
        parts
            .into_iter()
            .try_fold(0.0, |all, part| Some(all * 60.0 + number(part)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Launch, String> {
        Launch::read(arguments.iter().map(OsString::from))
    }

    #[test]
    fn each_word_of_the_help_means_something_else() {
        let mut all = Vec::new();
        for (word, what, _) in WORDS {
            assert!(Launch::help("sung").contains(word));
            let launch = match (word, what) {
                ("LINK", _) => continue,
                ("--play" | "--queue", _) => read(&[word, "a", "song"]).unwrap(),
                ("--volume" | "--seek", _) => read(&[word, "+5"]).unwrap(),
                _ => read(&[word]).unwrap(),
            };
            assert_eq!(launch == Launch::Open, word == "--show", "{word}");
            assert!(!all.contains(&launch), "{word}");
            all.push(launch);
        }
        assert_eq!(read(&["--play-pause"]), Ok(Launch::Do(Order::Toggle)));
        assert_eq!(read(&["--next"]), Ok(Launch::Do(Order::Next)));
        assert_eq!(read(&["--previous"]), Ok(Launch::Do(Order::Previous)));
        assert_eq!(
            read(&["--play", "a", "song"]),
            Ok(Launch::Do(Order::Play("a song".into())))
        );
    }

    #[test]
    fn links_open_it_and_what_is_neither_is_told() {
        assert_eq!(read(&[]), Ok(Launch::Open));
        assert_eq!(read(&["https://youtu.be/aaaaaaaaaaa"]), Ok(Launch::Open));
        for wrong in ["--nxet", "-x", "song.mp3", ""] {
            assert!(read(&[wrong]).unwrap_err().contains("--help"), "{wrong}");
        }
        assert!(read(&["--next", "--previous"]).is_err());
        assert!(read(&["--like", "--next"]).is_err());
        assert!(read(&["--like", "maybe"]).is_err());
    }

    #[test]
    fn numbers_are_places_or_steps_and_nothing_wild() {
        let told = |words: &[&str]| match read(words) {
            Ok(Launch::Do(Order::Volume(step) | Order::Seek(step))) => Some(step),
            _ => None,
        };
        for (said, step) in [
            ("40", Step::To(40.0)),
            ("40%", Step::To(40.0)),
            ("+5", Step::By(5.0)),
            ("-5", Step::By(-5.0)),
            ("0", Step::To(0.0)),
        ] {
            assert_eq!(told(&["--volume", said]), Some(step), "{said}");
        }
        for (said, step) in [
            ("90", Step::To(90.0)),
            ("1:30", Step::To(90.0)),
            ("1:00:01", Step::To(3601.0)),
            ("+0.5", Step::By(0.5)),
            ("-1:00", Step::By(-60.0)),
        ] {
            assert_eq!(told(&["--seek", said]), Some(step), "{said}");
        }
        for wrong in [
            "",
            "+",
            "-",
            "101",
            "+-5",
            "1e2",
            "nan",
            "inf",
            "5 0",
            "\u{ff15}",
            "1:2:3:4",
            ":",
            "9999999999999999",
        ] {
            assert_eq!(told(&["--volume", wrong]), None, "{wrong}");
            if wrong != "101" {
                assert_eq!(told(&["--seek", wrong]), None, "{wrong}");
            }
        }
        assert!(read(&["--volume"]).is_err() && read(&["--queue", " "]).is_err());
    }

    #[test]
    fn what_can_be_left_out_may_be() {
        for (words, order) in [
            (&["--play"][..], Order::Resume),
            (&["--play", " "], Order::Resume),
            (&["--like"], Order::Like(Switch::Turn)),
            (&["--like", "on"], Order::Like(Switch::On)),
            (&["--shuffle", "off"], Order::Shuffle(Switch::Off)),
            (&["--repeat"], Order::Repeat(None)),
            (&["--repeat", "one"], Order::Repeat(Some(Repeat::One))),
        ] {
            assert_eq!(read(words), Ok(Launch::Do(order)), "{words:?}");
        }
    }
}
