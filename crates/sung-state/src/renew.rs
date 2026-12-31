//! Newer editions of the two libraries that read the online catalogue. The site changes every few
//! weeks and they follow it, sooner than Sung or a distribution brings them out.
//!
//! They are fetched from Python's own index when somebody asks for that, into a directory of their
//! own among what cannot be fetched without a network. Nothing there is needed for a start, and
//! nothing is used before it was seen to work.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use sung_catalog::Catalog;
use sung_language::tr;
use sung_net::{Cancel, CancelOnDrop, Client, Limits};
use sung_process::{Program, Stop, StopOnDrop};

use crate::core::Message;
use crate::jobs::Jobs;

/// Python's index of packages, which answers `<name>/json`.
pub(crate) const INDEX: &str = "https://pypi.org/pypi";
/// The two, and what the first needs at just one version to work out addresses.
const SOUND: &str = "yt-dlp";
const SCRIPTS: &str = "yt-dlp-ejs";
const PAGES: &str = "ytmusicapi";
/// What these need besides. It ages slowly, so what is installed will do.
const OTHERS: [&str; 6] = [
    "requests",
    "urllib3",
    "certifi",
    "idna",
    "charset-normalizer",
    "PySocks",
];
/// One with what is not finished in it has this ending.
const PART: &str = "part";

/// What is told about a package lists every edition there ever was.
const ABOUT: Limits = Limits {
    bytes: 16 << 20,
    time: Duration::from_mins(1),
};
/// The largest is 3 MB.
const PACKAGE: Limits = Limits {
    bytes: 32 << 20,
    time: Duration::from_mins(5),
};
/// How long Python may take to unpack, compile and load them on a slow computer.
const LONGEST: Duration = Duration::from_mins(5);
/// How often keeping them is tried once more, and how long between two times.
const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_millis(250);
/// The longest answer: a few names.
const MOST: usize = 4096;

/// Given a directory of libraries, or nothing, and then names each with a version. If one of them is
/// neither there nor installed, it says which a new directory needs: those with a version, and of
/// the others, which may be any, what is not installed. Versions are compared as numbers, because
/// some write 2026.01.05 and some 2026.1.5.
const NEEDED: &str = r#"
import sys
sys.path[:] = [path for path in sys.path if path]
import re
from importlib.metadata import distributions
def numbers(version):
    return [int(part) for part in re.findall(r"\d+", version)]
def is_in(places, name, version):
    there = distributions(name=name, path=places)
    return any(not version or numbers(one.version) == numbers(version) for one in there)
fetched, *asked = sys.argv[1:]
asked = list(zip(asked[::2], asked[1::2]))
places = sys.path + [fetched] if fetched else sys.path
if not all(is_in(places, *one) for one in asked):
    for name, version in asked:
        if version or not is_in(sys.path, name, version):
            print(name)
"#;
/// Given a directory and packages: unpacks them there and loads what the helper will load, which
/// also leaves it compiled.
const UNPACK: &str = r"
import sys
sys.path[:] = [path for path in sys.path if path]
import zipfile
folder, *packages = sys.argv[1:]
for package in packages:
    with zipfile.ZipFile(package) as packed:
        packed.extractall(folder)
sys.path.insert(0, folder)
sys.dont_write_bytecode = False
import yt_dlp.extractor.youtube, yt_dlp_ejs, ytmusicapi
";

/// The Python that runs the catalogue's helper, and where that finds its libraries.
#[derive(Clone, Debug)]
pub(crate) struct Libraries {
    pub(crate) python: PathBuf,
    /// Where it looks first, for tests.
    pub(crate) modules: Option<PathBuf>,
    /// Those that were fetched, if any were.
    pub(crate) renewed: Option<PathBuf>,
}

impl Libraries {
    /// This Python with a script and what that is given.
    pub(crate) fn run(&self, script: &str) -> Program {
        let program = Program::python(&self.python).args(["-c", script]);
        match &self.modules {
            Some(modules) => program.env("PYTHONPATH", modules),
            None => program,
        }
    }
}

/// What came of looking for newer ones.
#[derive(Debug)]
pub(crate) enum Renewed {
    /// There are none than this version of the first.
    Newest(String),
    /// They are in this directory now.
    Fetched { folder: PathBuf, version: String },
}

/// Fetches them.
#[derive(Debug)]
pub(crate) struct Renewal {
    /// Has a directory for each time they were fetched, with a number for its name.
    folder: PathBuf,
    index: String,
    libraries: Libraries,
    catalog: Arc<Catalog>,
    client: Client,
    inbox: Sender<Message>,
    /// Dropping the guards ends what is under way.
    work: Option<(StopOnDrop, CancelOnDrop)>,
    /// After what stops them.
    jobs: Jobs,
}

impl Renewal {
    pub(crate) fn new(
        folder: PathBuf,
        index: String,
        libraries: Libraries,
        catalog: Arc<Catalog>,
        client: Client,
        inbox: Sender<Message>,
    ) -> Self {
        Self {
            folder,
            index,
            libraries,
            catalog,
            client,
            inbox,
            work: None,
            jobs: Jobs::default(),
        }
    }

    pub(crate) fn is_under_way(&self) -> bool {
        self.work.is_some()
    }

    /// Looks for newer ones, unless it does already. A message tells what came of it.
    pub(crate) fn begin(&mut self) -> Result<(), String> {
        if self.is_under_way() {
            return Ok(());
        }
        let work = Work {
            folder: self.folder.clone(),
            index: self.index.clone(),
            libraries: self.libraries.clone(),
            client: self.client.clone(),
            stop: Stop::new(),
            cancel: Cancel::new(),
        };
        let guards = (work.stop.on_drop(), work.cancel.on_drop());
        let inbox = self.inbox.clone();
        let started = self.jobs.start(move || {
            let _ = inbox.send(Message::Renewed(work.renew()));
        });
        started.map_err(|error| error.to_string())?;
        self.work = Some(guards);
        Ok(())
    }

    /// It is over. The next question to the catalogue is answered with those in this directory.
    pub(crate) fn done(&mut self, fetched: Option<&Path>) {
        self.work = None;
        if let Some(fetched) = fetched {
            self.libraries.renewed = Some(fetched.to_owned());
            self.catalog.renewed(fetched);
        }
    }
}

/// The libraries that were fetched last, if there are any. Removes what is left of others, so this
/// is for the start, when nobody uses them.
pub(crate) fn latest(folder: &Path) -> Option<PathBuf> {
    let latest = numbered(folder).max();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if latest.as_ref().is_none_or(|(_, latest)| *latest != path) {
            fs::remove_dir_all(path).ok();
        }
    }
    latest.map(|(_, path)| path)
}

/// The finished ones.
fn numbered(folder: &Path) -> impl Iterator<Item = (u32, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.filter_map(|entry| {
        let number = entry.file_name().to_str()?.parse().ok()?;
        Some((number, entry.path()))
    })
}

/// What the index tells about a package.
#[derive(Debug, Deserialize)]
struct About {
    info: Info,
    /// The files of its newest edition, or of the one that was asked for.
    urls: Vec<File>,
}

#[derive(Debug, Deserialize)]
struct Info {
    version: String,
    requires_dist: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct File {
    filename: String,
    url: String,
    digests: Digests,
}

#[derive(Debug, Deserialize)]
struct Digests {
    sha256: String,
}

/// One time of fetching them, on a thread of its own.
#[derive(Debug)]
struct Work {
    folder: PathBuf,
    index: String,
    libraries: Libraries,
    client: Client,
    stop: Stop,
    cancel: Cancel,
}

impl Work {
    fn renew(&self) -> Result<Renewed, String> {
        let sound = self.about(SOUND, None)?;
        let pages = self.about(PAGES, None)?;
        let wanted = sound.info.requires_dist.iter().flatten();
        let mut wanted = wanted.filter_map(|need| need.strip_prefix(SCRIPTS)?.strip_prefix("=="));
        let scripts = wanted.next().and_then(|need| need.split([';', ' ']).next());
        let scripts = self.about(SCRIPTS, scripts)?;

        let version = sound.info.version.clone();
        let mut packages = vec![(SOUND, sound), (SCRIPTS, scripts), (PAGES, pages)];
        let needed = self.needed(&packages)?;
        if needed.is_empty() {
            return Ok(Renewed::Newest(version));
        }
        for name in OTHERS
            .into_iter()
            .filter(|name| needed.lines().any(|line| line.trim() == *name))
        {
            packages.push((name, self.about(name, None)?));
        }

        let next = numbered(&self.folder).map(|(number, _)| number).max();
        let next = next.map_or(1, |last| last.saturating_add(1));
        let part = self.folder.join(format!("{next}.{PART}"));
        // One that an earlier try left.
        fs::remove_dir_all(&part).ok();
        let folder = self.folder.join(next.to_string());
        let done = self.fetch(&packages, &part);
        let done = done.and_then(|()| self.keep(&part, &folder));
        if let Err(why) = done {
            fs::remove_dir_all(&part).ok();
            return Err(why);
        }
        Ok(Renewed::Fetched { folder, version })
    }

    fn about(&self, name: &str, version: Option<&str>) -> Result<About, String> {
        let version = version.map(|version| format!("/{version}"));
        let version = version.unwrap_or_default();
        let url = format!("{}/{name}{version}/json", self.index);
        let answer = self.client.get(&url, ABOUT, &self.cancel);
        let answer = answer.map_err(|error| error.to_string())?;
        serde_json::from_slice(&answer).map_err(|error| {
            tr!(
                "what is told about {name} is not to be understood: {error}",
                name,
                error
            )
        })
    }

    /// Which packages are to be fetched. None if these editions and the others are all there.
    fn needed(&self, packages: &[(&str, About)]) -> Result<String, String> {
        let renewed = self.libraries.renewed.clone().unwrap_or_default();
        let mut program = self.libraries.run(NEEDED).arg(renewed);
        for (name, about) in packages {
            program = program.args([name, &*about.info.version]);
        }
        for name in OTHERS {
            program = program.args([name, ""]);
        }
        self.finish(program)
    }

    /// Fetches these packages into a new directory and sees whether they work.
    fn fetch(&self, packages: &[(&str, About)], part: &Path) -> Result<(), String> {
        let place = |error: std::io::Error| tr!("there is no place for it: {error}", error);
        fs::create_dir_all(part).map_err(place)?;
        let mut program = self.libraries.run(UNPACK).arg(part);
        let mut files = Vec::new();
        for (name, about) in packages {
            // One that runs with every Python.
            let file = about
                .urls
                .iter()
                .find(|file| file.filename.ends_with("-none-any.whl"));
            let file = file.ok_or_else(|| tr!("there is no {name} for every computer", name))?;
            let bytes = self.client.get(&file.url, PACKAGE, &self.cancel);
            let bytes = bytes.map_err(|error| error.to_string())?;
            let mut digest = String::with_capacity(64);
            for byte in Sha256::digest(&bytes) {
                // Writing into a text cannot fail.
                let _ = write!(digest, "{byte:02x}");
            }
            if digest != file.digests.sha256 {
                return Err(tr!("{name} arrived damaged", name));
            }
            let kept = part.join(format!("{name}.whl"));
            fs::write(&kept, bytes).map_err(place)?;
            program = program.arg(&kept);
            files.push(kept);
        }
        self.finish(program)?;
        for file in files {
            fs::remove_file(file).map_err(place)?;
        }
        Ok(())
    }

    /// Gives a directory its name. On Windows somebody who looks through new files for viruses may
    /// be in the way for a moment.
    fn keep(&self, part: &Path, folder: &Path) -> Result<(), String> {
        let mut tries = 0;
        loop {
            match fs::rename(part, folder) {
                Ok(()) => return Ok(()),
                Err(error) if tries == TRIES => {
                    return Err(tr!("they could not be kept: {error}", error));
                }
                Err(_) => tries += 1,
            }
            self.cancel.wait(PAUSE);
        }
    }

    /// Runs a script to its end and returns what it said.
    fn finish(&self, program: Program) -> Result<String, String> {
        let done = program.at_most(LONGEST).finish(MOST, &self.stop);
        let done = done.map_err(|error| error.to_string())?;
        if done.well {
            return Ok(String::from_utf8_lossy(&done.output).into_owned());
        }
        // The last line of what Python says about an error is the error.
        let why = done
            .words
            .lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty());
        Err(why.unwrap_or(tr!("Python was ended")).to_owned())
    }
}
