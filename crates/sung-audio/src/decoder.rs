//! One `ffmpeg` and the thread that moves its output into a ring.

use std::fmt;
use std::io::{self, Read, Write as _};
use std::path::Path;
use std::process::ChildStdin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use parking_lot::Mutex;
use rtrb::{Consumer, Producer, RingBuffer};
use sung_process::{Killer, Program};

use crate::control::{Message, Post};
use crate::ends;
use crate::input::{Feed, Input, More};
use crate::{CHANNELS, Error, Pace, RATE, Song, frames, time};

const PROGRAM: &str = "ffmpeg";
/// How much is decoded ahead. A decoder needs under half a second for a whole song, so with
/// eight seconds in hand it sleeps nearly always. Eight seconds are 3 MB. The tail of a song that
/// is overlapped comes on top of it, twelve seconds at most.
const AHEAD: usize = 8 * RATE as usize * CHANNELS;
/// How much must be there before a song begins: 200 ms.
pub(crate) const PREBUFFER: usize = RATE as usize / 5 * CHANNELS;
/// The longest [`Song::tail`] there is room for.
const LONGEST_TAIL: Duration = Duration::from_secs(12);
/// Bytes in a frame of 32-bit floats.
const FRAME: usize = 4 * CHANNELS;
/// How much of it is taken at once while a song plays: 0.7 s. The decoder writes 8 KiB at a time,
/// and who waits for each piece is woken with it, as is the decoder: 90 times for a second of sound.
const PIECE: usize = 256 * 1024;
/// How long the decoder gets to fill that. It needs a fifth of it.
const COLLECT: Duration = Duration::from_millis(20);
/// With fewer samples than this in the ring no time is lost: 2 s.
const URGENT: usize = AHEAD / 4;
/// The threads here only copy.
const STACK: usize = 256 * 1024;
/// How long a decoder that closed its output may take to end. Then it is stopped.
const GOODBYE: Duration = Duration::from_secs(2);

/// What a decoder tells the control thread. Each at most once.
#[derive(Debug)]
pub(crate) enum Progress {
    /// Enough is there to begin.
    Ready,
    /// Everything is decoded: the length of the song.
    Done(Duration),
    /// It cannot go on.
    Failed(Error),
}

/// The mixer's side of a decoder.
#[derive(Debug)]
pub(crate) struct Samples {
    pub(crate) ring: Consumer<f32>,
    /// Set before the producer goes, when it goes because the song ended.
    pub(crate) whole: Arc<AtomicBool>,
    /// The thread that fills the ring. It sleeps when the ring is full, and is woken when
    /// `low` is reached.
    pub(crate) reader: thread::Thread,
    /// How many are kept at least while there are more to come, for an overlap that is only asked
    /// for later.
    pub(crate) tail: usize,
    /// With fewer samples than this the reader is woken.
    pub(crate) low: usize,
    /// Enough to begin with was held and is in the ring already. [`Progress::Ready`] is not told.
    pub(crate) begins: bool,
}

/// Decodes one input from one place. Dropping it ends the process and joins the threads.
pub(crate) struct Decoder {
    stop: Arc<Stop>,
    input: Input,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for Decoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Decoder")
            .field("input", &self.input)
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct Stop {
    asked: AtomicBool,
    running: Mutex<Option<Killer>>,
}

impl Decoder {
    /// Starts decoding `input` at `start`. Progress goes to `post` under `id`.
    pub(crate) fn start(id: u64, song: &Song, post: Post) -> io::Result<(Self, Samples)> {
        let tail = usize::try_from(frames(song.tail.min(LONGEST_TAIL))).unwrap_or(0) * CHANNELS;
        let (mut producer, ring) = RingBuffer::new(AHEAD + tail);
        let held = song.beginning.as_ref();
        let held = held.and_then(|held| held.of(song)).unwrap_or_default();
        // The ring is empty and has room for four times as much.
        let held = held.len() - producer.push_partial_slice(held).1.len();
        let input = song.input.clone();
        let whole = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(Stop::default());
        let job = Job {
            id,
            input: input.clone(),
            start: song.start,
            pace: song.pace,
            whole: Arc::clone(&whole),
            stop: Arc::clone(&stop),
            post,
            held,
        };
        let thread = thread::Builder::new()
            .name("decoder".into())
            .stack_size(STACK)
            .spawn(move || job.run(producer))?;
        let reader = thread.thread().clone();
        let decoder = Self {
            stop,
            input,
            thread: Some(thread),
        };
        let samples = Samples {
            ring,
            whole,
            reader,
            tail,
            low: AHEAD / 2 + tail,
            begins: held >= PREBUFFER,
        };
        Ok((decoder, samples))
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.stop.asked.store(true, Ordering::Release);
        if let Some(killer) = &*self.stop.running.lock() {
            killer.kill();
        }
        if let Input::Feed(feed) = &self.input {
            feed.nudge();
        }
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

struct Job {
    id: u64,
    input: Input,
    start: Duration,
    pace: Pace,
    whole: Arc<AtomicBool>,
    stop: Arc<Stop>,
    post: Post,
    /// The first samples, which are in the ring already and are left out.
    held: usize,
}

impl Job {
    fn run(self, mut ring: Producer<f32>) {
        let result = self.decode(&mut ring);
        if self.stop.asked.load(Ordering::Acquire) {
            return;
        }
        let progress = match result {
            Ok(frames) => {
                self.whole.store(true, Ordering::Release);
                Progress::Done(self.start + time(frames).mul_f32(self.pace.speed))
            }
            Err(error) => Progress::Failed(error),
        };
        self.tell(progress);
        // The producer is dropped here, after `whole` is set: the mixer looks in that order.
    }

    fn tell(&self, progress: Progress) {
        self.post.send(Message::Decoder(self.id, progress));
    }

    /// Runs the decoder to its end and returns how many frames it made.
    fn decode(&self, ring: &mut Producer<f32>) -> Result<u64, Error> {
        let from_pipe = match &self.input {
            Input::File(_) => None,
            // A pipe cannot be skipped through, so anything but the beginning waits until the
            // file is whole. So does a file that is whole already, without waiting.
            Input::Feed(feed) if feed.whole().is_none() && self.start.is_zero() => Some(feed),
            Input::Feed(feed) => {
                self.wait_until_whole(feed)?;
                None
            }
        };
        let source = match &self.input {
            _ if from_pipe.is_some() => None,
            Input::File(path) => Some(path.clone()),
            Input::Feed(feed) => feed.whole(),
        };
        let mut running = program(source.as_deref(), self.start, self.pace).spawn()?;
        *self.stop.running.lock() = Some(running.killer());
        if self.stop.asked.load(Ordering::Acquire) {
            return Err(Error::Cut);
        }
        let output = running.take_output();
        let input = running.take_input();
        let (frames, fed) = thread::scope(|scope| {
            let feeder = match (from_pipe, input) {
                (Some(feed), Some(pipe)) => Some(
                    thread::Builder::new()
                        .name("feeder".into())
                        .stack_size(STACK)
                        .spawn_scoped(scope, || feed_pipe(feed, pipe, &self.stop.asked)),
                ),
                _ => None,
            };
            let frames = output.map_or(Ok(0), |output| self.pump(output, ring));
            let fed = match feeder {
                Some(Ok(feeder)) => feeder.join().unwrap_or(false),
                Some(Err(_)) => false,
                None => true,
            };
            (frames, fed)
        });
        let ended_well = is_good_end(running.wait(GOODBYE));
        if !fed {
            return Err(Error::Cut);
        }
        match frames {
            Ok(frames) if ended_well && (frames > 0 || !self.start.is_zero()) => Ok(frames),
            made => {
                let words = running.last_words();
                let without_words = match made {
                    Ok(0) => "there is no sound in it",
                    _ => "the decoder stopped",
                };
                let line = words.lines().last().unwrap_or(without_words);
                Err(Error::Decode(line.to_owned()))
            }
        }
    }

    fn wait_until_whole(&self, feed: &Feed) -> Result<(), Error> {
        let mut have = 0;
        loop {
            match feed.more(have, &self.stop.asked) {
                More::UpTo(now) => have = now,
                More::End => return Ok(()),
                More::Cut | More::Stopped => return Err(Error::Cut),
            }
        }
    }

    /// Moves samples until the output ends. Sleeps while the ring is full.
    fn pump(&self, mut output: impl Read, ring: &mut Producer<f32>) -> io::Result<u64> {
        let mut bytes = vec![0; 8192 * FRAME];
        let mut samples: Vec<f32> = Vec::with_capacity(8192 * CHANNELS);
        // Bytes of a frame that has not arrived whole.
        let mut kept = 0;
        let mut made = 0;
        let mut told = self.held >= PREBUFFER;
        loop {
            let read = output.read(bytes.get_mut(kept..).unwrap_or_default())?;
            if read == 0 {
                return Ok((made / CHANNELS) as u64);
            }
            let have = kept + read;
            let usable = have - have % FRAME;
            samples.clear();
            samples.extend(
                bytes
                    .get(..usable)
                    .unwrap_or_default()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|sample| sane(f32::from_le_bytes(*sample))),
            );
            bytes.copy_within(usable..have, 0);
            kept = have - usable;
            let known = self.held.saturating_sub(made).min(samples.len());
            let mut left = samples.get(known..).unwrap_or_default();
            while !left.is_empty() {
                left = ring.push_partial_slice(left).1;
                if self.stop.asked.load(Ordering::Acquire) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                if !left.is_empty() {
                    thread::park();
                }
            }
            made += samples.len();
            if !told && made >= PREBUFFER {
                told = true;
                self.tell(Progress::Ready);
            }
            // Nothing more was there, and nobody is in need of it.
            if have < bytes.len() && ring.buffer().capacity() - ring.slots() >= URGENT {
                thread::park_timeout(COLLECT);
            }
        }
    }
}

/// So many times full scale is the most a sample may be. A song that is louder than that is noise.
const LOUDEST: f32 = 64.0;

/// A sample as it was, or silence for what is no number: a file may hold that, and a filter that has
/// seen one gives nothing else from then on.
fn sane(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-LOUDEST, LOUDEST)
    } else {
        0.0
    }
}

/// The decoder of a whole file, or of one that is fed to it if there is no path. The same words make
/// the same samples each time.
pub(crate) fn program(path: Option<&Path>, start: Duration, pace: Pace) -> Program {
    let mut program = Program::new(PROGRAM).with_room(PIECE).args([
        "-nostdin",
        "-v",
        "error",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    if !start.is_zero() {
        program = program.args(["-ss", &format!("{:.6}", start.as_secs_f64())]);
    }
    let left = path
        .and_then(ends::length)
        .and_then(|length| length.checked_sub(start))
        .filter(|left| !left.is_zero());
    if let Some(left) = left {
        program = program.args(["-t", &format!("{:.6}", left.as_secs_f64())]);
    }
    program = if let Some(path) = path {
        // The explicit scheme keeps a name with a colon or a leading dash a name.
        let mut name = std::ffi::OsString::from("file:");
        name.push(path);
        program.arg("-i").arg(name)
    } else {
        program.with_input().args(["-i", "pipe:0"])
    };
    program
        .args(["-map", "0:a:0", "-threads", "1"])
        .args(filter(pace))
        .args(["-f", "f32le", "-ac"])
        .arg(CHANNELS.to_string())
        .arg("-ar")
        .arg(RATE.to_string())
        .arg("pipe:1")
}

/// What makes it faster or slower. Nothing at the speed it has: every filter would cost samples
/// their exact value.
fn filter(Pace { speed, keep_pitch }: Pace) -> Vec<String> {
    if (speed - 1.0).abs() < f32::EPSILON {
        return Vec::new();
    }
    let filter = if keep_pitch {
        format!("atempo={speed}")
    } else {
        // Said to be at another rate than it is, and then brought back to ours.
        let rate = f64::from(RATE) * f64::from(speed);
        format!("aresample={RATE},asetrate={rate:.0}")
    };
    vec!["-af".to_owned(), filter]
}

/// Whether a decoder that closed its output had no trouble. One that is still busy going away has
/// written all there was: a machine with a lot to do may take its time to clean up after it, and
/// the song is not unreadable for that.
fn is_good_end(ended: Option<bool>) -> bool {
    ended != Some(false)
}

/// Copies a growing file into the decoder. Returns whether the file ended whole. A decoder that
/// stops reading has all it wants, which is not our fault.
fn feed_pipe(feed: &Feed, mut pipe: ChildStdin, stop: &AtomicBool) -> bool {
    let Ok(mut file) = feed.open() else {
        return false;
    };
    let mut done = 0;
    loop {
        match feed.more(done, stop) {
            More::UpTo(have) => {
                let mut piece = Read::by_ref(&mut file).take(have - done);
                match io::copy(&mut piece, &mut pipe) {
                    Ok(0) => return false,
                    Ok(copied) => done += copied,
                    Err(error) => return error.kind() == io::ErrorKind::BrokenPipe,
                }
                if pipe.flush().is_err() {
                    return true;
                }
            }
            More::End => return true,
            More::Cut | More::Stopped => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn sound_is_taken_in_large_pieces_once_there_is_enough() {
        // Six seconds, in pieces as small as the decoder's, one each millisecond. The program does
        // not wait for the reader, so what was written since the last read lies there.
        const WRITES: usize = 6 * RATE as usize * FRAME / Slow::PIECE;
        let (inbox, _messages) = std::sync::mpsc::channel();
        let job = Job {
            id: 1,
            input: Input::File("song".into()),
            start: Duration::ZERO,
            pace: Pace::default(),
            whole: Arc::default(),
            stop: Arc::default(),
            post: Post::new(inbox, thread::current(), Arc::default()),
            held: 0,
        };
        let (mut producer, ring) = RingBuffer::new(AHEAD);
        let mut slow = Slow {
            begin: Instant::now(),
            left: WRITES,
            taken: 0,
            reads: 0,
        };
        let made = job.pump(&mut slow, &mut producer).unwrap();
        assert_eq!(usize::try_from(made).unwrap(), WRITES * Slow::PIECE / FRAME);
        assert_eq!(ring.slots(), WRITES * Slow::PIECE / 4);
        // The first two seconds may take one for each piece. The other four come twenty at a time,
        // which is four times what is read at once.
        let most = WRITES / 3 + WRITES * 2 / 3 / 20 * 4 + 10;
        assert!(slow.reads <= most, "{} reads, {most} at most", slow.reads);
    }

    /// Has one piece more to read each millisecond, until there are none left.
    struct Slow {
        begin: Instant,
        left: usize,
        taken: usize,
        reads: usize,
    }

    impl Slow {
        const PIECE: usize = 8192;
    }

    impl Read for Slow {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            self.reads += 1;
            if self.left == 0 {
                return Ok(0);
            }
            let written = loop {
                let written = usize::try_from(self.begin.elapsed().as_millis()).unwrap();
                if written > self.taken {
                    break written - self.taken;
                }
                thread::park_timeout(Duration::from_millis(1));
            };
            let pieces = written.min(self.left).min(into.len() / Self::PIECE);
            self.left -= pieces;
            self.taken += pieces;
            into[..pieces * Self::PIECE].fill(0);
            Ok(pieces * Self::PIECE)
        }
    }

    #[test]
    fn a_decoder_that_is_slow_to_go_did_nothing_wrong() {
        assert!(is_good_end(None));
        assert!(is_good_end(Some(true)));
        assert!(!is_good_end(Some(false)));
    }
}
