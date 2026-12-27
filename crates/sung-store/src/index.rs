//! What a search in the person's files looks through: the words of all of them in one piece of
//! memory, so that a letter costs a walk over a few megabytes and not over a hundred thousand songs.
//!
//! It is made at the first search and again when songs came, went or are described differently. For
//! a song of the usual kind it holds about 90 bytes beside the song itself.

use std::sync::Arc;

use memchr::memmem::Finder;
use parking_lot::Mutex;
use rusqlite::Connection;
use sung_model::{Collection, Track, fold, has_words};

use crate::files::{self, Group};
use crate::own::Own;
use crate::{Songs, StoreError};

/// After the title of a song and after the rest of it. No folded text has one.
const END: char = '\n';

#[derive(Debug, Default)]
pub(crate) struct Index {
    /// What it was made from. `None` before the first search.
    seen: Option<Seen>,
    /// As [`files::all`] has them.
    songs: Vec<Arc<Track>>,
    /// The title, and then the artists, the album and the path of each, in the order they are shown
    /// in: by title, then by id.
    words: String,
    /// What stands where there, in that order.
    lines: Vec<Line>,
    /// Folded names and what they are of, in the order they are shown in. `None` until somebody
    /// asks.
    albums: Option<Vec<(String, Collection)>>,
    artists: Option<Vec<(String, Collection)>>,
}

/// A song in the words.
#[derive(Debug)]
struct Line {
    /// Where its title ends.
    title: usize,
    /// Where the rest does. The next song begins after an [`END`].
    end: usize,
    song: Arc<Track>,
}

/// By what a change is known. That the songs are the same can only be seen by looking at them.
#[derive(Debug)]
struct Seen {
    /// It is another once anything was written.
    /// <https://www.sqlite.org/pragma.html#pragma_data_version>
    version: i64,
    /// The songs of the library in memory, which it may bring up to date only after that, and how
    /// many of them are known to be behind.
    songs: Songs,
    behind: usize,
}

impl Index {
    /// Brings it up to date.
    pub(crate) fn renew(
        &mut self,
        connection: &Connection,
        own: &Mutex<Own>,
    ) -> Result<(), StoreError> {
        let version = connection.query_row("PRAGMA data_version", [], |row| row.get(0))?;
        let (songs, behind) = {
            let own = own.lock();
            (Arc::clone(&own.songs), own.behind())
        };
        if self.seen.as_ref().is_some_and(|seen| {
            seen.version == version && seen.behind == behind && Arc::ptr_eq(&seen.songs, &songs)
        }) {
            return Ok(());
        }
        let now = files::all(connection, own)?;
        let is_same = |(was, now): (&Arc<Track>, &Arc<Track>)| Arc::ptr_eq(was, now) || was == now;
        let same_songs = self.songs.len() == now.len() && self.songs.iter().zip(&now).all(is_same);
        if !same_songs {
            self.fill(now);
            // All that is said of these is in the songs. To read them again takes a third of a
            // second for 100,000 files, so a song that was only liked or heard does not do it.
            (self.albums, self.artists) = (None, None);
        }
        // Only now, so that what failed is tried again.
        self.seen = Some(Seen {
            version,
            songs,
            behind,
        });
        Ok(())
    }

    fn fill(&mut self, songs: Vec<Arc<Track>>) {
        let titled = songs.iter().map(|song| (fold(&song.title), song));
        let mut titled: Vec<_> = titled.collect();
        titled.sort_by(|(one, of), (other, by)| (one, &of.id.0).cmp(&(other, &by.id.0)));
        self.words = String::new();
        self.lines = Vec::with_capacity(songs.len());
        for (name, song) in titled {
            let album = song.album.as_ref().map_or("", |album| &album.title);
            self.words.push_str(&name);
            let title = self.words.len();
            self.words.push(END);
            let rest = format!("{} {album} {}", song.artist_line(), song.remote);
            self.words.push_str(&fold(&rest));
            self.lines.push(Line {
                title,
                end: self.words.len(),
                song: Arc::clone(song),
            });
            self.words.push(END);
        }
        self.words.shrink_to_fit();
        self.songs = songs;
    }

    /// The first albums or artists with all of the folded `words` in their name.
    pub(crate) fn groups(
        &mut self,
        connection: &Connection,
        group: Group,
        words: &str,
        most: usize,
    ) -> Result<Arc<[Collection]>, StoreError> {
        let known = if group == Group::Album {
            &mut self.albums
        } else {
            &mut self.artists
        };
        let all = if let Some(all) = known {
            all
        } else {
            let all = files::groups(connection, group, None)?.into_iter();
            known.insert(all.map(|one| (fold(&one.title), one)).collect())
        };
        let all = all.iter().filter(|(name, _)| has_words(name, words));
        Ok(all.take(most).map(|(_, one)| one.clone()).collect())
    }

    /// The first songs that have all of the folded `words`: those that have them in the title, then
    /// those that have some elsewhere.
    pub(crate) fn songs(&self, words: &str, most: usize) -> Vec<Arc<Track>> {
        let (mut titled, mut others) = (Vec::new(), Vec::new());
        // The longest is in the fewest songs.
        let rarest = words.split(' ').max_by_key(|word| word.len());
        let rarest = Finder::new(rarest.unwrap_or_default());
        // The songs that were not looked at yet, and where the first of them begins.
        let (mut lines, mut begin) = (self.lines.iter(), 0);
        while titled.len() < most
            && let Some(hit) = self
                .words
                .get(begin..)
                .and_then(|left| rarest.find(left.as_bytes()))
        {
            let hit = begin + hit;
            let line = lines.by_ref().find(|line| {
                let is_past = line.end < hit;
                if is_past {
                    begin = line.end + END.len_utf8();
                }
                !is_past
            });
            let Some(line) = line else { break };
            let part = |from, to| self.words.get(from..to).unwrap_or_default();
            let (name, rest) = (part(begin, line.title), part(line.title, line.end));
            if has_words(name, words) {
                titled.push(&line.song);
            } else if others.len() < most {
                let mut all = words.split(' ');
                if all.all(|word| name.contains(word) || rest.contains(word)) {
                    others.push(&line.song);
                }
            }
            begin = line.end + END.len_utf8();
        }
        let found = titled.into_iter().chain(others).take(most);
        found.cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use sung_model::{Source, Tags, TrackId};

    use super::*;
    use crate::{OwnFile, schema};

    /// What is written is found while the library in memory waits for the files to be looked
    /// through, and a song that is another one now is not found as it was before.
    #[test]
    fn a_file_is_found_before_the_library_in_memory_knows_it() -> Result<(), StoreError> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("library.db");
        let writer = schema::open(&path, &mut Vec::new())?;
        let reader = schema::reader(&path)?;
        let own = Mutex::new(Own::read(&reader)?);
        let mut index = Index::default();
        let mut finds = |words: &str| -> Result<usize, StoreError> {
            index.renew(&reader, &own)?;
            Ok(index.songs(words, 9).len())
        };
        let file = |title: &str| OwnFile {
            path: "/m/a.flac".into(),
            stamp: title.into(),
            track: Track {
                id: TrackId("local_a".into()),
                source: Source::Local,
                remote: "/m/a.flac".into(),
                title: title.into(),
                artists: Vec::new(),
                album: None,
                duration: None,
                art: None,
                explicit: false,
            },
            tags: Tags::default(),
            by_hand: false,
        };
        assert_eq!(finds("one")?, 0);
        files::put(&writer, &[file("One")])?;
        assert_eq!(finds("one")?, 1);
        *own.lock() = Own::read(&reader)?;
        assert_eq!(finds("one")?, 1);
        let changed = files::put(&writer, &[file("Two")])?;
        // As when somebody types just between the two.
        finds("two")?;
        own.lock().fall_behind(&changed);
        assert_eq!((finds("one")?, finds("two")?), (0, 1));
        Ok(())
    }
}
