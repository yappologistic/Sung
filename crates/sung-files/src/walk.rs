//! Going through folders.

mod closed;

use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sung_process::Stop;

use self::closed::is_closed;

/// What music files end with.
const MUSIC: [&str; 10] = [
    "mp3", "flac", "ogg", "opus", "m4a", "aac", "wav", "aiff", "aif", "wma",
];
/// What the picture beside a song is called, after the song's own name. The first there is wins.
const COVERS: [&str; 4] = ["cover", "folder", "front", "artwork"];
/// What pictures end with, the better first.
const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// How deep folders in folders are followed.
const DEPTH: usize = 64;
/// The most names that are looked at. A library of 100,000 files is read in a minute or so and
/// takes about 50 MB in memory; beyond that it is a disk, not a library.
const NAMES: usize = 100_000;
/// The most folders that are named for [`Watch`](crate::Watch).
pub(crate) const FOLDERS: usize = 4_096;

/// A music file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub(crate) path: PathBuf,
    /// Another one if the file or the picture beside it was changed.
    pub(crate) stamp: String,
    /// The picture beside it.
    pub(crate) cover: Option<PathBuf>,
}

/// What a folder was found to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whole {
    /// Everything in it was seen.
    Yes,
    /// Some of it could not be read, or there was too much.
    No,
    /// It is not there.
    Absent,
}

/// What is in some folders.
#[derive(Debug, Default)]
pub(crate) struct Walk {
    pub(crate) files: Vec<File>,
    /// Every folder that was read, up to [`FOLDERS`].
    pub(crate) folders: Vec<PathBuf>,
    /// How much of each root was seen, in their order.
    pub(crate) roots: Vec<Whole>,
    /// There was too much.
    pub(crate) is_cut: bool,
    names: usize,
}

/// Whether a file's name says that it is music.
pub fn is_music(path: &Path) -> bool {
    has_ending(path, &MUSIC)
}

pub(crate) fn is_picture(path: &Path) -> bool {
    has_ending(path, &PICTURES)
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| {
        endings
            .iter()
            .any(|other| ending.eq_ignore_ascii_case(other))
    })
}

/// The one name of a file or a folder, however it was reached. One that is not there keeps the
/// name it was given.
pub fn plain_name(path: &Path) -> PathBuf {
    canonical(path).unwrap_or_else(|_| path.to_owned())
}

#[cfg(not(windows))]
pub(crate) fn canonical(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
}

/// Windows gives long names, and `dunce` makes them short where that is the same file, but for those
/// in the network: `\\?\UNC\server\share` is `\\server\share` to people and to other programs.
#[cfg(windows)]
pub(crate) fn canonical(path: &Path) -> io::Result<PathBuf> {
    let path = dunce::canonicalize(path)?;
    let rest = path
        .to_str()
        .and_then(|path| path.strip_prefix(r"\\?\UNC\"));
    let short = rest.and_then(|rest| {
        // Some names only the long form can say. `dunce` knows them on a disk.
        let on_disk = format!(r"\\?\C:\{rest}");
        let is_safe = dunce::simplified(Path::new(&on_disk)) != Path::new(&on_disk);
        is_safe.then(|| format!(r"\\{rest}").into())
    });
    Ok(short.unwrap_or(path))
}

impl Walk {
    /// Looks through folders. `say` hears how many files there are so far, now and then.
    pub(crate) fn of(roots: &[PathBuf], stop: &Stop, say: &dyn Fn(usize)) -> Self {
        let mut walk = Self::default();
        for root in roots {
            let whole = if root.is_dir() {
                walk.folder(root, 0, stop, say)
            } else {
                Whole::Absent
            };
            walk.roots.push(whole);
        }
        walk
    }

    fn folder(&mut self, folder: &Path, depth: usize, stop: &Stop, say: &dyn Fn(usize)) -> Whole {
        if stop.is_stopped() {
            return Whole::No;
        }
        if depth > DEPTH {
            self.is_cut = true;
            return Whole::No;
        }
        if self.folders.len() < FOLDERS {
            // Before it is read, so that nothing falls between reading and watching.
            self.folders.push(folder.to_owned());
        }
        let Ok(entries) = fs::read_dir(folder) else {
            return Whole::No;
        };
        let mut whole = Whole::Yes;
        let (mut music, mut pictures, mut folders) = (Vec::new(), Vec::new(), Vec::new());
        for entry in entries {
            self.names += 1;
            if self.names > NAMES {
                self.is_cut = true;
                whole = Whole::No;
                break;
            }
            let Ok(entry) = entry else {
                whole = Whole::No;
                continue;
            };
            // Hidden ones are not music somebody keeps: the rubbish bin of a disk is one of them.
            // A name that is no text could not be written down.
            let name = entry.file_name();
            if name.to_str().is_none_or(|name| name.starts_with('.')) {
                continue;
            }
            let path = entry.path();
            match entry.file_type() {
                // Links to folders are not followed: they lead round in circles.
                Ok(kind) if kind.is_dir() && !is_closed(&entry) => folders.push(path),
                Ok(kind) if kind.is_dir() => {}
                Ok(kind) if is_music(&path) && !is_closed(&entry) => {
                    music.push((path, kind.is_symlink()));
                }
                // Also a hidden one: Windows' own player hides the covers it saves.
                Ok(_) if is_picture(&path) => pictures.push(path),
                Ok(_) => {}
                Err(_) => whole = Whole::No,
            }
        }
        let beside = Beside::new(pictures);
        // The same order every time, whatever the disk says.
        music.sort();
        // Asking for the one name of a file looks at every folder above it. Windows may also have a
        // short form for it.
        let named = canonical(folder).ok().filter(|_| !cfg!(windows));
        for (path, is_link) in music {
            let plain = named.as_ref().filter(|_| !is_link);
            let plain = plain.and_then(|folder| Some(folder.join(path.file_name()?)));
            // A link stands for what it leads to.
            let path = plain.map_or_else(|| canonical(&path), Ok);
            match path.and_then(|path| file(path, &beside)) {
                Ok(Some(file)) => self.files.push(file),
                Ok(None) => {}
                // It went away in this moment, or leads nowhere.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => whole = Whole::No,
            }
        }
        say(self.files.len());
        folders.sort();
        for folder in folders {
            if self.folder(&folder, depth + 1, stop, say) != Whole::Yes {
                whole = Whole::No;
            }
        }
        whole
    }
}

/// The pictures in a folder, by their name in small letters.
pub(crate) struct Beside(HashMap<String, PathBuf>);

impl Beside {
    fn new(mut pictures: Vec<PathBuf>) -> Self {
        // Of two names that differ in case the first always wins.
        pictures.sort_by(|a, b| b.cmp(a));
        let named = pictures.into_iter().filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_lowercase();
            Some((name, path))
        });
        Self(named.collect())
    }

    /// Those in the folder of a file.
    fn of(path: &Path) -> Self {
        let entries = path.parent().and_then(|folder| fs::read_dir(folder).ok());
        let paths = entries.into_iter().flatten().take(NAMES).flatten();
        let pictures = paths
            .map(|entry| entry.path())
            .filter(|path| is_picture(path));
        Self::new(pictures.collect())
    }

    /// The one that belongs to a song.
    fn cover(&self, song: &Path) -> Option<&PathBuf> {
        if self.0.is_empty() {
            return None;
        }
        let own = song.file_stem()?.to_str()?.to_lowercase();
        let mut names = [&*own].into_iter().chain(COVERS);
        names.find_map(|name| {
            let mut endings = PICTURES.iter();
            endings.find_map(|ending| self.0.get(&format!("{name}.{ending}")))
        })
    }
}

/// A single file, if it is music.
pub(crate) fn single(path: &Path) -> io::Result<Option<File>> {
    Singles::default().file(path)
}

/// Files that are asked for one by one. Many are often of one folder, which is read once for its
/// pictures.
#[derive(Default)]
pub(crate) struct Singles(HashMap<PathBuf, Beside>);

impl Singles {
    /// One of them, if it is music.
    pub(crate) fn file(&mut self, path: &Path) -> io::Result<Option<File>> {
        let path = canonical(path)?;
        if !is_music(&path) || path.to_str().is_none() {
            return Ok(None);
        }
        let folder = path.parent().unwrap_or(&path).to_owned();
        let beside = self.0.entry(folder).or_insert_with(|| Beside::of(&path));
        file(path, beside)
    }
}

/// `None` if it is a pipe or the like, which nobody should open.
fn file(path: PathBuf, beside: &Beside) -> io::Result<Option<File>> {
    let about = fs::metadata(&path)?;
    if !about.is_file() || path.to_str().is_none() {
        return Ok(None);
    }
    let mut stamp = time(&about);
    let cover = beside.cover(&path).cloned();
    if let Some(cover) = &cover
        && let Ok(about) = fs::metadata(cover)
    {
        stamp.push('|');
        stamp.push_str(&cover.to_string_lossy());
        stamp.push(':');
        stamp.push_str(&time(&about));
    }
    Ok(Some(File { path, stamp, cover }))
}

/// When a file was changed, and how large it is.
pub(crate) fn time(about: &Metadata) -> String {
    let changed = about.modified().unwrap_or(UNIX_EPOCH);
    let (sign, since) = match changed.duration_since(UNIX_EPOCH) {
        Ok(since) => ("", since),
        Err(before) => ("-", before.duration()),
    };
    let (seconds, part, size) = (since.as_secs(), since.subsec_nanos(), about.len());
    format!("{sign}{seconds}.{part}:{size}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_gets_the_picture_that_belongs_to_it() {
        let folder = |names: &[&str]| Beside::new(names.iter().map(PathBuf::from).collect());
        let song = Path::new("/a/One Song.flac");
        for (names, wanted) in [
            (&["x.png", "back.jpg"][..], None),
            (&["Folder.JPG", "x.png"], Some("Folder.JPG")),
            (&["folder.jpg", "cover.webp"], Some("cover.webp")),
            (&["cover.jpg", "cover.png"], Some("cover.png")),
            (&["cover.png", "one song.jpeg"], Some("one song.jpeg")),
            (&["Cover.png", "cover.png"], Some("Cover.png")),
        ] {
            let beside = folder(names);
            let cover = beside.cover(song).map(PathBuf::as_path);
            assert_eq!(cover, wanted.map(Path::new), "{names:?}");
        }
    }
}
