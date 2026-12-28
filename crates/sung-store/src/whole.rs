//! Writing a file so that it is there whole or as it was, whenever the power goes.

use std::ffi::OsString;
#[cfg(unix)]
use std::fs::rename;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Result, Write as _};
use std::path::{Path, PathBuf};

/// Everybody may read it, as far as the person lets them. The system takes away what they do not.
pub(crate) const OPEN: u32 = 0o666;
/// Only the person may.
pub(crate) const PRIVATE: u32 = 0o600;

/// Writes `bytes` into a file in place of what is there. The new one has another name until all of
/// it is on the disk, and is removed if that does not work. A link is followed, so that whoever
/// keeps the file elsewhere and links to it still does.
pub fn replace_file(path: &Path, bytes: &[u8]) -> Result<()> {
    follow_and_replace(path, bytes, OPEN)
}

/// The same for what is nobody else's business.
pub(crate) fn replace_private(path: &Path, bytes: &[u8]) -> Result<()> {
    follow_and_replace(path, bytes, PRIVATE)
}

fn follow_and_replace(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    replace(&path, bytes, mode)
}

/// The same with rights for a file that is not there yet, and without following a link.
pub(crate) fn replace(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let (part, mut file) = part(path, mode)?;
    let done = file
        .write_all(bytes)
        // Before the name changes, or a file without its content could have it after a crash.
        .and_then(|()| file.sync_all())
        .and_then(|()| rename(&part, path));
    if done.is_err() {
        // What is wrong with the disk is said already.
        let _ = std::fs::remove_file(&part);
        return done;
    }
    settle(path);
    Ok(())
}

/// On Windows whoever just looks at the file keeps it from being replaced: a virus scanner, a
/// backup. They are done with it in a moment.
#[cfg(windows)]
fn rename(part: &Path, path: &Path) -> Result<()> {
    for _ in 0..20 {
        match std::fs::rename(part, path) {
            Err(error) if error.kind() == ErrorKind::PermissionDenied && !path.is_dir() => {
                std::thread::park_timeout(std::time::Duration::from_millis(25));
            }
            done => return done,
        }
    }
    std::fs::rename(part, path)
}

/// Removes a file, and what is left of a new one if a program was ended while it wrote that.
pub(crate) fn forget(path: &Path) -> Result<()> {
    remove(&beside(path))?;
    remove(path)
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The name of the new file: a hidden one that nobody else uses.
fn beside(path: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".sung-part");
    path.with_file_name(name)
}

/// Makes a directory, and those it is in, that nobody else can look into. On Windows the ones
/// everything of a person is in are closed to others already.
pub(crate) fn make_private(directory: &Path) -> Result<()> {
    let mut maker = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut maker, 0o700);
    maker.recursive(true).create(directory)
}

/// Closes a directory that is there to others.
#[cfg(unix)]
pub(crate) fn keep_private(directory: &Path) -> Result<()> {
    let rights = std::os::unix::fs::PermissionsExt::from_mode(0o700);
    std::fs::set_permissions(directory, rights)
}

/// It is as closed as the one it is in.
#[cfg(windows)]
#[expect(clippy::unnecessary_wraps, reason = "elsewhere it can fail")]
pub(crate) fn keep_private(_: &Path) -> Result<()> {
    Ok(())
}

/// Makes the new file. Windows knows no `mode`: a file there is as open as its directory.
#[cfg_attr(windows, expect(unused_variables, reason = "there is no such thing"))]
fn part(path: &Path, mode: u32) -> Result<(PathBuf, File)> {
    let part = beside(path);
    // One that is left from before would keep its own rights.
    remove(&part)?;
    let mut opener = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opener, mode);
    let file = opener.write(true).create_new(true).open(&part)?;
    Ok((part, file))
}

/// Brings the new name to the disk as well. The file is right in any case, so a file system that
/// cannot do this for a directory is no fault.
fn settle(path: &Path) {
    if let Some(Ok(directory)) = path.parent().map(File::open) {
        let _ = directory.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    fn names(directory: &Path) -> Vec<String> {
        let names = fs::read_dir(directory).unwrap();
        let mut names: Vec<_> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn nothing_that_is_there_is_lost() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("a");
        // Somebody's own, and what another program left behind.
        fs::write(home.path().join("a.part"), "mine").unwrap();
        let half = home.path().join(".a.sung-part");
        fs::write(&half, "half").unwrap();
        #[cfg(unix)]
        fs::set_permissions(&half, fs::Permissions::from_mode(0o666)).unwrap();
        replace(&file, b"one", PRIVATE).unwrap();
        replace(&file, b"two", PRIVATE).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(names(home.path()), ["a", "a.part"]);
        assert_eq!(fs::read(home.path().join("a.part")).unwrap(), b"mine");
    }

    #[test]
    fn what_cannot_be_written_leaves_nothing_behind() {
        let home = tempfile::tempdir().unwrap();
        // The place is taken by a directory with something in it.
        let place = home.path().join("a");
        fs::create_dir(&place).unwrap();
        fs::write(place.join("b"), "").unwrap();
        assert!(replace_file(&place, b"text").is_err());
        assert_eq!(names(home.path()), ["a"]);
        assert!(replace_file(&home.path().join("no/such"), b"text").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link() {
        let home = tempfile::tempdir().unwrap();
        let (kept, link) = (home.path().join("kept"), home.path().join("link"));
        fs::create_dir(&kept).unwrap();
        fs::write(kept.join("a"), "one").unwrap();
        symlink(kept.join("a"), &link).unwrap();
        replace_file(&link, b"two").unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read(kept.join("a")).unwrap(), b"two");
        assert_eq!(names(&kept), ["a"]);
    }
}
