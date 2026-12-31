//! Which server there is, whether it answers, and what can be asked of it.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use parking_lot::Mutex;
use sung_language::tr;
use sung_model::{
    Art, Collection, CollectionId, Link, PageBody, PageRequest, Problem, Secret, ServerFolder,
    ServerQuality, Source, Track, TrackId,
};
use sung_net::{Cancel, Client};

use crate::Report;
use crate::ids::{self, Ids};
use crate::jellyfin::Jellyfin;
use crate::subsonic::Subsonic;

/// How often somebody who waits for another's attempt to connect looks whether to go on waiting.
const TURN: Duration = Duration::from_millis(50);
/// After nobody answered, so long nobody is asked for a cover. Otherwise each of fifty would wait
/// for an attempt of its own. Whatever a person waits for is tried in any case.
const REST: Duration = Duration::from_secs(5);

/// Why the server did not do what it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Trouble {
    /// The caller ended it.
    #[error("cancelled")]
    Cancelled,
    /// Nobody answers there.
    #[error("{}", tr!("the music server does not answer"))]
    Absent,
    /// The name or the password is wrong, or the key has run out.
    #[error("{}", tr!("the music server does not accept the name and password"))]
    Refused,
    /// The account signs in through another program, which this way of asking cannot do.
    #[error("{}", tr!("this account cannot be used with a password by other apps"))]
    NoPassword,
    /// The account may not do this.
    #[error("{}", tr!("your account on the music server does not allow this"))]
    Forbidden,
    /// Subsonic itself wants to be paid.
    #[error("{}", tr!("the music server needs a Premium licence for this"))]
    Licence,
    /// It speaks a version that is too old or too new.
    #[error("{}", tr!("the version of the music server does not fit"))]
    Version,
    /// It sends us to another address.
    #[error("{}", tr!("the music server is at another address now. Enter that one"))]
    Moved,
    /// It is something else that answers.
    #[error("{}", tr!("this address does not answer as a music server does"))]
    Stranger,
    /// It is not there any more.
    #[error("{}", tr!("the music server does not have it any more"))]
    Gone,
    /// It is from a server that is not the connected one.
    #[error("{}", tr!("it is on a music server that is not connected"))]
    Elsewhere,
    /// Somebody changed the playlist since it was read.
    #[error("{}", tr!("the playlist was changed elsewhere, so nothing was done"))]
    Changed,
    /// Too much at once.
    #[error("{}", tr!("it is too much for the music server at once"))]
    TooLarge,
    /// This kind of server has nothing like it.
    #[error("{}", tr!("this kind of music server cannot do that"))]
    Unable,
    /// Anything else.
    #[error("{}", tr!("the music server could not do it"))]
    Broken,
}

impl Trouble {
    /// What a request that failed means.
    pub(crate) fn of(error: &sung_net::Error) -> Self {
        match error {
            sung_net::Error::Cancelled => Self::Cancelled,
            sung_net::Error::Offline(_) => Self::Absent,
            sung_net::Error::Status { code, .. } => match code {
                300..=399 => Self::Moved,
                401 => Self::Refused,
                403 => Self::Forbidden,
                404 | 410 => Self::Gone,
                413 | 414 => Self::TooLarge,
                502..=504 => Self::Absent,
                _ => Self::Broken,
            },
            sung_net::Error::TooLarge(_) => Self::TooLarge,
            _ => Self::Stranger,
        }
    }
}

impl From<Trouble> for Problem {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Gone => Self::Unavailable,
            other => Self::Other(other.to_string().into()),
        }
    }
}

impl From<Trouble> for Link {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Absent => Self::Absent,
            Trouble::Refused => Self::Refused,
            other => Self::Failed(other.into()),
        }
    }
}

/// What lets us in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// What the person typed.
    Password(Secret),
    /// What Jellyfin gave for it.
    Token {
        /// The key itself.
        token: Secret,
        /// What the server calls the person.
        person: Arc<str>,
    },
}

/// A server and who the person is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// [`Source::Subsonic`] or [`Source::Jellyfin`].
    pub source: Source,
    /// As [`address`] returns it.
    pub address: Arc<str>,
    /// The name there.
    pub user: Arc<str>,
    /// What lets us in.
    pub key: Key,
    /// What Jellyfin tells this computer from others by. Empty before the first time.
    pub device: Arc<str>,
}

/// An address as a person types it, in the form that is kept. `None` if it cannot be one.
pub fn address(typed: &str) -> Option<Arc<str>> {
    let typed = typed.trim();
    let (scheme, rest) = typed.split_once("://").unwrap_or(("http", typed));
    let scheme = scheme.to_ascii_lowercase();
    let mut rest = rest.trim_end_matches('/');
    // What Subsonic's own documents call the address.
    rest = rest.strip_suffix("/rest").unwrap_or(rest);
    let odd =
        |letter: char| letter.is_whitespace() || letter.is_control() || "@?#\\".contains(letter);
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    let is_v6 = rest.starts_with('[') && rest.contains(']');
    let fits =
        matches!(&*scheme, "http" | "https") && (!host.is_empty() || is_v6) && !rest.contains(odd);
    fits.then(|| format!("{scheme}://{rest}").into())
}

/// Text inside an address.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// A page and where it goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The rows, or with a place from before only the new ones.
    pub body: PageBody,
    /// To be given to [`Connection::page`] for the rows that follow.
    pub next: Option<Arc<str>>,
}

/// What is worth knowing about a server from the start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// What it calls itself.
    pub name: Arc<str>,
    /// The parts of its music.
    pub folders: Arc<[ServerFolder]>,
    /// The playlists that the person may change.
    pub playlists: Arc<[Collection]>,
    /// The songs the person likes there.
    pub liked: HashSet<TrackId>,
    /// Whether it rates songs and keeps a queue.
    pub rates: bool,
}

/// Something to do to a playlist on the server.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Give it another title.
    Rename(Arc<str>),
    /// Add songs to its end, and with `again` those that are in it already.
    Add {
        /// The songs.
        tracks: Vec<Arc<Track>>,
        /// Even if they are in it.
        again: bool,
    },
    /// Take out the songs at these places, if they are still there.
    Remove(Vec<(usize, TrackId)>),
    /// Move them together, so that the first is at `to` after all of them are taken out.
    Move {
        /// The places, and the song expected at each.
        rows: Vec<(usize, TrackId)>,
        /// Where they go.
        to: usize,
    },
    /// Delete it.
    Delete,
}

/// What became of songs that were to go into a playlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// So many are in it now.
    pub new: usize,
    /// These were in it already and were not added again.
    pub there: Vec<Arc<Track>>,
    /// So many are not from this server.
    pub others: usize,
}

/// Where the sound of a song or a picture is. It lets one in, so it prints as dots.
#[derive(Clone, PartialEq, Eq)]
pub struct Place {
    /// The address.
    pub url: String,
    /// Headers that have to be sent with it.
    pub headers: Vec<(String, String)>,
}

impl std::fmt::Debug for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Place(…)")
    }
}

/// A queue that is kept on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptQueue {
    /// Its songs.
    pub tracks: Vec<Arc<Track>>,
    /// Which is the current one.
    pub current: usize,
    /// How far that was played.
    pub at: Duration,
}

/// A server that let us in.
#[derive(Clone)]
pub(crate) enum Api {
    Subsonic(Arc<Subsonic>),
    Jellyfin(Arc<Jellyfin>),
}

/// Calls the same function of whichever it is.
macro_rules! ask {
    ($api:expr, $server:ident => $ask:expr) => {
        match $api {
            Api::Subsonic($server) => $ask,
            Api::Jellyfin($server) => $ask,
        }
    };
}

impl Api {
    fn ids(&self) -> &Ids {
        ask!(self, server => server.ids())
    }

    pub(crate) fn report(&self, report: &Report, cancel: &Cancel) -> Result<(), Trouble> {
        ask!(self, server => server.report(report, cancel))
    }
}

/// What everybody who asks shares.
#[derive(Default)]
struct State {
    account: Option<Account>,
    /// `Some` while it works.
    api: Option<Api>,
    /// When nobody answered the last attempt to connect.
    absent: Option<Instant>,
}

/// The way to the server. It connects when somebody asks for something, also after the server was
/// away. Every call blocks. Clones are the same connection.
#[derive(Clone)]
pub struct Connection {
    client: Client,
    state: Arc<Mutex<State>>,
    /// Held while somebody connects, so that two do not do it at once.
    connecting: Arc<Mutex<()>>,
    tell: Arc<dyn Fn(Link) + Send + Sync>,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection").finish_non_exhaustive()
    }
}

impl Connection {
    /// A connection to nowhere yet. `tell` hears how it is doing, on the thread that found out.
    pub fn new(client: Client, tell: impl Fn(Link) + Send + Sync + 'static) -> Self {
        Self {
            client,
            state: Arc::default(),
            connecting: Arc::default(),
            tell: Arc::new(tell),
        }
    }

    /// Tries to get in with what a person typed. Returns the account with what is to be kept. The
    /// connection itself stays as it is.
    pub fn sign_in(&self, account: Account, cancel: &Cancel) -> Result<Account, Trouble> {
        self.open(account, cancel).map(|(account, _)| account)
    }

    /// Uses another account, or none. It is only tried when somebody asks for something, or by
    /// [`Self::reach`].
    pub fn set(&self, account: Option<Account>) {
        let is_off = account.is_none();
        *self.state.lock() = State {
            account,
            ..State::default()
        };
        if is_off {
            (self.tell)(Link::Off);
        }
    }

    /// Connects unless that is done.
    pub fn reach(&self, cancel: &Cancel) -> Result<(), Trouble> {
        self.api(cancel, false).map(drop)
    }

    /// The connection, which is made if there is none. With `can_wait` it is not tried again right
    /// after nobody answered.
    fn api(&self, cancel: &Cancel, can_wait: bool) -> Result<Api, Trouble> {
        let _turn = loop {
            if let Some(api) = &self.state.lock().api {
                return Ok(api.clone());
            }
            if cancel.is_cancelled() {
                return Err(Trouble::Cancelled);
            }
            if let Some(turn) = self.connecting.try_lock_for(TURN) {
                break turn;
            }
        };
        // The one before may have done it.
        let account = {
            let state = self.state.lock();
            if let Some(api) = &state.api {
                return Ok(api.clone());
            }
            if can_wait && state.absent.is_some_and(|at| at.elapsed() < REST) {
                return Err(Trouble::Absent);
            }
            state.account.clone().ok_or(Trouble::Elsewhere)?
        };
        (self.tell)(Link::Connecting);
        let answer = self.open(account.clone(), cancel).map(|(_, api)| api);
        let mut state = self.state.lock();
        // Another account was chosen meanwhile, and says how it is doing itself.
        if state.account.as_ref() != Some(&account) {
            return Err(Trouble::Cancelled);
        }
        if let Ok(api) = &answer {
            state.api = Some(api.clone());
        }
        state.absent = matches!(answer, Err(Trouble::Absent)).then(Instant::now);
        drop(state);
        (self.tell)(match &answer {
            Ok(_) => Link::Ready,
            // Nobody waits for it any more. It is tried when somebody does.
            Err(Trouble::Cancelled) => Link::Absent,
            Err(trouble) => (*trouble).into(),
        });
        answer
    }

    fn open(&self, account: Account, cancel: &Cancel) -> Result<(Account, Api), Trouble> {
        let client = self.client.clone();
        // Whatever is not there answers for something else.
        let stranger = |trouble| match trouble {
            Trouble::Gone | Trouble::Broken => Trouble::Stranger,
            other => other,
        };
        if account.source == Source::Jellyfin {
            let (account, api) = Jellyfin::open(client, account, cancel).map_err(stranger)?;
            Ok((account, Api::Jellyfin(Arc::new(api))))
        } else {
            let api = Subsonic::open(client, &account, cancel).map_err(stranger)?;
            Ok((account, Api::Subsonic(Arc::new(api))))
        }
    }

    /// Does something with a connection, and remembers if it is lost.
    fn with<T>(
        &self,
        cancel: &Cancel,
        work: impl FnOnce(&Api) -> Result<T, Trouble>,
    ) -> Result<T, Trouble> {
        let api = self.api(cancel, false)?;
        let answer = work(&api);
        if let Err(trouble @ (Trouble::Absent | Trouble::Refused)) = answer {
            let mut state = self.state.lock();
            let is_same = |now: &Api| now.is(&api);
            if state.api.take_if(|now| is_same(now)).is_some() {
                drop(state);
                (self.tell)(trouble.into());
            }
        }
        answer
    }

    /// What there is to know from the start, which takes several questions.
    pub fn about(&self, cancel: &Cancel) -> Result<About, Trouble> {
        self.with(cancel, |api| {
            Ok(About {
                name: ask!(api, server => server.name()),
                folders: ask!(api, server => server.folders(cancel))?.into(),
                playlists: ask!(api, server => server.playlists(cancel))?.into(),
                liked: ask!(api, server => server.liked(cancel))?,
                rates: matches!(api, Api::Subsonic(_)),
            })
        })
    }

    /// The playlists that the person may change.
    pub fn playlists(&self, cancel: &Cancel) -> Result<Vec<Collection>, Trouble> {
        self.with(cancel, |api| ask!(api, server => server.playlists(cancel)))
    }

    /// Fetches a page of the server, from `next` if it is about the rows after those that are
    /// there. `folder` is the part of the music to show, or all of it.
    pub fn page(
        &self,
        request: &PageRequest,
        next: Option<&str>,
        folder: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Answer, Trouble> {
        self.with(cancel, |api| {
            ask!(api, server => match request {
                PageRequest::Browse { view, .. } => server.browse(*view, next, folder, cancel),
                PageRequest::Find { query, filter, .. } => {
                    server.find(query, *filter, next, folder, cancel)
                }
                PageRequest::Collection(id) => server.group(id, next, folder, cancel),
                PageRequest::Home
 | PageRequest::Search { .. } | PageRequest::Own { .. } | PageRequest::Explore(_) => {
                    Err(Trouble::Unable)
                }
            })
        })
    }

    /// Whether a song is from the connected server, or from the one that is being connected.
    pub fn owns(&self, track: &Track) -> bool {
        let state = self.state.lock();
        state.api.as_ref().is_some_and(|api| api.ids().owns(track))
    }

    /// Likes a song there, or not.
    pub fn like(&self, track: &Track, liked: bool, cancel: &Cancel) -> Result<(), Trouble> {
        self.with(cancel, |api| {
            let song = api.ids().of_song(track)?;
            ask!(api, server => server.like(song, liked, cancel))
        })
    }

    /// Rates a song there, from 1 to 5, or 0 for not at all.
    pub fn rate(&self, track: &Track, rating: u8, cancel: &Cancel) -> Result<(), Trouble> {
        self.with(cancel, |api| {
            let song = api.ids().of_song(track)?;
            ask!(api, server => server.rate(song, rating.min(5), cancel))
        })
    }

    /// How a song is rated there. `None` on a server without that.
    pub fn rating(&self, track: &Track, cancel: &Cancel) -> Result<Option<u8>, Trouble> {
        self.with(cancel, |api| {
            let song = api.ids().of_song(track)?;
            ask!(api, server => server.rating(song, cancel))
        })
    }

    /// Makes a playlist. Songs of other places are left out.
    pub fn create(
        &self,
        title: &str,
        tracks: &[Arc<Track>],
        cancel: &Cancel,
    ) -> Result<Added, Trouble> {
        self.with(cancel, |api| {
            let (songs, others) = ours(api.ids(), tracks);
            ask!(api, server => server.create(&titled(title), &songs, cancel))?;
            Ok(Added {
                new: songs.len(),
                there: Vec::new(),
                others,
            })
        })
    }

    /// Changes a playlist.
    pub fn change(
        &self,
        id: &CollectionId,
        change: &Change,
        cancel: &Cancel,
    ) -> Result<Added, Trouble> {
        self.with(cancel, |api| {
            let list = api.ids().of_group(id)?;
            ask!(api, server => match change {
                Change::Rename(title) => server.rename(list, &titled(title), cancel)?,
                Change::Delete => server.delete(list, cancel)?,
                Change::Remove(rows) => {
                    let now = server.rows(list, cancel)?;
                    server.remove(list, &found(&now, rows)?, cancel)?;
                }
                Change::Move { rows, to } => {
                    let now = server.rows(list, cancel)?;
                    let moved = found(&now, rows)?;
                    let is_moved: HashSet<usize> = moved.iter().map(|(at, _)| *at).collect();
                    let left = now.iter().enumerate().filter(|(at, _)| !is_moved.contains(at));
                    let mut order: Vec<&Row> = left.map(|(_, row)| row).collect();
                    let to = (*to).min(order.len());
                    order.splice(to..to, moved.into_iter().map(|(_, row)| row));
                    let songs: Vec<&str> = order.iter().map(|row| &*row.remote).collect();
                    server.arrange(list, &songs, cancel)?;
                }
                Change::Add { tracks, again } => {
                    let now = server.rows(list, cancel)?;
                    let known: HashSet<&TrackId> = now.iter().map(|row| &row.id).collect();
                    let is_there = |track: &&Arc<Track>| !again && known.contains(&track.id);
                    let (there, new): (Vec<_>, Vec<_>) = tracks.iter().partition(is_there);
                    let new: Vec<_> = new.into_iter().cloned().collect();
                    let (songs, others) = ours(api.ids(), &new);
                    if !songs.is_empty() {
                        server.add(list, &songs, cancel)?;
                    }
                    return Ok(Added {
                        new: songs.len(),
                        there: there.into_iter().cloned().collect(),
                        others,
                    });
                }
            });
            Ok(Added::default())
        })
    }

    /// Where the sound of a song is.
    pub fn sound(
        &self,
        track: &Track,
        quality: ServerQuality,
        cancel: &Cancel,
    ) -> Result<Place, Trouble> {
        self.with(cancel, |api| {
            let song = api.ids().of_song(track)?;
            Ok(ask!(api, server => server.sound(song, rate(quality))))
        })
    }

    /// Whether a picture is one that [`Self::cover`] is asked for.
    pub fn is_cover(art: &Art) -> bool {
        ids::is_art(art)
    }

    /// Where a picture is, about as wide as `width`.
    pub fn cover(&self, art: &Art, width: u32, cancel: &Cancel) -> Result<Place, Trouble> {
        let api = self.api(cancel, true)?;
        let id = api.ids().of_art(art).ok_or(Trouble::Elsewhere)?;
        Ok(ask!(&api, server => server.cover(id, width)))
    }

    /// The words of a song, with times in the usual form if the server knows any.
    pub fn lyrics(&self, track: &Track, cancel: &Cancel) -> Result<Option<String>, Trouble> {
        self.with(cancel, |api| {
            let song = api.ids().of_song(track)?;
            ask!(api, server => server.lyrics(song, track, cancel))
        })
    }

    /// Keeps a queue on the server. Songs of other places are left out; the answer says how many
    /// there are of each.
    pub fn send_queue(&self, queue: &KeptQueue, cancel: &Cancel) -> Result<Added, Trouble> {
        self.with(cancel, |api| {
            let Api::Subsonic(server) = api else {
                return Err(Trouble::Unable);
            };
            let (songs, others) = ours(api.ids(), &queue.tracks);
            let current = queue.tracks.get(queue.current);
            let current = current.and_then(|track| api.ids().of_song(track).ok());
            server.send_queue(&songs, current, queue.at, cancel)?;
            Ok(Added {
                new: songs.len(),
                there: Vec::new(),
                others,
            })
        })
    }

    /// The queue that is kept on the server. `None` if there is none.
    pub fn take_queue(&self, cancel: &Cancel) -> Result<Option<KeptQueue>, Trouble> {
        self.with(cancel, |api| match api {
            Api::Subsonic(server) => server.take_queue(cancel),
            Api::Jellyfin(_) => Err(Trouble::Unable),
        })
    }

    /// Tells what is played.
    pub(crate) fn report(&self, report: &Report, cancel: &Cancel) -> Result<(), Trouble> {
        self.with(cancel, |api| api.report(report, cancel))
    }
}

impl Api {
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Subsonic(a), Self::Subsonic(b)) => Arc::ptr_eq(a, b),
            (Self::Jellyfin(a), Self::Jellyfin(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A row of a playlist as it is on the server now.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) id: TrackId,
    pub(crate) remote: Arc<str>,
    /// What the server calls the row, if it has a name for that.
    pub(crate) entry: Option<Arc<str>>,
}

/// These rows, in order, if each still holds the song that is expected there.
fn found<'a>(now: &'a [Row], rows: &[(usize, TrackId)]) -> Result<Vec<(usize, &'a Row)>, Trouble> {
    let mut found = Vec::with_capacity(rows.len());
    for (at, id) in rows {
        let row = now.get(*at).filter(|row| row.id == *id);
        found.push((*at, row.ok_or(Trouble::Changed)?));
    }
    found.sort_by_key(|(at, _)| *at);
    found.dedup_by_key(|(at, _)| *at);
    Ok(found)
}

/// What the server calls its songs among these, and how many are not its own.
fn ours<'a>(ids: &Ids, tracks: &'a [Arc<Track>]) -> (Vec<&'a str>, usize) {
    let songs: Vec<&str> = tracks
        .iter()
        .filter_map(|track| ids.of_song(track).ok())
        .collect();
    let others = tracks.len() - songs.len();
    (songs, others)
}

/// A title as long as every server takes it.
fn titled(title: &str) -> String {
    title.trim().chars().take(120).collect()
}

/// In kbit/s, or the file as it is.
fn rate(quality: ServerQuality) -> Option<u32> {
    match quality {
        ServerQuality::Original => None,
        ServerQuality::High => Some(320),
        ServerQuality::Medium => Some(192),
        ServerQuality::Low => Some(128),
    }
}

/// Milliseconds since 1970, as servers count.
pub(crate) fn millis(at: SystemTime) -> u128 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_taken_as_people_type_it() {
        for (typed, kept) in [
            ("https://music.home/", "https://music.home"),
            (" music.home:4533 ", "http://music.home:4533"),
            (
                "HTTPS://music.home/navidrome//",
                "https://music.home/navidrome",
            ),
            ("http://music.home/rest", "http://music.home"),
            ("http://[fd00::1]:4040", "http://[fd00::1]:4040"),
        ] {
            assert_eq!(address(typed).as_deref(), Some(kept), "{typed}");
        }
        for typed in [
            "",
            "http://",
            "ftp://music.home",
            "http://me:secret@music.home",
            "http://music.home?u=me",
            "http://music.home#x",
            "http://music.home\r\nHost: elsewhere",
            "http://:4533",
            "http://a b",
        ] {
            assert_eq!(address(typed), None, "{typed}");
        }
    }

    #[test]
    fn rows_that_moved_are_not_touched() {
        let row = |id: &str| Row {
            id: TrackId(id.into()),
            remote: id.into(),
            entry: None,
        };
        let now = ["a", "b", "a"].map(row);
        let at = |at: usize, id: &str| (at, TrackId(id.into()));
        let places = |rows: &[(usize, TrackId)]| -> Result<Vec<usize>, Trouble> {
            Ok(found(&now, rows)?.iter().map(|(at, _)| *at).collect())
        };
        assert_eq!(
            places(&[at(2, "a"), at(0, "a"), at(2, "a")]),
            Ok(vec![0, 2])
        );
        assert_eq!(places(&[at(0, "a"), at(1, "a")]), Err(Trouble::Changed));
        assert_eq!(places(&[at(3, "a")]), Err(Trouble::Changed));
    }
}
