//! Sound on its way to an output, in the mode in which programs share it.
//! <https://learn.microsoft.com/windows/win32/coreaudio/rendering-a-stream>
//!
//! Windows takes ten milliseconds of sound at a time and would wake whoever makes it as often. This
//! writes [`FRAMES`] in one go into a buffer that holds twice as many, and sleeps meanwhile.

use std::io;
use std::os::windows::io::OwnedHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::{
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AudioCategory_Media, AudioClientProperties,
    IAudioClient2, IAudioClock, IAudioRenderClient, IMMDeviceEnumerator, WAVEFORMATEX,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, INFINITE,
    SetEvent, WaitForSingleObject,
};
use windows::core::{HSTRING, Result, w};

use super::news::{Heard, Listener};
use super::{Com, chosen, endpoints};
use crate::sound::{CHANNELS, FRAMES};
use crate::windows::handle::{own, raw};
use crate::windows::list::size;

/// How much is left when more is written. The clock that ends a wait goes in steps of 16 ms, so a
/// wait may be that much longer than it was asked to be, and Windows takes its ten milliseconds
/// ahead. What remains is for a computer that is busy.
const LEFT: u32 = FRAMES;
/// How long the system may take to choose another output when the one it had goes away, and how
/// often to look.
const CHOICE: Duration = Duration::from_millis(500);
const LOOK: Duration = Duration::from_millis(20);
/// The times of the system are counted in 100 ns.
const TICKS: u64 = 10_000_000;

/// What the thread of a stream is asked for. It ends when nobody can ask any more.
enum Order {
    Play(Sender<Result<()>>),
    Pause,
}

/// A way to an output that is open. Dropping it closes it.
pub struct Stream {
    orders: Option<Sender<Order>>,
    bell: Arc<Bell>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").finish_non_exhaustive()
    }
}

impl Stream {
    /// Opens the output with this [`id`](crate::sound::Output::id), or the one the system chose.
    /// While it plays, `render` is asked to fill a piece with frames of two samples, `rate` of them
    /// a second, and told how long after now the first one is heard. `lost` is told, on any thread,
    /// when it is not to go on here: the output is gone, or the system's choice is another one now.
    pub fn open(
        output: Option<&str>,
        rate: u32,
        render: impl FnMut(&mut [f32], Duration) + Send + 'static,
        lost: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let output = output.map(HSTRING::from);
        let bell = Arc::new(Bell::new()?);
        let (orders, inbox) = channel();
        let (answer, answered) = channel();
        let own = Arc::clone(&bell);
        let thread = std::thread::Builder::new()
            .name("speaker".into())
            .spawn(move || {
                let com = match Com::enter() {
                    Ok(com) => com,
                    Err(error) => {
                        let _ = answer.send(Err(error));
                        return;
                    }
                };
                match Player::open(&com, output.as_ref(), rate, &own) {
                    Ok(player) => {
                        let _ = answer.send(Ok(()));
                        player.run(&inbox, &own, render, lost);
                    }
                    Err(error) => {
                        let _ = answer.send(Err(error));
                    }
                }
            })?;
        let stream = Self {
            orders: Some(orders),
            bell,
            thread: Some(thread),
        };
        answered.recv().map_err(io::Error::other)??;
        Ok(stream)
    }

    /// Begins to ask for samples, or goes on.
    pub fn play(&self) -> io::Result<()> {
        let (answer, answered) = channel();
        self.ask(Order::Play(answer));
        Ok(answered.recv().map_err(io::Error::other)??)
    }

    /// Asks no more, and is silent. Nothing wakes until it plays again.
    pub fn pause(&self) {
        self.ask(Order::Pause);
    }

    fn ask(&self, order: Order) {
        if let Some(orders) = &self.orders {
            // Fails when the thread has ended, which `play` notices by its answer.
            let _ = orders.send(order);
            self.bell.ring();
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.orders = None;
        self.bell.ring();
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

/// Wakes one thread.
struct Bell(OwnedHandle);

impl Bell {
    fn new() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: an event without a name and with the usual rights.
        let event = unsafe { CreateEventW(None, false, false, None) }?;
        Ok(Self(own(event)))
    }

    fn ring(&self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open as long as `self` is there.
        let _ = unsafe { SetEvent(raw(&self.0)) };
    }

    /// Waits for it, and no longer than so many milliseconds.
    fn wait(&self, milliseconds: u32) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open as long as `self` is there.
        let _ = unsafe { WaitForSingleObject(raw(&self.0), milliseconds) };
    }
}

/// The thread's side of a stream.
struct Player {
    line: Line,
    /// Says when the system chooses another output, where its choice is followed.
    _listener: Option<Listener>,
    /// It did.
    moved: Arc<AtomicBool>,
}

impl Player {
    fn open(com: &Com, output: Option<&HSTRING>, rate: u32, bell: &Arc<Bell>) -> io::Result<Self> {
        let endpoints = endpoints(com)?;
        let moved = Arc::new(AtomicBool::new(false));
        let listener = output.is_none().then(|| {
            let (moved, bell) = (Arc::clone(&moved), Arc::clone(bell));
            let hear = move |heard| {
                if heard == Heard::Choice {
                    moved.store(true, Ordering::Release);
                    bell.ring();
                }
            };
            Listener::new(&endpoints, Arc::new(hear))
        });
        let begin = Instant::now();
        let line = loop {
            match Line::open(&endpoints, output, rate) {
                // The system still names the one that just went away.
                Err(error)
                    if output.is_none()
                        && error.code() == AUDCLNT_E_DEVICE_INVALIDATED
                        && begin.elapsed() < CHOICE =>
                {
                    std::thread::park_timeout(LOOK);
                }
                line => break line?,
            }
        };
        Ok(Self {
            line,
            _listener: listener.transpose()?,
            moved,
        })
    }

    fn run(
        mut self,
        orders: &Receiver<Order>,
        bell: &Bell,
        mut render: impl FnMut(&mut [f32], Duration),
        lost: impl Fn(),
    ) {
        let _haste = Haste::new();
        let pause = FRAMES * 1000 / self.line.rate;
        let mut plays = false;
        // Whoever listens is told once.
        let mut told = false;
        let mut tell = move || {
            if !std::mem::replace(&mut told, true) {
                lost();
            }
        };
        loop {
            match orders.try_recv() {
                Ok(Order::Play(answer)) => {
                    let begun = if plays {
                        Ok(())
                    } else {
                        self.line.begin(&mut render)
                    };
                    plays = begun.is_ok();
                    let _ = answer.send(begun);
                    continue;
                }
                Ok(Order::Pause) => {
                    if std::mem::take(&mut plays) {
                        self.line.rest();
                    }
                    continue;
                }
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {}
            }
            if plays && self.line.fill(&mut render).is_err() {
                plays = false;
                tell();
            }
            if self.moved.swap(false, Ordering::AcqRel) {
                tell();
            }
            bell.wait(if plays { pause } else { INFINITE });
        }
    }
}

/// Lets a thread run before others that are not about sound.
/// <https://learn.microsoft.com/windows/win32/procthread/multimedia-class-scheduler-service>
struct Haste(Option<HANDLE>);

impl Haste {
    fn new() -> Self {
        let mut task = 0;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: `task` outlives the call.
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &raw mut task) };
        // Without it the thread is like any other.
        Self(handle.ok())
    }
}

impl Drop for Haste {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            #[expect(unsafe_code, reason = "a call of the system without pointers")]
            // SAFETY: it is what this thread was given, and is given back once.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// An output that takes samples.
struct Line {
    client: IAudioClient2,
    writer: IAudioRenderClient,
    clock: IAudioClock,
    /// How far the clock goes in a second.
    speed: u64,
    rate: u32,
    /// Frames the buffer holds.
    size: u32,
    /// Frames written since it began.
    written: u64,
    /// What the system says it takes at least from the buffer to the output.
    latency: Duration,
}

impl Line {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "small numbers in large types"
    )]
    fn open(endpoints: &IMMDeviceEnumerator, output: Option<&HSTRING>, rate: u32) -> Result<Self> {
        const SAMPLE: u16 = size_of::<f32>() as u16;
        const FRAME: u16 = CHANNELS * SAMPLE;
        // Windows brings it into the form the output has.
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: CHANNELS,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(FRAME),
            nBlockAlign: FRAME,
            wBitsPerSample: SAMPLE * 8,
            cbSize: 0,
        };
        let about = AudioClientProperties {
            cbSize: size::<AudioClientProperties>(),
            eCategory: AudioCategory_Media,
            ..AudioClientProperties::default()
        };
        let length = u64::from(FRAMES + LEFT) * TICKS / u64::from(rate);
        #[expect(unsafe_code, reason = "calls of the system")]
        // SAFETY: what is pointed to outlives each call, `format` and `about` are what they say they
        // are, and the client is asked for its parts after it was set up.
        unsafe {
            let endpoint = match output {
                Some(id) => endpoints.GetDevice(id),
                None => chosen(endpoints),
            }?;
            let client: IAudioClient2 = endpoint.Activate(CLSCTX_ALL, None)?;
            // Only says what it is for.
            let _ = client.SetClientProperties(&raw const about);
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                length.cast_signed(),
                0,
                &raw const format,
                None,
            )?;
            let clock: IAudioClock = client.GetService()?;
            Ok(Self {
                writer: client.GetService()?,
                speed: clock.GetFrequency()?.max(1),
                clock,
                rate,
                size: client.GetBufferSize()?,
                written: 0,
                latency: ticks(client.GetStreamLatency()?.max(0).cast_unsigned()),
                client,
            })
        }
    }

    /// Begins with a full buffer.
    fn begin(&mut self, render: &mut impl FnMut(&mut [f32], Duration)) -> Result<()> {
        self.fill(render)?;
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: it has no conditions.
        unsafe {
            self.client.Start()
        }
    }

    /// Stops, and forgets what was not heard.
    fn rest(&mut self) {
        #[expect(unsafe_code, reason = "calls of the system without pointers")]
        // SAFETY: they have no conditions.
        let _ = unsafe { self.client.Stop().and_then(|()| self.client.Reset()) };
        self.written = 0;
    }

    /// Fills what is free of the buffer.
    fn fill(&mut self, render: &mut impl FnMut(&mut [f32], Duration)) -> Result<()> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: it has no conditions.
        let left = unsafe { self.client.GetCurrentPadding() }?;
        let free = self.size.saturating_sub(left);
        if free == 0 {
            return Ok(());
        }
        let delay = self.delay(left);
        #[expect(
            unsafe_code,
            clippy::cast_ptr_alignment,
            reason = "the system lends a piece of its buffer, which begins with a whole frame"
        )]
        // SAFETY: the piece is `free` frames long, of the format asked for in `open`, and ours until
        // it is given back. Every pattern of bits is a number, and it is not read before it is
        // written.
        unsafe {
            let piece = self.writer.GetBuffer(free)?.cast::<f32>();
            let samples = free as usize * usize::from(CHANNELS);
            piece.write_bytes(0, samples);
            render(std::slice::from_raw_parts_mut(piece, samples), delay);
            self.writer.ReleaseBuffer(free, 0)?;
        }
        self.written += u64::from(free);
        Ok(())
    }

    /// How long until what is written now is heard, behind `left` frames in the buffer.
    fn delay(&self, left: u32) -> Duration {
        let least = ticks(u64::from(left) * TICKS / u64::from(self.rate)) + self.latency;
        self.heard().map_or(least, |heard| {
            let written = ticks(self.written * TICKS / u64::from(self.rate));
            written.saturating_sub(heard).max(least)
        })
    }

    /// How much was heard since it began.
    /// <https://learn.microsoft.com/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getposition>
    fn heard(&self) -> Option<Duration> {
        let (mut place, mut then, mut now, mut speed) = (0, 0, 0, 0);
        #[expect(unsafe_code, reason = "calls of the system")]
        // SAFETY: what is pointed to outlives the calls.
        unsafe {
            self.clock
                .GetPosition(&raw mut place, Some(&raw mut then))
                .ok()?;
            QueryPerformanceCounter(&raw mut now).ok()?;
            QueryPerformanceFrequency(&raw mut speed).ok()?;
        }
        let now = i128::from(now) * i128::from(TICKS) / i128::from(speed.max(1));
        let since = u64::try_from(now - i128::from(then)).unwrap_or(0);
        let place = u128::from(place) * u128::from(TICKS) / u128::from(self.speed);
        // Before it has moved it stands still.
        (place > 0).then(|| ticks(u64::try_from(place).unwrap_or(0) + since))
    }
}

/// So many times 100 ns.
fn ticks(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(100))
}
