//! Shows the video of a song in step with its sound.
//!
//! The sound is somebody else's, and the pictures follow it: whoever looks says where the song is,
//! and gets the picture of that moment. `ffmpeg` begins at the piece the moment is in and is read a
//! few pictures ahead. Those that come too late are passed over, and after a jump it begins anew.
//!
//! It decodes on the processor. With 1280 by 720 pixels that is half of the work, the other half is
//! turning them into red, green and blue; measured with a card that can do the first, the way there
//! and back cost as much as it saved, and each start took half a second longer.

use std::collections::VecDeque;
use std::io::Write as _;
use std::process::ChildStdin;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::{JoinHandle, ScopedJoinHandle};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex, MutexGuard};
use sung_net::{Cancel, Client};
use sung_process::{Killer, Program, Running};

use crate::projector::{PIECE, Picture, blank, keep};
use crate::reel::{Index, Reel, Trouble};

/// How long after the last look it goes on.
const LINGER: Duration = Duration::from_millis(500);
/// The threads need little: neither pictures nor pieces are on their stacks.
const STACK: usize = 256 * 1024;
/// Pictures that are read before their time. Each of 1280 by 720 has 3.7 MB.
const AHEAD: usize = 3;
/// Pictures whose memory is used again: those, the one that is shown, the one the interface still
/// has, the one that was passed over and the one that is read.
const SPARE: usize = AHEAD + 4;
/// So much earlier than what is on is no jump: the clock of a song is corrected now and then.
const BACK: Duration = Duration::from_millis(60);
/// A jump ahead by less than this is made by reading on, which is quicker than beginning anew. The
/// first picture of all may take longer than that to come.
const JUMP: Duration = Duration::from_secs(5);
const FIRST: Duration = Duration::from_secs(20);
/// Of pictures that are all too late, one is shown this often.
const LEAST: Duration = Duration::from_millis(250);
/// Pieces that are kept, so that nothing is fetched twice after a pause or a small jump back, and
/// the most bytes of them.
const KEPT: usize = 4;
const KEPT_BYTES: usize = 16 << 20;

/// What is to be seen at a moment of the song.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// The picture that is on. None while the first has yet to come.
    pub picture: Option<Picture>,
    /// The moment of the song it belongs to.
    pub at: Duration,
    /// Whether it is the one of the moment that was asked for, and not the last one there was.
    pub is_right: bool,
    /// When the next one is due, by the clock of the song, if that is there already.
    pub next: Option<Duration>,
}

/// Shows a video on its [`Canvas`]. Dropping it ends its threads and its program.
#[derive(Debug)]
pub struct Cinema {
    room: Arc<Room>,
    client: Client,
    thread: Option<JoinHandle<()>>,
}

/// Where the video is seen. Clones show the same.
#[derive(Clone, Debug)]
pub struct Canvas(Arc<Room>);

#[derive(Debug, Default)]
struct Room {
    state: Mutex<State>,
    /// Somebody looks, looks elsewhere, or it is over.
    changed: Condvar,
}

/// A picture and its moment.
#[derive(Debug)]
struct Shot {
    /// The run it is from.
    run: u64,
    at: Duration,
    picture: Picture,
}

/// Where the song was when somebody looked.
#[derive(Clone, Copy, Debug)]
struct Glance {
    at: Duration,
    rate: f32,
    when: Instant,
}

impl Glance {
    fn is_fresh(&self) -> bool {
        self.when.elapsed() < LINGER
    }

    /// Where the song is now.
    fn now(&self) -> Duration {
        self.at + self.when.elapsed().mul_f32(self.rate.max(0.0))
    }
}

/// What one run of the program has.
#[derive(Debug)]
struct Span {
    /// Nothing before this comes from it any more.
    from: Duration,
    /// The last picture that came.
    to: Option<Duration>,
    /// It has come to the end of the film.
    is_through: bool,
}

#[derive(Debug, Default)]
struct State {
    reel: Option<Arc<Reel>>,
    /// What its beginning says, once that is here.
    index: Option<Arc<Index>>,
    pieces: VecDeque<(usize, Arc<[u8]>)>,
    glance: Option<Glance>,
    /// Counts runs, so that what comes from an old one is recognised.
    run: u64,
    span: Option<Span>,
    queue: VecDeque<Shot>,
    shown: Option<Shot>,
    number: u64,
    /// It cannot be fetched or read, so it is not tried again.
    is_blank: bool,
    killer: Option<Killer>,
    cancel: Option<Cancel>,
    is_over: bool,
}

impl State {
    /// Whether there is something to do for the thread.
    fn is_wanted(&self) -> bool {
        self.reel.is_some()
            && !self.is_blank
            && !self.span.as_ref().is_some_and(|span| span.is_through)
            && self.glance.is_some_and(|glance| glance.is_fresh())
    }

    fn is_on(&self, run: u64) -> bool {
        !self.is_over && self.run == run
    }

    /// Ends the run there is.
    fn stop(&mut self) {
        self.run += 1;
        self.span = None;
        self.queue.clear();
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        if let Some(killer) = self.killer.take() {
            killer.kill();
        }
    }

    /// Whether the run there is does not lead to this moment.
    fn is_elsewhere(&self, at: Duration) -> bool {
        let Some(span) = &self.span else {
            return false;
        };
        // The one that is shown may be from before the last jump, which says nothing.
        let shown = self.shown.as_ref().filter(|shot| shot.run == self.run);
        let from = shown.map_or(span.from, |shot| shot.at);
        let far = match span.to {
            Some(to) => to + JUMP,
            None => span.from + FIRST,
        };
        at + BACK < from || (at > far && !span.is_through)
    }

    fn keep(&mut self, number: usize, piece: &Arc<[u8]>) {
        self.pieces.push_back((number, Arc::clone(piece)));
        let bytes = |state: &Self| {
            state
                .pieces
                .iter()
                .map(|(_, piece)| piece.len())
                .sum::<usize>()
        };
        while self.pieces.len() > KEPT || (self.pieces.len() > 1 && bytes(self) > KEPT_BYTES) {
            self.pieces.pop_front();
        }
    }
}

impl Cinema {
    /// One without a video. Nothing runs until there is one and somebody looks.
    pub fn new(client: Client) -> Self {
        Self {
            room: Arc::default(),
            client,
            thread: None,
        }
    }

    /// Where it is seen.
    pub fn canvas(&self) -> Canvas {
        Canvas(Arc::clone(&self.room))
    }

    /// Shows this video, or none. Nothing is fetched before somebody looks.
    pub fn show(&mut self, reel: Option<Reel>) {
        let mut state = self.room.state.lock();
        if state.reel.as_deref() == reel.as_ref() && !state.is_blank {
            return;
        }
        state.stop();
        state.reel = reel.map(Arc::new);
        state.index = None;
        state.pieces.clear();
        state.shown = None;
        state.is_blank = false;
        self.room.changed.notify_all();
        let is_needed = state.reel.is_some() && self.thread.is_none();
        drop(state);
        if is_needed {
            let (room, client) = (Arc::clone(&self.room), self.client.clone());
            let thread = std::thread::Builder::new()
                .name("video".into())
                .stack_size(STACK)
                .spawn(move || room.run(&client));
            // Without one there is no video, and the next one tries again.
            self.thread = thread.ok();
        }
    }
}

impl Drop for Cinema {
    fn drop(&mut self) {
        let mut state = self.room.state.lock();
        state.stop();
        state.is_over = true;
        state.shown = None;
        self.room.changed.notify_all();
        drop(state);
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

impl Canvas {
    /// What is to be seen when the song is `at` this moment and goes on with `rate` seconds of it a
    /// second. Looking is what makes the video go on; it stops half a second after the last look, and
    /// at once when the song stands still on its picture. Never blocks.
    pub fn look(&self, at: Duration, rate: f32) -> Look {
        let mut state = self.0.state.lock();
        let was_wanted = state.is_wanted();
        state.glance = Some(Glance {
            at,
            rate,
            when: Instant::now(),
        });
        let mut has_room = false;
        while state.queue.front().is_some_and(|shot| shot.at <= at) {
            state.shown = state.queue.pop_front();
            has_room = true;
        }
        let elsewhere = state.is_elsewhere(at);
        if elsewhere {
            state.stop();
        }
        if has_room || elsewhere || !was_wanted {
            self.0.changed.notify_all();
        }
        let Some(shown) = &state.shown else {
            return Look::default();
        };
        let picture = Some(shown.picture.clone());
        let from = shown.at;
        let step = state.reel.as_ref().map_or(BACK, |reel| reel.step());
        let ended = state.span.as_ref().is_some_and(|span| span.is_through);
        let late = at.saturating_sub(from);
        let is_last = ended && state.queue.is_empty();
        let is_right = from <= at + BACK && (late <= step * 2 || is_last);
        if rate <= 0.0 && is_right {
            // The song stands still on its picture, so there is nothing to go on for.
            state.glance = None;
            if state.span.is_some() {
                state.stop();
                self.0.changed.notify_all();
            }
        }
        Look {
            picture,
            at: from,
            is_right,
            next: state.queue.front().map(|shot| shot.at),
        }
    }

    /// Whether the video cannot be fetched or read.
    pub fn is_blank(&self) -> bool {
        self.0.state.lock().is_blank
    }
}

impl Room {
    /// The thread: reads whatever video is there while somebody looks, and otherwise sleeps without
    /// waking up.
    fn run(&self, client: &Client) {
        loop {
            let mut state = self.state.lock();
            while !state.is_over && !state.is_wanted() {
                self.changed.wait(&mut state);
            }
            if state.is_over {
                return;
            }
            state.stop();
            let (Some(reel), Some(glance)) = (state.reel.clone(), state.glance) else {
                continue;
            };
            let (run, cancel) = (state.run, Cancel::new());
            state.cancel = Some(cancel.clone());
            // On the picture of this moment, or the one before.
            let nth = glance.now().as_nanos() / reel.step().as_nanos().max(1);
            let nth = u32::try_from(nth).unwrap_or(u32::MAX);
            state.span = Some(Span {
                from: reel.step() * nth,
                to: None,
                is_through: false,
            });
            drop(state);
            let done = Run {
                room: self,
                client,
                reel: &reel,
                number: run,
                cancel: &cancel,
            }
            .play(nth);
            let mut state = self.state.lock();
            if !state.is_on(run) {
                continue;
            }
            (state.killer, state.cancel) = (None, None);
            match done {
                Ok(End::Left) => state.stop(),
                Ok(End::Through) => {
                    // One without a picture is damaged, unless the song goes on longer than it.
                    let begun = state.span.as_ref().map_or(Duration::ZERO, |span| span.from);
                    state.is_blank =
                        state.shown.is_none() && state.queue.is_empty() && begun.is_zero();
                    if let Some(span) = &mut state.span {
                        span.is_through = true;
                    }
                }
                Err(_) => {
                    state.stop();
                    state.is_blank = true;
                }
            }
        }
    }
}

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// The film was read to its end.
    Through,
    /// Nobody looks, or it is not what is wanted any more.
    Left,
}

/// One run of the program, from one place in the video on.
struct Run<'a> {
    room: &'a Room,
    client: &'a Client,
    reel: &'a Reel,
    number: u64,
    cancel: &'a Cancel,
}

impl Run<'_> {
    /// Reads it from its picture `nth` on.
    fn play(&self, nth: u32) -> Result<End, Trouble> {
        let known = self.known(|state| state.index.clone());
        let index = if let Some(index) = known {
            index
        } else {
            let index = Arc::new(self.reel.open(self.client, self.cancel)?);
            self.room.state.lock().index = Some(Arc::clone(&index));
            index
        };
        let from = self.reel.step() * nth;
        // Before the program, which would only wait for it.
        let first = index.at(from);
        let Some(piece) = self.piece(&index, first)? else {
            return Ok(End::Through);
        };
        let mut running = start(self.reel, index.zero + from).map_err(|_| Trouble::Shape)?;
        {
            let mut state = self.room.state.lock();
            if !state.is_on(self.number) {
                return Ok(End::Left);
            }
            state.killer = Some(running.killer());
        }
        let (Some(input), Some(output)) = (running.take_input(), running.take_output()) else {
            return Err(Trouble::Shape);
        };
        std::thread::scope(|scope| {
            // One piece waits while the last is read, and one is fetched meanwhile.
            let (give, pieces) = sync_channel(1);
            let index = &*index;
            let small = |name: &str| {
                let thread = std::thread::Builder::new().name(name.into());
                thread.stack_size(STACK)
            };
            let fetches = small("video in")
                .spawn_scoped(scope, move || self.fetch(index, first, piece, &give));
            let feeds = small("video on").spawn_scoped(scope, move || feed(input, index, &pieces));
            let end = match (&fetches, &feeds) {
                (Ok(_), Ok(_)) => self.read(output, nth),
                _ => End::Left,
            };
            // This ends the others: one writes to it, and the other waits for that one.
            drop(running);
            self.cancel.cancel();
            let fetched = fetches.map(ScopedJoinHandle::join);
            match (end, fetched) {
                // It ended because no more came.
                (End::Through, Ok(Ok(Err(trouble)))) => Err(trouble),
                (_, Err(_)) => Err(Trouble::Shape),
                _ => Ok(end),
            }
        })
    }

    fn known<T>(&self, look: impl FnOnce(&State) -> Option<T>) -> Option<T> {
        let state = self.room.state.lock();
        state.is_on(self.number).then(|| look(&state)).flatten()
    }

    /// A piece, from before or from afar.
    fn piece(&self, index: &Index, number: usize) -> Result<Option<Arc<[u8]>>, Trouble> {
        let kept = self.known(|state| {
            let mut pieces = state.pieces.iter();
            let kept = pieces.find(|(other, _)| *other == number);
            kept.map(|(_, piece)| Arc::clone(piece))
        });
        if kept.is_some() {
            return Ok(kept);
        }
        let piece = self.reel.piece(index, number, self.client, self.cancel)?;
        if let Some(piece) = &piece {
            let mut state = self.room.state.lock();
            if state.is_on(self.number) {
                state.keep(number, piece);
            }
        }
        Ok(piece)
    }

    /// Fetches one piece after the other, for as long as somebody takes them.
    fn fetch(
        &self,
        index: &Index,
        first: usize,
        piece: Arc<[u8]>,
        give: &SyncSender<Arc<[u8]>>,
    ) -> Result<(), Trouble> {
        let mut next = Some(piece);
        for number in first + 1.. {
            let Some(piece) = next else { break };
            if give.send(piece).is_err() {
                break;
            }
            next = self.piece(index, number)?;
        }
        Ok(())
    }

    /// Takes the pictures as they come, and keeps those whose time has not passed.
    fn read(&self, mut output: impl std::io::Read, nth: u32) -> End {
        let reel = self.reel;
        let size = reel.width as usize * reel.height as usize * 4;
        let mut spare = Vec::new();
        let mut last = None;
        // The latest that came too late, for as long as none came after it. The film may end there,
        // and its last picture stays on for the rest of the song.
        let mut passed = None;
        for number in nth.. {
            let at = reel.step() * number;
            let mut pixels = blank(&mut spare, size);
            let Some(place) = Arc::get_mut(&mut pixels) else {
                return End::Left;
            };
            if output.read_exact(place).is_err() {
                break;
            }
            let mut state = self.room.state.lock();
            loop {
                if !state.is_on(self.number) {
                    return End::Left;
                }
                let Some(glance) = state.glance.filter(Glance::is_fresh) else {
                    return End::Left;
                };
                if let Some(span) = &mut state.span {
                    span.to = Some(at);
                }
                let is_late = at + reel.step() < glance.now();
                if is_late && last.is_some_and(|last| at < last + LEAST) {
                    passed = Some((at, Arc::clone(&pixels)));
                    break;
                }
                if state.queue.len() < AHEAD {
                    (last, passed) = (Some(at), None);
                    self.queue(&mut state, at, Arc::clone(&pixels));
                    break;
                }
                let until = glance.when + LINGER;
                self.room.changed.wait_until(&mut state, until);
            }
            MutexGuard::unlock_fair(state);
            keep(&mut spare, pixels, SPARE);
        }
        if let Some((at, pixels)) = passed {
            let mut state = self.room.state.lock();
            if state.is_on(self.number) {
                self.queue(&mut state, at, pixels);
            }
        }
        End::Through
    }

    /// Has a picture wait for its time.
    fn queue(&self, state: &mut State, at: Duration, pixels: Arc<[u8]>) {
        state.number += 1;
        let picture = Picture {
            number: state.number,
            width: self.reel.width,
            height: self.reel.height,
            pixels,
        };
        let run = self.number;
        state.queue.push_back(Shot { run, at, picture });
    }
}

/// Writes what the program reads. It takes a piece as fast as it needs it.
fn feed(mut input: ChildStdin, index: &Index, pieces: &Receiver<Arc<[u8]>>) {
    let mut goes = input.write_all(&index.head).is_ok();
    while goes && let Ok(piece) = pieces.recv() {
        goes = input.write_all(&piece).is_ok();
    }
}

/// Starts the program, which gives its first picture for this time in the file.
fn start(reel: &Reel, from: Duration) -> Result<Running, sung_process::Error> {
    // The pieces have their own times in them, which stay as they are, so that the first picture is
    // the one of `from` however much of the piece lies before it. It is told apart before pictures
    // are turned into colours, which is half of the work.
    let shape = format!(
        "fps=fps={}:start_time={:.6},scale={}:{}:flags=bilinear,format=rgba",
        reel.pace(),
        from.as_secs_f64(),
        reel.width,
        reel.height
    );
    Program::new("ffmpeg")
        .with_input()
        .args(["-v", "error", "-threads", "1", "-filter_threads", "1"])
        .args(["-max_alloc", PIECE, "-protocol_whitelist", "pipe"])
        .args(["-f", "mov", "-copyts", "-i", "pipe:0"])
        .args(["-map", "0:v:0", "-vf", &shape])
        .args(["-threads", "1", "-f", "rawvideo", "pipe:1"])
        .spawn()
}
