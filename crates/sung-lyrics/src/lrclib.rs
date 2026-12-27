//! lrclib.net, a free collection of lyrics that needs no account. Its interface is described at
//! <https://lrclib.net/docs>.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::Value;
use sung_model::{LyricLine, Lyrics, LyricsSource, OtherWords, Track};
use sung_net::{Cancel, Client, Error, Limits};

use crate::parse;

const SITE: &str = "https://lrclib.net";
const LIMITS: Limits = Limits {
    bytes: 1024 * 1024,
    time: Duration::from_secs(8),
};
/// The site itself accepts a length this far off.
const TOLERANCE: Duration = Duration::from_secs(2);
/// How long to stay away when the site says "too many requests" without saying for how long.
const PAUSE: Duration = Duration::from_mins(10);
/// The most that somebody looks through.
const MOST_OTHERS: usize = 30;

/// Finds lyrics on lrclib.net. Calls block on the network.
#[derive(Debug)]
pub struct Lrclib {
    client: Client,
    site: String,
    /// Set after the site asked to be left alone.
    quiet_until: Mutex<Option<Instant>>,
}

/// One entry, as far as it matters here.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    track_name: String,
    artist_name: String,
    #[serde(default)]
    album_name: Option<String>,
    duration: f64,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Lrclib {
    /// Asks the real site.
    pub fn new(client: Client) -> Self {
        Self::at(client, SITE)
    }

    /// Asks a copy of the site at another address.
    pub fn at(client: Client, site: &str) -> Self {
        Self {
            client,
            site: site.trim_end_matches('/').to_owned(),
            quiet_until: Mutex::new(None),
        }
    }

    /// The words of a song. `None` when the site has none, or has them only for another
    /// recording: words that run at the wrong time are worse than no words.
    ///
    /// The song needs an artist and a length, because without them there is nothing to tell
    /// recordings apart by.
    pub fn find(&self, track: &Track, cancel: &Cancel) -> Result<Option<Lyrics>, Error> {
        let (Some(artist), Some(length)) = (track.artists.first(), track.duration) else {
            return Ok(None);
        };
        if self.is_quiet() {
            return Ok(None);
        }
        let mut exact = format!(
            "{}/api/get?track_name={}&artist_name={}&duration={}",
            self.site,
            encode(&track.title),
            encode(&artist.name),
            length.as_secs()
        );
        if let Some(album) = &track.album {
            let _ = write!(exact, "&album_name={}", encode(&album.title));
        }
        if let Some(entry) = self.ask::<Entry>(&exact, cancel)?
            && fits(&entry, track, &artist.name, length)
            && let Some(lyrics) = lyrics(&entry, length)
        {
            return Ok(Some(lyrics));
        }
        // Stores write "Song (feat. B)" by "A, B" where the site has "Song" by "A". The album
        // also differs between editions. A search with the bare names finds those.
        let found = self.search(&track.title, &artist.name, cancel)?;
        let mut fitting: Vec<&Entry> = found
            .iter()
            .filter(|entry| fits(entry, track, &artist.name, length))
            .collect();
        // Timed words first, then the closest length.
        fitting.sort_by_key(|entry| (entry.synced_lyrics.is_none(), apart(entry, length)));
        Ok(fitting.into_iter().find_map(|entry| lyrics(entry, length)))
    }

    /// All the words there are for songs of this name by this artist, the likeliest first: those of
    /// a recording as long as this one, then those with a time for every word, then those with
    /// times. Which of them are right is for the person to say.
    pub fn others(&self, track: &Track, cancel: &Cancel) -> Result<Vec<OtherWords>, Error> {
        let Some(artist) = track.artists.first().filter(|_| !self.is_quiet()) else {
            return Ok(Vec::new());
        };
        let length = track.duration.unwrap_or_default();
        let found = self.search(&track.title, &artist.name, cancel)?;
        let mut others: Vec<OtherWords> = Vec::new();
        for entry in found {
            let own = Duration::try_from_secs_f64(entry.duration).unwrap_or_default();
            let Some((text, lines)) = best(&entry, own) else {
                continue;
            };
            let text: Arc<str> = text.into();
            // The same words are there for every edition of an album.
            if others.iter().any(|other| other.text == text) {
                continue;
            }
            others.push(OtherWords {
                title: entry.track_name.into(),
                artist: entry.artist_name.into(),
                album: entry.album_name.unwrap_or_default().into(),
                length: own,
                lines: lines.into(),
                text,
            });
        }
        others.sort_by_key(|other| {
            let apart = other.length.abs_diff(length);
            let rough = other.lines.iter().all(|line| line.beats.is_empty());
            let bare = other.lines.iter().all(|line| line.start.is_none());
            (apart > TOLERANCE, bare, rough, apart)
        });
        others.truncate(MOST_OTHERS);
        Ok(others)
    }

    /// Whether the site asked to be left alone.
    fn is_quiet(&self) -> bool {
        let until = self.quiet_until.lock();
        until.is_some_and(|until| Instant::now() < until)
    }

    /// The entries for a song by its bare name and its first artist.
    fn search(&self, title: &str, artist: &str, cancel: &Cancel) -> Result<Vec<Entry>, Error> {
        let search = format!(
            "{}/api/search?track_name={}&artist_name={}",
            self.site,
            encode(&bare_title(title)),
            encode(main_artist(artist))
        );
        // An entry without a length or a name is left out, not the whole answer with it.
        let found: Vec<Value> = self.ask(&search, cancel)?.unwrap_or_default();
        let entries = found.into_iter();
        Ok(entries
            .filter_map(|entry| serde_json::from_value(entry).ok())
            .collect())
    }

    /// Fetches and reads an answer. `None` for "not found" and for one that makes no sense.
    fn ask<T: for<'a> Deserialize<'a>>(
        &self,
        url: &str,
        cancel: &Cancel,
    ) -> Result<Option<T>, Error> {
        match self.client.get(url, LIMITS, cancel) {
            Ok(answer) => Ok(serde_json::from_slice(&answer).ok()),
            Err(Error::Status { code: 404, .. }) => Ok(None),
            Err(error) => {
                if let Error::Status {
                    code: 429,
                    retry_after,
                } = &error
                {
                    let pause = retry_after.unwrap_or(PAUSE);
                    *self.quiet_until.lock() = Instant::now().checked_add(pause);
                }
                Err(error)
            }
        }
    }
}

/// The best text of an entry and its lines, for a song of this length.
fn best(entry: &Entry, length: Duration) -> Option<(&str, Vec<LyricLine>)> {
    if entry.instrumental {
        return None;
    }
    [&entry.synced_lyrics, &entry.plain_lyrics]
        .into_iter()
        .flatten()
        .map(|text| (text.as_str(), parse(text, Some(length))))
        .find(|(_, lines)| !lines.is_empty())
}

fn lyrics(entry: &Entry, length: Duration) -> Option<Lyrics> {
    best(entry, length).map(|(_, lines)| Lyrics {
        lines: lines.into(),
        source: LyricsSource::Lrclib,
        shift: 0,
    })
}

fn fits(entry: &Entry, track: &Track, artist: &str, length: Duration) -> bool {
    let title = fold(&bare_title(&entry.track_name)) == fold(&bare_title(&track.title));
    let artist = fold(main_artist(&entry.artist_name)) == fold(main_artist(artist));
    title && artist && apart(entry, length) <= TOLERANCE
}

fn apart(entry: &Entry, length: Duration) -> Duration {
    Duration::try_from_secs_f64(entry.duration).map_or(Duration::MAX, |other| {
        // Sources round to whole seconds, some down and some up.
        other.abs_diff(length)
    })
}

/// The title without a trailing "(feat. …)" or "[with …]", which only names guests. Other
/// brackets stay: "(Live)" is another recording.
fn bare_title(title: &str) -> String {
    let mut bare = title.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some((before, inside)) = bare
            .strip_suffix(close)
            .and_then(|title| title.rsplit_once(open))
        {
            let inside = inside.to_lowercase();
            let guests = ["feat", "ft.", "ft ", "with ", "prod"];
            if !before.trim().is_empty() && guests.iter().any(|word| inside.starts_with(word)) {
                bare = before.trim_end();
            }
        }
    }
    bare.to_owned()
}

/// "A" from "A, B & C". A name that has a comma of its own is cut on both sides of a
/// comparison, so it still fits itself.
fn main_artist(artists: &str) -> &str {
    let ends = [", ", " & ", " feat. ", " ft. "];
    let end = ends.iter().filter_map(|end| artists.find(end)).min();
    end.and_then(|end| artists.get(..end))
        .unwrap_or(artists)
        .trim()
}

/// Letters and digits only, in lower case, so that spelling of punctuation does not matter:
/// "Don’t" and "don't" are the same. A title made of nothing else is kept as it is.
fn fold(text: &str) -> String {
    let folded: String = text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if folded.is_empty() {
        text.trim().to_owned()
    } else {
        folded
    }
}

/// Percent-encodes everything a query value may not hold (RFC 3986, section 2.3).
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}
