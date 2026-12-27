//! Shows a film while somebody looks.

use std::io::Read as _;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex, MutexGuard};
use sung_process::{Killer, Program, Running};

use crate::film::{Film, name};

/// How long after the last look the film goes on.
const LINGER: Duration = Duration::from_millis(500);
/// The thread needs little: the pictures are not on its stack.
const STACK: usize = 256 * 1024;
/// Pictures that are kept to be filled again: the one that is shown, the one the interface still
/// has, and the next.
const SPARE: usize = 3;
/// The most memory `ffmpeg` may ask for in one piece. A picture of 4096 by 4096 needs 67 MB.
pub(crate) const PIECE: &str = "268435456";

/// One picture of a film.
#[derive(Clone, Debug)]
pub struct Picture {
    /// Counts up over all films, so another number is another picture.
    pub number: u64,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// Red, green, blue and alpha, row by row from the top.
    pub pixels: Arc<[u8]>,
}

/// Shows a film on its [`Screen`]. Dropping it ends its thread and its program.
#[derive(Debug)]
pub struct Projector {
    room: Arc<Room>,
    thread: Option<JoinHandle<()>>,
}

/// Where the film is seen. Clones show the same.
#[derive(Clone, Debug)]
pub struct Screen(Arc<Room>);

#[derive(Debug, Default)]
struct Room {
    state: Mutex<State>,
    /// Somebody looks again, the film is another one, or it is over.
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    film: Option<Film>,
    /// Counts films, so that a picture of the last one is recognised.
    reel: u64,
    /// When somebody looked last.
    looked: Option<Instant>,
    /// How far the film was when nobody looked any more.
    at: Duration,
    /// Nothing can be read from it, so it is not tried again.
    is_blank: bool,
    picture: Option<Picture>,
    number: u64,
    /// The program that reads the film.
    killer: Option<Killer>,
    is_over: bool,
}

impl State {
    fn is_watched(&self) -> bool {
        let looked = self.looked;
        self.film.is_some()
            && !self.is_blank
            && looked.is_some_and(|looked| looked.elapsed() < LINGER)
    }

    fn is_on(&self, reel: u64) -> bool {
        !self.is_over && self.reel == reel
    }
}

impl Projector {
    /// One without a film. Nothing runs until there is one.
    pub fn new() -> Self {
        Self {
            room: Arc::default(),
            thread: None,
        }
    }

    /// Where it is seen.
    pub fn screen(&self) -> Screen {
        Screen(Arc::clone(&self.room))
    }

    /// Shows this film from its beginning, or nothing. The same one again goes on.
    pub fn show(&mut self, film: Option<Film>) {
        let mut state = self.room.state.lock();
        if state.film == film {
            return;
        }
        state.film = film;
        state.reel += 1;
        state.at = Duration::ZERO;
        state.is_blank = false;
        state.picture = None;
        if let Some(killer) = state.killer.take() {
            killer.kill();
        }
        self.room.changed.notify_all();
        let is_needed = state.film.is_some() && self.thread.is_none();
        drop(state);
        if is_needed {
            let room = Arc::clone(&self.room);
            let thread = std::thread::Builder::new()
                .name("film".into())
                .stack_size(STACK)
                .spawn(move || room.run());
            // Without one the cover stands still, and the next film tries again.
            self.thread = thread.ok();
        }
    }
}

impl Default for Projector {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Projector {
    fn drop(&mut self) {
        let mut state = self.room.state.lock();
        state.is_over = true;
        state.picture = None;
        if let Some(killer) = state.killer.take() {
            killer.kill();
        }
        self.room.changed.notify_all();
        drop(state);
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

impl Screen {
    /// The picture that is on now. Looking is what makes the film go on; it stops by itself half
    /// a second after the last look, and goes on from there. Never blocks.
    pub fn look(&self) -> Option<Picture> {
        let mut state = self.0.state.lock();
        let was_watched = state.is_watched();
        state.looked = Some(Instant::now());
        if !was_watched && state.is_watched() {
            self.0.changed.notify_all();
        }
        state.picture.clone()
    }
}

/// How a film stopped.
enum End {
    /// It was read to its end.
    Through,
    /// Nobody looks, or it is not the film any more.
    Left,
}

impl Room {
    /// The thread: shows whatever film is there while it is watched, and otherwise sleeps without
    /// waking up.
    fn run(&self) {
        let mut spare = Vec::new();
        loop {
            let mut state = self.state.lock();
            while !state.is_over && !state.is_watched() {
                self.changed.wait(&mut state);
            }
            if state.is_over {
                return;
            }
            let (film, reel, at) = (state.film.clone(), state.reel, state.at);
            drop(state);
            let Some(film) = film else { continue };
            let mut shown = 0;
            let end = self.play(&film, reel, at, &mut shown, &mut spare);
            let mut state = self.state.lock();
            state.killer = None;
            if state.is_on(reel) && matches!(end, End::Through) {
                // One that does not go round by itself begins again. One without a picture is
                // damaged.
                state.at = Duration::ZERO;
                state.is_blank = shown == 0 && at.is_zero();
            }
        }
    }

    /// Reads a film and shows its pictures at their time. `shown` counts them.
    fn play(
        &self,
        film: &Film,
        reel: u64,
        at: Duration,
        shown: &mut u32,
        spare: &mut Vec<Arc<[u8]>>,
    ) -> End {
        let Ok(mut running) = start(film, at) else {
            return End::Through;
        };
        {
            let mut state = self.state.lock();
            if !state.is_on(reel) {
                return End::Left;
            }
            state.killer = Some(running.killer());
        }
        let Some(mut output) = running.take_output() else {
            return End::Through;
        };
        let size = film.width as usize * film.height as usize * 4;
        // The first picture is shown when it is there, and the time runs from then on.
        let mut due: Option<Instant> = None;
        loop {
            let mut pixels = blank(spare, size);
            let Some(place) = Arc::get_mut(&mut pixels) else {
                return End::Left;
            };
            if output.read_exact(place).is_err() {
                return End::Through;
            }
            let mut state = self.state.lock();
            loop {
                if !state.is_on(reel) {
                    return End::Left;
                }
                if !state.is_watched() {
                    state.at = film.place(at + film.step * *shown);
                    return End::Left;
                }
                match due {
                    Some(due) if Instant::now() < due => {
                        self.changed.wait_until(&mut state, due);
                    }
                    _ => break,
                }
            }
            let now = Instant::now();
            // A little late is made up for. After more than that the film goes on from now, so
            // that it never runs.
            let in_time = due.filter(|due| now.duration_since(*due) < film.step);
            due = Some(in_time.unwrap_or(now) + film.step);
            state.number += 1;
            state.picture = Some(Picture {
                number: state.number,
                width: film.width,
                height: film.height,
                pixels: Arc::clone(&pixels),
            });
            *shown = shown.saturating_add(1);
            MutexGuard::unlock_fair(state);
            keep(spare, pixels, SPARE);
        }
    }
}

/// Memory for a picture: that of one nobody has any more, or new.
pub(crate) fn blank(spare: &mut Vec<Arc<[u8]>>, size: usize) -> Arc<[u8]> {
    spare.retain(|pixels| pixels.len() == size);
    let free = spare
        .iter()
        .position(|pixels| Arc::strong_count(pixels) == 1);
    free.map_or_else(|| vec![0; size].into(), |free| spare.swap_remove(free))
}

/// Puts the memory of a picture where [`blank`] finds it, `most` of them at a time.
pub(crate) fn keep(spare: &mut Vec<Arc<[u8]>>, pixels: Arc<[u8]>, most: usize) {
    if spare.len() >= most {
        spare.remove(0);
    }
    spare.push(pixels);
}

/// Starts reading a film `at` this place. It is written as fast as it is taken, so the program
/// waits for its pipe most of the time.
fn start(film: &Film, at: Duration) -> Result<Running, sung_process::Error> {
    let mut program = Program::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-max_alloc",
            PIECE,
        ])
        .args(["-protocol_whitelist", "file,pipe", "-f", film.kind]);
    if film.turns() {
        let from = format!("{:.3}", at.as_secs_f64());
        program = program.args(["-stream_loop", "-1", "-ss", &from]);
    }
    let rate = film.step.as_secs_f64().recip();
    let shape = format!(
        "fps={rate:.3},scale={}:{}:flags=bilinear,format=rgba",
        film.width, film.height
    );
    program
        .arg("-i")
        .arg(name(&film.path))
        .args(["-map", "0:v:0", "-vf", &shape])
        // One for what is handed over too. Left alone, it begins one for each core at each of the
        // three places, and they wake each other for a picture this small.
        .args(["-threads", "1", "-f", "rawvideo", "pipe:1"])
        .spawn()
}
