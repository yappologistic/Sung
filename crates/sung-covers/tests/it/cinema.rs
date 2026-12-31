//! A film whose every picture says which one it is, fetched in pieces from a small server.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sung_covers::{Canvas, Cinema, Look, Reel};
use sung_net::Client;
use sung_testkit::{Film, film, number_in_film};

use crate::{PARTS, programs, threads};

const PATIENCE: Duration = Duration::from_secs(20);
/// As far as a picture may be off its moment.
const OFF: Duration = Duration::from_millis(80);
const STEP: Duration = Duration::from_millis(40);

/// Which picture it is.
fn number(look: &Look) -> u32 {
    let picture = look.picture.as_ref().unwrap();
    assert_eq!((picture.width, picture.height), (Film::WIDTH, Film::HEIGHT));
    number_in_film(&picture.pixels)
}

#[derive(Default)]
struct State {
    asked: Vec<(u64, u64)>,
    /// Answers to give before it is good again.
    refuses: usize,
    code: u16,
    slow: Duration,
}

struct Server {
    address: String,
    state: Arc<Mutex<State>>,
}

impl Server {
    fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/film", listener.local_addr().unwrap());
        let state: Arc<Mutex<State>> = Arc::default();
        let theirs = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let state = Arc::clone(&theirs);
                std::thread::spawn(move || serve(stream.unwrap(), &state).ok());
            }
        });
        Self { address, state }
    }

    fn reel(&self) -> Reel {
        let film = film();
        Reel {
            url: self.address.clone(),
            headers: vec![("X-Who".into(), "me".into())],
            head: film.head.clone(),
            index: film.index.clone(),
            width: Film::WIDTH,
            height: Film::HEIGHT,
            rate: Film::RATE,
        }
    }

    fn asked(&self) -> Vec<(u64, u64)> {
        self.state.lock().asked.clone()
    }

    fn bytes(&self) -> u64 {
        self.asked().iter().map(|(from, to)| to - from + 1).sum()
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    while let Some(Ok(_)) = lines.next() {
        let head = lines.by_ref().map_while(Result::ok);
        let head: HashMap<String, String> = head
            .take_while(|line| !line.is_empty())
            .filter_map(|line| {
                let (name, value) = line.split_once(": ")?;
                Some((name.to_lowercase(), value.to_owned()))
            })
            .collect();
        assert_eq!(head["x-who"], "me");
        let range = head["range"].strip_prefix("bytes=").unwrap();
        let (from, to) = range.split_once('-').unwrap();
        let (from, to): (u64, u64) = (from.parse().unwrap(), to.parse().unwrap());
        let (code, slow) = {
            let mut state = state.lock();
            state.asked.push((from, to));
            let refuses = state.refuses > 0;
            state.refuses = state.refuses.saturating_sub(1);
            (if refuses { state.code } else { 206 }, state.slow)
        };
        std::thread::sleep(slow);
        let [from, to] = [from, to].map(|at| usize::try_from(at).unwrap());
        let bytes = &film().bytes[from..=to];
        let bytes = if code == 206 { bytes } else { &[] };
        write!(
            stream,
            "HTTP/1.1 {code} X\r\nContent-Length: {}\r\n\r\n",
            bytes.len()
        )?;
        stream.write_all(bytes)?;
    }
    Ok(())
}

fn cinema() -> Cinema {
    Cinema::new(Client::new("test"))
}

/// A song that plays, for a while.
struct Song {
    at: Duration,
    since: Instant,
    rate: f32,
}

impl Song {
    fn from(at: Duration, rate: f32) -> Self {
        Self {
            at,
            since: Instant::now(),
            rate,
        }
    }

    fn now(&self) -> Duration {
        self.at + self.since.elapsed().mul_f32(self.rate)
    }

    /// Looks until the picture is the right one.
    fn catch_up(&self, canvas: &Canvas) -> Look {
        let begun = Instant::now();
        loop {
            let look = canvas.look(self.now(), self.rate);
            if look.is_right {
                return look;
            }
            assert!(begun.elapsed() < PATIENCE, "{look:?}");
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    /// Looks as an interface does, and returns how far each picture was off, sorted.
    fn watch(&self, canvas: &Canvas, long: Duration) -> Vec<Duration> {
        let begun = Instant::now();
        let mut off = Vec::new();
        while begun.elapsed() < long {
            let now = self.now();
            let look = canvas.look(now, self.rate);
            let shown = STEP * number(&look);
            assert_eq!(shown, look.at, "each is given out for its own moment");
            // From when it is due until the next one is.
            off.push(
                now.saturating_sub(shown + STEP)
                    .max(shown.saturating_sub(now)),
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        off.sort();
        off
    }
}

/// Half a second at a time, until the pictures were in step for all of one but for a few. A machine
/// that does ten other things makes them late, and one that is always late is found out.
fn assert_near(song: &Song, canvas: &Canvas, what: &str) {
    const TRIES: usize = 12;
    let mut off = Vec::new();
    let is_near = (0..TRIES).any(|_| {
        song.catch_up(canvas);
        off = song.watch(canvas, Duration::from_millis(500));
        off[off.len() * 95 / 100] <= OFF
    });
    assert!(is_near, "{what}: {off:?}");
}

fn until(what: &str, is_so: impl Fn() -> bool) {
    let begun = Instant::now();
    while !is_so() {
        assert!(begun.elapsed() < PATIENCE, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_pictures_follow_the_song() {
    let server = Server::open();
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    // From the beginning, from the middle of a piece, faster and slower, and after jumps.
    let mut before = Duration::ZERO;
    for (from, rate) in [(0.0, 1.0), (7.3, 1.0), (2.0, 2.0), (13.9, 0.5), (3.5, 1.0)] {
        let song = Song::from(Duration::from_secs_f64(from), rate);
        let begun = song.now();
        song.catch_up(&canvas);
        // Read anew, and not waited for until the song is about where the pictures were.
        let is_early = song.now() + Duration::from_millis(200) < before;
        assert!(begun >= before || is_early, "from {from}");
        assert_near(&song, &canvas, &format!("from {from} at {rate}"));
        let threads = threads();
        assert!(threads <= PARTS, "{threads}");
        before = song.now();
    }
}

#[test]
fn only_what_is_about_to_be_seen_is_fetched_and_only_while_somebody_looks() {
    let server = Server::open();
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    std::thread::sleep(Duration::from_millis(200));
    assert!(server.asked().is_empty(), "nobody has looked yet");
    let song = Song::from(Duration::from_secs(9), 1.0);
    song.catch_up(&canvas);
    song.watch(&canvas, Duration::from_millis(300));
    assert_eq!(programs().len(), 1);
    // The beginning, the piece it is in and those that wait. Never one from before.
    let asked = server.asked();
    assert!((2..=5).contains(&asked.len()), "{asked:?}");
    assert!(asked.windows(2).all(|two| two[0].1 < two[1].0), "{asked:?}");
    assert!(server.bytes() < film().bytes.len() as u64 / 2, "{asked:?}");
    // The song was paused: nobody asks any more.
    until("it ends", || programs().is_empty());
    let before = server.asked().len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(server.asked().len(), before);
    // What was there is there, and the picture has stayed.
    let song = Song::from(Duration::from_secs(9), 1.0);
    let still = canvas.look(song.now(), 1.0);
    assert!(still.picture.is_some());
    song.catch_up(&canvas);
    song.watch(&canvas, Duration::from_millis(100));
    let again = &server.asked()[before..];
    assert!(
        again.iter().all(|piece| !asked.contains(piece)),
        "{again:?}"
    );
    drop(cinema);
    assert_eq!(programs(), Vec::<u32>::new());
}

#[test]
fn a_song_that_is_paused_has_the_picture_of_where_it_is_put() {
    let server = Server::open();
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    for seconds in [3.0, 15.02, 4.98, 0.0, 19.9] {
        let song = Song::from(Duration::from_secs_f64(seconds), 0.0);
        let look = song.catch_up(&canvas);
        let off = song.now().abs_diff(STEP * number(&look));
        assert!(off <= OFF, "{seconds}: {off:?}");
        // One picture is all there is to see, so nothing goes on for it, however often one looks.
        until("it ends", || {
            assert!(canvas.look(song.now(), 0.0).is_right);
            programs().is_empty()
        });
    }
}

#[test]
fn a_film_that_is_shorter_than_the_song_keeps_its_last_picture() {
    let server = Server::open();
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    let song = Song::from(Duration::from_millis(19_700), 1.0);
    song.catch_up(&canvas);
    until("the last one", || {
        let look = canvas.look(song.now(), 1.0);
        number(&look) == Film::COUNT - 1 && song.now() > Duration::from_millis(20_200)
    });
    until("the program ends", || {
        canvas.look(song.now(), 1.0);
        programs().is_empty()
    });
    let look = canvas.look(song.now(), 1.0);
    assert!(look.is_right && !canvas.is_blank());
    // Back into it.
    let song = Song::from(Duration::from_secs(1), 1.0);
    let off = song.catch_up(&canvas).at.abs_diff(song.now());
    assert!(off <= OFF, "{off:?}");
}

#[test]
fn a_film_whose_end_comes_too_late_keeps_its_last_picture_too() {
    let server = Server::open();
    server.state.lock().slow = Duration::from_millis(700);
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    let song = Song::from(Duration::from_millis(19_350), 1.0);
    until("the last one", || {
        let look = canvas.look(song.now(), 1.0);
        look.picture.is_some() && number(&look) == Film::COUNT - 1 && look.is_right
    });
}

#[test]
fn what_is_refused_is_not_asked_for_again_and_a_stumble_is() {
    let server = Server::open();
    (server.state.lock().code, server.state.lock().refuses) = (403, 1);
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    until("it is given up", || {
        assert!(canvas.look(Duration::ZERO, 1.0).picture.is_none());
        canvas.is_blank()
    });
    for _ in 0..50 {
        canvas.look(Duration::ZERO, 1.0);
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(server.asked().len(), 1);
    // Shown once more, it is tried once more.
    (server.state.lock().code, server.state.lock().refuses) = (503, 2);
    cinema.show(Some(server.reel()));
    Song::from(Duration::ZERO, 1.0).catch_up(&canvas);
    assert_eq!(programs().len(), 1);
}

#[test]
fn another_one_leaves_nothing_of_the_last() {
    let server = Server::open();
    server.state.lock().slow = Duration::from_millis(150);
    let mut cinema = cinema();
    let canvas = cinema.canvas();
    cinema.show(Some(server.reel()));
    Song::from(Duration::from_secs(5), 1.0).catch_up(&canvas);
    let mut other = server.reel();
    other.rate = 10;
    cinema.show(Some(other));
    assert!(canvas.look(Duration::from_secs(5), 1.0).picture.is_none());
    Song::from(Duration::from_secs(5), 1.0).catch_up(&canvas);
    cinema.show(None);
    assert!(canvas.look(Duration::ZERO, 1.0).picture.is_none());
    until("its program ends", || programs().is_empty());
    // One that makes no sense is no reason to ask anybody. What the last had asked for may still be on
    // its way, so this one has a server of its own.
    let server = Server::open();
    let mut bad = server.reel();
    bad.width = 0;
    cinema.show(Some(bad));
    until("it is given up", || {
        canvas.look(Duration::ZERO, 1.0);
        canvas.is_blank()
    });
    assert!(server.asked().is_empty());
}
