//! `colours.toml` in the settings folder, followed as the person edits it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use sung_language::tr;
use sung_model::OwnColours;
use sung_store::read_colours;

use crate::reading;

/// The name of the file.
const NAME: &str = "colours.toml";
/// Far more than six colours and all there is to say about them.
const LARGEST: u64 = 64 << 10;

/// The file, and what it said when it could be read last.
#[derive(Debug)]
pub(crate) struct Written {
    file: PathBuf,
    colours: Option<OwnColours>,
    /// What was wrong with it, so that it is said once.
    wrong: Option<String>,
}

impl Written {
    /// The one in this folder, not read yet.
    pub(crate) fn new(folder: &Path) -> Self {
        Self {
            file: folder.join(NAME),
            colours: None,
            wrong: None,
        }
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// What it says, or said before it was broken. `None` without the file.
    pub(crate) fn colours(&self) -> Option<OwnColours> {
        self.colours
    }

    /// Reads it, because it may have changed. Returns what to tell the person, if something is
    /// wrong that was not wrong before.
    pub(crate) fn look(&mut self) -> Option<String> {
        let read = match reading::read(&self.file, LARGEST) {
            Ok(Some(bytes)) => read_colours(&String::from_utf8_lossy(&bytes)),
            Ok(None) => Err(tr!("it is too large").to_owned()),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                (self.colours, self.wrong) = (None, None);
                return None;
            }
            Err(error) => Err(error.to_string()),
        };
        match read {
            Ok(colours) => {
                (self.colours, self.wrong) = (Some(colours), None);
                None
            }
            Err(why) => {
                // One that was never right is there all the same: it can be chosen and mended.
                self.colours.get_or_insert_default();
                let is_new = self.wrong.as_ref() != Some(&why);
                self.wrong = Some(why.clone());
                is_new.then(|| tr!("{file} is not used as it is now, {why}", file = NAME, why))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_told_once_and_the_last_good_one_stays() {
        let folder = tempfile::tempdir().unwrap();
        let mut written = Written::new(folder.path());
        let write = |text: &str| std::fs::write(folder.path().join(NAME), text).unwrap();
        assert_eq!((written.look(), written.colours()), (None, None));
        write("[dark]\naccent = \"#123456\"\n");
        assert_eq!(written.look(), None);
        let good = written.colours();
        assert_eq!(good.unwrap().dark.accent, Some(0x0012_3456));
        write("[dark]\naccent = \"#12345\"\n");
        let told = written.look().expect("it is told");
        assert!(told.contains(NAME) && told.contains("line 2"), "{told}");
        assert_eq!(written.colours(), good);
        assert_eq!(written.look(), None, "it is told once");
        write("[light]\ntext = \"#111111\"\n");
        assert_eq!(written.look(), None);
        assert_eq!(written.colours().unwrap().light.text, Some(0x0011_1111));
        std::fs::remove_file(folder.path().join(NAME)).unwrap();
        assert_eq!((written.look(), written.colours()), (None, None));
    }
}
