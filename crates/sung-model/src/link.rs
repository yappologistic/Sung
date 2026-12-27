//! Addresses of songs and groups on the web.

use std::sync::Arc;

use crate::{CollectionId, CollectionKind, Source, Track};

/// What an address stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A song, by its id. [`Command::PlayLink`](crate::Command::PlayLink) plays it.
    Song(Arc<str>),
    /// A page to open.
    Page(CollectionId),
}

/// The longest address looked at.
const LONGEST: usize = 2_048;

impl Target {
    /// Reads an address of youtube.com, music.youtube.com or youtu.be, with or without `https://`.
    /// `None` is anything else, words to search for included.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() > LONGEST || text.contains(char::is_whitespace) {
            return None;
        }
        let rest = text
            .strip_prefix("https://")
            .or_else(|| text.strip_prefix("http://"))
            .unwrap_or(text);
        let rest = rest.split('#').next()?;
        let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = address.split_once('/')?;
        let host = host.to_ascii_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let path = path.trim_end_matches('/');
        let value = |name: &str| {
            query.split('&').find_map(|pair| {
                let (key, value) = pair.split_once('=')?;
                (key == name).then_some(value)
            })
        };
        let song = |id: &str| is_song(id).then(|| Self::Song(id.into()));
        let page = |kind, id: &str| {
            let id = is_id(id).then(|| id.into())?;
            Some(Self::Page(CollectionId { kind, id }))
        };
        match (host, path) {
            ("youtu.be", id) => song(id),
            ("youtube.com" | "m.youtube.com" | "music.youtube.com", path) => {
                match path.split_once('/').unwrap_or((path, "")) {
                    ("watch", "") => song(value("v")?),
                    ("shorts" | "live" | "embed", id) => song(id),
                    ("playlist", "") => page(CollectionKind::OnlinePlaylist, value("list")?),
                    ("channel", id) => page(CollectionKind::Artist, id),
                    ("browse", id) if id.starts_with("MPRE") => page(CollectionKind::Album, id),
                    ("browse", id) if id.starts_with("UC") => page(CollectionKind::Artist, id),
                    ("browse", id) if id.starts_with(CollectionId::SHOW) => {
                        page(CollectionKind::OnlinePlaylist, id)
                    }
                    ("browse", id) => page(CollectionKind::OnlinePlaylist, id.strip_prefix("VL")?),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// Song ids have eleven letters of the alphabet that RFC 4648 calls base64url.
fn is_song(id: &str) -> bool {
    id.len() == 11 && is_id(id)
}

fn is_id(id: &str) -> bool {
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
    !id.is_empty() && id.len() <= 128 && id.bytes().all(fits)
}

impl Track {
    /// Its address for somebody else, if it has one.
    pub fn link(&self) -> Option<String> {
        let id = &self.remote;
        (self.source == Source::YouTube).then(|| format!("https://music.youtube.com/watch?v={id}"))
    }
}

impl CollectionId {
    /// Its address for somebody else, if it has one.
    pub fn link(&self) -> Option<String> {
        if Source::of(&self.id) != Source::YouTube || !is_id(&self.id) {
            return None;
        }
        let id = &self.id;
        let path = match self.kind {
            CollectionKind::Album => format!("browse/{id}"),
            CollectionKind::Artist => format!("channel/{id}"),
            CollectionKind::OnlinePlaylist => {
                format!(
                    "playlist?list={}",
                    id.strip_prefix(Self::SHOW).unwrap_or(id)
                )
            }
            CollectionKind::Playlist | CollectionKind::Liked => return None,
        };
        Some(format!("https://music.youtube.com/{path}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_told_from_words() {
        let song = Some(Target::Song("dQw4w9WgXcQ".into()));
        for text in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=12",
            "http://YouTube.com/watch?list=PL1&v=dQw4w9WgXcQ",
            "music.youtube.com/watch?v=dQw4w9WgXcQ&si=abc",
            " https://youtu.be/dQw4w9WgXcQ?si=abc#x ",
            "https://m.youtube.com/shorts/dQw4w9WgXcQ/",
        ] {
            assert_eq!(Target::read(text), song, "{text}");
        }
        for text in [
            "",
            "youtube",
            "youtube.com",
            "youtube.com/watch",
            "youtube.com/watch?v=short",
            "youtube.com/watch?v=dQw4w9WgXc%",
            "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://example.org/watch?v=dQw4w9WgXcQ",
            "a song/with a slash",
            "youtu.be/",
            "https://music.youtube.com/playlist?list=../../x",
            "https://music.youtube.com/browse/V\u{e4}",
        ] {
            assert_eq!(Target::read(text), None, "{text}");
        }
    }

    #[test]
    fn an_address_we_give_out_leads_back() {
        for (kind, id) in [
            (CollectionKind::Album, "MPREb_abc123"),
            (CollectionKind::Artist, "UCabc-123"),
            (CollectionKind::OnlinePlaylist, "PLabc_123"),
            (CollectionKind::OnlinePlaylist, "RDCLAK5uy_abc"),
        ] {
            let id = CollectionId {
                kind,
                id: id.into(),
            };
            let link = id.link().unwrap();
            assert_eq!(Target::read(&link), Some(Target::Page(id)), "{link}");
        }
        for (kind, id) in [
            (CollectionKind::Album, "am_123"),
            (CollectionKind::Album, "library:Light\u{1f}Elder"),
            (CollectionKind::Playlist, "0123abcd"),
            (CollectionKind::Liked, ""),
        ] {
            let id = CollectionId {
                kind,
                id: id.into(),
            };
            assert_eq!(id.link(), None);
        }
    }
}
