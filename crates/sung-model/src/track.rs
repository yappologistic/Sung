//! One song and how it is identified.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

/// Identifies a song across restarts and across the old library. The text is the old app's:
/// a bare video id for YouTube, `local_`, `sub_`, `jf_` and `am_` prefixes for the rest.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TrackId(pub Arc<str>);

/// Where a song's sound comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    /// The online catalogue.
    #[default]
    YouTube,
    /// A file on this computer.
    Local,
    /// A Subsonic or Navidrome server.
    Subsonic,
    /// A Jellyfin server.
    Jellyfin,
    /// Apple Music, which another program has to play.
    AppleMusic,
}

impl Source {
    /// The source that a [`TrackId`] or a [`CollectionId`](crate::CollectionId) belongs to, by
    /// the start of its text. Ids without one are from the online catalogue or the library.
    pub fn of(id: &str) -> Self {
        if is_video(id) {
            return Self::YouTube;
        }
        match id.split_once('_') {
            Some(("am", _)) => Self::AppleMusic,
            Some(("sub", _)) => Self::Subsonic,
            Some(("jf", _)) => Self::Jellyfin,
            Some(("local", _)) => Self::Local,
            _ => Self::YouTube,
        }
    }
}

/// Whether an id is one of a video that only looks like it had a prefix: eleven letters, digits,
/// `-` and `_` in any order are one. Apple's ids are numbers or have a dot, and Jellyfin's are much
/// longer. A short id of a Subsonic server can look the same, so there the prefix counts.
fn is_video(id: &str) -> bool {
    let rest = match id.split_once('_') {
        Some(("am", rest)) if !rest.bytes().all(|byte| byte.is_ascii_digit()) => rest,
        Some(("jf", rest)) => rest,
        _ => return false,
    };
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
    id.len() == 11 && rest.bytes().all(fits)
}

/// Where a picture is. The engine fetches it; the interface only ever names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Art(pub Arc<str>);

impl Art {
    /// What an address starts with that stands for four pictures in a square.
    const FOUR: &str = "four:";

    /// The picture for a list: its first four different covers together, or the first alone if
    /// there are fewer.
    pub fn of_list<'a>(covers: impl Iterator<Item = &'a Self>) -> Option<Self> {
        let mut four: Vec<&Self> = Vec::with_capacity(4);
        for cover in covers {
            if !four.contains(&cover) {
                four.push(cover);
            }
            if four.len() == 4 {
                let names: Vec<&str> = four.iter().map(|cover| &*cover.0).collect();
                return Some(Self(format!("{}{}", Self::FOUR, names.join("\n")).into()));
            }
        }
        four.first().map(|cover| (*cover).clone())
    }

    /// What an address starts with that stands for the picture in one of the person's files.
    const OWN: &str = "own:";

    /// The picture in a file, a picture or a song that carries one. `stamp` is another one when
    /// the file was changed, so that the old picture is not taken for the new. `None` for a path
    /// with a line break, which could not stand in a list of four.
    pub fn own(stamp: &str, path: &str) -> Option<Self> {
        let is_whole = Path::new(path).has_root() && !path.contains('\n') && !stamp.contains('/');
        // The stamp ends where the path begins. One of Windows begins with the letter of a disk.
        let between = if path.starts_with('/') { "" } else { "/" };
        is_whole.then(|| Self(format!("{}{stamp}{between}{path}", Self::OWN).into()))
    }

    /// The file the picture is in, if it is one of the person's own.
    pub fn own_file(&self) -> Option<&Path> {
        let rest = self.0.strip_prefix(Self::OWN)?;
        let path = rest.find('/').and_then(|at| rest.get(at..))?;
        let bare = path
            .strip_prefix('/')
            .filter(|bare| cfg!(windows) && Path::new(bare).has_root());
        Some(Path::new(bare.unwrap_or(path)))
    }

    /// The four that it is made of, if it is.
    pub fn parts(&self) -> Option<[Self; 4]> {
        let names = self.0.strip_prefix(Self::FOUR)?;
        let parts: Vec<Self> = names.split('\n').map(|name| Self(name.into())).collect();
        parts.try_into().ok()
    }
}

/// An artist as a song names it. Not every source can open an artist's page.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArtistRef {
    /// The name as written on the song.
    pub name: Arc<str>,
    /// What to ask the source for, when it has a page.
    pub id: Option<Arc<str>>,
}

/// An album as a song names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AlbumRef {
    /// The album's title.
    pub title: Arc<str>,
    /// What to ask the source for, when it has a page.
    pub id: Option<Arc<str>>,
}

/// One song.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    /// Its identity.
    pub id: TrackId,
    /// Where the sound comes from.
    pub source: Source,
    /// What the source calls it: a video id, a file path or a server's id.
    pub remote: Arc<str>,
    /// The title.
    pub title: Arc<str>,
    /// Its artists, the main one first. Never empty for a song with a known artist.
    pub artists: Vec<ArtistRef>,
    /// Its album, when known.
    pub album: Option<AlbumRef>,
    /// Its length. `None` is "unknown" and is drawn as unknown. It is never zero.
    #[serde(default, deserialize_with = "length")]
    pub duration: Option<Duration>,
    /// Its cover.
    pub art: Option<Art>,
    /// Marked explicit by the source.
    pub explicit: bool,
}

/// Reads a length that was saved, or that a file from another computer holds.
fn length<'a, D: Deserializer<'a>>(from: D) -> Result<Option<Duration>, D::Error> {
    let claimed = Option::<Duration>::deserialize(from)?;
    Ok(claimed.and_then(Track::length))
}

impl Track {
    /// The longest a song can be, a week, and so the last place in one. What a server or a file
    /// claims beyond that is no length, and calculating with it could overflow.
    pub const LONGEST: Duration = Duration::from_hours(7 * 24);

    /// The length of a song from what somebody says about it, `None` if that is none. All
    /// sources pass theirs through here.
    pub fn length(claimed: Duration) -> Option<Duration> {
        (!claimed.is_zero() && claimed <= Self::LONGEST).then_some(claimed)
    }

    /// Whether Sung makes the sound itself. Speed, crossfade, even loudness and trim only work on
    /// such a song, so do not offer them for another.
    pub fn sounds_here(&self) -> bool {
        self.source != Source::AppleMusic
    }

    /// The artists in one line, "A, B".
    pub fn artist_line(&self) -> String {
        let names: Vec<&str> = self.artists.iter().map(|artist| &*artist.name).collect();
        names.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_shows_its_first_four_different_covers() {
        let art = |name: &str| Art(name.into());
        let covers = ["a", "b", "a", "c", "b", "d", "e"].map(art);
        let four = Art::of_list(covers.iter()).unwrap();
        assert_eq!(four.parts(), Some(["a", "b", "c", "d"].map(art)));
        assert_eq!(Art::of_list(covers.iter().take(5)), Some(art("a")));
        assert_eq!(Art::of_list([].iter()), None);
        assert_eq!(art("https://pictures.test/a").parts(), None);
    }

    #[test]
    fn a_picture_in_a_file_is_told_from_an_address() {
        let own = Art::own("12.5:900", "/music/a: b.flac").unwrap();
        assert_eq!(own.own_file(), Some(Path::new("/music/a: b.flac")));
        assert_ne!(Art::own("13.5:900", "/music/a: b.flac"), Some(own));
        assert_eq!(Art::own("1:1", "/two\nlines.flac"), None);
        assert_eq!(Art::own("1:1", "a.flac"), None);
        assert_eq!(Art("https://pictures.test/a".into()).own_file(), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_picture_on_any_disk_of_windows_is_found_again() {
        for path in [r"C:\Music\a.flac", r"\\nas\music\a b.flac"] {
            let own = Art::own("12.5:900", path).unwrap();
            assert_eq!(own.own_file(), Some(Path::new(path)));
        }
    }
}
