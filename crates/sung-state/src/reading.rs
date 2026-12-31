//! Opening files that somebody else named.

use std::fs::{self, File};
use std::io::{Error, Read as _, Result};
use std::path::Path;

use sung_language::tr;

/// Opens a file for reading. A pipe or a device is refused: opening one waits for whoever is at
/// the other end, and there may never be anybody.
pub(crate) fn open(path: &Path) -> Result<File> {
    if fs::metadata(path)?.is_file() {
        File::open(path)
    } else {
        Err(Error::other(tr!("it is not a file")))
    }
}

/// Reads one with at most so many bytes. `None` if it has more.
pub(crate) fn read(path: &Path, most: u64) -> Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    open(path)?
        .take(most.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= most).then_some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_are_read_and_no_more_than_was_said() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("a");
        fs::write(&file, "four").unwrap();
        assert_eq!(read(&file, 4).unwrap().unwrap(), b"four");
        assert_eq!(read(&file, 3).unwrap(), None);
        assert!(read(home.path(), 9).is_err());
        #[cfg(unix)]
        {
            // Nobody writes into it, so opening it would never end.
            let pipe = home.path().join("pipe");
            let made = std::process::Command::new("mkfifo").arg(&pipe).status();
            assert!(made.unwrap().success());
            assert!(read(&pipe, 9).is_err());
            assert!(read(Path::new("/dev/zero"), 9).is_err());
        }
        #[cfg(windows)]
        for device in ["NUL", "CON", r"\\.\NUL"] {
            assert!(read(Path::new(device), 9).is_err(), "{device}");
        }
    }
}
