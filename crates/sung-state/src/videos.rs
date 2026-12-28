//! The video of the current song, to be watched in place of its cover.
//!
//! A song of the catalogue may be a video itself, or the catalogue has one that was made for it.
//! Nobody is asked about that before somebody wants to watch: then the site is asked for videos of
//! the song, and where the pictures of the right one are. The sound is the song's as ever, and the
//! pictures follow its clock.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use sung_catalog::{Catalog, Error, Finding, Pictures, Ticket, Video as Found};
use sung_covers::{Canvas, Cinema, Reel, Song};
use sung_model::{Frame, Showing, Source, Track, TrackId, Video};
use sung_net::Client;

use crate::core::Message;
use crate::films::is_scene;
use crate::kept::Kept;

/// The most lines of a picture. With 1080 each second costs twice as much, and it is not seen from
/// where one looks at a window full of film.
const LINES: u32 = 720;
/// How far the length of a video may be off that of the song. One that is further off was cut
/// another way, and its pictures would belong to other words.
const TOLERANCE: Duration = Duration::from_secs(2);
/// The most songs of which it is remembered which video they have, until the program ends.
const FINDS: usize = 300;

/// What the site said about the video of a song.
#[derive(Debug)]
pub(crate) enum Answer {
    /// Those that some words find.
    Found(Result<Vec<Found>, Error>),
    /// Where the pictures of one are.
    Pictures(Result<Option<Pictures>, Error>),
}

/// The video that a song has.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Which {
    id: Arc<str>,
    /// It is what one hears, so there is no need to compare them.
    is_own: bool,
}

/// Where the video is seen from outside the engine's thread.
#[derive(Clone, Debug)]
pub(crate) struct Seat {
    canvas: Canvas,
    /// The number of the song of which the engine knows that somebody looks, and of the one of
    /// which it knows that its video is lost.
    known: Arc<AtomicU64>,
    lost: Arc<AtomicU64>,
    now: Arc<AtomicU64>,
    inbox: Sender<Message>,
}

impl Seat {
    /// See [`Engine::watch`](crate::Engine::watch).
    pub(crate) fn watch(&self, at: Duration, rate: f32) -> Option<Showing> {
        let number = self.now.load(Ordering::Relaxed);
        if self.known.swap(number, Ordering::Relaxed) != number {
            let _ = self.inbox.send(Message::Watching(number));
        }
        let look = self.canvas.look(at, rate);
        if self.canvas.is_blank() && self.lost.swap(number, Ordering::Relaxed) != number {
            let _ = self.inbox.send(Message::Lost(number));
        }
        let picture = look.picture?;
        Some(Showing {
            frame: Frame {
                number: picture.number,
                width: picture.width,
                height: picture.height,
                pixels: picture.pixels,
            },
            at: look.at,
            is_right: look.is_right,
            next: look.next,
        })
    }
}

/// A question to the site. Dropping it withdraws it.
#[derive(Debug)]
enum Asked {
    Videos { _ticket: Ticket },
    Pictures { _finding: Finding },
}

#[derive(Debug)]
pub(crate) struct Videos {
    catalog: Arc<Catalog>,
    inbox: Sender<Message>,
    cinema: Cinema,
    seat: Seat,
    /// Videos are to be seen at all.
    is_wanted: bool,
    song: Option<Arc<Track>>,
    /// Counts what is looked at, so that a late answer about another one is recognised.
    number: u64,
    finds: Kept<Option<Which>>,
    which: Option<Which>,
    /// Its address was asked for once more, because it had stopped working.
    is_again: bool,
    asked: Option<Asked>,
    view: Video,
}

impl Videos {
    pub(crate) fn new(catalog: Arc<Catalog>, client: Client, inbox: Sender<Message>) -> Self {
        let cinema = Cinema::new(client);
        let seat = Seat {
            canvas: cinema.canvas(),
            known: Arc::default(),
            lost: Arc::default(),
            now: Arc::new(AtomicU64::new(1)),
            inbox: inbox.clone(),
        };
        Self {
            catalog,
            inbox,
            cinema,
            seat,
            is_wanted: false,
            song: None,
            number: 1,
            finds: Kept::new(Vec::new(), FINDS),
            which: None,
            is_again: false,
            asked: None,
            view: Video::None,
        }
    }

    pub(crate) fn seat(&self) -> Seat {
        self.seat.clone()
    }

    pub(crate) fn view(&self) -> Video {
        self.view
    }

    /// Whether videos are to be seen from now on. Without that nothing of one is kept.
    pub(crate) fn want(&mut self, is_wanted: bool) {
        if std::mem::replace(&mut self.is_wanted, is_wanted) && !is_wanted {
            self.begin();
        }
    }

    /// Turns to the current song.
    pub(crate) fn follow(&mut self, track: Option<&Arc<Track>>) {
        if self.song.as_ref().map(|song| &song.id) != track.map(|track| &track.id) {
            self.song = track.cloned();
            self.begin();
        }
    }

    fn begin(&mut self) {
        self.number += 1;
        self.seat.now.store(self.number, Ordering::Relaxed);
        self.asked = None;
        self.which = None;
        self.is_again = false;
        self.cinema.show(None);
        let song = self.song.as_ref();
        let may = song.is_some_and(|song| {
            song.source == Source::YouTube && self.finds.get(&song.id) != Some(&None)
        });
        self.view = if may { Video::Maybe } else { Video::None };
    }

    /// Somebody wants to see the video of the song with this number.
    pub(crate) fn watching(&mut self, number: u64) {
        if number != self.number || self.view != Video::Maybe {
            return;
        }
        let Some(song) = self.song.clone() else {
            return;
        };
        self.view = Video::Looking;
        if let Some(Some(which)) = self.finds.get(&song.id).cloned() {
            return self.fetch(which);
        }
        // A picture out of a video is what only a video has.
        if song.art.as_ref().is_some_and(is_scene) {
            return self.found(Some(own(&song.id)));
        }
        let Some(wanted) = Song::of(&song) else {
            return self.found(None);
        };
        let inbox = self.inbox.clone();
        let words = format!("{} {}", wanted.artist, wanted.title);
        let ticket = self.catalog.videos(&words, move |found| {
            let _ = inbox.send(Message::Video(number, Answer::Found(found)));
        });
        self.asked = Some(Asked::Videos { _ticket: ticket });
    }

    /// Knows now which video the song has.
    fn found(&mut self, which: Option<Which>) {
        if let Some(song) = &self.song {
            self.finds.put(&song.id, Some(which.clone()));
        }
        match which {
            Some(which) => self.fetch(which),
            None => self.nothing(),
        }
    }

    /// Asks where its pictures are.
    fn fetch(&mut self, which: Which) {
        let (inbox, number) = (self.inbox.clone(), self.number);
        let finding = self.catalog.pictures(&which.id, LINES, move |pictures| {
            let _ = inbox.send(Message::Video(number, Answer::Pictures(pictures)));
        });
        self.which = Some(which);
        self.asked = Some(Asked::Pictures { _finding: finding });
    }

    fn nothing(&mut self) {
        self.asked = None;
        self.view = Video::None;
        self.cinema.show(None);
    }

    pub(crate) fn arrived(&mut self, number: u64, answer: Answer) {
        if number != self.number {
            return;
        }
        self.asked = None;
        match answer {
            Answer::Found(Ok(videos)) => {
                let which = self.song.as_deref().and_then(|song| choose(song, &videos));
                self.found(which);
            }
            Answer::Pictures(Ok(pictures)) => {
                let is_own = self.which.as_ref().is_some_and(|which| which.is_own);
                let length = self.song.as_ref().and_then(|song| song.duration);
                let fits = |pictures: &Pictures| is_own || is_near(length, pictures.duration);
                match pictures.filter(fits) {
                    Some(pictures) => {
                        self.cinema.show(Some(reel(pictures)));
                        // Should these not work either, it is said again.
                        self.seat.lost.store(0, Ordering::Relaxed);
                        self.view = Video::There;
                    }
                    None => self.nothing(),
                }
            }
            // No connection, or the site wants to be left alone. The next time the song is on, it
            // may be another thing.
            Answer::Found(Err(_)) | Answer::Pictures(Err(_)) => self.nothing(),
        }
    }

    /// The pictures could not be fetched. An address stops working after some hours, and a new one
    /// is asked for once.
    pub(crate) fn lost(&mut self, number: u64) {
        if number != self.number || self.view != Video::There {
            return;
        }
        // Said of the last address, by somebody who looked just before there was this one.
        if !self.seat.canvas.is_blank() {
            self.seat.lost.store(0, Ordering::Relaxed);
            return;
        }
        let which = self.which.take().filter(|_| !self.is_again);
        self.is_again = true;
        match which {
            Some(which) => {
                self.view = Video::Looking;
                self.fetch(which);
            }
            None => self.nothing(),
        }
    }
}

fn own(id: &TrackId) -> Which {
    Which {
        id: Arc::clone(&id.0),
        is_own: true,
    }
}

fn is_near(one: Option<Duration>, other: Option<Duration>) -> bool {
    one.zip(other)
        .is_some_and(|(one, other)| one.abs_diff(other) <= TOLERANCE)
}

/// The video of a song, out of those that its name finds: it itself if it is one, or else the first
/// that was made for it and is as long.
fn choose(song: &Track, videos: &[Found]) -> Option<Which> {
    if videos.iter().any(|video| video.track.id == song.id) {
        return Some(own(&song.id));
    }
    let wanted = Song::of(song)?;
    let mut videos = videos.iter();
    let video = videos.find(|video| {
        video.is_official
            && is_near(song.duration, video.track.duration)
            && wanted.is_shown_by(&video.track)
    })?;
    Some(Which {
        id: Arc::clone(&video.track.id.0),
        is_own: false,
    })
}

fn reel(pictures: Pictures) -> Reel {
    Reel {
        url: pictures.url,
        headers: pictures.headers,
        head: pictures.head,
        index: pictures.index,
        width: pictures.width,
        height: pictures.height,
        rate: pictures.rate,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Instant;

    use sung_catalog::Config;
    use sung_model::ArtistRef;

    use super::*;

    fn track(id: &str, title: &str, artist: &str, seconds: u64) -> Track {
        Track {
            id: TrackId(id.into()),
            source: Source::YouTube,
            remote: id.into(),
            title: title.into(),
            artists: vec![ArtistRef {
                name: artist.into(),
                id: None,
            }],
            album: None,
            duration: Some(Duration::from_secs(seconds)),
            art: None,
            explicit: false,
        }
    }

    fn video(id: &str, title: &str, artist: &str, seconds: u64) -> Found {
        Found {
            track: track(id, title, artist, seconds),
            is_official: true,
        }
    }

    #[test]
    fn the_right_video_is_chosen_or_none() {
        let song = track("song", "Teardrop", "Massive Attack", 285);
        let chosen = |videos: &[Found]| choose(&song, videos).map(|which| which.id.to_string());
        let good = video("good", "Teardrop (Official Video)", "Massive Attack", 284);
        for (what, other) in [
            ("another title", video("no", "Angel", "Massive Attack", 285)),
            (
                "a concert",
                video("no", "Teardrop (Live)", "Massive Attack", 285),
            ),
            (
                "another artist",
                video("no", "Teardrop", "Newton Faulkner", 285),
            ),
            ("longer", video("no", "Teardrop", "Massive Attack", 288)),
            ("shorter", video("no", "Teardrop", "Massive Attack", 282)),
            ("a picture that stands still", {
                let mut still = video("no", "Teardrop", "Massive Attack", 285);
                still.is_official = false;
                still
            }),
        ] {
            assert_eq!(chosen(std::slice::from_ref(&other)), None, "{what}");
            assert_eq!(
                chosen(&[other, good.clone()]).as_deref(),
                Some("good"),
                "{what}"
            );
        }
        for title in [
            "Massive Attack - Teardrop",
            "Massive Attack: Teardrop [Official Music Video]",
        ] {
            let video = video("yes", title, "Massive Attack", 287);
            assert_eq!(chosen(&[video]).as_deref(), Some("yes"), "{title}");
        }
        // One that is a video itself is what one hears, whoever put it there.
        let mut own = video("song", "whatever", "Somebody", 9);
        own.is_official = false;
        let which = choose(&song, &[good, own]).unwrap();
        assert!(which.is_own && *which.id == *"song");
        assert_eq!(chosen(&[]), None);
    }

    /// Looks until the engine is told that nothing can be seen.
    fn until_lost(seat: &Seat, inbox: &Receiver<Message>) {
        let begun = Instant::now();
        loop {
            assert!(seat.watch(Duration::ZERO, 1.0).is_none());
            if inbox
                .try_iter()
                .any(|said| matches!(said, Message::Lost(_)))
            {
                return;
            }
            assert!(begun.elapsed() < Duration::from_secs(20), "nobody says it");
            std::thread::park_timeout(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_late_word_about_the_last_address_does_not_take_the_new_one_away() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new("test");
        // Nobody answers it, and what it says about that is passed over.
        let catalog = Catalog::new(Config {
            client: client.clone(),
            python: "there-is-no-such-program".into(),
            directory: dir.path().into(),
            modules: None,
            renewed: None,
            idle: Duration::from_secs(1),
            site: None,
            sound_site: None,
        });
        let (send, inbox) = channel();
        let mut videos = Videos::new(Arc::new(catalog.unwrap()), client, send);
        videos.want(true);
        videos.follow(Some(&Arc::new(track("song", "Song", "Somebody", 30))));
        let (seat, number) = (videos.seat(), videos.number);
        videos.watching(number);
        let found = video("video", "Song", "Somebody", 30);
        videos.arrived(number, Answer::Found(Ok(vec![found])));
        // Without a width they cannot be read, which shows as soon as somebody looks.
        let pictures = |name: &str| {
            Answer::Pictures(Ok(Some(Pictures {
                url: name.into(),
                headers: Vec::new(),
                duration: Some(Duration::from_secs(30)),
                head: 0..=9,
                index: 10..=19,
                width: 0,
                height: 16,
                rate: 25,
            })))
        };
        videos.arrived(number, pictures("old"));
        until_lost(&seat, &inbox);
        videos.lost(number);
        assert_eq!(videos.view(), Video::Looking);
        // For so long after a look they would be fetched at once.
        std::thread::park_timeout(Duration::from_secs(1));
        videos.arrived(number, pictures("new"));
        videos.lost(number);
        assert_eq!(videos.view(), Video::There, "nobody has looked at it yet");
        until_lost(&seat, &inbox);
        videos.lost(number);
        assert_eq!(videos.view(), Video::None);
    }

    #[test]
    fn a_length_that_is_not_known_is_not_the_same() {
        let second = Duration::from_secs(1);
        assert!(is_near(Some(second * 10), Some(second * 12)));
        assert!(!is_near(Some(second * 10), Some(second * 13)));
        assert!(!is_near(None, Some(second)) && !is_near(None, None));
    }
}
