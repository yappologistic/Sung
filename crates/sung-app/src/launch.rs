//! What the program is started with. Links are the toolkit's affair, see [`App::visit`]; the
//! rest is one of a few words. The desktop entry uses them for its actions, and a person can
//! bind them to keys where the desktop has none for music.
//!
//! [`App::visit`]: crate::App::visit

use std::ffi::OsString;
use std::fmt::Write as _;

use sung_model::Command;

/// What a start is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Launch {
    /// To see the window, and whatever a link leads to.
    Open,
    /// To steer the music. The player that runs already does it, or else this one once it has
    /// opened.
    Do(Command),
    /// To read what can be asked.
    Help,
    /// To read which version this is.
    Version,
}

/// The words and what they do, as the help has them.
const WORDS: [(&str, &str); 5] = [
    ("--play-pause", "Play, or pause"),
    ("--next", "Go to the next song"),
    ("--previous", "Go to the previous song"),
    ("--version", "Say which version this is"),
    ("--help", "Say this"),
];

impl Launch {
    /// Reads the arguments after the program's name. An error is a sentence for the terminal.
    pub fn read(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut launch = Self::Open;
        for argument in arguments {
            let word = argument.to_string_lossy();
            let next = match &*word {
                "--play-pause" => Self::Do(Command::Toggle),
                "--next" => Self::Do(Command::Next),
                "--previous" => Self::Do(Command::Previous),
                "--version" | "-V" => Self::Version,
                "--help" | "-h" => Self::Help,
                link if link.contains("://") => continue,
                other => return Err(format!("`{other}` means nothing here. See --help.")),
            };
            if launch != Self::Open {
                return Err("only one thing at a time. See --help.".to_owned());
            }
            launch = next;
        }
        Ok(launch)
    }

    /// The help, for a program that goes by `name`.
    pub fn help(name: &str) -> String {
        let mut help = format!(
            "Usage: {name} [LINK]\n       {name} WORD\n\n\
             Opens Sung, or the one that is open already. LINK is the address of a song, an\n\
             album, an artist or a playlist of YouTube or YouTube Music.\n\n"
        );
        for (word, does) in WORDS {
            // Writing to a string cannot fail.
            let _ = writeln!(help, "  {word:<14}{does}");
        }
        help
    }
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
        for (word, _) in WORDS {
            let launch = read(&[word]).unwrap();
            assert_ne!(launch, Launch::Open, "{word}");
            assert!(!all.contains(&launch), "{word}");
            assert!(Launch::help("sung").contains(word));
            all.push(launch);
        }
        assert_eq!(read(&["--play-pause"]), Ok(Launch::Do(Command::Toggle)));
        assert_eq!(read(&["--next"]), Ok(Launch::Do(Command::Next)));
        assert_eq!(read(&["--previous"]), Ok(Launch::Do(Command::Previous)));
    }

    #[test]
    fn links_open_it_and_what_is_neither_is_told() {
        assert_eq!(read(&[]), Ok(Launch::Open));
        assert_eq!(read(&["https://youtu.be/aaaaaaaaaaa"]), Ok(Launch::Open));
        for wrong in ["--nxet", "-x", "song.mp3", ""] {
            assert!(read(&[wrong]).unwrap_err().contains("--help"), "{wrong}");
        }
        assert!(read(&["--next", "--previous"]).is_err());
    }
}
