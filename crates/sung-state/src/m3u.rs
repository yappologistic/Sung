//! Playlists as other players write them: a text file with a path on each line.
//!
//! `#EXTINF:seconds,artist - title` may stand before a path, and `#PLAYLIST:title` anywhere. Only
//! files on this computer are taken, because an address on the web in such a file is a radio
//! station or a stream that ends some day.

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use sung_model::{Source, Track};

/// The largest file that is read, and the most songs taken from one.
pub(crate) const LARGEST: u64 = 4 << 20;
const MOST: usize = 5_000;

/// A playlist as the file has it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct List {
    /// Its title, if the file says one.
    pub(crate) title: Option<String>,
    /// Whole paths, in order.
    pub(crate) files: Vec<PathBuf>,
    /// How many lines named something else than a file here.
    pub(crate) others: usize,
}

/// Writes the songs that are files here, and says how many were left out.
pub(crate) fn write(title: &str, songs: &[std::sync::Arc<Track>]) -> (String, usize) {
    let one_line = |text: &str| text.replace(['\r', '\n'], " ");
    let mut text = format!("#EXTM3U\n#PLAYLIST:{}\n", one_line(title));
    let mut left_out = 0;
    for song in songs {
        // A line break in a name would make two lines of one path.
        if song.source != Source::Local || song.remote.contains(['\r', '\n']) {
            left_out += 1;
            continue;
        }
        let seconds = song.duration.map_or(-1, |length| {
            i64::try_from(length.as_secs()).unwrap_or(i64::MAX)
        });
        let artist = song.artist_line();
        let dash = if artist.is_empty() { "" } else { " - " };
        let name = one_line(&format!("{artist}{dash}{}", song.title));
        // Who reads the file takes the blanks at the ends of a line for nothing.
        let place = if song.remote.trim() == &*song.remote {
            song.remote.to_string()
        } else {
            escaped(&song.remote)
        };
        // Writing into a text cannot fail.
        let _ = writeln!(text, "#EXTINF:{seconds},{name}\n{place}");
    }
    (text, left_out)
}

/// Reads such a file. `folder` is where it is, which paths that are not whole start from.
pub(crate) fn read(bytes: &[u8], folder: &Path) -> List {
    // Older files are in Latin-1 when they are not in UTF-8.
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => bytes.iter().copied().map(char::from).collect(),
    };
    let mut list = List {
        title: None,
        files: Vec::new(),
        others: 0,
    };
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(note) = line.strip_prefix('#') {
            let title = note.strip_prefix("PLAYLIST:").map(str::trim);
            if let Some(title) = title.filter(|title| !title.is_empty()) {
                list.title.get_or_insert_with(|| title.to_owned());
            }
            continue;
        }
        let path = match line.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("file") => {
                // "file:///path", or with this computer's name before the path.
                let path = rest.strip_prefix("localhost").unwrap_or(rest);
                path.starts_with('/').then(|| unescaped(path))
            }
            Some(_) => None,
            None => Some(line.to_owned()),
        };
        match path {
            Some(path) if list.files.len() < MOST && !path.contains('\0') => {
                list.files.push(plain(&folder.join(path)));
            }
            _ => list.others += 1,
        }
    }
    list
}

/// A path as an address that has neither blanks nor signs with a meaning in it.
fn escaped(path: &str) -> String {
    let mut out = String::from("file://");
    for &byte in path.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing into a text cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Takes `%20` and the like out of an address.
fn unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| first == b'%');
        let code = code.and_then(|code| std::str::from_utf8(code).ok());
        if let Some(byte) = code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            bytes.push(byte);
            rest = after.get(2..).unwrap_or_default();
        } else {
            bytes.push(first);
            rest = after;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The path without `.` and `..`, so that a file has one name however it was reached.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use sung_model::{ArtistRef, TrackId};

    use super::*;
    use crate::random::Random;

    fn song(source: Source, remote: &str, title: &str) -> Arc<Track> {
        Arc::new(Track {
            id: TrackId(remote.into()),
            source,
            remote: remote.into(),
            title: title.into(),
            artists: vec![ArtistRef {
                name: "Ann".into(),
                id: None,
            }],
            album: None,
            duration: Some(Duration::from_secs(61)),
            art: None,
            explicit: false,
        })
    }

    #[test]
    fn what_is_written_is_read_again() {
        let files = [
            "/music/a.flac",
            "/music/Ünïcode & 100%.mp3",
            "/#odd name.ogg",
        ];
        let mut songs: Vec<_> = files
            .iter()
            .map(|file| song(Source::Local, file, "A\nB"))
            .collect();
        songs.insert(1, song(Source::YouTube, "abc", "Online"));
        songs.push(song(Source::Local, "/two\nlines.mp3", "Odd"));
        let (text, left_out) = write("My\nlist", &songs);
        assert_eq!(left_out, 2);
        assert!(text.contains("\n#EXTINF:61,Ann - A B\n/music/a.flac\n"));
        let read = read(text.as_bytes(), Path::new("/elsewhere"));
        assert_eq!(read.title.as_deref(), Some("My list"));
        assert_eq!(read.files, files.map(PathBuf::from));
        assert_eq!(read.others, 0);
    }

    #[test]
    fn any_path_that_is_written_is_read_again() {
        let signs: Vec<char> = "ab.# %:/\\?&é\t\u{feff}\u{a0}\"'2".chars().collect();
        let mut dice = Random::seeded(5);
        for _ in 0..3_000 {
            let name: String = (0..dice.below(9))
                .map(|_| signs[dice.below(signs.len())])
                .collect();
            let path = plain(Path::new(&format!("/m/{name}x{name}")));
            let one = song(Source::Local, path.to_str().unwrap(), "A");
            let (text, _) = write("List", &[one]);
            let list = read(text.as_bytes(), Path::new("/elsewhere"));
            assert_eq!((list.files, list.others), (vec![path], 0), "{text:?}");
        }
    }

    #[test]
    fn files_of_other_players_with_everything_they_may_hold() {
        let text = "\u{feff}#EXTM3U\r\n#PLAYLIST: Road \r\n\r\n#EXTINF:-1,x\r\nsub/a.mp3\r\n\
            ../b.mp3\r\n./c.mp3\nfile:///d%20e.mp3\nFILE://localhost/f%zz.mp3\n\
            https://radio.example/live\nfile://server/g.mp3\nhttp://h\n";
        let list = read(text.as_bytes(), Path::new("/lists/mine"));
        assert_eq!(list.title.as_deref(), Some("Road"));
        let wanted = [
            "/lists/mine/sub/a.mp3",
            "/lists/b.mp3",
            "/lists/mine/c.mp3",
            "/d e.mp3",
            "/f%zz.mp3",
        ];
        assert_eq!(list.files, wanted.map(PathBuf::from));
        assert_eq!(list.others, 3);
        let latin = read(b"caf\xe9.mp3", Path::new("/"));
        assert_eq!(latin.files, [PathBuf::from("/café.mp3")]);
        let long = "a.mp3\n".repeat(MOST + 7);
        assert_eq!(read(long.as_bytes(), Path::new("/")).others, 7);
    }
}
