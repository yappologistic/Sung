//! What has to be on the computer besides Sung: programs it starts and what they are written
//! with. Looked for when somebody asks, because it takes a few hundredths of a second.

use std::path::Path;
use std::time::Duration;

use sung_model::Need;
use sung_process::{Error, Program, Stop};

/// What decodes, measures and describes every song. One package has both.
pub(crate) const PROGRAMS: [&str; 2] = ["ffmpeg", "ffprobe"];
/// Python's names for what the catalogue's helper imports.
const MODULES: [(&str, Need); 2] = [("ytmusicapi", Need::Catalogue), ("yt_dlp", Need::Addresses)];
/// Looks for the modules it is given the names of and says which are not there. Nothing is
/// imported, which would take seconds. Python looks in the directory Sung was started from first,
/// which is no place to run anything from, so that is left out before the first import.
const LOOK: &str = "import sys\n\
                    sys.path[:] = [path for path in sys.path if path]\n\
                    import importlib.util as u\n\
                    for name in sys.argv[1:]:\n    if u.find_spec(name) is None: print(name)";
/// The longest answer: a few names.
const MOST: usize = 4096;
/// How long each may take, which is far more than a slow disk needs. One that hangs is there.
const LONGEST: Duration = Duration::from_secs(10);

/// What of it is not there. `programs` are those for sound; `python` runs the helper of the
/// catalogue and looks for modules in `modules` first. Blocks, so call it from a worker thread.
pub(crate) fn missing(
    programs: [&str; 2],
    python: &Path,
    modules: Option<&Path>,
    stop: &Stop,
) -> Vec<Need> {
    let mut missing = Vec::new();
    // One that is there and does not run says why when a song needs it.
    let is_missing = |name| {
        let asked = Program::new(name)
            .arg("-version")
            .at_most(LONGEST)
            .finish(1 << 16, stop);
        matches!(asked, Err(Error::Missing(_)))
    };
    if programs.into_iter().any(is_missing) {
        missing.push(Need::Ffmpeg);
    }
    let mut program = Program::new(python)
        .args(["-B", "-c", LOOK])
        .args(MODULES.map(|(name, _)| name))
        .at_most(LONGEST);
    if let Some(modules) = modules {
        program = program.env("PYTHONPATH", modules);
    }
    match program.finish(MOST, stop) {
        Ok(done) => {
            let said = String::from_utf8_lossy(&done.output);
            let is_named = |name: &str| said.lines().any(|line| line.trim() == name);
            missing.extend(
                MODULES
                    .iter()
                    .filter(|(name, _)| is_named(name))
                    .map(|(_, need)| *need),
            );
        }
        Err(Error::Missing(_)) => {
            missing.push(Need::Python);
            missing.extend(MODULES.map(|(_, need)| need));
        }
        // It is there, and says more when it is used.
        Err(Error::Refused { .. }) => {}
    }
    missing
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    #[test]
    fn what_is_not_there_is_named_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        // A Python that has nothing but itself, whatever this computer has installed.
        let bare = folder.path().join("python");
        std::fs::write(&bare, "#!/bin/sh\nexec python3 -S \"$@\"\n").unwrap();
        std::fs::set_permissions(&bare, std::fs::Permissions::from_mode(0o755)).unwrap();
        let stop = Stop::new();
        let there = ["true", "true"];
        let look = |programs, python, modules| missing(programs, python, modules, &stop);

        let both = [Need::Catalogue, Need::Addresses];
        assert_eq!(look(there, &bare, Some(folder.path())), both);
        std::fs::write(folder.path().join("yt_dlp.py"), "").unwrap();
        assert_eq!(look(there, &bare, Some(folder.path())), [Need::Catalogue]);
        std::fs::create_dir(folder.path().join("ytmusicapi")).unwrap();
        std::fs::write(
            folder.path().join("ytmusicapi/__init__.py"),
            "raise SystemExit",
        )
        .unwrap();
        assert_eq!(look(there, &bare, Some(folder.path())), []);

        for programs in [["true", "no-such-program"], ["no-such-program", "true"]] {
            assert_eq!(look(programs, &bare, Some(folder.path())), [Need::Ffmpeg]);
        }
        let none = look(there, Path::new("/no/python"), None);
        assert_eq!(none, [Need::Python, Need::Catalogue, Need::Addresses]);
    }

    /// Otherwise the thread that looks would never end.
    #[test]
    fn what_hangs_is_not_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let hangs = folder.path().join("hangs");
        std::fs::write(&hangs, "#!/bin/sh\nexec sleep 60\n").unwrap();
        std::fs::set_permissions(&hangs, std::fs::Permissions::from_mode(0o755)).unwrap();
        let begin = std::time::Instant::now();
        let name = hangs.to_str().unwrap();
        assert_eq!(missing([name, "true"], &hangs, None, &Stop::new()), []);
        assert!(begin.elapsed() < Duration::from_secs(40));
    }

    /// Sung may be started in a directory that somebody else has filled.
    #[test]
    fn nothing_is_run_from_the_directory_it_is_started_in() {
        let folder = tempfile::tempdir().unwrap();
        let here = folder.path().join("here");
        std::fs::create_dir(&here).unwrap();
        // Python's own library needs one of this name.
        std::fs::write(here.join("types.py"), "open('run', 'w')\n").unwrap();
        std::fs::write(here.join("yt_dlp.py"), "").unwrap();
        let python = folder.path().join("python");
        let script = format!(
            "#!/bin/sh\ncd '{}' && exec python3 -S \"$@\"\n",
            here.display()
        );
        std::fs::write(&python, script).unwrap();
        std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755)).unwrap();
        let told = missing(["true", "true"], &python, None, &Stop::new());
        assert!(!here.join("run").exists(), "what lies there was run");
        assert_eq!(told, [Need::Catalogue, Need::Addresses]);
    }
}
