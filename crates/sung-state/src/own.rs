//! Finding things in the person's own library while they type.

use std::sync::Arc;

use sung_model::{Collection, Library, Loadable, PageBody, SearchResults, Track, fold, has_words};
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
            .enumerate()
            .filter_map(|(place, (title, line))| {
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
                // The songs are by id, so among equals that decides.
                Some((rank, title, place))
            })
            .collect();
        // One letter is in nearly every song, and only the first few are shown.
        if found.len() > SONGS {
            found.select_nth_unstable(SONGS);
            found.truncate(SONGS);
        }
        found.sort_unstable();
        Loadable::Ready(PageBody::Search(SearchResults {
            tracks: found
                .into_iter()
                .filter_map(|(_, _, place)| songs.get(place).cloned())
                .collect(),
            albums: groups(&library.albums, &words),
            artists: groups(&library.artists, &words),
            playlists: groups(&library.playlists, &words),
            ..SearchResults::default()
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

    /// What is shown is the beginning of all that is found, in its order.
    #[test]
    fn the_first_few_are_those_of_all_that_is_found() {
        let mut dice = sung_testkit::Dice(9);
        let words = ["a", "an", "ann", "night", "Níght", "song", "b"];
        for _ in 0..200 {
            let mut songs: Vec<_> = (0..dice.below(60))
                .map(|number| {
                    let title = format!("{} {}", dice.one(&words), dice.one(&words));
                    let mut song = (*song(&title, dice.one(&words), dice.one(&words))).clone();
                    song.id = TrackId(format!("{number:02}").into());
                    Arc::new(song)
                })
                .collect();
            songs.sort_unstable_by(|a, b| a.id.cmp(&b.id));
            let asked = fold(dice.one(&words));
            let mut all: Vec<_> = songs
                .iter()
                .filter_map(|song| {
                    let (title, line) = text(song);
                    let rank = if title.starts_with(&asked) {
                        0
                    } else if has_words(&title, &asked) {
                        1
                    } else if title.contains(&asked) || line.contains(&asked) {
                        2
                    } else {
                        return None;
                    };
                    Some((rank, title, song.id.clone()))
                })
                .collect();
            all.sort_unstable();
            let wanted: Vec<_> = all.into_iter().take(SONGS).map(|(_, _, id)| id).collect();
            let mut own = Own::new(songs.into());
            let Loadable::Ready(PageBody::Search(found)) = own.find(&asked, &Library::default())
            else {
                panic!("an answer of another kind");
            };
            let found: Vec<_> = found.tracks.iter().map(|song| song.id.clone()).collect();
            assert_eq!(found, wanted, "{asked}");
        }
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

    #[test]
    #[ignore = "it measures and proves nothing"]
    fn measure_a_large_library() {
        for count in [1_000, 10_000, 100_000] {
            let songs = |number: usize| {
                let words = ["Amber", "Song", "Night", "River", "Stone", "Glass", "Paper"];
                let word = |by: usize| words[number / by % words.len()];
                let title = format!("{} {} {number:06}", word(1), word(7));
                let artist = format!("{} Ann {}", word(140), number / 140);
                song(&title, &artist, &format!("{} {}", word(14), number / 14))
            };
            let mut songs: Vec<_> = (0..count).map(songs).collect();
            songs.sort_unstable_by(|a, b| a.id.cmp(&b.id));
            let mut own = Own::new(songs.into());
            let library = Library::default();
            for words in [
                "first", "s", "so", "son", "song", "song a", "ann 77", "nothing",
            ] {
                let mut times: Vec<_> = (0..5)
                    .map(|_| {
                        let begin = std::time::Instant::now();
                        own.find(words, &library);
                        begin.elapsed()
                    })
                    .collect();
                times.sort_unstable();
                println!(
                    "{count:>6} {words:<8} {:?}, at most {:?}",
                    times[2], times[4]
                );
            }
        }
    }
}
