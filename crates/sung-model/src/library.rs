//! Groups of songs.

use std::sync::Arc;

use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{Art, ArtistRef, More, Track};

/// What kind of group a [`Collection`] stands for, which decides how it is drawn and opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CollectionKind {
    /// An album from any source.
    Album,
    /// A playlist from the online catalogue.
    OnlinePlaylist,
    /// A playlist kept in the library.
    Playlist,
    /// An artist.
    Artist,
    /// The songs marked as liked.
    Liked,
}

/// Names a group without holding its songs.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CollectionId {
    /// What it is.
    pub kind: CollectionKind,
    /// Its id at its source, or in the library. Starts like a [`TrackId`](crate::TrackId) if it
    /// is from another source than the online catalogue; see [`Source::of`](crate::Source::of).
    /// Empty for [`CollectionKind::Liked`].
    pub id: Arc<str>,
}

impl CollectionId {
    /// What the id of a playlist starts with that fills itself by [`Rules`](crate::Rules).
    pub const SMART: &str = "smart:";
    /// What the id of a mix of the person's own music starts with.
    pub const MIX: &str = "mix:";
    /// What the id of all songs of one kind of music starts with, after the prefix of its source.
    pub const GENRE: &str = "genre:";
    /// What the id of all songs of one of the person's folders starts with.
    pub const FOLDER: &str = "local_folder:";

    /// What the id of a podcast starts with. The rest is the playlist its episodes are in.
    pub const SHOW: &str = "MPSP";

    /// Whether it is a podcast. It is an [`CollectionKind::OnlinePlaylist`] with
    /// [`Playlist::show`].
    pub fn is_show(&self) -> bool {
        self.kind == CollectionKind::OnlinePlaylist && self.id.starts_with(Self::SHOW)
    }

    /// Whether it is a playlist that fills itself by rules. It can be renamed, pinned and
    /// deleted like another, and its rules changed, but no song put in or taken out by hand.
    pub fn is_smart(&self) -> bool {
        self.kind == CollectionKind::Playlist && self.id.starts_with(Self::SMART)
    }

    /// Whether it is all songs of a genre. It is an [`CollectionKind::OnlinePlaylist`] that nobody
    /// can change.
    pub fn is_genre(&self) -> bool {
        let is_genre = |(_, id): (&str, &str)| id.starts_with(Self::GENRE);
        self.kind == CollectionKind::OnlinePlaylist && self.id.split_once('_').is_some_and(is_genre)
    }

    /// Whether it is all songs of one of the person's folders, those in folders within it not
    /// included. It is an [`CollectionKind::OnlinePlaylist`] that nobody can change.
    pub fn is_folder(&self) -> bool {
        self.kind == CollectionKind::OnlinePlaylist && self.id.starts_with(Self::FOLDER)
    }

    /// Whether it is a mix, one of [`Library::mixes`](crate::Library::mixes). Nothing about it
    /// can be changed.
    pub fn is_mix(&self) -> bool {
        self.kind == CollectionKind::Playlist && self.id.starts_with(Self::MIX)
    }
}

/// A group as a tile or a row shows it: enough to draw and to open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    /// What it opens.
    pub id: CollectionId,
    /// Its title, or an artist's name.
    pub title: Arc<str>,
    /// The line under the title: an artist, a year, a number of songs.
    pub detail: Arc<str>,
    /// Its picture.
    pub art: Option<Art>,
}

/// A titled run of groups on Home and on an artist's page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    /// The heading.
    pub title: Arc<str>,
    /// The groups, in the source's order.
    pub items: Arc<[Collection]>,
}

/// An album with its songs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    /// How it is named elsewhere.
    pub summary: Collection,
    /// Its artists.
    pub artists: Vec<ArtistRef>,
    /// Its year, as the source writes it.
    pub year: Option<Arc<str>>,
    /// Its songs in order.
    pub tracks: Arc<[Arc<Track>]>,
    /// The disc each of them is on. Empty for an album that is one disc, or does not say. See
    /// [`Album::on_discs`].
    pub discs: Arc<[u16]>,
    /// What else the source says of it.
    pub extra: Arc<crate::Extra>,
}

impl Album {
    /// What [`Album::discs`] is for songs that say, one after the other, which disc they are on.
    /// One that says nothing is on the first. Songs that go back to a disc they have left are in
    /// some other order, and are not parted.
    pub fn on_discs(songs: impl Iterator<Item = Option<u16>>) -> Arc<[u16]> {
        let discs: Vec<u16> = songs.map(|disc| disc.unwrap_or(1)).collect();
        if discs.first() == discs.last() || !discs.is_sorted() {
            return Arc::default();
        }
        discs.into()
    }

    /// The disc that song `at` is on, if there are several, and its number there from 1.
    pub fn number(&self, at: usize) -> (Option<u16>, usize) {
        let disc = self.discs.get(at).copied();
        let first = disc.map_or(0, |disc| self.discs.partition_point(|other| *other < disc));
        (disc, at - first + 1)
    }
}

/// An artist's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artist {
    /// How the artist is named elsewhere.
    pub summary: Collection,
    /// The songs people play most.
    pub popular: Arc<[Arc<Track>]>,
    /// Albums, singles and related artists.
    pub shelves: Arc<[Shelf]>,
    /// What else the source says of them.
    pub extra: Arc<crate::Extra>,
}

/// A playlist with its songs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playlist {
    /// How it is named elsewhere.
    pub summary: Collection,
    /// Whether the person may change it.
    pub editable: bool,
    /// Its songs in order. The same song may be there twice.
    pub tracks: Arc<[Arc<Track>]>,
    /// Whether [`Command::More`](crate::Command::More) brings more songs.
    pub more: More,
    /// What is said about it and its episodes if it is a podcast.
    pub show: Option<Arc<Show>>,
}

/// What a podcast says beyond its episodes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Show {
    /// About itself. Empty if it says nothing.
    pub about: Arc<str>,
    /// About each episode of [`Playlist::tracks`], in the same order.
    pub notes: Arc<[Note]>,
}

/// What is said about one episode.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// When it came, as the source writes it: "5h ago" or "Dec 17".
    pub when: Arc<str>,
    /// What it is about. Empty if nothing is said.
    pub text: Arc<str>,
}

/// A queue that was put away with everything about how it played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Names it in commands.
    pub id: u64,
    /// Its name, at most [`Session::NAME`] letters.
    pub name: Arc<str>,
    /// How many songs it holds.
    pub songs: usize,
    /// The song it goes on with, and where in it.
    pub track: Option<Arc<Track>>,
    /// The place in that song.
    pub at: std::time::Duration,
    /// When it was saved last.
    pub saved: SystemTime,
}

impl Session {
    /// The most there can be.
    pub const MOST: usize = 20;
    /// The most songs of one. A longer queue is cut around its current song.
    pub const SONGS: usize = 2_000;
    /// The most letters of a name.
    pub const NAME: usize = 80;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_are_numbered_from_the_start_of_their_disc() {
        let album = |discs: &[Option<u16>]| Album {
            summary: Collection {
                id: CollectionId {
                    kind: CollectionKind::Album,
                    id: "a".into(),
                },
                title: "a".into(),
                detail: "".into(),
                art: None,
            },
            artists: Vec::new(),
            year: None,
            tracks: Arc::default(),
            discs: Album::on_discs(discs.iter().copied()),
            extra: Arc::default(),
        };
        let two = album(&[None, Some(1), Some(2), Some(4), Some(4)]);
        let numbers: Vec<_> = (0..5).map(|at| two.number(at)).collect();
        assert_eq!(
            numbers,
            [
                (Some(1), 1),
                (Some(1), 2),
                (Some(2), 1),
                (Some(4), 1),
                (Some(4), 2)
            ]
        );
        for whole in [
            &[][..],
            &[None, None],
            &[Some(2), Some(2)],
            // By title, or in no order: a heading over every song would help nobody.
            &[Some(1), Some(2), Some(1), Some(2)],
        ] {
            let whole = album(whole);
            assert!(whole.discs.is_empty());
            assert_eq!(whole.number(1), (None, 2));
        }
    }
    use crate::Source;

    #[test]
    fn genres_and_folders_are_told_from_playlists() {
        let id = |kind, id: &str| CollectionId {
            kind,
            id: id.into(),
        };
        let list = CollectionKind::OnlinePlaylist;
        for (id, source, genre, folder) in [
            (
                id(list, "sub_genre:Hip-Hop/Rap"),
                Source::Subsonic,
                true,
                false,
            ),
            (id(list, "jf_genre:0a1b"), Source::Jellyfin, true, false),
            (
                id(list, "local_folder:/music/a_b"),
                Source::Local,
                false,
                true,
            ),
            (id(list, "sub_12"), Source::Subsonic, false, false),
            (id(list, "PLgenre:x"), Source::YouTube, false, false),
            (
                id(CollectionKind::Album, "sub_genre:x"),
                Source::Subsonic,
                false,
                false,
            ),
        ] {
            assert_eq!(Source::of(&id.id), source, "{id:?}");
            assert_eq!((id.is_genre(), id.is_folder()), (genre, folder), "{id:?}");
        }
    }
}
