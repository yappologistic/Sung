//! What a person does not want to hear unless they ask for it.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{ArtistRef, Track, TrackId, fold};

/// A song or an artist that is left out of what plays by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unwanted {
    /// This song.
    Song(Arc<Track>),
    /// Every song this artist is on. Each source has an id of its own for them, and some have none,
    /// so the name is what counts.
    Artist(ArtistRef),
}

impl Unwanted {
    /// The most there can be.
    pub const MOST: usize = 5_000;

    /// What it is told from the others by. `None` if there is nothing to know it by.
    pub fn key(&self) -> Option<String> {
        match self {
            Self::Song(track) => Some(format!("song:{}", track.id.0)),
            Self::Artist(artist) => {
                let name = fold(artist.name.trim());
                (!name.is_empty()).then(|| format!("artist:{name}"))
            }
        }
    }

    /// The song's title or the artist's name.
    pub fn name(&self) -> &Arc<str> {
        match self {
            Self::Song(track) => &track.title,
            Self::Artist(artist) => &artist.name,
        }
    }
}

/// All that is left out.
#[derive(Clone, Debug, Default)]
pub struct NotForMe {
    list: Arc<[Unwanted]>,
    songs: HashSet<TrackId>,
    /// Their names, folded.
    artists: HashSet<String>,
}

impl PartialEq for NotForMe {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

impl Eq for NotForMe {}

impl NotForMe {
    /// With these, the one added last first.
    pub fn new(list: Vec<Unwanted>) -> Self {
        let (mut songs, mut artists) = (HashSet::new(), HashSet::new());
        for one in &list {
            match one {
                Unwanted::Song(track) => {
                    songs.insert(track.id.clone());
                }
                Unwanted::Artist(artist) => {
                    artists.insert(fold(artist.name.trim()));
                }
            }
        }
        Self {
            list: list.into(),
            songs,
            artists,
        }
    }

    /// These with one more, or without it. `None` if there is no room for it.
    pub fn with(&self, one: &Unwanted, avoided: bool) -> Option<Self> {
        let key = one.key();
        let others = self.list.iter().filter(|other| other.key() != key);
        let first = avoided.then(|| one.clone());
        let list: Vec<_> = first.into_iter().chain(others.cloned()).collect();
        (list.len() <= Unwanted::MOST).then(|| Self::new(list))
    }

    /// All of them, the one added last first.
    pub fn list(&self) -> &Arc<[Unwanted]> {
        &self.list
    }

    /// Whether this very song or this very artist was left out.
    pub fn holds(&self, one: &Unwanted) -> bool {
        match one {
            Unwanted::Song(track) => self.songs.contains(&track.id),
            Unwanted::Artist(artist) => self.artists.contains(&fold(artist.name.trim())),
        }
    }

    /// Whether a song is not to play by itself, for its own sake or for one of its artists'.
    pub fn leaves_out(&self, track: &Track) -> bool {
        let by = |artist: &ArtistRef| self.artists.contains(&fold(artist.name.trim()));
        self.songs.contains(&track.id) || !self.artists.is_empty() && track.artists.iter().any(by)
    }
}
