//! Playlists as other players write them: a text file with a path on each line.
//!
//! `#EXTINF:seconds,artist - title` may stand before a path, and `#PLAYLIST:title` anywhere. Only
//! files on this computer are taken, because an address on the web in such a file is a radio
//! station or a stream that ends some day.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf, Prefix};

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
                match path.strip_prefix('/') {
                    // "/C:/path"
                    Some(path) if cfg!(windows) => Some(unescaped(path)),
                    Some(_) => Some(unescaped(path)),
                    // Another computer, whose files have such names as `\\server\music\a.mp3`.
                    None => cfg!(windows).then(|| unescaped(&format!("//{path}"))),
                }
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

/// Whether a path is on another computer than this one and than the playlist in `folder`. Windows
/// calls any computer that a path names, and may tell it who asks, so a playlist of a stranger must
/// not choose one.
pub(crate) fn is_strange(path: &Path, folder: &Path) -> bool {
    let computer = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) | Prefix::VerbatimDisk(_) => None,
            Prefix::UNC(name, _) | Prefix::VerbatimUNC(name, _) => Some(name.to_ascii_lowercase()),
            // Other ways to name something in the system, some of which lead out as well.
            _ => Some(prefix.as_os_str().to_ascii_lowercase()),
        },
        _ => None,
    };
    computer(path).is_some_and(|name| computer(folder) != Some(name))
}

/// A path as an address that has neither blanks nor signs with a meaning in it.
fn escaped(path: &str) -> String {
    let (mut out, path, plain) = if cfg!(windows) {
        let path = path.replace('\\', "/");
        let start = if path.starts_with("//") {
            "file:"
        } else {
            "file:///"
        };
        (String::from(start), Cow::Owned(path), &b"/-._~:"[..])
    } else {
        (String::from("file://"), Cow::Borrowed(path), &b"/-._~"[..])
    };
    for &byte in path.as_bytes() {
        if byte.is_ascii_alphanumeric() || plain.contains(&byte) {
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

    /// A whole path as this system writes it.
    fn whole(path: &str) -> String {
        if cfg!(windows) {
            format!("C:{}", path.replace('/', "\\"))
        } else {
            path.to_owned()
        }
    }

    #[test]
    fn what_is_written_is_read_again() {
        let files = [
            "/music/a.flac",
            "/music/Ünïcode & 100%.mp3",
            "/#odd name.ogg",
            "/blank at its end ",
        ]
        .map(whole);
        let mut songs: Vec<_> = files
            .iter()
            .map(|file| song(Source::Local, file, "A\nB"))
            .collect();
        songs.insert(1, song(Source::YouTube, "abc", "Online"));
        songs.push(song(Source::Local, "/two\nlines.mp3", "Odd"));
        let (text, left_out) = write("My\nlist", &songs);
        assert_eq!(left_out, 2);
        let first = format!("\n#EXTINF:61,Ann - A B\n{}\n", files[0]);
        assert!(text.contains(&first));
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
            let path = plain(Path::new(&whole(&format!("/m/{name}x{name}"))));
            let one = song(Source::Local, path.to_str().unwrap(), "A");
            let (text, _) = write("List", &[one]);
            let list = read(text.as_bytes(), Path::new("/elsewhere"));
            assert_eq!((list.files, list.others), (vec![path], 0), "{text:?}");
        }
    }

    #[test]
    fn files_of_other_players_with_everything_they_may_hold() {
        let text = "\u{feff}#EXTM3U\r\n#PLAYLIST: Road \r\n\r\n#EXTINF:-1,x\r\nsub/a.mp3\r\n\
            ../b.mp3\r\n./c.mp3\nfile://DISK/d%20e.mp3\nFILE://localhostDISK/f%zz.mp3\n\
            https://radio.example/live\nhttp://h\n";
        let text = text.replace("DISK", if cfg!(windows) { "/C:" } else { "" });
        let list = read(text.as_bytes(), Path::new(&whole("/lists/mine")));
        assert_eq!(list.title.as_deref(), Some("Road"));
        let wanted = [
            "/lists/mine/sub/a.mp3",
            "/lists/b.mp3",
            "/lists/mine/c.mp3",
            "/d e.mp3",
            "/f%zz.mp3",
        ];
        assert_eq!(list.files, wanted.map(|path| PathBuf::from(whole(path))));
        assert_eq!(list.others, 2);
        let latin = read(b"caf\xe9.mp3", Path::new(&whole("/")));
        assert_eq!(latin.files, [PathBuf::from(whole("/café.mp3"))]);
        let long = "a.mp3\n".repeat(MOST + 7);
        assert_eq!(read(long.as_bytes(), Path::new("/")).others, 7);
    }

    #[cfg(windows)]
    #[test]
    fn a_playlist_leads_to_no_computer_but_its_own() {
        for (path, folder, strange) in [
            (r"C:\Music\a.mp3", r"D:\Lists", false),
            (r"\\?\C:\Music\a.mp3", r"D:\Lists", false),
            (r"\\NAS\music\a.mp3", r"\\nas\lists", false),
            (r"\\nas\music\a.mp3", r"C:\Lists", true),
            (r"//nas/music/a.mp3", r"C:\Lists", true),
            (r"\\nas@SSL\music\a.mp3", r"\\nas\lists", true),
            (r"\\?\UNC\nas\music\a.mp3", r"C:\Lists", true),
            (r"\\.\UNC\nas\music\a.mp3", r"C:\Lists", true),
            (r"\\?\GLOBALROOT\Device\Mup\nas\a.mp3", r"C:\Lists", true),
        ] {
            let is = is_strange(Path::new(path), Path::new(folder));
            assert_eq!(is, strange, "{path} from {folder}");
        }
        let list = read(
            b"file://nas/music/a.mp3\n\\\\nas\\b.mp3",
            Path::new(r"C:\Lists"),
        );
        assert!(
            list.files
                .iter()
                .all(|path| is_strange(path, Path::new(r"C:\Lists")))
        );
    }

    #[test]
    fn a_file_of_this_computer_is_not_strange() {
        let folder = std::env::temp_dir();
        assert!(!is_strange(&folder.join("a.mp3"), &folder));
        assert!(!is_strange(&folder.join("a.mp3"), Path::new("lists")));
    }

    /// Windows reaches files of other computers by their name, and the rest does not.
    #[test]
    fn a_file_of_another_computer() {
        let list = read(b"file://server/music/a%20b.mp3", Path::new("/"));
        if cfg!(windows) {
            assert_eq!(list.files, [PathBuf::from(r"\\server\music\a b.mp3")]);
            assert_eq!(
                escaped(r"\\server\music\a b.mp3"),
                "file://server/music/a%20b.mp3"
            );
        } else {
            assert_eq!((list.files.len(), list.others), (0, 1));
        }
    }
}
