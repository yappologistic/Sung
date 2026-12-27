//! The open pages of Apple Music: the search of its shop, and what the page of an album shows.
//!
//! The search is described at <https://performance-partners.apple.com/search-api>. The film of an
//! album is only on its page, in the data that the page brings along for itself.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::Value;
use sung_model::{Art, Track};
use sung_net::{Cancel, Client, Download, Error, Limits};

use crate::{names, stream};

const TIME: Duration = Duration::from_secs(8);
/// The most bytes of an answer or a page, and of a playlist.
const PAGE: u64 = 2 << 20;
const PLAYLIST: u64 = 256 << 10;
/// How far the length of a recording may be off. The sources round, and cut silence differently.
const TOLERANCE: Duration = Duration::from_secs(5);
/// How long to stay away when the shop says "too many requests" without saying for how long, and
/// the longest it is believed.
const PAUSE: Duration = Duration::from_mins(10);
const LONGEST_PAUSE: Duration = Duration::from_hours(1);
/// The most albums that are looked at for one song, and streams for one film.
const ALBUMS: usize = 3;
const STREAMS: usize = 4;
/// The most songs of an answer that are looked at. An album lists its songs after itself.
const ITEMS: usize = 201;

/// Where the shop is, without a slash at the end. Nothing is fetched from anywhere else.
#[derive(Clone, Debug)]
pub struct Places {
    /// The search.
    pub search: String,
    /// The pages of the albums.
    pub pages: String,
    /// The films.
    pub films: String,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            search: "https://itunes.apple.com".into(),
            pages: "https://music.apple.com".into(),
            films: "https://mvod.itunes.apple.com".into(),
        }
    }
}

/// What is known of a song that is looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Song {
    /// Its title.
    pub title: String,
    /// All of its artists in one line.
    pub artist: String,
    /// Its album.
    pub album: Option<String>,
    /// Its length.
    pub length: Option<Duration>,
}

impl Song {
    /// The song of a track. `None` if it says too little to be found.
    pub fn of(track: &Track) -> Option<Self> {
        let line = track.artist_line();
        let artist = names::artist(&line);
        let song = Self {
            title: track.title.to_string(),
            artist: artist.to_owned(),
            album: track.album.as_ref().map(|album| album.title.to_string()),
            length: track.duration,
        };
        let is_known = !names::plain(artist).is_empty() && !names::title(&song.title).is_empty();
        is_known.then_some(song)
    }

    /// Whether a video says that it is this song by this artist. It may name the artist in front of
    /// the title too, and several of them where the song has only the first.
    pub fn is_shown_by(&self, video: &Track) -> bool {
        let (artist, wanted) = (names::plain(&self.artist), names::title(&self.title));
        let by = names::plain(names::artist(&video.artist_line()));
        let title = names::title(&video.title);
        let bare = title.strip_prefix(&*artist).map(str::trim_start);
        let is_theirs = by == artist || {
            let first = video.artists.first();
            first.is_some_and(|first| names::plain(&first.name) == artist)
        };
        !artist.is_empty()
            && !wanted.is_empty()
            && is_theirs
            && (title == wanted || bare == Some(&*wanted))
    }
}

/// An album in the shop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    /// Its number there.
    pub id: u64,
    title: String,
    /// The artist of the album, who may be another than that of the song.
    artist: String,
    /// Its cover.
    pub art: Option<Art>,
}

/// Asks the shop. Clones share when it wants to be left alone.
#[derive(Debug)]
pub struct Shop {
    client: Client,
    places: Places,
    /// Set after it asked to be left alone.
    quiet_until: Mutex<Option<Instant>>,
}

/// A song in an answer of the search.
struct Item {
    title: String,
    artist: String,
    length: Option<Duration>,
    album: Album,
}

impl Item {
    fn read(value: &Value) -> Option<Self> {
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        let artist = text("artistName")?.to_owned();
        let art = text("artworkUrl100").filter(|art| is_cover(art));
        Some(Self {
            title: text("trackName")?.to_owned(),
            length: value
                .get("trackTimeMillis")
                .and_then(Value::as_u64)
                .map(Duration::from_millis),
            album: Album {
                id: value.get("collectionId")?.as_u64()?,
                title: text("collectionName")?.to_owned(),
                artist: text("collectionArtistName").unwrap_or(&artist).to_owned(),
                art: art.map(|art| Art(art.into())),
            },
            artist,
        })
    }

    /// Whether it is the recording that is looked for, on whatever album.
    fn is(&self, song: &Song) -> bool {
        let near = match (song.length, self.length) {
            (Some(one), Some(other)) => one.abs_diff(other) <= TOLERANCE,
            (Some(_), None) => false,
            (None, _) => true,
        };
        near && names::plain(&self.artist) == names::plain(&song.artist)
            && names::title(&self.title) == names::title(&song.title)
    }

    fn is_on(&self, album: &str) -> bool {
        names::plain(&self.album.title) == names::plain(album)
    }
}

/// Whether it is a cover on Apple's own picture servers, in a form that can be asked for in
/// another size.
fn is_cover(url: &str) -> bool {
    let host = url
        .strip_prefix("https://is")
        .and_then(|rest| rest.split('/').next());
    let is_theirs = host.is_some_and(|host| {
        let number = host.strip_suffix("-ssl.mzstatic.com").unwrap_or_default();
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    });
    is_theirs && url.contains("/image/thumb/") && !url.contains(['?', '#', '@'])
}

/// The albums of some songs, each once.
fn albums<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<Album> {
    let mut found: Vec<Album> = Vec::new();
    for item in items {
        if !found.iter().any(|album| album.id == item.album.id) && found.len() < ALBUMS {
            found.push(item.album.clone());
        }
    }
    found
}

impl Shop {
    /// One that asks through `client`.
    pub fn new(client: Client, places: Places) -> Self {
        Self {
            client,
            places,
            quiet_until: Mutex::new(None),
        }
    }

    /// The albums a song is on, best first and three at most. None when it is not clear which one
    /// is meant: a wrong cover is worse than none. Blocks on the network.
    pub fn albums(&self, song: &Song, cancel: &Cancel) -> Result<Vec<Album>, Error> {
        let words = format!("{} {}", song.artist, names::title(&song.title));
        let items = self.songs(
            &format!(
                "search?term={}&media=music&entity=song&limit=40&country=us",
                encode(&words)
            ),
            cancel,
        )?;
        let known = song.album.as_deref();
        if let Some(album) = known {
            let exact = items
                .iter()
                .filter(|item| item.is(song) && item.is_on(album));
            let exact = albums(exact);
            if !exact.is_empty() {
                return Ok(exact);
            }
            let single = album.trim_end().strip_suffix("- Single").unwrap_or(album);
            if names::plain(single) != names::title(&song.title) {
                return self.on_album(song, album, &items, cancel);
            }
        }
        self.original(song, &items, cancel)
    }

    /// Looks for the song in the list of its album. A search for a song may only find others.
    fn on_album(
        &self,
        song: &Song,
        album: &str,
        items: &[Item],
        cancel: &Cancel,
    ) -> Result<Vec<Album>, Error> {
        let artist = names::plain(&song.artist);
        let title = names::plain(album);
        let found = items.iter().filter(|item| {
            names::plain(&item.artist) == artist && names::plain(&item.album.title) == title
        });
        let mut ids: Vec<u64> = albums(found).iter().map(|album| album.id).collect();
        if ids.is_empty() {
            let words = encode(&format!("{} {album}", song.artist));
            let question =
                format!("search?term={words}&media=music&entity=album&limit=20&country=us");
            for value in self.ask(&question, cancel)? {
                let is = |name: &str, plain: &str| {
                    let text = value.get(name).and_then(Value::as_str);
                    text.is_some_and(|text| names::plain(text) == plain)
                };
                if is("artistName", &artist) && is("collectionName", &title) {
                    ids.extend(value.get("collectionId").and_then(Value::as_u64));
                }
            }
        }
        ids.truncate(2);
        for id in ids {
            let question = format!("lookup?id={id}&entity=song&limit=200&country=us");
            let songs = self.songs(&question, cancel)?;
            let found = albums(
                songs
                    .iter()
                    .filter(|item| item.is(song) && item.is_on(album)),
            );
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Ok(Vec::new())
    }

    /// The album a song first came out on. Collections and later editions have it too, and the
    /// order of a search says nothing about which was first.
    fn original(&self, song: &Song, items: &[Item], cancel: &Cancel) -> Result<Vec<Album>, Error> {
        // Without a length there is nothing to tell recordings apart by.
        let found: Vec<&Item> = items
            .iter()
            .filter(|item| song.length.is_some() && item.is(song))
            .collect();
        let mut ids: Vec<u64> = Vec::new();
        for item in &found {
            if !ids.contains(&item.album.id) && ids.len() < 8 {
                ids.push(item.album.id);
            }
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
        let question = format!("lookup?id={}&entity=album&country=us", ids.join(","));
        let mut dated: Vec<(String, String, Album)> = Vec::new();
        for value in self.ask(&question, cancel)? {
            let text = |name: &str| value.get(name).and_then(Value::as_str);
            let id = value.get("collectionId").and_then(Value::as_u64);
            let item = found.iter().find(|item| Some(item.album.id) == id);
            let (Some(item), Some(title), Some(artist)) =
                (item, text("collectionName"), text("artistName"))
            else {
                continue;
            };
            let is_same = names::plain(artist) == names::plain(&song.artist) && item.is_on(title);
            // A single has the picture of the song, if any. The album is what is meant.
            let songs = value.get("trackCount").and_then(Value::as_u64);
            let day = text("releaseDate").and_then(|date| date.get(..10));
            if let Some(day) = day.filter(|day| is_day(day))
                && is_same
                && songs.is_some_and(|songs| songs >= 2)
            {
                dated.push((day.to_owned(), names::album(title), item.album.clone()));
            }
        }
        let Some(first) = dated.iter().map(|(day, ..)| day.clone()).min() else {
            return Ok(Vec::new());
        };
        dated.retain(|(day, ..)| *day == first);
        let is_one = dated.windows(2).all(|two| match two {
            [(_, one, _), (_, other, _)] => one == other,
            _ => true,
        });
        if !is_one {
            return Ok(Vec::new());
        }
        // The plain edition before the others.
        dated.sort_by_key(|(_, name, album)| names::plain(&album.title) != *name);
        dated.truncate(ALBUMS);
        Ok(dated.into_iter().map(|(.., album)| album).collect())
    }

    /// Where the film of an album is: one square MP4 without sound. `None` if it has none. Blocks
    /// on the network.
    pub fn film(&self, album: &Album, cancel: &Cancel) -> Result<Option<String>, Error> {
        let url = format!("{}/us/album/{}", self.places.pages, album.id);
        let page = self.fetch(&url, PAGE, cancel)?;
        let page = String::from_utf8_lossy(&page);
        let Some(master) = film_on(&page, album).filter(|url| self.is_theirs(url)) else {
            return Ok(None);
        };
        let list = self.fetch(&master, PLAYLIST, cancel)?;
        let streams = stream::choices(&String::from_utf8_lossy(&list), &master);
        for url in streams.iter().take(STREAMS) {
            if !self.is_theirs(url) {
                continue;
            }
            let list = self.fetch(url, PLAYLIST, cancel)?;
            let file = stream::file(&String::from_utf8_lossy(&list), url);
            if let Some(file) = file.filter(|file| self.is_theirs(file)) {
                return Ok(Some(file));
            }
        }
        Ok(None)
    }

    /// Fetches a film into a new file. Blocks on the network.
    pub fn download(
        &self,
        url: &str,
        path: &std::path::Path,
        cancel: &Cancel,
    ) -> Result<(), Error> {
        let what = Download {
            url,
            headers: &[],
            max_bytes: stream::LARGEST,
        };
        self.client.download(&what, path, cancel, |_| {})?;
        Ok(())
    }

    /// Whether an address that somebody wrote is at the place for films.
    fn is_theirs(&self, url: &str) -> bool {
        let rest = url.strip_prefix(&*self.places.films);
        rest.is_some_and(|rest| rest.starts_with('/'))
    }

    fn songs(&self, question: &str, cancel: &Cancel) -> Result<Vec<Item>, Error> {
        let found = self.ask(question, cancel)?;
        Ok(found.iter().filter_map(Item::read).collect())
    }

    fn ask(&self, question: &str, cancel: &Cancel) -> Result<Vec<Value>, Error> {
        let url = format!("{}/{question}", self.places.search);
        let answer = self.fetch(&url, PAGE, cancel)?;
        let answer: Value = serde_json::from_slice(&answer).unwrap_or_default();
        let found = answer.get("results").and_then(Value::as_array);
        let found = found.into_iter().flatten().take(ITEMS);
        Ok(found.cloned().collect())
    }

    /// Fetches something small. A page that is not there is empty.
    fn fetch(&self, url: &str, bytes: u64, cancel: &Cancel) -> Result<Vec<u8>, Error> {
        let quiet = *self.quiet_until.lock();
        let left = quiet.map(|until| until.saturating_duration_since(Instant::now()));
        if let Some(left) = left.filter(|left| !left.is_zero()) {
            return Err(Error::Status {
                code: 429,
                retry_after: Some(left),
            });
        }
        let limits = Limits { bytes, time: TIME };
        match self.client.get(url, limits, cancel) {
            Err(Error::Status {
                code: 404 | 410, ..
            }) => Ok(Vec::new()),
            Err(error) => {
                if let Error::Status {
                    code: 403 | 429,
                    retry_after,
                } = &error
                {
                    let pause = retry_after.unwrap_or(PAUSE).min(LONGEST_PAUSE);
                    *self.quiet_until.lock() = Instant::now().checked_add(pause);
                }
                Err(error)
            }
            answer => answer,
        }
    }
}

/// The address of the square film on the page of an album.
fn film_on(page: &str, album: &Album) -> Option<String> {
    let (_, rest) = page.split_once("id=\"serialized-server-data\"")?;
    let (_, rest) = rest.split_once('>')?;
    let (data, _) = rest.split_once("</script>")?;
    let data: Value = serde_json::from_str(data).ok()?;
    let list = |value: Option<&Value>| {
        let list = value.and_then(Value::as_array);
        list.cloned().unwrap_or_default()
    };
    let wanted = format!("album-detail-header - {}", album.id);
    for part in list(data.get("data")).iter().take(4) {
        for section in list(part.pointer("/data/sections")).iter().take(12) {
            for item in list(section.get("items")).iter().take(20) {
                let is = |value: Option<&Value>, name: &str| {
                    let text = value.and_then(Value::as_str);
                    text.is_some_and(|text| names::plain(text) == names::plain(name))
                };
                let artists = list(item.get("subtitleLinks"));
                let is_it = item.get("id").and_then(Value::as_str) == Some(&wanted)
                    && is(item.get("title"), &album.title)
                    && matches!(&*artists, [one] if is(one.get("title"), &album.artist));
                if is_it {
                    let film = "/videoArtwork/dictionary/motionDetailSquare/video";
                    return Some(item.pointer(film)?.as_str()?.to_owned());
                }
            }
        }
    }
    None
}

/// Whether a text is a day written as 2020-03-20, so that the order of the texts is that of the
/// days.
fn is_day(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_covers_on_their_own_servers_are_taken() {
        let good = "https://is1-ssl.mzstatic.com/image/thumb/Music/a/b.jpg/100x100bb.jpg";
        assert!(is_cover(good));
        for (from, to) in [
            ("https", "http"),
            ("is1", "isx"),
            ("is1", "is"),
            (".com/", ".com.other.test/"),
            ("image/thumb", "image"),
            ("100x100bb.jpg", "a?b"),
        ] {
            assert!(!is_cover(&good.replacen(from, to, 1)), "{from} {to}");
        }
    }
}
