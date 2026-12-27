//! What Subsonic and the servers that follow it understand: <https://opensubsonic.netlify.app/>.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use md5::{Digest as _, Md5};
use serde_json::Value;
use sung_model::{
    Album, AlbumRef, Artist, ArtistRef, Collection, CollectionId, CollectionKind, More, PageBody,
    Playlist, SearchFilter, SearchResults, Secret, ServerFolder, Shelf, Source, Track, TrackId,
    View,
};
use sung_net::{Cancel, Client, Limits, Method, Question};

use crate::connection::{Row, escaped, millis};
use crate::ids::{Ids, chance, hex, shared};
use crate::rows::{
    MOST, PAGE, after, list, lyrics, number, of_playlists, of_tracks, on_discs, search, songs,
    start, text,
};
use crate::{Account, Answer, KeptQueue, Key, Place, Report, Trouble};

/// The version of the interface that has all that is asked here.
const VERSION: &str = "1.16.1";
/// The most an answer may hold.
const LARGEST: u64 = 16 << 20;
const TIME: Duration = Duration::from_secs(30);
/// The most letters in an address, which servers cut off somewhere above 8,000.
const ADDRESS: usize = 7_500;
/// The most in the body of a request, for a server that takes one.
const BODY: usize = 2 << 20;

type Params<'a> = Vec<(&'a str, String)>;

pub(crate) struct Subsonic {
    client: Client,
    address: Arc<str>,
    user: Arc<str>,
    password: Secret,
    ids: Ids,
    name: Arc<str>,
    /// It knows words with times.
    has_lyrics: bool,
    /// It reads what is asked from the body, where there is room for a long playlist.
    takes_forms: bool,
}

impl Subsonic {
    pub(crate) fn open(
        client: Client,
        account: &Account,
        cancel: &Cancel,
    ) -> Result<Self, Trouble> {
        let Key::Password(password) = &account.key else {
            return Err(Trouble::Refused);
        };
        let mut api = Self {
            client,
            address: Arc::clone(&account.address),
            user: Arc::clone(&account.user),
            password: password.clone(),
            ids: Ids::new(Source::Subsonic, &account.address, &account.user),
            name: "Subsonic".into(),
            has_lyrics: false,
            takes_forms: false,
        };
        let hello = api.call("ping", &[], cancel)?;
        // Servers other than the first say what they are.
        if let Some(kind) = text(&hello, "type") {
            let mut letters = kind.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            let mut name: String = first.chain(letters).collect();
            if let Some(version) = text(&hello, "serverVersion") {
                // "0.58.0 (a1b2c3)"
                let version = version.split(' ').next().unwrap_or_default();
                name = format!("{name} {version}");
            }
            api.name = name.into();
        }
        match api.call("getOpenSubsonicExtensions", &[], cancel) {
            Ok(said) => {
                let all = list(&said, "openSubsonicExtensions").iter();
                for extension in all.filter_map(|one| text(one, "name")) {
                    api.has_lyrics |= &*extension == "songLyrics";
                    api.takes_forms |= &*extension == "formPost";
                }
            }
            Err(trouble @ (Trouble::Cancelled | Trouble::Absent)) => return Err(trouble),
            // It has none.
            Err(_) => {}
        }
        Ok(api)
    }

    pub(crate) fn ids(&self) -> &Ids {
        &self.ids
    }

    pub(crate) fn name(&self) -> Arc<str> {
        Arc::clone(&self.name)
    }

    /// Everything that is asked, with what lets us in: a hash of the password that is another one
    /// each time.
    fn form(&self, params: &[(&str, String)]) -> String {
        let salt = chance();
        let token = Md5::digest(format!("{}{salt}", self.password.reveal()).as_bytes());
        let own = [
            ("u", self.user.to_string()),
            ("t", hex(&token)),
            ("s", salt),
            ("v", VERSION.to_owned()),
            ("c", "Sung".to_owned()),
            ("f", "json".to_owned()),
        ];
        let mut form = String::new();
        for (name, value) in own.iter().chain(params) {
            if !form.is_empty() {
                form.push('&');
            }
            form.push_str(name);
            form.push('=');
            form.push_str(&escaped(value));
        }
        form
    }

    fn call(
        &self,
        what: &str,
        params: &[(&str, String)],
        cancel: &Cancel,
    ) -> Result<Value, Trouble> {
        let form = self.form(params);
        let most = if self.takes_forms { BODY } else { ADDRESS };
        if form.len() > most {
            return Err(Trouble::TooLarge);
        }
        let url = format!("{}/rest/{what}.view", self.address);
        let limits = Limits {
            bytes: LARGEST,
            time: TIME,
        };
        let answer = if self.takes_forms {
            let question = Question {
                url: &url,
                headers: &[("Content-Type", "application/x-www-form-urlencoded")],
                method: Method::Post(form.as_bytes()),
            };
            self.client.ask(&question, limits, cancel)
        } else {
            let question = Question {
                url: &format!("{url}?{form}"),
                headers: &[],
                method: Method::Get,
            };
            self.client.ask(&question, limits, cancel)
        };
        let answer = answer.map_err(|error| Trouble::of(&error))?;
        let mut said: Value = serde_json::from_slice(&answer).map_err(|_| Trouble::Stranger)?;
        let said = said
            .get_mut("subsonic-response")
            .map(Value::take)
            .ok_or(Trouble::Stranger)?;
        if said.get("status").and_then(Value::as_str) == Some("ok") {
            return Ok(said);
        }
        let error = said.get("error").unwrap_or(&Value::Null);
        Err(match number(error, "code") {
            Some(20 | 30) => Trouble::Version,
            Some(40 | 44) => Trouble::Refused,
            Some(41 | 42) => Trouble::NoPassword,
            Some(50) => Trouble::Forbidden,
            Some(60) => Trouble::Licence,
            Some(70) => Trouble::Gone,
            Some(_) => Trouble::Broken,
            None => Trouble::Stranger,
        })
    }

    fn do_it(&self, what: &str, params: &[(&str, String)], cancel: &Cancel) -> Result<(), Trouble> {
        self.call(what, params, cancel).map(drop)
    }

    // Rows.

    fn track(&self, row: &Value) -> Option<Arc<Track>> {
        let remote = text(row, "id")?;
        if row.get("isDir").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let group = |kind, id: &str| self.ids.group(kind, id).id;
        // Servers that know several artists of a song name each with an id.
        let mut artists: Vec<ArtistRef> = list(row, "artists")
            .iter()
            .filter_map(|artist| {
                Some(ArtistRef {
                    name: text(artist, "name")?,
                    id: text(artist, "id").map(|id| group(CollectionKind::Artist, &id)),
                })
            })
            .collect();
        if artists.is_empty() {
            artists.extend(text(row, "artist").map(|name| ArtistRef {
                name,
                id: text(row, "artistId").map(|id| group(CollectionKind::Artist, &id)),
            }));
        }
        Some(Arc::new(Track {
            id: self.ids.song(&remote),
            source: Source::Subsonic,
            title: text(row, "title").or_else(|| text(row, "name"))?,
            artists,
            album: text(row, "album").map(|title| AlbumRef {
                title,
                id: text(row, "albumId").map(|id| group(CollectionKind::Album, &id)),
            }),
            duration: number(row, "duration")
                .and_then(|seconds| Track::length(Duration::from_secs(seconds))),
            art: self.art(row),
            explicit: text(row, "explicitStatus").as_deref() == Some("explicit"),
            remote,
        }))
    }

    fn art(&self, row: &Value) -> Option<sung_model::Art> {
        self.ids.art(&text(row, "coverArt")?)
    }

    fn tracks(&self, rows: &[Value]) -> Vec<Arc<Track>> {
        rows.iter().filter_map(|row| self.track(row)).collect()
    }

    fn collection(&self, row: &Value, kind: CollectionKind) -> Option<Collection> {
        let detail = match kind {
            CollectionKind::Album => text(row, "artist").unwrap_or_default(),
            CollectionKind::Artist => match number(row, "albumCount") {
                None => shared(""),
                Some(1) => shared("1 album"),
                Some(albums) => format!("{albums} albums").into(),
            },
            _ => songs(number(row, "songCount")),
        };
        Some(Collection {
            id: self.ids.group(kind, &text(row, "id")?),
            title: text(row, "name").or_else(|| text(row, "title"))?,
            detail,
            art: self.art(row),
        })
    }

    fn collections(&self, rows: &[Value], kind: CollectionKind) -> Vec<Collection> {
        let rows = rows.iter();
        rows.filter_map(|row| self.collection(row, kind)).collect()
    }

    /// Whether the person may change a playlist: it is their own.
    fn is_own(&self, row: &Value) -> bool {
        text(row, "owner").is_some_and(|owner| owner.eq_ignore_ascii_case(&self.user))
            && row.get("readonly").and_then(Value::as_bool) != Some(true)
    }

    // Pages.

    pub(crate) fn folders(&self, cancel: &Cancel) -> Result<Vec<ServerFolder>, Trouble> {
        let said = self.call("getMusicFolders", &[], cancel)?;
        let folders = list(within(&said, "musicFolders"), "musicFolder").iter();
        let folder = |row| {
            let id = text(row, "id")?;
            let name = text(row, "name").unwrap_or_else(|| Arc::clone(&id));
            Some(ServerFolder { id, name })
        };
        Ok(folders.filter_map(folder).collect())
    }

    pub(crate) fn playlists(&self, cancel: &Cancel) -> Result<Vec<Collection>, Trouble> {
        let said = self.call("getPlaylists", &[], cancel)?;
        let rows = list(within(&said, "playlists"), "playlist").iter();
        let own = rows.filter(|row| self.is_own(row));
        let kind = CollectionKind::OnlinePlaylist;
        Ok(own.filter_map(|row| self.collection(row, kind)).collect())
    }

    pub(crate) fn liked(&self, cancel: &Cancel) -> Result<HashSet<TrackId>, Trouble> {
        let said = self.call("getStarred2", &[], cancel)?;
        let rows = list(within(&said, "starred2"), "song").iter();
        let ids = rows.filter_map(|row| text(row, "id"));
        Ok(ids.map(|id| self.ids.song(&id)).collect())
    }

    pub(crate) fn browse(
        &self,
        view: View,
        next: Option<&str>,
        folder: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Answer, Trouble> {
        let from = start(next);
        let mut params = in_folder(folder);
        match view {
            View::Albums => {
                params.push(("type", "newest".to_owned()));
                params.push(("size", PAGE.to_string()));
                params.push(("offset", from.to_string()));
                let said = self.call("getAlbumList2", &params, cancel)?;
                let rows = list(within(&said, "albumList2"), "album");
                let found = SearchResults {
                    albums: self.collections(rows, CollectionKind::Album).into(),
                    ..SearchResults::default()
                };
                Ok(search(found, after(from, rows.len(), rows.len() >= PAGE)))
            }
            View::Artists => {
                let said = self.call("getArtists", &params, cancel)?;
                // By their first letters.
                let letters = list(within(&said, "artists"), "index").iter();
                let rows = letters.flat_map(|letter| list(letter, "artist"));
                let kind = CollectionKind::Artist;
                let artists = rows.filter_map(|row| self.collection(row, kind));
                let found = SearchResults {
                    artists: artists.collect(),
                    ..SearchResults::default()
                };
                Ok(search(found, None))
            }
            View::Playlists => {
                let said = self.call("getPlaylists", &[], cancel)?;
                let rows = list(within(&said, "playlists"), "playlist");
                let lists = self.collections(rows, CollectionKind::OnlinePlaylist);
                Ok(search(of_playlists(lists), None))
            }
            View::Discover => {
                params.push(("size", PAGE.to_string()));
                let said = self.call("getRandomSongs", &params, cancel)?;
                let rows = list(within(&said, "randomSongs"), "song");
                Ok(search(of_tracks(self.tracks(rows)), None))
            }
            View::Genres => {
                let said = self.call("getGenres", &params, cancel)?;
                let rows = list(within(&said, "genres"), "genre").iter();
                let genre = |row| {
                    let title = text(row, "value").or_else(|| text(row, "name"))?;
                    Some(Collection {
                        id: self.ids.genre(&title),
                        title,
                        detail: songs(number(row, "songCount")),
                        art: None,
                    })
                };
                Ok(search(of_playlists(rows.filter_map(genre).collect()), None))
            }
            View::Liked => {
                let said = self.call("getStarred2", &params, cancel)?;
                let rows = list(within(&said, "starred2"), "song");
                Ok(search(of_tracks(self.tracks(rows)), None))
            }
            View::Songs | View::Folders => Err(Trouble::Unable),
        }
    }

    pub(crate) fn find(
        &self,
        query: &str,
        filter: SearchFilter,
        next: Option<&str>,
        folder: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Answer, Trouble> {
        let from = start(next);
        let mut params = in_folder(folder);
        params.push(("query", query.to_owned()));
        for (name, kind, few) in [
            ("song", SearchFilter::Songs, 25),
            ("album", SearchFilter::Albums, 12),
            ("artist", SearchFilter::Artists, 12),
        ] {
            let count = match filter {
                SearchFilter::All => few,
                one if one == kind => PAGE,
                _ => 0,
            };
            let (count_name, offset) = match name {
                "song" => ("songCount", "songOffset"),
                "album" => ("albumCount", "albumOffset"),
                _ => ("artistCount", "artistOffset"),
            };
            params.push((count_name, count.to_string()));
            params.push((offset, from.to_string()));
        }
        let said = self.call("search3", &params, cancel)?;
        let said = within(&said, "searchResult3");
        let (tracks, albums) = (list(said, "song"), list(said, "album"));
        let artists = list(said, "artist");
        let found = SearchResults {
            tracks: self.tracks(tracks).into(),
            albums: self.collections(albums, CollectionKind::Album).into(),
            artists: self.collections(artists, CollectionKind::Artist).into(),
            ..SearchResults::default()
        };
        let rows = tracks.len() + albums.len() + artists.len();
        let more = filter != SearchFilter::All && rows >= PAGE;
        Ok(search(found, after(from, rows, more)))
    }

    pub(crate) fn group(
        &self,
        id: &CollectionId,
        next: Option<&str>,
        folder: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Answer, Trouble> {
        if let Some(genre) = self.ids.of_genre(id) {
            return self.genre(id, genre, start(next), folder, cancel);
        }
        let remote = [("id", self.ids.of_group(id)?.to_owned())];
        let body = match id.kind {
            CollectionKind::Album => {
                let said = self.call("getAlbum", &remote, cancel)?;
                let album = within(&said, "album");
                let kind = CollectionKind::Album;
                let summary = self.collection(album, kind).ok_or(Trouble::Gone)?;
                let artist = text(album, "artist").map(|name| ArtistRef {
                    name,
                    id: text(album, "artistId")
                        .map(|id| self.ids.group(CollectionKind::Artist, &id).id),
                });
                let (tracks, discs) =
                    on_discs(list(album, "song"), "discNumber", |row| self.track(row));
                PageBody::Album(Album {
                    summary,
                    artists: artist.into_iter().collect(),
                    year: number(album, "year").map(|year| year.to_string().into()),
                    tracks,
                    discs,
                    extra: Arc::default(),
                })
            }
            CollectionKind::Artist => {
                let said = self.call("getArtist", &remote, cancel)?;
                let artist = within(&said, "artist");
                let kind = CollectionKind::Artist;
                let summary = self.collection(artist, kind).ok_or(Trouble::Gone)?;
                let albums = self.collections(list(artist, "album"), CollectionKind::Album);
                PageBody::Artist(Artist {
                    summary,
                    popular: Arc::default(),
                    shelves: shelf(albums),
                    extra: Arc::default(),
                })
            }
            _ => {
                let said = self.call("getPlaylist", &remote, cancel)?;
                let playlist = within(&said, "playlist");
                let kind = CollectionKind::OnlinePlaylist;
                PageBody::Playlist(Playlist {
                    summary: self.collection(playlist, kind).ok_or(Trouble::Gone)?,
                    editable: self.is_own(playlist),
                    more: More::End,
                    tracks: self.tracks(first(list(playlist, "entry"))).into(),
                    show: None,
                })
            }
        };
        Ok(Answer { body, next: None })
    }

    fn genre(
        &self,
        id: &CollectionId,
        genre: &str,
        from: usize,
        folder: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Answer, Trouble> {
        let mut params = in_folder(folder);
        params.push(("genre", genre.to_owned()));
        params.push(("count", PAGE.to_string()));
        params.push(("offset", from.to_string()));
        let said = self.call("getSongsByGenre", &params, cancel)?;
        let rows = list(within(&said, "songsByGenre"), "song");
        let next = after(from, rows.len(), rows.len() >= PAGE);
        Ok(Answer {
            body: PageBody::Playlist(genre_page(id, genre, self.tracks(rows), next.is_some())),
            next,
        })
    }

    // Changes.

    pub(crate) fn like(&self, song: &str, liked: bool, cancel: &Cancel) -> Result<(), Trouble> {
        let what = if liked { "star" } else { "unstar" };
        self.do_it(what, &[("id", song.to_owned())], cancel)
    }

    pub(crate) fn rate(&self, song: &str, rating: u8, cancel: &Cancel) -> Result<(), Trouble> {
        let params = vec![("id", song.to_owned()), ("rating", rating.to_string())];
        self.do_it("setRating", &params, cancel)
    }

    pub(crate) fn rating(&self, song: &str, cancel: &Cancel) -> Result<Option<u8>, Trouble> {
        let said = self.call("getSong", &[("id", song.to_owned())], cancel)?;
        let rating = number(within(&said, "song"), "userRating").unwrap_or(0);
        Ok(Some(u8::try_from(rating).unwrap_or(5).min(5)))
    }

    pub(crate) fn create(
        &self,
        title: &str,
        songs: &[&str],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let mut params = vec![("name", title.to_owned())];
        params.extend(songs.iter().map(|song| ("songId", (*song).to_owned())));
        self.do_it("createPlaylist", &params, cancel)
    }

    pub(crate) fn rows(&self, list_id: &str, cancel: &Cancel) -> Result<Vec<Row>, Trouble> {
        let said = self.call("getPlaylist", &[("id", list_id.to_owned())], cancel)?;
        let rows = list(within(&said, "playlist"), "entry").iter();
        let row = |row| {
            let remote = text(row, "id")?;
            Some(Row {
                id: self.ids.song(&remote),
                remote,
                entry: None,
            })
        };
        // They are changed by their places. One that is left out would move all behind it.
        let rows: Option<Vec<Row>> = rows.map(row).collect();
        rows.ok_or(Trouble::Stranger)
    }

    pub(crate) fn rename(&self, list: &str, title: &str, cancel: &Cancel) -> Result<(), Trouble> {
        let params = vec![("playlistId", list.to_owned()), ("name", title.to_owned())];
        self.do_it("updatePlaylist", &params, cancel)
    }

    pub(crate) fn delete(&self, list: &str, cancel: &Cancel) -> Result<(), Trouble> {
        self.do_it("deletePlaylist", &[("id", list.to_owned())], cancel)
    }

    pub(crate) fn add(&self, list: &str, songs: &[&str], cancel: &Cancel) -> Result<(), Trouble> {
        let mut params = vec![("playlistId", list.to_owned())];
        params.extend(songs.iter().map(|song| ("songIdToAdd", (*song).to_owned())));
        self.do_it("updatePlaylist", &params, cancel)
    }

    pub(crate) fn remove(
        &self,
        list: &str,
        rows: &[(usize, &Row)],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let mut params = vec![("playlistId", list.to_owned())];
        // The last first: some servers take them out one after the other, and the places of those
        // behind one that is gone are others then.
        let rows = rows.iter().rev();
        params.extend(rows.map(|(at, _)| ("songIndexToRemove", at.to_string())));
        self.do_it("updatePlaylist", &params, cancel)
    }

    /// Puts these songs into a playlist in place of what is in it.
    pub(crate) fn arrange(
        &self,
        list: &str,
        songs: &[&str],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let mut params = vec![("playlistId", list.to_owned())];
        params.extend(songs.iter().map(|song| ("songId", (*song).to_owned())));
        self.do_it("createPlaylist", &params, cancel)
    }

    // Files.

    fn place(&self, what: &str, params: &[(&str, String)]) -> Place {
        Place {
            url: format!("{}/rest/{what}.view?{}", self.address, self.form(params)),
            headers: Vec::new(),
        }
    }

    pub(crate) fn sound(&self, song: &str, rate: Option<u32>) -> Place {
        let mut params = vec![("id", song.to_owned())];
        match rate {
            Some(rate) => {
                params.push(("format", "mp3".to_owned()));
                params.push(("maxBitRate", rate.to_string()));
            }
            None => params.push(("format", "raw".to_owned())),
        }
        self.place("stream", &params)
    }

    pub(crate) fn cover(&self, id: &str, width: u32) -> Place {
        let params = [("id", id.to_owned()), ("size", width.to_string())];
        self.place("getCoverArt", &params)
    }

    pub(crate) fn lyrics(
        &self,
        song: &str,
        track: &Track,
        cancel: &Cancel,
    ) -> Result<Option<String>, Trouble> {
        if self.has_lyrics {
            let said = self.call("getLyricsBySongId", &[("id", song.to_owned())], cancel)?;
            let all = list(within(&said, "lyricsList"), "structuredLyrics");
            let is_timed = |one: &&Value| one.get("synced").and_then(Value::as_bool) == Some(true);
            if let Some(chosen) = all.iter().find(is_timed).or_else(|| all.first()) {
                let timed = is_timed(&chosen);
                let offset = chosen.get("offset").and_then(Value::as_i64).unwrap_or(0);
                let lines = list(chosen, "line").iter().map(|line| {
                    let at = line.get("start").and_then(Value::as_i64).unwrap_or(0);
                    let words = line.get("value").and_then(Value::as_str);
                    let words = words.unwrap_or_default().to_owned();
                    // What is above zero lets the words come sooner.
                    (timed.then(|| at.saturating_sub(offset)), words)
                });
                return Ok(lyrics(lines));
            }
        }
        // By their names, which is all the first servers could do.
        let artist = track.artists.first().map(|artist| artist.name.to_string());
        let params = vec![
            ("artist", artist.unwrap_or_default()),
            ("title", track.title.to_string()),
        ];
        let said = self.call("getLyrics", &params, cancel)?;
        let words = text(within(&said, "lyrics"), "value");
        Ok(words.map(|words| words.to_string()))
    }

    // The queue.

    pub(crate) fn send_queue(
        &self,
        songs: &[&str],
        current: Option<&str>,
        at: Duration,
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let mut params: Params<'_> = Vec::with_capacity(songs.len() + 2);
        params.extend(songs.iter().map(|song| ("id", (*song).to_owned())));
        if let Some(current) = current.or_else(|| songs.first().copied()) {
            params.push(("current", current.to_owned()));
            params.push(("position", at.as_millis().to_string()));
        }
        self.do_it("savePlayQueue", &params, cancel)
    }

    pub(crate) fn take_queue(&self, cancel: &Cancel) -> Result<Option<KeptQueue>, Trouble> {
        let said = self.call("getPlayQueue", &[], cancel)?;
        let queue = within(&said, "playQueue");
        let tracks = self.tracks(first(list(queue, "entry")));
        if tracks.is_empty() {
            return Ok(None);
        }
        let current = text(queue, "current");
        let current = current.and_then(|id| tracks.iter().position(|track| track.remote == id));
        // The place is in that song and in no other.
        let at = current.and_then(|_| number(queue, "position"));
        Ok(Some(KeptQueue {
            tracks,
            current: current.unwrap_or(0),
            at: at.map_or_default(|at| Duration::from_millis(at).min(Track::LONGEST)),
        }))
    }

    pub(crate) fn report(&self, report: &Report, cancel: &Cancel) -> Result<(), Trouble> {
        let (track, when, is_heard) = match report {
            Report::Started(track) => (track, None, "false"),
            Report::Heard(track, when) => (track, Some(*when), "true"),
            Report::At { .. } | Report::Stopped { .. } => return Ok(()),
        };
        let mut params = vec![
            ("id", self.ids.of_song(track)?.to_owned()),
            ("submission", is_heard.to_owned()),
        ];
        params.extend(when.map(|when| ("time", millis(when).to_string())));
        self.do_it("scrobble", &params, cancel)
    }
}

/// What stands under a name, or nothing.
fn within<'a>(from: &'a Value, name: &str) -> &'a Value {
    from.get(name).unwrap_or(&Value::Null)
}

/// The rows that are read of a long list.
fn first(rows: &[Value]) -> &[Value] {
    rows.get(..MOST).unwrap_or(rows)
}

fn in_folder(folder: Option<&str>) -> Params<'static> {
    let folder = folder.map(|folder| ("musicFolderId", folder.to_owned()));
    folder.into_iter().collect()
}

pub(crate) fn shelf(albums: Vec<Collection>) -> Arc<[Shelf]> {
    let shelf = (!albums.is_empty()).then(|| Shelf {
        title: "Albums".into(),
        items: albums.into(),
    });
    shelf.into_iter().collect()
}

/// The songs of a genre, which nobody can change.
pub(crate) fn genre_page(
    id: &CollectionId,
    title: &str,
    tracks: Vec<Arc<Track>>,
    more: bool,
) -> Playlist {
    Playlist {
        summary: Collection {
            id: id.clone(),
            title: title.into(),
            detail: "".into(),
            art: tracks.iter().find_map(|track| track.art.clone()),
        },
        editable: false,
        more: if more { More::There } else { More::End },
        tracks: tracks.into(),
        show: None,
    }
}
