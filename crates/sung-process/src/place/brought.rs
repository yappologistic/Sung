//! They are beside Sung. One that was built by hand has nothing beside it and uses what the person
//! installed.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::Program;

/// Where they are, from the directory that Sung itself is in.
#[cfg(windows)]
const BESIDE: &str = "helpers";
/// <https://developer.apple.com/documentation/bundleresources/placing-content-in-a-bundle>
#[cfg(target_os = "macos")]
const BESIDE: &str = "../Helpers";
/// The Python, from the same directory. In a bundle for macOS what is not all programs belongs with
/// the resources.
#[cfg(windows)]
const PYTHON: &str = "helpers/python/python.exe";
#[cfg(target_os = "macos")]
const PYTHON: &str = "../Resources/python/bin/python3";

/// Where people install programs beside `PATH`, of which one that is started from Finder knows
/// little: Homebrew on both kinds of processor, and `MacPorts`.
#[cfg(windows)]
const OWN: &[&str] = &[];
#[cfg(target_os = "macos")]
const OWN: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// The directory that Sung is in, and with it what was brought along.
fn here() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    program.parent().map(Path::to_owned)
}

/// Every directory to look in, the first that has a program first.
fn places() -> Vec<PathBuf> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the system would look there by itself, and find what is no program"
    )]
    let path = std::env::var_os("PATH").unwrap_or_default();
    let beside = here().map(|here| here.join(BESIDE));
    let own = OWN.iter().map(PathBuf::from);
    let path: Vec<PathBuf> = std::env::split_paths(&path).collect();
    let places = beside.into_iter().chain(own).chain(path);
    // One that is relative is where Sung was started, and anybody may have filled that.
    places.filter(|place| place.is_absolute()).collect()
}

/// The program that a name stands for. A path stands for itself.
pub(crate) fn find(program: &OsStr) -> Option<PathBuf> {
    let program = Path::new(program);
    if program.components().count() > 1 {
        return Some(program.to_owned());
    }
    find_in(&places(), program)
}

fn find_in(places: &[PathBuf], name: &Path) -> Option<PathBuf> {
    let is_python = name.to_string_lossy().starts_with("python");
    let mut places = places.iter().filter(|place| !is_python || !is_shop(place));
    places.find_map(|place| {
        let program = place
            .join(name)
            .with_extension(std::env::consts::EXE_EXTENSION);
        program.is_file().then_some(program)
    })
}

/// Whether what is called Python in this directory only offers to install one. Windows keeps an
/// alias there that opens the Store, and macOS a program that asks whether to fetch Apple's tools.
/// <https://docs.python.org/3/using/windows.html>
fn is_shop(place: &Path) -> bool {
    if cfg!(windows) {
        place.ends_with("Microsoft/WindowsApps")
    } else {
        place == Path::new("/usr/bin")
    }
}

/// The Python there is: what was brought along, or else the person's. That may not be there.
pub fn python() -> PathBuf {
    ours().unwrap_or_else(|| {
        let mut names = ["python3", "python"].iter();
        let found = names.find_map(|name| find(OsStr::new(name)));
        found.unwrap_or_else(|| "python3".into())
    })
}

fn ours() -> Option<PathBuf> {
    let python = here()?.join(PYTHON);
    python.is_file().then_some(python)
}

/// Has it find the other programs as Sung does. The one that was brought along hears nothing of
/// another that may be installed (`-I`).
pub(super) fn acquaint(program: Program, python: &Path) -> Program {
    let program = if ours().as_deref() == Some(python) {
        program.arg("-I")
    } else {
        program
    };
    match std::env::join_paths(places()) {
        Ok(path) => program.env("PATH", path),
        // One of them has a name that no list can have.
        Err(_) => program,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_first_there_is_is_taken_and_no_shop() {
        let folder = tempfile::tempdir().unwrap();
        let place = |name: &str| {
            let place = folder.path().join(name);
            fs::create_dir_all(&place).unwrap();
            place
        };
        let program = |place: &Path, name: &str| {
            let program = place.join(name);
            let program = program.with_extension(std::env::consts::EXE_EXTENSION);
            fs::write(&program, "").unwrap();
            program
        };
        let (empty, first, second) = (place("a"), place("b"), place("c"));
        let wanted = program(&first, "ffmpeg");
        program(&second, "ffmpeg");
        // A directory of that name is no program.
        fs::create_dir(program(&empty, "x").with_file_name("ffmpeg")).unwrap();
        let places = [empty, first, second];
        assert_eq!(find_in(&places, Path::new("ffmpeg")), Some(wanted));
        assert_eq!(find_in(&places, Path::new("ffprobe")), None);
        let shop = place("Microsoft/WindowsApps");
        program(&shop, "python3");
        program(&shop, "ffmpeg");
        if cfg!(windows) {
            assert_eq!(
                find_in(std::slice::from_ref(&shop), Path::new("python3")),
                None
            );
            assert!(find_in(&[shop], Path::new("ffmpeg")).is_some());
        }
        assert!(cfg!(windows) || is_shop(Path::new("/usr/bin")));
    }

    #[test]
    fn a_path_stands_for_itself() {
        let path = std::env::temp_dir().join("no such program");
        assert_eq!(find(path.as_os_str()), Some(path));
    }
}
