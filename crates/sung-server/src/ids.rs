//! What songs, groups and pictures of a server are called here.
//!
//! The names say which server they are from, so that those of one are never asked of another.

use std::fmt::Write as _;
use std::sync::Arc;

use sha2::{Digest as _, Sha256};
use sung_model::{Art, CollectionId, CollectionKind, Source, Track, TrackId};

use crate::Trouble;

/// What an [`Art`] starts with that is a picture on the server.
const ART: &str = "server:";
/// So much of the server's name is in the name of a group, in letters.
const SHORT: usize = 12;

#[derive(Clone, Debug)]
pub(crate) struct Ids {
    source: Source,
    /// Names the server and the person there.
    identity: String,
}

pub(crate) fn hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing into a text cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

impl Ids {
    pub(crate) fn new(source: Source, address: &str, person: &str) -> Self {
        Self {
            source,
            identity: hash(&format!("{address}\n{person}")),
        }
    }

    fn prefix(&self) -> &'static str {
        if self.source == Source::Jellyfin {
            "jf_"
        } else {
            "sub_"
        }
    }

    fn short(&self) -> &str {
        self.identity.get(..SHORT).unwrap_or_default()
    }

    /// The name of a song, which is the one it had in the app before this one: songs that were
    /// liked there are the same songs here.
    pub(crate) fn song(&self, remote: &str) -> TrackId {
        let whole = hash(&format!("{}\nsong\n{remote}", self.identity));
        TrackId(format!("{}{whole}", self.prefix()).into())
    }

    /// Whether a song is from this server.
    pub(crate) fn owns(&self, track: &Track) -> bool {
        track.source == self.source && track.id == self.song(&track.remote)
    }

    /// What the server calls a song.
    pub(crate) fn of_song<'a>(&self, track: &'a Track) -> Result<&'a str, Trouble> {
        self.owns(track)
            .then_some(&*track.remote)
            .ok_or(Trouble::Elsewhere)
    }

    pub(crate) fn group(&self, kind: CollectionKind, remote: &str) -> CollectionId {
        let id = format!("{}{}_{remote}", self.prefix(), self.short());
        CollectionId {
            kind,
            id: id.into(),
        }
    }

    pub(crate) fn genre(&self, name: &str) -> CollectionId {
        let id = format!("{}{}{name}", self.prefix(), CollectionId::GENRE);
        CollectionId {
            kind: CollectionKind::OnlinePlaylist,
            id: id.into(),
        }
    }

    /// The genre an id stands for.
    pub(crate) fn of_genre<'a>(&self, id: &'a CollectionId) -> Option<&'a str> {
        let id = id.id.strip_prefix(self.prefix())?;
        id.strip_prefix(CollectionId::GENRE)
    }

    /// What the server calls a group.
    pub(crate) fn of_group<'a>(&self, id: &'a CollectionId) -> Result<&'a str, Trouble> {
        let rest = id.id.strip_prefix(self.prefix());
        let rest = rest.and_then(|rest| rest.strip_prefix(self.short()));
        rest.and_then(|rest| rest.strip_prefix('_'))
            .ok_or(Trouble::Elsewhere)
    }

    pub(crate) fn art(&self, remote: &str) -> Option<Art> {
        // It may stand in a list of four, one in each line.
        let is_whole = !remote.is_empty() && !remote.contains('\n');
        is_whole.then(|| Art(format!("{ART}{}{}/{remote}", self.prefix(), self.short()).into()))
    }

    /// What the server calls a picture.
    pub(crate) fn of_art<'a>(&self, art: &'a Art) -> Option<&'a str> {
        let rest = art.0.strip_prefix(ART)?.strip_prefix(self.prefix())?;
        rest.strip_prefix(self.short())?.strip_prefix('/')
    }
}

/// Whether a picture is on a server, whichever that is.
pub(crate) fn is_art(art: &Art) -> bool {
    art.0.starts_with(ART)
}

/// A name for a request that nobody can foresee and that is not used twice.
pub(crate) fn chance() -> String {
    use std::hash::{BuildHasher as _, Hasher as _, RandomState};
    let half = || RandomState::new().build_hasher().finish();
    hash(&format!("{:x}{:x}", half(), half()))
        .get(..32)
        .unwrap_or_default()
        .to_owned()
}

/// Several ids as one text, for a server that takes them so.
pub(crate) fn joined<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for id in ids {
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(id);
    }
    out
}

/// The same text, shared.
pub(crate) fn shared(text: &str) -> Arc<str> {
    text.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(ids: &Ids, remote: &str) -> Track {
        Track {
            id: ids.song(remote),
            source: ids.source,
            remote: remote.into(),
            title: "T".into(),
            artists: Vec::new(),
            album: None,
            duration: None,
            art: None,
            explicit: false,
        }
    }

    #[test]
    fn nothing_of_one_server_is_asked_of_another() {
        let here = Ids::new(Source::Subsonic, "http://a", "ann");
        for there in [
            Ids::new(Source::Subsonic, "http://b", "ann"),
            Ids::new(Source::Subsonic, "http://a", "bob"),
            Ids::new(Source::Jellyfin, "http://a", "ann"),
        ] {
            assert!(!there.owns(&track(&here, "1")));
            let album = here.group(CollectionKind::Album, "x_y");
            assert_eq!(here.of_group(&album), Ok("x_y"));
            assert_eq!(there.of_group(&album), Err(Trouble::Elsewhere));
            let art = here.art("al-1").unwrap();
            assert_eq!(
                (here.of_art(&art), there.of_art(&art)),
                (Some("al-1"), None)
            );
            assert!(is_art(&art));
        }
        assert!(here.owns(&track(&here, "1")));
    }

    #[test]
    fn names_say_what_they_are() {
        let ids = Ids::new(Source::Jellyfin, "http://a", "ann");
        let genre = ids.genre("Nu Jazz");
        assert!(genre.is_genre());
        assert_eq!(ids.of_genre(&genre), Some("Nu Jazz"));
        let album = ids.group(CollectionKind::Album, "genre:x");
        assert_eq!(ids.of_genre(&album), None);
        for id in [&genre.id, &album.id, &ids.song("1").0] {
            assert_eq!(Source::of(id), Source::Jellyfin);
        }
        assert_ne!(chance(), chance());
    }
}
