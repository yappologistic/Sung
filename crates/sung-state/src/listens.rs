//! Tells `ListenBrainz`, or a server like it, what was listened to.
//!
//! What plays now is said once and forgotten. A listen waits until the server has taken it, also
//! over the end of the program. Nothing is asked by the clock while nothing waits.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sung_language::tr;
use sung_model::{Link, Listens as View, Problem, Secret, Track};
use sung_net::{Cancel, CancelOnDrop, Client, Error, Limits, Method, Question};
use sung_server::{Report, address};
use sung_store::{SavedListen, Secrets, Store};

use crate::core::Message;
use crate::jobs::Jobs;

/// The name of its file among the secrets.
const NAME: &str = "listens";
/// The most listens that wait. Then the oldest go: this is a month without a network.
const MOST: usize = 500;
/// The most that are sent at once. The server allows 1,000.
const BATCH: usize = 50;
/// A song that is shorter than this is not counted. The server's own documents say so.
const SHORTEST: Duration = Duration::from_secs(30);
/// How soon it is tried again, and how long that gets when it goes on not working.
const SOON: Duration = Duration::from_mins(1);
const LATE: Duration = Duration::from_hours(1);
/// What an answer may cost. They are a line long.
const LIMITS: Limits = Limits {
    bytes: 64 << 10,
    time: Duration::from_secs(20),
};

/// What comes back from the server.
#[derive(Debug)]
pub(crate) enum Event {
    /// Who the token belongs to, to the question with this number.
    Known(u64, Result<Arc<str>, Trouble>),
    /// What was sent under this number was taken, or not.
    Taken(u64, Result<(), Trouble>),
}

/// Why it did not work.
#[derive(Debug)]
pub(crate) enum Trouble {
    /// Nobody answers, or it has no time now.
    Absent,
    /// The token is not, or no longer, one of its own.
    Refused,
    /// It will never take what was sent.
    Unfit,
    /// Anything else, as the end of a sentence.
    Other(String),
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error {
            Error::Status {
                code: 401 | 403, ..
            } => Self::Refused,
            Error::Status {
                code: 400 | 413, ..
            } => Self::Unfit,
            Error::Status {
                code: 300..=399, ..
            } => Self::Other(tr!("it is at another address now").to_owned()),
            Error::Status { code: 404, .. } | Error::Protocol(_) | Error::TooLarge(_) => {
                Self::Other(tr!("nobody there takes listens").to_owned())
            }
            error if error.is_temporary() => Self::Absent,
            error => Self::Other(error.to_string()),
        }
    }
}

impl From<Trouble> for Link {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Absent => Self::Absent,
            Trouble::Refused => Self::Refused,
            Trouble::Unfit => Self::Failed(Problem::Other(tr!("it did not understand us").into())),
            Trouble::Other(why) => Self::Failed(Problem::Other(why.into())),
        }
    }
}

/// The file. It has no `Debug`, because of the token.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    address: String,
    user: String,
    token: String,
}

/// The server, what is known about it and what it does not know yet.
pub(crate) struct Listens {
    secrets: Secrets,
    client: Client,
    inbox: Sender<Message>,
    kept: Option<Kept>,
    view: View,
    /// The view is about what was typed last, which did not let us in, or not yet. What is kept
    /// works on until then.
    is_typed: bool,
    /// The oldest first.
    waiting: VecDeque<SavedListen>,
    last_number: u64,
    /// The question whom a token belongs to, and that token if it was typed just now.
    asking: Option<(u64, CancelOnDrop, Option<Kept>)>,
    /// So many of the first that wait are on their way.
    sending: Option<(u64, CancelOnDrop, usize)>,
    /// Somebody says what plays.
    saying: Option<CancelOnDrop>,
    /// How many are sent at once. Halved to find the one that the server will never take.
    most: usize,
    /// The token that is kept does not count any more. It has to be typed again.
    is_refused: bool,
    /// When to try again, and how long to wait after that.
    again: Option<Instant>,
    pause: Duration,
    /// When it was asked anything last.
    tried: Instant,
    /// After what cancels them.
    jobs: Jobs,
}

impl std::fmt::Debug for Listens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listens")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Listens {
    pub(crate) fn new(
        secrets: Secrets,
        client: Client,
        waiting: Vec<SavedListen>,
        inbox: Sender<Message>,
    ) -> Self {
        let is_whole =
            |kept: &Kept| place(&kept.address).is_ok_and(|place| *place == *kept.address);
        let mut listens = Self {
            kept: secrets.read(NAME).filter(is_whole),
            secrets,
            client,
            inbox,
            view: View::default(),
            is_typed: false,
            waiting: waiting.into(),
            last_number: 0,
            asking: None,
            sending: None,
            saying: None,
            most: BATCH,
            is_refused: false,
            again: None,
            pause: SOON,
            tried: Instant::now(),
            jobs: Jobs::default(),
        };
        listens.look();
        if listens.kept.is_some() {
            listens.reach();
        }
        listens
    }

    pub(crate) fn view(&self) -> &View {
        &self.view
    }

    /// Shows what is kept, as long as nothing else is known.
    fn look(&mut self) {
        self.is_typed = false;
        self.view = self.kept.as_ref().map_or_else(View::default, |kept| View {
            link: Link::Connecting,
            address: kept.address.as_str().into(),
            user: kept.user.as_str().into(),
            waiting: 0,
        });
        self.view.waiting = self.waiting.len();
    }

    /// Runs `work` beside everything else. Dropping what comes back ends it.
    fn start(&mut self, work: impl FnOnce(&Client, &Cancel) + Send + 'static) -> CancelOnDrop {
        self.tried = Instant::now();
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let client = self.client.clone();
        if let Err(error) = self.jobs.start(move || work(&client, &cancel)) {
            self.view.link = Link::Failed(Problem::Other(error.to_string().into()));
        }
        guard
    }

    /// Asks whom the token belongs to: the one that was `typed`, or the one that is kept.
    fn ask(&mut self, typed: Option<Kept>) {
        let Some(kept) = typed.clone().or_else(|| self.kept.clone()) else {
            return;
        };
        self.last_number += 1;
        let (number, inbox) = (self.last_number, self.inbox.clone());
        let guard = self.start(move |client, cancel| {
            let answer = who(client, &kept, cancel);
            if !cancel.is_cancelled() {
                let _ = inbox.send(Message::Listens(Event::Known(number, answer)));
            }
        });
        self.asking = Some((number, guard, typed));
    }

    /// Tries again with what is kept.
    pub(crate) fn reach(&mut self) {
        self.again = None;
        self.ask(None);
    }

    /// Signs in with what was typed. `None` is what it was before.
    pub(crate) fn choose(&mut self, typed: Option<&str>, token: Option<&Secret>) {
        self.asking = None;
        self.is_typed = true;
        let before = self.kept.as_ref();
        let typed = typed.filter(|typed| !typed.trim().is_empty());
        let chosen = typed.map_or_else(
            || Ok(before.map_or(View::ADDRESS, |kept| &kept.address).into()),
            place,
        );
        let address = match chosen {
            Ok(address) => address,
            Err(why) => {
                self.view.address = typed.unwrap_or_default().trim().into();
                self.view.link = Link::Failed(Problem::Other(why.into()));
                return;
            }
        };
        let token = token.map(Secret::reveal).filter(|token| !token.is_empty());
        let same = before.filter(|kept| *kept.address == *address);
        if same.is_some_and(|kept| token.is_none_or(|token| token == kept.token)) {
            self.look();
            return self.reach();
        }
        self.view.address = Arc::clone(&address);
        self.view.user = Arc::default();
        let Some(token) = token else {
            self.view.link = Link::Failed(Problem::Other(tr!("the token is missing").into()));
            return;
        };
        self.view.link = Link::Connecting;
        self.ask(Some(Kept {
            address: address.to_string(),
            user: String::new(),
            token: token.to_owned(),
        }));
    }

    /// Forgets the server, the token and what waits.
    pub(crate) fn forget(&mut self, store: &Store) {
        if let Err(error) = self.secrets.forget(NAME) {
            self.view.link = not_kept(&error);
            return;
        }
        (self.asking, self.sending, self.saying) = (None, None, None);
        self.again = None;
        self.kept = None;
        self.waiting.clear();
        self.save(store);
        self.look();
    }

    /// Takes what comes back.
    pub(crate) fn told(&mut self, event: Event, store: &Store) {
        match event {
            Event::Known(number, answer) => self.known(number, answer),
            Event::Taken(number, answer) => self.taken(number, answer, store),
        }
    }

    fn known(&mut self, number: u64, answer: Result<Arc<str>, Trouble>) {
        let Some((.., typed)) = self.asking.take_if(|(at, ..)| *at == number) else {
            return;
        };
        let user = match answer {
            Ok(user) => user,
            Err(trouble) if typed.is_some() => {
                self.view.link = trouble.into();
                // The one from before goes on.
                return self.send_now();
            }
            Err(trouble) => return self.went_wrong(trouble),
        };
        let is_new = typed.is_some();
        let kept = typed.or_else(|| self.kept.take()).map(|kept| Kept {
            user: user.to_string(),
            ..kept
        });
        if is_new && let Some(Err(error)) = kept.as_ref().map(|kept| self.secrets.write(NAME, kept))
        {
            self.view.link = not_kept(&error);
            return;
        }
        self.kept = kept;
        // What is on its way was signed with the token from before.
        self.sending = None;
        self.is_typed = false;
        self.works();
        self.send();
    }

    fn works(&mut self) {
        self.pause = SOON;
        self.again = None;
        self.is_refused = false;
        if !self.is_typed {
            self.look();
            self.view.link = Link::Ready;
        }
    }

    /// Shows it, and tries again later if that may help.
    fn went_wrong(&mut self, trouble: Trouble) {
        self.is_refused = matches!(trouble, Trouble::Refused);
        if !self.is_typed {
            self.view.link = trouble.into();
        }
        if !self.is_refused && !self.waiting.is_empty() && self.kept.is_some() {
            self.again = Some(Instant::now() + self.pause);
            self.pause = (self.pause * 2).min(LATE);
        }
    }

    // What was listened to.

    /// Takes what happened to a song.
    pub(crate) fn tell(&mut self, report: &Report, store: &Store) {
        if self.kept.is_none() {
            return;
        }
        match report {
            Report::Started(track) => self.say(track),
            Report::Heard(track, began) => {
                let short = track.duration.is_some_and(|length| length < SHORTEST);
                let Some(listen) = listen(track, *began).filter(|_| !short) else {
                    return;
                };
                self.waiting.push_back(listen);
                self.save(store);
                self.pause = SOON;
                self.send_now();
            }
            Report::At { .. } | Report::Stopped { .. } => {}
        }
    }

    /// Says what plays now. If that does not work it is not worth another try.
    fn say(&mut self, track: &Track) {
        self.saying = None;
        let (Some(kept), Some(listen)) = (&self.kept, listen(track, SystemTime::now())) else {
            return;
        };
        if self.is_refused {
            return;
        }
        let kept = kept.clone();
        let mut listen = about(&listen);
        if let Some(listen) = listen.as_object_mut() {
            listen.remove("listened_at");
        }
        let guard = self.start(move |client, cancel| {
            let _ = submit(client, &kept, "playing_now", &[listen], cancel);
        });
        self.saying = Some(guard);
    }

    /// Sends what waits, unless the token was refused: then it has to be typed again first.
    pub(crate) fn send_now(&mut self) {
        if !self.is_refused && self.asking.is_none() {
            self.send();
        }
    }

    fn send(&mut self) {
        let Some(kept) = self.kept.clone().filter(|_| self.sending.is_none()) else {
            return;
        };
        self.again = None;
        let listens: Vec<_> = self.waiting.iter().take(self.most).map(about).collect();
        let count = listens.len();
        if count == 0 {
            return;
        }
        self.last_number += 1;
        let (number, inbox) = (self.last_number, self.inbox.clone());
        let guard = self.start(move |client, cancel| {
            let kind = if count == 1 { "single" } else { "import" };
            let answer = submit(client, &kept, kind, &listens, cancel);
            if !cancel.is_cancelled() {
                let _ = inbox.send(Message::Listens(Event::Taken(number, answer)));
            }
        });
        self.sending = Some((number, guard, count));
    }

    fn taken(&mut self, number: u64, answer: Result<(), Trouble>, store: &Store) {
        let Some((.., count)) = self.sending.take_if(|(at, ..)| *at == number) else {
            return;
        };
        match answer {
            // One of them is at fault, and the others need not wait for it.
            Err(Trouble::Unfit) if count > 1 => self.most = count / 2,
            Ok(()) | Err(Trouble::Unfit) => {
                self.waiting.drain(..count.min(self.waiting.len()));
                self.most = (self.most * 2).min(BATCH);
                self.save(store);
                self.works();
            }
            Err(trouble) => return self.went_wrong(trouble),
        }
        self.send();
    }

    fn save(&mut self, store: &Store) {
        // Those that are on their way are the oldest. They stay until they have arrived or not.
        let first = self.sending.as_ref().map_or(0, |(.., count)| *count);
        while self.waiting.len() > MOST {
            self.waiting.remove(first);
        }
        self.view.waiting = self.waiting.len();
        store.save_listens(self.waiting.make_contiguous());
    }

    // Trying again.

    pub(crate) fn wake_at(&self) -> Option<Instant> {
        self.again
    }

    /// Tries again if it is time.
    pub(crate) fn tend(&mut self) {
        if self.again.is_some_and(|at| at <= Instant::now()) {
            self.again = None;
            self.send_now();
        }
    }

    /// Whether to look for a server again that was not there, because the window is used.
    pub(crate) fn is_worth_a_look(&self) -> bool {
        self.view.link == Link::Absent && self.tried.elapsed() >= SOON
    }
}

fn not_kept(error: &sung_store::StoreError) -> Link {
    let why = tr!("it cannot be saved: {error}", error);
    Link::Failed(Problem::Other(why.into()))
}

/// An address as it is kept, or why it cannot be used.
fn place(typed: &str) -> Result<Arc<str>, &'static str> {
    let place = address(typed).ok_or(tr!("that is not an address"))?;
    // The token would go out for everybody on the way to read, and with it what is listened to.
    if place.starts_with("http://") && !is_near(&place) {
        return Err(tr!("it needs https, or others can read the token"));
    }
    Ok(place)
}

/// Whether an address is one in the house.
fn is_near(place: &str) -> bool {
    let rest = place.split_once("://").map_or(place, |(_, rest)| rest);
    let rest = rest.split('/').next().unwrap_or_default();
    let host = match rest.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => rest.split(':').next().unwrap_or_default(),
    };
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => {
            let ends = [".local", ".lan", ".home", ".home.arpa", ".internal"];
            !host.contains('.') || ends.iter().any(|end| host.ends_with(end))
        }
    }
}

/// A song in the form that waits. `None` without a title or an artist: the server wants both.
fn listen(track: &Track, began: SystemTime) -> Option<SavedListen> {
    let at = began.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let (title, artist) = (track.title.trim(), track.artist_line());
    let artist = artist.trim();
    if title.is_empty() || artist.is_empty() {
        return None;
    }
    Some(SavedListen {
        at,
        title: title.to_owned(),
        artist: artist.to_owned(),
        album: track.album.as_ref().map(|album| album.title.to_string()),
        seconds: track.duration.map(|length| length.as_secs()),
    })
}

/// A listen as the server wants it.
fn about(listen: &SavedListen) -> Value {
    let album = listen.album.as_ref().filter(|album| !album.is_empty());
    let seconds = listen.seconds.filter(|seconds| *seconds > 0);
    let known = [
        ("track_name", Some(json!(listen.title))),
        ("artist_name", Some(json!(listen.artist))),
        ("release_name", album.map(|album| json!(album))),
        (
            "additional_info",
            seconds.map(|seconds| json!({ "duration": seconds })),
        ),
    ];
    let known = known
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_owned(), value?)));
    let song: serde_json::Map<_, _> = known.collect();
    json!({"listened_at": listen.at, "track_metadata": song})
}

/// Whom a token belongs to.
fn who(client: &Client, kept: &Kept, cancel: &Cancel) -> Result<Arc<str>, Trouble> {
    #[derive(Deserialize)]
    struct Answer {
        valid: bool,
        #[serde(default)]
        user_name: String,
    }
    let answer = ask(client, kept, "validate-token", Method::Get, cancel)?;
    // Another program that answers everything with a page of its own is no such server.
    let answer: Answer = serde_json::from_slice(&answer)
        .map_err(|_| Trouble::Other(tr!("nobody there takes listens").to_owned()))?;
    if answer.valid {
        Ok(answer.user_name.into())
    } else {
        Err(Trouble::Refused)
    }
}

fn submit(
    client: &Client,
    kept: &Kept,
    kind: &str,
    listens: &[Value],
    cancel: &Cancel,
) -> Result<(), Trouble> {
    let body = json!({"listen_type": kind, "payload": listens}).to_string();
    let method = Method::Post(body.as_bytes());
    ask(client, kept, "submit-listens", method, cancel)?;
    Ok(())
}

fn ask(
    client: &Client,
    kept: &Kept,
    what: &str,
    method: Method<'_>,
    cancel: &Cancel,
) -> Result<Vec<u8>, Error> {
    let question = Question {
        url: &format!("{}/1/{what}", kept.address),
        headers: &[
            ("Authorization", &format!("Token {}", kept.token)),
            ("Content-Type", "application/json"),
        ],
        method,
    };
    client.ask(&question, LIMITS, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_tried_again_ever_later_and_only_while_something_waits() {
        let home = tempfile::tempdir().unwrap();
        let dirs = sung_store::Dirs {
            config: home.path().join("config"),
            data: home.path().join("data"),
            old: None,
        };
        let (store, _) = Store::open(&dirs, |_| {}).unwrap();
        let secrets = Secrets::under(home.path());
        // Nobody listens there.
        let kept = Kept {
            address: "http://127.0.0.1:9".to_owned(),
            user: "me".to_owned(),
            token: "word".to_owned(),
        };
        secrets.write(NAME, &kept).unwrap();
        let listen = SavedListen {
            at: 1,
            title: "One".to_owned(),
            artist: "Somebody".to_owned(),
            album: None,
            seconds: None,
        };
        let (inbox, messages) = std::sync::mpsc::channel();
        let open =
            |waiting| Listens::new(secrets.clone(), Client::new("test"), waiting, inbox.clone());
        let mut listens = open(vec![listen]);
        assert_eq!(listens.view().link, Link::Connecting);
        for minutes in [1, 2, 4, 8, 16, 32, 60, 60] {
            let Ok(Message::Listens(event)) = messages.recv() else {
                panic!("something else");
            };
            let before = Instant::now();
            listens.told(event, &store);
            assert_eq!(listens.view().link, Link::Absent);
            let wait = listens.wake_at().unwrap() - before;
            let wanted = Duration::from_mins(minutes);
            assert!(wait.abs_diff(wanted) < SOON / 2, "{wait:?} {wanted:?}");
            // It is time.
            listens.tend();
            assert!(listens.sending.is_none());
            listens.again = Some(Instant::now());
            listens.tend();
            assert!(listens.sending.is_some() && listens.wake_at().is_none());
        }
        drop(listens);
        while messages.try_recv().is_ok() {}
        let mut listens = open(Vec::new());
        let Ok(Message::Listens(event)) = messages.recv() else {
            panic!("something else");
        };
        listens.told(event, &store);
        assert_eq!(
            (&listens.view().link, listens.wake_at()),
            (&Link::Absent, None)
        );
    }

    #[test]
    fn a_token_goes_over_https_or_stays_in_the_house() {
        for fine in [
            "https://api.listenbrainz.org/",
            "https://example.org/apis/listenbrainz",
            "http://localhost:7000",
            "http://nas",
            "http://nas.local:42010/api",
            "http://192.168.1.5",
            "http://[fd00::1]:80/x",
        ] {
            assert!(place(fine).is_ok(), "{fine}");
        }
        for not in [
            "http://api.listenbrainz.org",
            "http://93.184.216.34",
            "http://local.example.org",
            "http://[2606::1]",
            "example.org",
            "ftp://nas",
            "",
        ] {
            assert!(place(not).is_err(), "{not}");
        }
    }
}
