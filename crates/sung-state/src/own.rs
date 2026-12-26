//! Finding things in the person's own library while they type.

use std::sync::Arc;

use sung_model::{
    Collection, Library, Loadable, More, PageBody, SearchResults, Track, fold, has_words,
};
use sung_store::Songs;

/// The most songs and the most of each other kind in an answer.
const SONGS: usize = 8;
const GROUPS: usize = 4;

/// A folded title, and the folded artists and album.
type Text = (String, String);

/// The songs of the library, and what is looked at in each.
#[derive(Debug, Default)]
pub(crate) struct Own {
    songs: Songs,
    /// The folded title and the folded artists and album of each. Made by the first search, about
    /// 60 bytes a song.
    texts: Option<Vec<Text>>,
}

impl Own {
    pub(crate) fn new(songs: Songs) -> Self {
        Self { songs, texts: None }
    }

    /// Takes the songs as they are after a change. What was made for those that stay is kept.
    pub(crate) fn renew(&mut self, songs: Songs) {
        let before = std::mem::replace(&mut self.songs, songs);
        let Some(texts) = self.texts.take() else {
            return;
        };
        // Both are by id.
        let mut known = before.iter().zip(texts).peekable();
        let texts = self.songs.iter().map(|song| {
            while known.next_if(|(old, _)| old.id < song.id).is_some() {}
            match known.next_if(|(old, _)| Arc::ptr_eq(old, song)) {
                Some((_, text)) => text,
                None => text(song),
            }
        });
        self.texts = Some(texts.collect());
    }

    pub(crate) fn songs(&self) -> Songs {
        Arc::clone(&self.songs)
    }

    /// A song of the library by its id.
    pub(crate) fn song(&self, id: &str) -> Option<&Arc<Track>> {
        let place = self.songs.binary_search_by(|song| (*song.id.0).cmp(id));
        self.songs.get(place.ok()?)
    }

    /// Everything that has all the words. What has them in its title comes first, and of those
    /// what begins with them.
    pub(crate) fn find(&mut self, words: &str, library: &Library) -> Loadable<PageBody> {
        let words = fold(words);
        let songs = &self.songs;
        let texts = self
            .texts
            .get_or_insert_with(|| songs.iter().map(|song| text(song)).collect());
        let mut found: Vec<_> = texts
            .iter()
            .zip(&**songs)
            .filter_map(|((title, line), song)| {
                let rank = if title.starts_with(&words) {
                    0
                } else if has_words(title, &words) {
                    1
                } else if words
                    .split(' ')
                    .all(|word| title.contains(word) || line.contains(word))
                {
                    2
                } else {
                    return None;
                };
                Some((rank, title, song))
            })
            .collect();
        found.sort_unstable_by(|(rank, title, song), (other_rank, other_title, other)| {
            (rank, title, &song.id.0).cmp(&(other_rank, other_title, &other.id.0))
        });
        Loadable::Ready(PageBody::Search(SearchResults {
            top: None,
            tracks: found
                .into_iter()
                .take(SONGS)
                .map(|(_, _, song)| Arc::clone(song))
                .collect(),
            albums: groups(&library.albums, &words),
            artists: groups(&library.artists, &words),
            playlists: groups(&library.playlists, &words),
            more: More::End,
        }))
    }
}

fn text(song: &Track) -> Text {
    let album = song.album.as_ref().map_or("", |album| &album.title);
    let line = format!("{} {album}", song.artist_line());
    (fold(&song.title), fold(&line))
}

/// The groups with all the words in their title, those that begin with them first.
fn groups(all: &[Collection], words: &str) -> Arc<[Collection]> {
    let mut found: Vec<_> = all
        .iter()
        .map(|group| (fold(&group.title), group))
        .filter(|(title, _)| has_words(title, words))
        .collect();
    // Among equals they stay in the order of the library, which is by title.
    found.sort_by_key(|(title, _)| !title.starts_with(words));
    let few = found.into_iter().take(GROUPS);
    few.map(|(_, group)| group.clone()).collect()
}

#[cfg(test)]
mod tests {
    use sung_model::{AlbumRef, ArtistRef, Source, TrackId};

    use super::*;

    fn song(title: &str, artist: &str, album: &str) -> Arc<Track> {
        Arc::new(Track {
            id: TrackId(title.into()),
            source: Source::YouTube,
            remote: title.into(),
            title: title.into(),
            artists: vec![ArtistRef {
                name: artist.into(),
                id: None,
            }],
            album: Some(AlbumRef {
                title: album.into(),
                id: None,
            }),
            duration: None,
            art: None,
            explicit: false,
        })
    }

    #[test]
    fn titles_come_before_names_and_accents_do_not_matter() {
        let mut own = Own::new(
            [
                song("Night drive", "Ann", "One"),
                song("Long night", "Ann", "One"),
                song("Other", "Los Níght", "Two"),
                song("Else", "Ann", "Night"),
                song("Day", "Bob", "Three"),
            ]
            .into(),
        );
        let library = Library::default();
        let mut find = |words: &str| {
            let Loadable::Ready(PageBody::Search(found)) = own.find(words, &library) else {
                panic!("an answer of another kind");
            };
            let titles = found.tracks.iter().map(|song| song.title.to_string());
            titles.collect::<Vec<_>>()
        };
        assert_eq!(
            find("night"),
            ["Night drive", "Long night", "Else", "Other"]
        );
        // One word in the title and one in the name.
        assert_eq!(find("ANN  long"), ["Long night"]);
        assert_eq!(find("nothing"), Vec::<String>::new());
    }

    /// Making the texts of a large library takes a tenth of a second, in which nothing else is
    /// answered, and there may be a change with each song that plays.
    #[test]
    fn after_a_change_only_what_changed_is_folded_again() {
        let all: Vec<_> = (10..60)
            .map(|index| song(&format!("Song {index}"), "Ann", "One"))
            .collect();
        let mut own = Own::new(all.clone().into());
        let library = Library::default();
        own.find("song", &library);
        // Whatever is folded again loses this mark.
        for (title, _) in own.texts.iter_mut().flatten() {
            title.push('!');
        }

        // One goes, one is described differently, and one comes.
        let mut now = all;
        now.remove(20);
        let mut other = (*now[5]).clone();
        other.title = "Song of Bob".into();
        now[5] = Arc::new(other);
        now.insert(0, song("Song 0", "Bob", "Two"));
        own.renew(now.clone().into());
        let mut kept = 0;
        for (title, _) in own.texts.iter_mut().flatten() {
            if title.ends_with('!') {
                title.pop();
                kept += 1;
            }
        }
        assert_eq!(kept, 48);
        for words in ["bob", "song 1", "ann 5", "song 30", ""] {
            let found = own.find(words, &library);
            assert_eq!(found, Own::new(now.clone().into()).find(words, &library));
        }
    }
}
