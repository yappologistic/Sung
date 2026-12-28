//! What has to be on the computer besides Sung: programs it starts and what they are written
//! with. Looked for when somebody asks, because it takes a few hundredths of a second.

use std::time::Duration;

use sung_model::Need;
use sung_process::{Error, Program, Stop};

use crate::renew::Libraries;

/// What decodes, measures and describes every song. One package has both.
pub(crate) const PROGRAMS: [&str; 2] = ["ffmpeg", "ffprobe"];
/// Python's names for what the catalogue's helper imports.
const MODULES: [(&str, Need); 2] = [("ytmusicapi", Need::Catalogue), ("yt_dlp", Need::Addresses)];
/// Looks for modules, also in the directory it is given first if that is one, and says which are not
/// there. Nothing is imported, which would take seconds. Python looks in the directory Sung was started from first,
/// which is no place to run anything from, so that is left out before the first import.
const LOOK: &str = "import sys\n\
                    sys.path[:] = [path for path in sys.path + sys.argv[1:2] if path]\n\
                    import importlib.util as u\n\
                    for name in sys.argv[2:]:\n    if u.find_spec(name) is None: print(name)";
/// The longest answer: a few names.
const MOST: usize = 4096;
/// How long each may take, which is far more than a slow disk needs. One that hangs is there.
const LONGEST: Duration = Duration::from_secs(10);

/// What of it is not there. `programs` are those for sound, `libraries` what the helper of the
/// catalogue is run with. Blocks, so call it from a worker thread.
pub(crate) fn missing(programs: [&str; 2], libraries: &Libraries, stop: &Stop) -> Vec<Need> {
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
    let renewed = libraries.renewed.clone().unwrap_or_default();
    let program = libraries
        .run(LOOK)
        .arg(renewed)
        .args(MODULES.map(|(name, _)| name));
    match program.at_most(LONGEST).finish(MOST, stop) {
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
    use std::path::{Path, PathBuf};

    use super::*;

    /// A Python that has nothing but itself, whatever this computer has installed, and does this
    /// before anything else.
    fn bare(folder: &Path, first: &str) -> PathBuf {
        let made = Program::new(sung_process::python())
            .args(["-m", "venv", "--without-pip"])
            .arg(folder)
            .finish(MOST, &Stop::new())
            .unwrap();
        assert!(made.well, "{}", made.words);
        let python = if cfg!(windows) {
            "Scripts/python.exe"
        } else {
            "bin/python"
        };
        let python = folder.join(python);
        let script = "import sysconfig; print(sysconfig.get_path('purelib'))";
        let asked = Program::new(&python).args(["-c", script]);
        let modules = asked.finish(MOST, &Stop::new()).unwrap().output;
        let modules = String::from_utf8(modules).unwrap();
        // Python runs what files with this ending say as soon as it starts.
        std::fs::write(Path::new(modules.trim()).join("first.pth"), first).unwrap();
        python
    }

    fn look(programs: [&str; 2], python: &Path, modules: [Option<&Path>; 2]) -> Vec<Need> {
        let [modules, renewed] = modules.map(|modules| modules.map(Path::to_owned));
        let libraries = Libraries {
            python: python.to_owned(),
            modules,
            renewed,
        };
        missing(programs, &libraries, &Stop::new())
    }

    /// A program that is certainly there: this one, which says that it does not know the question.
    fn there() -> String {
        std::env::current_exe()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn what_is_not_there_is_named_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let bare = bare(&folder.path().join("python"), "");
        let there = there();
        let both = [&*there; 2];
        let modules = folder.path().join("modules");
        let own = [Some(&*modules), None];
        std::fs::create_dir(&modules).unwrap();

        assert_eq!(look(both, &bare, own), [Need::Catalogue, Need::Addresses]);
        std::fs::write(modules.join("yt_dlp.py"), "").unwrap();
        assert_eq!(look(both, &bare, own), [Need::Catalogue]);
        std::fs::create_dir(modules.join("ytmusicapi")).unwrap();
        std::fs::write(modules.join("ytmusicapi/__init__.py"), "raise SystemExit").unwrap();
        assert_eq!(look(both, &bare, own), []);
        // What was fetched counts too.
        assert_eq!(look(both, &bare, [None, Some(&modules)]), []);

        for programs in [[&*there, "no-such-program"], ["no-such-program", &there]] {
            assert_eq!(look(programs, &bare, own), [Need::Ffmpeg]);
        }
        let none = look(both, Path::new("/no/python"), [None; 2]);
        assert_eq!(none, [Need::Python, Need::Catalogue, Need::Addresses]);
    }

    /// Otherwise the thread that looks would never end.
    #[test]
    fn what_hangs_is_not_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let python = bare(&folder.path().join("python"), "import time; time.sleep(60)");
        let (name, script) = if cfg!(windows) {
            ("hangs.bat", "@ping -n 60 127.0.0.1 >nul")
        } else {
            ("hangs", "#!/bin/sh\nexec sleep 60\n")
        };
        let hangs = folder.path().join(name);
        std::fs::write(&hangs, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&hangs, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let begin = std::time::Instant::now();
        let programs = [hangs.to_str().unwrap(), &there()];
        assert_eq!(look(programs, &python, [None; 2]), []);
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
        let first = format!("import os; os.chdir({:?})", here.to_str().unwrap());
        let python = bare(&folder.path().join("python"), &first);
        let there = there();
        let told = look([&there; 2], &python, [None; 2]);
        assert!(!here.join("run").exists(), "what lies there was run");
        assert_eq!(told, [Need::Catalogue, Need::Addresses]);
    }
}
