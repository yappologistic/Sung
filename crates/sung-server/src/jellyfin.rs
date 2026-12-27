//! What Jellyfin understands: <https://api.jellyfin.org/>.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use sung_model::{
    Album, AlbumRef, Artist, ArtistRef, Collection, CollectionId, CollectionKind, More, PageBody,
    Playlist, SearchFilter, SearchResults, Secret, ServerFolder, Source, Track, TrackId, View,
};
use sung_net::{Cancel, Client, Limits, Method, Question};

use crate::connection::{Row, escaped};
use crate::ids::{Ids, chance, joined};
use crate::rows::{
    MOST, PAGE, after, list, lyrics, number, of_playlists, of_tracks, on_discs, search, songs,
    start, text,
};
use crate::subsonic::{genre_page, shelf};
use crate::{Account, Answer, Key, Place, Report, Trouble};

/// The most an answer may hold.
const LARGEST: u64 = 16 << 20;
const TIME: Duration = Duration::from_secs(30);
/// Rows asked for at once where all of them are wanted.
const MANY: usize = 1_000;
/// Songs named in one address when a playlist is changed.
const NAMED: usize = 100;
/// The most playlists of other people it is asked about, one by one, whether they may be changed.
const FOREIGN: usize = 50;
/// It counts time in ten-millionths of a second.
const TICKS: u64 = 10_000_000;
const TICKS_IN_MILLI: i64 = 10_000;

type Params<'a> = Vec<(&'a str, String)>;

pub(crate) struct Jellyfin {
    client: Client,
    address: Arc<str>,
    /// What every request carries. It holds the key.
    header: Secret,
    person: Arc<str>,
    device: Arc<str>,
    ids: Ids,
    name: Arc<str>,
    /// Whether the sound that was asked for last is made smaller there.
    converts: AtomicBool,
}

impl Jellyfin {
    /// Gets in with the key, or with the password, which is exchanged for a key.
    pub(crate) fn open(
        client: Client,
        mut account: Account,
        cancel: &Cancel,
    ) -> Result<(Account, Self), Trouble> {
        if account.device.is_empty() {
            account.device = chance().into();
        }
        let (address, device) = (Arc::clone(&account.address), Arc::clone(&account.device));
        let mut api = Self {
            client,
            address: Arc::clone(&address),
            header: header(&device, None),
            person: "".into(),
            device: Arc::clone(&device),
            ids: Ids::new(Source::Jellyfin, &address, ""),
            name: "Jellyfin".into(),
            converts: AtomicBool::new(false),
        };
        let about = api.get("System/Info/Public", &[], cancel)?;
        let version = text(&about, "Version").ok_or(Trouble::Stranger)?;
        api.name = format!("Jellyfin {version}").into();
        let token = match &account.key {
            Key::Token { token, .. } => token.clone(),
            Key::Password(password) => {
                let who = json!({"Username": &*account.user, "Pw": password.reveal()});
                let said = api.post("Users/AuthenticateByName", &[], &who, cancel)?;
                let token = text(&said, "AccessToken").ok_or(Trouble::Stranger)?;
                let odd = |letter: char| letter.is_control() || letter == '"';
                if token.contains(odd) {
                    return Err(Trouble::Stranger);
                }
                Secret::new(&token)
            }
        };
        api.header = header(&device, Some(&token));
        let me = api.get("Users/Me", &[], cancel)?;
        let person = text(&me, "Id").ok_or(Trouble::Stranger)?;
        api.person = Arc::clone(&person);
        api.ids = Ids::new(Source::Jellyfin, &address, &person);
        account.key = Key::Token { token, person };
        Ok((account, api))
    }

    pub(crate) fn ids(&self) -> &Ids {
        &self.ids
    }

    pub(crate) fn name(&self) -> Arc<str> {
        Arc::clone(&self.name)
    }

    fn url(&self, path: &str, params: &[(&str, String)]) -> String {
        let mut url = format!("{}/{path}", self.address);
        for (at, (name, value)) in params.iter().enumerate() {
            url.push(if at == 0 { '?' } else { '&' });
            url.push_str(name);
            url.push('=');
            url.push_str(&escaped(value));
        }
        url
    }

    fn call(&self, url: &str, method: Method<'_>, cancel: &Cancel) -> Result<Value, Trouble> {
        let headers = [
            ("Authorization", self.header.reveal()),
            ("Accept", "application/json"),
            ("Content-Type", "application/json"),
        ];
        // Only what is sent has a type.
        let sends = matches!(method, Method::Post(_));
        let headers = headers.get(..if sends { 3 } else { 2 }).unwrap_or_default();
        let question = Question {
            url,
            headers,
            method,
        };
        let limits = Limits {
            bytes: LARGEST,
            time: TIME,
        };
        let answer = self.client.ask(&question, limits, cancel);
        let answer = answer.map_err(|error| Trouble::of(&error))?;
        if answer.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&answer).map_err(|_| Trouble::Stranger)
    }

    fn get(
        &self,
        path: &str,
        params: &[(&str, String)],
        cancel: &Cancel,
    ) -> Result<Value, Trouble> {
        self.call(&self.url(path, params), Method::Get, cancel)
    }

    fn post(
        &self,
        path: &str,
        params: &[(&str, String)],
        body: &Value,
        cancel: &Cancel,
    ) -> Result<Value, Trouble> {
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let method = Method::Post(body.as_bytes());
        self.call(&self.url(path, params), method, cancel)
    }

    fn remove_it(
        &self,
        path: &str,
        params: &[(&str, String)],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let url = self.url(path, params);
        self.call(&url, Method::Delete, cancel).map(drop)
    }

    // Rows.

    fn track(&self, row: &Value) -> Option<Arc<Track>> {
        let remote = text(row, "Id")?;
        let group = |kind, id: &str| self.ids.group(kind, id).id;
        let mut artists: Vec<ArtistRef> = list(row, "ArtistItems")
            .iter()
            .filter_map(|artist| {
                Some(ArtistRef {
                    name: text(artist, "Name")?,
                    id: text(artist, "Id").map(|id| group(CollectionKind::Artist, &id)),
                })
            })
            .collect();
        if artists.is_empty() {
            let names = list(row, "Artists").iter().filter_map(Value::as_str);
            artists.extend(names.map(|name| ArtistRef {
                name: name.into(),
                id: None,
            }));
        }
        if artists.is_empty() {
            let name = text(row, "AlbumArtist");
            artists.extend(name.map(|name| ArtistRef { name, id: None }));
        }
        Some(Arc::new(Track {
            id: self.ids.song(&remote),
            source: Source::Jellyfin,
            title: text(row, "Name")?,
            artists,
            album: text(row, "Album").map(|title| AlbumRef {
                title,
                id: text(row, "AlbumId").map(|id| group(CollectionKind::Album, &id)),
            }),
            duration: number(row, "RunTimeTicks")
                .and_then(|ticks| Track::length(Duration::from_millis(ticks / (TICKS / 1_000)))),
            art: self.art(row),
            explicit: false,
            remote,
        }))
    }

    /// The picture of a row, or that of its album.
    fn art(&self, row: &Value) -> Option<sung_model::Art> {
        let own = row.get("ImageTags").and_then(|tags| tags.get("Primary"));
        let id = if own.is_some() {
            text(row, "Id")
        } else {
            text(row, "AlbumPrimaryImageTag").and_then(|_| text(row, "AlbumId"))
        };
        self.ids.art(&id?)
    }

    fn tracks(&self, rows: &[Value]) -> Vec<Arc<Track>> {
        rows.iter().filter_map(|row| self.track(row)).collect()
    }

    fn collection(&self, row: &Value, kind: CollectionKind) -> Option<Collection> {
        let detail = match kind {
            CollectionKind::Album => text(row, "AlbumArtist").unwrap_or_default(),
            CollectionKind::Artist => "".into(),
            _ => songs(number(row, "ChildCount")),
        };
        Some(Collection {
            id: self.ids.group(kind, &text(row, "Id")?),
            title: text(row, "Name")?,
            detail,
            art: self.art(row),
        })
    }

    fn collections(&self, rows: &[Value], kind: CollectionKind) -> Vec<Collection> {
        let rows = rows.iter();
        rows.filter_map(|row| self.collection(row, kind)).collect()
    }

    /// What is asked in every list, with a part of the music or all of it.
    fn params(&self, folder: Option<&str>) -> Params<'static> {
        let mut params = vec![
            ("UserId", self.person.to_string()),
            ("Recursive", "true".to_owned()),
            ("Fields", "ChildCount,CanDelete".to_owned()),
        ];
        params.extend(folder.map(|folder| ("ParentId", folder.to_owned())));
        params
    }

    /// Rows from `from` on, and where the list goes on after them.
    fn part(
        &self,
        path: &str,
        mut params: Params<'_>,
        from: usize,
        count: usize,
        cancel: &Cancel,
    ) -> Result<(Vec<Value>, Option<Arc<str>>), Trouble> {
        params.push(("StartIndex", from.to_string()));
        params.push(("Limit", count.to_string()));
        let mut said = self.get(path, &params, cancel)?;
        let total = number(&said, "TotalRecordCount");
        let total = total.and_then(|total| usize::try_from(total).ok());
        let rows = match said.get_mut("Items").map(Value::take) {
            Some(Value::Array(rows)) => rows,
            _ => Vec::new(),
        };
        let have = from + rows.len();
        let more = total.map_or(rows.len() >= count, |total| have < total);
        let next = after(from, rows.len(), more);
        Ok((rows, next))
    }

    /// All rows, up to [`MOST`].
    fn all(&self, path: &str, params: &Params<'_>, cancel: &Cancel) -> Result<Vec<Value>, Trouble> {
        let mut all = Vec::new();
        loop {
            let from = all.len();
            let (rows, next) = self.part(path, params.clone(), from, MANY, cancel)?;
            all.extend(rows);
            if next.is_none() || all.len() >= MOST {
                all.truncate(MOST);
                return Ok(all);
            }
        }
    }

    // Pages.

    pub(crate) fn folders(&self, cancel: &Cancel) -> Result<Vec<ServerFolder>, Trouble> {
        let path = format!("Users/{}/Views", escaped(&self.person));
        let said = self.get(&path, &[], cancel)?;
        let is_music = |row: &&Value| text(row, "CollectionType").as_deref() == Some("music");
        let folders = list(&said, "Items").iter().filter(is_music);
        let folder = |row| {
            let id = text(row, "Id")?;
            let name = text(row, "Name").unwrap_or_else(|| Arc::clone(&id));
            Some(ServerFolder { id, name })
        };
        Ok(folders.filter_map(folder).collect())
    }

    fn all_playlists(&self, cancel: &Cancel) -> Result<Vec<Value>, Trouble> {
        let mut params = self.params(None);
        params.push(("IncludeItemTypes", "Playlist".to_owned()));
        params.push(("MediaTypes", "Audio".to_owned()));
        params.push(("SortBy", "SortName".to_owned()));
        self.all("Items", &params, cancel)
    }

    /// Whether the person may change a playlist that is not theirs.
    fn may_edit(&self, list: &str, cancel: &Cancel) -> Result<bool, Trouble> {
        let path = format!(
            "Playlists/{}/Users/{}",
            escaped(list),
            escaped(&self.person)
        );
        match self.get(&path, &[], cancel) {
            Ok(said) => Ok(said.get("CanEdit").and_then(Value::as_bool) == Some(true)),
            Err(trouble @ (Trouble::Cancelled | Trouble::Absent)) => Err(trouble),
            // Nobody shares it with them, or the server is older than sharing.
            Err(_) => Ok(false),
        }
    }

    pub(crate) fn playlists(&self, cancel: &Cancel) -> Result<Vec<Collection>, Trouble> {
        let mut own = Vec::new();
        let mut asked = 0;
        for row in self.all_playlists(cancel)? {
            let mut is_own = is_own(&row);
            if !is_own
                && asked < FOREIGN
                && let Some(id) = text(&row, "Id")
            {
                asked += 1;
                is_own = self.may_edit(&id, cancel)?;
            }
            if is_own {
                own.extend(self.collection(&row, CollectionKind::OnlinePlaylist));
            }
        }
        Ok(own)
    }

    pub(crate) fn liked(&self, cancel: &Cancel) -> Result<HashSet<TrackId>, Trouble> {
        let rows = self.all("Items", &liked(self.params(None)), cancel)?;
        let ids = rows.iter().filter_map(|row| text(row, "Id"));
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
        let mut params = self.params(folder);
        match view {
            View::Albums => {
                params.push(("IncludeItemTypes", "MusicAlbum".to_owned()));
                params.push(("SortBy", "DateCreated,SortName".to_owned()));
                params.push(("SortOrder", "Descending".to_owned()));
                let (rows, next) = self.part("Items", params, from, PAGE, cancel)?;
                let found = SearchResults {
                    albums: self.collections(&rows, CollectionKind::Album).into(),
                    ..SearchResults::default()
                };
                Ok(search(found, next))
            }
            View::Artists => {
                params.push(("SortBy", "SortName".to_owned()));
                let (rows, next) = self.part("Artists", params, from, PAGE, cancel)?;
                let found = SearchResults {
                    artists: self.collections(&rows, CollectionKind::Artist).into(),
                    ..SearchResults::default()
                };
                Ok(search(found, next))
            }
            View::Playlists => {
                let rows = self.all_playlists(cancel)?;
                let lists = self.collections(&rows, CollectionKind::OnlinePlaylist);
                Ok(search(of_playlists(lists), None))
            }
            View::Discover => {
                params.push(("IncludeItemTypes", "Audio".to_owned()));
                params.push(("SortBy", "Random".to_owned()));
                let (rows, _) = self.part("Items", params, 0, PAGE, cancel)?;
                Ok(search(of_tracks(self.tracks(&rows)), None))
            }
            View::Genres => {
                params.push(("IncludeItemTypes", "Audio".to_owned()));
                params.push(("SortBy", "SortName".to_owned()));
                let (rows, next) = self.part("MusicGenres", params, from, PAGE, cancel)?;
                let genres = rows.iter().filter_map(|row| text(row, "Name"));
                let genres = genres.map(|title| Collection {
                    id: self.ids.genre(&title),
                    title,
                    detail: "".into(),
                    art: None,
                });
                Ok(search(of_playlists(genres.collect()), next))
            }
            View::Liked => {
                params.push(("SortBy", "SortName".to_owned()));
                let (rows, next) = self.part("Items", liked(params), from, PAGE, cancel)?;
                Ok(search(of_tracks(self.tracks(&rows)), next))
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
        let mut params = self.params(folder);
        params.push(("SearchTerm", query.to_owned()));
        let of = |kind: &str| {
            let mut params = params.clone();
            params.push(("IncludeItemTypes", kind.to_owned()));
            params
        };
        let is_all = filter == SearchFilter::All;
        let mut found = SearchResults::default();
        let mut next = None;
        if is_all || filter == SearchFilter::Songs {
            let count = if is_all { 25 } else { PAGE };
            let (rows, after) = self.part("Items", of("Audio"), from, count, cancel)?;
            found.tracks = self.tracks(&rows).into();
            next = after;
        }
        let count = if is_all { 12 } else { PAGE };
        if is_all || filter == SearchFilter::Albums {
            let (rows, after) = self.part("Items", of("MusicAlbum"), from, count, cancel)?;
            found.albums = self.collections(&rows, CollectionKind::Album).into();
            next = after;
        }
        if is_all || filter == SearchFilter::Artists {
            let (rows, after) = self.part("Artists", params, from, count, cancel)?;
            found.artists = self.collections(&rows, CollectionKind::Artist).into();
            next = after;
        }
        Ok(search(found, next.filter(|_| !is_all)))
    }

    pub(crate) fn group(
        &self,
        id: &CollectionId,
        next: Option<&str>,
        folder: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Answer, Trouble> {
        if let Some(genre) = self.ids.of_genre(id) {
            let mut params = self.params(folder);
            params.push(("Genres", genre.to_owned()));
            params.push(("IncludeItemTypes", "Audio".to_owned()));
            params.push(("SortBy", "SortName".to_owned()));
            let (rows, next) = self.part("Items", params, start(next), PAGE, cancel)?;
            return Ok(Answer {
                body: PageBody::Playlist(genre_page(id, genre, self.tracks(&rows), next.is_some())),
                next,
            });
        }
        let remote = self.ids.of_group(id)?;
        let path = format!("Users/{}/Items/{}", escaped(&self.person), escaped(remote));
        let about = self.get(&path, &[], cancel)?;
        let summary = |kind| self.collection(&about, kind).ok_or(Trouble::Gone);
        let body = match id.kind {
            CollectionKind::Album => {
                let mut params = self.params(Some(remote));
                params.push(("IncludeItemTypes", "Audio".to_owned()));
                let order = "ParentIndexNumber,IndexNumber,SortName";
                params.push(("SortBy", order.to_owned()));
                let artists = list(&about, "AlbumArtists").iter();
                let artist = |row| {
                    let id = text(row, "Id");
                    let id = id.map(|id| self.ids.group(CollectionKind::Artist, &id).id);
                    let name = text(row, "Name")?;
                    Some(ArtistRef { name, id })
                };
                let rows = self.all("Items", &params, cancel)?;
                let (tracks, discs) = on_discs(&rows, "ParentIndexNumber", |row| self.track(row));
                PageBody::Album(Album {
                    summary: summary(CollectionKind::Album)?,
                    artists: artists.filter_map(artist).collect(),
                    year: number(&about, "ProductionYear").map(|year| year.to_string().into()),
                    tracks,
                    discs,
                    extra: Arc::default(),
                })
            }
            CollectionKind::Artist => {
                let mut params = self.params(folder);
                params.push(("ArtistIds", remote.to_owned()));
                params.push(("IncludeItemTypes", "MusicAlbum".to_owned()));
                params.push(("SortBy", "ProductionYear,SortName".to_owned()));
                params.push(("SortOrder", "Descending".to_owned()));
                let rows = self.all("Items", &params, cancel)?;
                PageBody::Artist(Artist {
                    summary: summary(CollectionKind::Artist)?,
                    popular: Arc::default(),
                    shelves: shelf(self.collections(&rows, CollectionKind::Album)),
                    extra: Arc::default(),
                })
            }
            _ => PageBody::Playlist(Playlist {
                summary: summary(CollectionKind::OnlinePlaylist)?,
                editable: is_own(&about) || self.may_edit(remote, cancel)?,
                more: More::End,
                tracks: self.tracks(&self.entries(remote, cancel)?).into(),
                show: None,
            }),
        };
        Ok(Answer { body, next: None })
    }

    fn entries(&self, list: &str, cancel: &Cancel) -> Result<Vec<Value>, Trouble> {
        let path = format!("Playlists/{}/Items", escaped(list));
        self.all(&path, &vec![("UserId", self.person.to_string())], cancel)
    }

    // Changes.

    pub(crate) fn like(&self, song: &str, liked: bool, cancel: &Cancel) -> Result<(), Trouble> {
        let person = escaped(&self.person);
        let path = format!("Users/{person}/FavoriteItems/{}", escaped(song));
        if liked {
            let sent = self.post(&path, &[], &Value::Null, cancel);
            sent.map(drop)
        } else {
            self.remove_it(&path, &[], cancel)
        }
    }

    #[expect(
        clippy::unused_self,
        reason = "both servers are asked in the same words"
    )]
    pub(crate) fn rate(&self, _: &str, _: u8, _: &Cancel) -> Result<(), Trouble> {
        Err(Trouble::Unable)
    }

    #[expect(
        clippy::unused_self,
        clippy::unnecessary_wraps,
        reason = "both servers are asked in the same words"
    )]
    pub(crate) fn rating(&self, _: &str, _: &Cancel) -> Result<Option<u8>, Trouble> {
        Ok(None)
    }

    pub(crate) fn create(
        &self,
        title: &str,
        songs: &[&str],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let body = json!({
            "Name": title,
            "Ids": songs,
            "UserId": &*self.person,
            "MediaType": "Audio",
            "IsPublic": false,
        });
        self.post("Playlists", &[], &body, cancel).map(drop)
    }

    pub(crate) fn rows(&self, list: &str, cancel: &Cancel) -> Result<Vec<Row>, Trouble> {
        let rows = self.entries(list, cancel)?;
        let row = |row| {
            let remote = text(row, "Id")?;
            Some(Row {
                id: self.ids.song(&remote),
                remote,
                entry: text(row, "PlaylistItemId"),
            })
        };
        // One that is left out would move all places behind it.
        let rows: Option<Vec<Row>> = rows.iter().map(row).collect();
        rows.ok_or(Trouble::Stranger)
    }

    /// Changes what a playlist is. Servers before 10.9 cannot, and say that it is not there,
    /// although it has just been read.
    fn update(&self, list: &str, body: &Value, cancel: &Cancel) -> Result<(), Trouble> {
        let path = format!("Playlists/{}", escaped(list));
        let done = self.post(&path, &[], body, cancel);
        done.map(drop).map_err(|trouble| match trouble {
            Trouble::Gone => Trouble::Version,
            other => other,
        })
    }

    pub(crate) fn rename(&self, list: &str, title: &str, cancel: &Cancel) -> Result<(), Trouble> {
        self.update(list, &json!({"Name": title}), cancel)
    }

    /// Puts these songs into a playlist in place of what is in it.
    pub(crate) fn arrange(
        &self,
        list: &str,
        songs: &[&str],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        // No more than that are read, and what comes after them would be gone.
        if songs.len() >= MOST {
            return Err(Trouble::TooLarge);
        }
        self.update(list, &json!({"Ids": songs}), cancel)
    }

    pub(crate) fn delete(&self, list: &str, cancel: &Cancel) -> Result<(), Trouble> {
        self.remove_it(&format!("Items/{}", escaped(list)), &[], cancel)
    }

    pub(crate) fn add(&self, list: &str, songs: &[&str], cancel: &Cancel) -> Result<(), Trouble> {
        let path = format!("Playlists/{}/Items", escaped(list));
        for some in songs.chunks(NAMED) {
            let ids = joined(some.iter().copied());
            let params = vec![("Ids", ids), ("UserId", self.person.to_string())];
            self.post(&path, &params, &Value::Null, cancel)?;
        }
        Ok(())
    }

    pub(crate) fn remove(
        &self,
        list: &str,
        rows: &[(usize, &Row)],
        cancel: &Cancel,
    ) -> Result<(), Trouble> {
        let entries: Option<Vec<&str>> = rows.iter().map(|(_, row)| row.entry.as_deref()).collect();
        let entries = entries.ok_or(Trouble::Version)?;
        let path = format!("Playlists/{}/Items", escaped(list));
        for some in entries.chunks(NAMED) {
            let params = vec![("EntryIds", joined(some.iter().copied()))];
            self.remove_it(&path, &params, cancel)?;
        }
        Ok(())
    }

    // Files.

    fn place(&self, path: &str, params: &[(&str, String)]) -> Place {
        let header = ("Authorization".to_owned(), self.header.reveal().to_owned());
        Place {
            url: self.url(path, params),
            headers: vec![header],
        }
    }

    pub(crate) fn sound(&self, song: &str, rate: Option<u32>) -> Place {
        self.converts.store(rate.is_some(), Ordering::Relaxed);
        let song = escaped(song);
        match rate {
            None => {
                let params = [("Static", "true".to_owned())];
                self.place(&format!("Audio/{song}/stream"), &params)
            }
            Some(rate) => {
                let params = [
                    ("AudioCodec", "mp3".to_owned()),
                    ("Container", "mp3".to_owned()),
                    ("AudioBitRate", (rate * 1_000).to_string()),
                    ("UserId", self.person.to_string()),
                    ("DeviceId", self.device.to_string()),
                ];
                self.place(&format!("Audio/{song}/stream.mp3"), &params)
            }
        }
    }

    pub(crate) fn cover(&self, id: &str, width: u32) -> Place {
        let params = [
            ("maxWidth", width.to_string()),
            ("quality", "90".to_owned()),
        ];
        self.place(&format!("Items/{}/Images/Primary", escaped(id)), &params)
    }

    pub(crate) fn lyrics(
        &self,
        song: &str,
        _: &Track,
        cancel: &Cancel,
    ) -> Result<Option<String>, Trouble> {
        let path = format!("Audio/{}/Lyrics", escaped(song));
        let said = match self.get(&path, &[], cancel) {
            // It has no words for this song.
            Err(Trouble::Gone) => return Ok(None),
            other => other?,
        };
        let ticks = |of: &Value, name: &str| of.get(name).and_then(Value::as_i64);
        let about = said.get("Metadata").unwrap_or(&Value::Null);
        let offset = ticks(about, "Offset").unwrap_or(0);
        let lines = list(&said, "Lyrics").iter().map(|line| {
            let start =
                ticks(line, "Start").map(|start| start.saturating_sub(offset) / TICKS_IN_MILLI);
            let words = line.get("Text").and_then(Value::as_str);
            (start, words.unwrap_or_default().to_owned())
        });
        Ok(lyrics(lines))
    }

    /// It counts plays by itself, from where songs were when they stopped.
    pub(crate) fn report(&self, report: &Report, cancel: &Cancel) -> Result<(), Trouble> {
        let (what, track, at, paused) = match report {
            Report::Started(track) => ("Playing", track, Duration::ZERO, false),
            Report::At { track, at, paused } => ("Playing/Progress", track, *at, *paused),
            Report::Stopped { track, at } => ("Playing/Stopped", track, *at, false),
            Report::Heard(..) => return Ok(()),
        };
        let converts = self.converts.load(Ordering::Relaxed);
        let body = json!({
            "ItemId": self.ids.of_song(track)?,
            "PositionTicks": u64::try_from(at.as_nanos() / 100).unwrap_or(0),
            "IsPaused": paused,
            "CanSeek": true,
            "PlayMethod": if converts { "Transcode" } else { "DirectPlay" },
        });
        let path = format!("Sessions/{what}");
        self.post(&path, &[], &body, cancel).map(drop)
    }
}

/// Who asks. What was not made here has been checked for quotes.
fn header(device: &str, token: Option<&Secret>) -> Secret {
    let version = env!("CARGO_PKG_VERSION");
    let mut header = format!(
        "MediaBrowser Client=\"Sung\", Device=\"Linux\", DeviceId=\"{device}\", \
         Version=\"{version}\""
    );
    if let Some(token) = token {
        // Writing into a text cannot fail.
        let _ = write!(header, ", Token=\"{}\"", token.reveal());
    }
    Secret::new(&header)
}

/// Only what the person likes.
fn liked(mut params: Params<'_>) -> Params<'_> {
    params.push(("IncludeItemTypes", "Audio".to_owned()));
    params.push(("Filters", "IsFavorite".to_owned()));
    params
}

/// Who may delete a playlist made it.
fn is_own(row: &Value) -> bool {
    row.get("CanDelete").and_then(Value::as_bool) == Some(true)
}
