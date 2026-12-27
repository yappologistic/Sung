//! The thread that starts and ends decoders, opens the output and speaks for the mixer.
//!
//! It is woken by [`Post::send`] and by the mixer's notes, and otherwise sleeps.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::Thread;
use std::time::{Duration, Instant};

use rtrb::{Consumer, Producer, RingBuffer};

use crate::decoder::{Decoder, Progress};
use crate::effects::{Curve, Rack, Shape};
use crate::mixer::{Deck, Left, Mixer, Note, Order, Ramp, Render};
use crate::output::{Output, Stream};
use crate::spectrum::{Pen, Scope};
use crate::watch::{Change, Watch};
use crate::{Command, Error, Event, Key, Pace, Song, frames, time};

/// Orders that can wait. A command causes a handful at most.
const WAITING: usize = 64;
/// Notes that can wait: also those of all waiting orders, carried out at once when the device has
/// stopped asking.
const NOTES: usize = 2 * WAITING;
/// How long the stream runs on after the last sound, so that the device plays what it was given.
const REST: Duration = Duration::from_millis(300);
/// How long to wait for further changes before the outputs are listed again. A headset is several
/// objects that appear one after the other.
const SETTLE: Duration = Duration::from_millis(200);

/// Everything the control thread is told, apart from notes.
#[derive(Debug)]
pub(crate) enum Message {
    Command(Command),
    Decoder(u64, Progress),
    /// The stream with this number lost its device.
    Lost(u64),
    Outputs(Change),
    Quit,
}

/// What the control thread was told and has not dealt with. A device never asks; the listener of a
/// [`Tape`](crate::Tape) is faster than the clock and waits until all of it is done.
#[derive(Debug, Default)]
pub(crate) struct Work {
    told: AtomicU64,
    done: AtomicU64,
    /// Something is under way of which it will hear later.
    more: AtomicBool,
}

impl Work {
    pub(crate) fn add(&self) {
        self.told.fetch_add(1, Ordering::Release);
    }

    fn done(&self, how_many: u64, more: bool) {
        self.more.store(more, Ordering::Release);
        self.done.fetch_add(how_many, Ordering::Release);
    }

    pub(crate) fn is_done(&self) -> bool {
        // In this order: what is told in between makes them differ.
        let done = self.done.load(Ordering::Acquire);
        let more = self.more.load(Ordering::Acquire);
        !more && done == self.told.load(Ordering::Acquire)
    }
}

/// Puts messages in the control thread's inbox and wakes it.
#[derive(Clone, Debug)]
pub(crate) struct Post {
    inbox: Sender<Message>,
    thread: Thread,
    work: Arc<Work>,
}

impl Post {
    pub(crate) fn new(inbox: Sender<Message>, thread: Thread, work: Arc<Work>) -> Self {
        Self {
            inbox,
            thread,
            work,
        }
    }

    pub(crate) fn send(&self, message: Message) {
        self.work.add();
        // Fails only after the thread has ended, when nobody waits for an answer.
        let _ = self.inbox.send(message);
        self.thread.unpark();
    }
}

/// A song being decoded.
#[derive(Debug)]
struct Slot {
    id: u64,
    key: Key,
    song: Song,
    /// Frames heard of the same key in slots before this one.
    before: u64,
    /// Ends the decoder when the slot goes. Never read.
    _decoder: Decoder,
    /// Until it is handed to the mixer.
    deck: Option<Box<Deck>>,
    error: Option<Error>,
}

/// A slot whose deck is on its way back from the mixer.
#[derive(Debug)]
struct Leaving {
    slot: Slot,
    fate: Fate,
}

/// What it means that a slot goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Another slot plays on for the same key.
    Continued,
    /// It was prepared and never had its turn.
    Unheard,
    /// Its song is over.
    Over,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is about something else: the device, the stream, the person and the effects"
)]
pub(crate) struct Control {
    output: Box<dyn Output>,
    event: Box<dyn Fn(Event) + Send>,
    post: Post,
    render: Render,
    orders: Producer<Order>,
    notes: Consumer<Note>,
    stream: Option<Box<dyn Stream>>,
    /// Counts streams, so that a late message about an old one is recognised.
    opened: u64,
    device: Option<Arc<str>>,
    /// The chosen device was not there, and the stream follows the system meanwhile.
    substitute: bool,
    /// When to list the outputs again.
    list: Option<Instant>,
    /// Tells when that is needed.
    _watch: Option<Watch>,
    /// Whether the stream asks for samples now.
    running: bool,
    playing: bool,
    /// When the stream may rest.
    rest: Option<Instant>,
    current: Option<Slot>,
    /// Takes over from `current` when it is ready.
    seeking: Option<Slot>,
    next: Option<Slot>,
    /// Empties itself: the mixer gives every deck back.
    leaving: Vec<Leaving>,
    /// What is done to the sound.
    shape: Shape,
    /// The mixer has, or is about to have, what does it.
    shapes: bool,
    last_id: u64,
}

impl fmt::Debug for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Control").finish_non_exhaustive()
    }
}

impl Control {
    /// Belongs on the thread it will run on.
    pub(crate) fn new(
        mut output: Box<dyn Output>,
        event: Box<dyn Fn(Event) + Send>,
        post: Post,
        scope: Arc<Scope>,
    ) -> Self {
        let to_itself = post.clone();
        let watch = output.watch(Box::new(move |change| {
            to_itself.send(Message::Outputs(change));
        }));
        let (orders, to_mixer) = RingBuffer::new(WAITING);
        let (from_mixer, notes) = RingBuffer::new(NOTES);
        let owner = (post.thread.clone(), Arc::clone(&post.work));
        let mixer = Mixer::new(to_mixer, from_mixer, Pen::new(scope), owner);
        Self {
            output,
            event,
            post,
            render: Render::new(mixer),
            orders,
            notes,
            stream: None,
            opened: 0,
            device: None,
            substitute: false,
            list: None,
            _watch: watch,
            running: false,
            playing: false,
            rest: None,
            current: None,
            seeking: None,
            next: None,
            leaving: Vec::new(),
            shape: Shape::default(),
            shapes: false,
            last_id: 0,
        }
    }

    pub(crate) fn run(mut self, inbox: &Receiver<Message>) {
        loop {
            let mut seek = None;
            let mut dealt_with = 0;
            while let Ok(message) = inbox.try_recv() {
                dealt_with += 1;
                // Dragging along the seek bar asks for many places; only the last is decoded.
                if let Message::Command(Command::Seek(to)) = message {
                    seek = Some(to);
                    continue;
                }
                if let Some(to) = seek.take() {
                    self.seek(to);
                }
                match message {
                    Message::Command(command) => self.command(command),
                    Message::Decoder(id, progress) => self.progress(id, progress),
                    Message::Lost(number) => self.lost(number),
                    Message::Outputs(Change::Outputs) => {
                        self.list = Some(Instant::now() + SETTLE);
                    }
                    Message::Outputs(Change::Pulled { id, system }) => self.pulled(&id, system),
                    Message::Outputs(Change::Route(route)) => self.tell(Event::Route(route)),
                    Message::Quit => return self.quit(),
                }
                // Not only at the end: many commands may give back more songs than can wait.
                dealt_with += self.read_notes();
            }
            if let Some(to) = seek {
                self.seek(to);
            }
            dealt_with += self.read_notes();
            self.rest_stream();
            if self.list.is_some_and(|at| Instant::now() >= at) {
                self.list_devices();
            }
            // A song is begun, or decoded from another place, or the outputs are about to be
            // listed.
            let begins = |slot: &Slot| slot.deck.is_some();
            let more = self.seeking.is_some()
                || self.current.as_ref().is_some_and(begins)
                || self.list.is_some();
            self.post.work.done(dealt_with, more);
            match self.rest.into_iter().chain(self.list).min() {
                Some(at) => {
                    std::thread::park_timeout(at.saturating_duration_since(Instant::now()));
                }
                None => std::thread::park(),
            }
        }
    }

    fn quit(mut self) {
        // The stream goes first, then nothing uses the mixer any more and it gives back its
        // decks at once.
        self.stream = None;
        self.running = false;
        self.command(Command::Stop);
        self.read_notes();
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Load(song) => self.load(song),
            Command::Prepare(song) => self.prepare(song),
            Command::Play => {
                self.playing = true;
                self.run_stream();
                if self.running {
                    self.order(Order::Play);
                }
                self.begin_early();
            }
            Command::Pause => {
                self.playing = false;
                self.order(Order::Pause);
            }
            // Handled in `run`, where the ones after it are known.
            Command::Seek(to) => self.seek(to),
            Command::Pace(pace, at) => self.pace(pace, at),
            Command::Stop => {
                self.playing = false;
                self.leave_current(Fate::Over);
                self.drop_next();
                self.order(Order::Stop);
            }
            Command::Volume(heard) => self.order(Order::Volume(amplitude(heard))),
            Command::Dim(to, over) => self.order(Order::Dim(to.clamp(0.0, 1.0), frames(over))),
            Command::Gain(key, factor) => self.gain(key, factor),
            Command::Shape(shape) => {
                let shape = shape.bounded();
                if shape != self.shape {
                    self.shape = shape;
                    self.send_shape();
                }
            }
            Command::Original(on) => self.order(Order::Original(on)),
            Command::Device(id) => {
                if id != self.device {
                    self.device = id;
                    self.reopen();
                }
            }
            Command::ListDevices => self.list_devices(),
        }
    }

    fn tell(&self, event: Event) {
        (self.event)(event);
    }

    /// Hands the mixer what is to be done to the sound, and what does it if it has none.
    fn send_shape(&mut self) {
        let brings = !self.shapes && !self.shape.is_none();
        if self.shapes || brings {
            self.shapes = true;
            let curve = Curve::new(&self.shape.tone);
            let rack = brings.then(|| Box::new(Rack::new()));
            self.order(Order::Shape(self.shape, curve, rack));
        }
    }

    // Songs.

    fn start_slot(&mut self, song: Song) -> Result<Slot, Error> {
        self.last_id += 1;
        let id = self.last_id;
        let (decoder, samples) = Decoder::start(id, &song, self.post.clone())
            .map_err(|error| Error::Decode(error.to_string()))?;
        Ok(Slot {
            id,
            key: song.key,
            _decoder: decoder,
            deck: Some(Box::new(Deck::new(id, &song, samples))),
            song,
            before: 0,
            error: None,
        })
    }

    fn load(&mut self, song: Song) {
        // It may have joined a moment before its turn was announced by the caller.
        let joined = self.current.as_ref();
        if let Some(slot) =
            joined.filter(|slot| slot.key == song.key && slot.song.start == song.start)
        {
            // It joined at the speed from before it was taken back.
            if slot.song.pace != song.pace {
                self.pace(song.pace, song.start);
            }
            return;
        }
        self.leave_current(Fate::Over);
        let prepared = self
            .next
            .as_ref()
            .is_some_and(|next| next.key == song.key && next.song.start == song.start);
        if prepared {
            self.current = self.next.take();
            self.order(Order::Skip);
        } else {
            self.drop_next();
            // The old song falls silent now, not when the new one is ready.
            self.order(Order::Stop);
            if self.playing {
                self.order(Order::Play);
            }
            let (key, at) = (song.key, song.start);
            match self.start_slot(song) {
                Ok(slot) => {
                    self.current = Some(slot);
                    // Else once it plays, after the order to do so: a song that was there before
                    // that order is one that was paused, and comes in softly.
                    if self.playing {
                        self.begin_early();
                    }
                }
                Err(error) => {
                    self.tell(Event::Broken { key, at, error });
                    self.over(key, 0, false);
                }
            }
        }
        self.run_stream();
    }

    fn prepare(&mut self, song: Option<Song>) {
        let same = match (&song, &self.next) {
            (Some(song), Some(next)) => song.key == next.key,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.drop_next();
        let deck = song.and_then(|song| {
            // Failing to start a thread now is not the end: it is tried again on its turn.
            let mut slot = self.start_slot(song).ok()?;
            let deck = slot.deck.take();
            self.next = Some(slot);
            deck
        });
        self.order(Order::Follow(deck));
    }

    fn seek(&mut self, to: Duration) {
        let Some(current) = &self.current else {
            return;
        };
        let song = Song {
            start: to,
            ..current.song.clone()
        };
        self.restart(song, false);
    }

    /// Goes on at another speed from where the song is, which was `at` a moment ago.
    fn pace(&mut self, pace: Pace, at: Duration) {
        let Some(current) = &mut self.current else {
            return;
        };
        current.song.pace = pace;
        let song = Song {
            start: at,
            ..current.song.clone()
        };
        // If it is on its way to another place, that place is `at` and is not caught up with.
        let there = self.seeking.as_ref();
        let caught_up = there.is_none_or(|slot| slot.deck.as_ref().is_some_and(|d| d.joins));
        self.restart(song, caught_up);
    }

    /// Decodes the current song anew. The new one takes over when it is ready, and `joins` the
    /// old one where that is by then instead of beginning at its own start.
    fn restart(&mut self, song: Song, joins: bool) {
        let Some(current) = &self.current else {
            return;
        };
        let to = song.start;
        let (handed, before) = (current.deck.is_none(), current.before);
        // One that is not ready was never handed over and can just go.
        self.seeking = None;
        match self.start_slot(song) {
            Ok(mut slot) if handed => {
                if let Some(deck) = &mut slot.deck {
                    deck.joins = joins;
                }
                self.seeking = Some(slot);
                if !joins {
                    self.order(Order::Await);
                }
            }
            Ok(slot) => self.current = Some(Slot { before, ..slot }),
            Err(error) => return self.break_off(to, error),
        }
        self.begin_early();
    }

    /// Hands a song that was just started to the mixer if its first moments were held for it.
    fn begin_early(&mut self) {
        let slot = self.seeking.as_ref().or(self.current.as_ref());
        let begins = slot.filter(|slot| slot.deck.as_ref().is_some_and(|deck| deck.begins()));
        if let Some(id) = begins.map(|slot| slot.id) {
            self.hand_over(id);
        }
    }

    fn gain(&mut self, key: Key, factor: f32) {
        let mut handed = Vec::new();
        let slots = [&mut self.current, &mut self.seeking, &mut self.next];
        for slot in slots.into_iter().flatten().filter(|slot| slot.key == key) {
            slot.song.gain = factor;
            match &mut slot.deck {
                Some(deck) => deck.gain = Ramp::at(factor),
                None => handed.push(slot.id),
            }
        }
        for id in handed {
            self.order(Order::Gain(id, factor));
        }
    }

    fn over(&self, key: Key, heard: u64, finished: bool) {
        self.tell(Event::Over {
            key,
            listened: time(heard),
            finished,
        });
    }

    /// Takes the current song away. The mixer is told by the caller. One that it never had is
    /// over at once, the others when they come back.
    fn leave_current(&mut self, fate: Fate) {
        self.seeking = None;
        let Some(slot) = self.current.take() else {
            return;
        };
        if slot.deck.is_none() {
            self.leaving.push(Leaving { slot, fate });
        } else if fate == Fate::Over {
            self.over(slot.key, slot.before, false);
        }
    }

    fn drop_next(&mut self) {
        if let Some(slot) = self.next.take() {
            self.leaving.push(Leaving {
                slot,
                fate: Fate::Unheard,
            });
            self.order(Order::Follow(None));
        }
    }

    fn progress(&mut self, id: u64, progress: Progress) {
        let is = |slot: &Option<Slot>| slot.as_ref().is_some_and(|slot| slot.id == id);
        let (current, seeking, next) = (is(&self.current), is(&self.seeking), is(&self.next));
        if !current && !seeking && !next {
            return;
        }
        match progress {
            Progress::Ready => self.hand_over(id),
            Progress::Done(length) => {
                let slot = [&self.current, &self.seeking, &self.next]
                    .into_iter()
                    .flatten()
                    .find(|slot| slot.id == id);
                if let Some(slot) = slot {
                    // A seek past the end decodes nothing and says nothing about the length.
                    let key = slot.key;
                    if length > slot.song.start {
                        self.tell(Event::Length(key, length));
                    }
                }
                self.hand_over(id);
            }
            Progress::Failed(error) if next => {
                if let Some(slot) = &self.next {
                    let (key, at) = (slot.key, slot.song.start);
                    self.drop_next();
                    self.tell(Event::Broken { key, at, error });
                }
            }
            Progress::Failed(error) => {
                let place = if seeking {
                    &self.seeking
                } else {
                    &self.current
                };
                let at = place
                    .as_ref()
                    .map_or(Duration::ZERO, |slot| slot.song.start);
                match &mut self.current {
                    // What was decoded is played first. Then the mixer says that it broke.
                    Some(slot) if current && slot.deck.is_none() => slot.error = Some(error),
                    _ => self.break_off(at, error),
                }
            }
        }
    }

    /// Gives a deck that is ready to the mixer.
    fn hand_over(&mut self, id: u64) {
        if self.seeking.as_ref().is_some_and(|slot| slot.id == id) {
            let slot = self.seeking.take();
            let before = self.current.as_ref().map_or(0, |slot| slot.before);
            self.leave_current(Fate::Continued);
            self.current = slot.map(|slot| Slot { before, ..slot });
        }
        let deck = self
            .current
            .as_mut()
            .filter(|slot| slot.id == id)
            .and_then(|slot| slot.deck.take());
        if let Some(deck) = deck {
            self.order(Order::Begin(deck));
        }
    }

    /// The current song cannot go on at `at`.
    fn break_off(&mut self, at: Duration, error: Error) {
        if let Some(slot) = &self.current {
            self.tell(Event::Broken {
                key: slot.key,
                at,
                error,
            });
        }
        self.leave_current(Fate::Over);
        self.drop_next();
        self.order(Order::Stop);
        if self.playing {
            self.order(Order::Play);
        }
    }

    // The mixer.

    /// Deals with what the mixer told and returns how many notes that were.
    fn read_notes(&mut self) -> u64 {
        let mut read = 0;
        while let Ok(note) = self.notes.pop() {
            read += 1;
            self.note(note);
        }
        read
    }

    fn note(&mut self, note: Note) {
        match note {
            Note::Sounding(id, frame, heard) => {
                self.settle_on(id);
                if let Some(slot) = self.current.as_ref().filter(|slot| slot.id == id) {
                    self.tell(Event::Sounding {
                        key: slot.key,
                        at: time(frame),
                        heard,
                        rate: slot.song.pace.speed,
                    });
                }
            }
            Note::Overlapping(old, new) => {
                // The old one is over when it comes back, and until then it is only heard.
                if self.current.as_ref().is_some_and(|slot| slot.id == old) {
                    self.leave_current(Fate::Over);
                    self.go_on_with(new);
                }
            }
            Note::Waiting(id, frame) => {
                if let Some(slot) = self.current.as_ref().filter(|slot| slot.id == id) {
                    self.tell(Event::Waiting {
                        key: slot.key,
                        at: time(frame),
                    });
                }
            }
            Note::Paused(place) => {
                let slot = self.current.as_ref();
                if let Some((id, frame)) = place
                    && let Some(slot) = slot.filter(|slot| slot.id == id)
                {
                    self.tell(Event::Paused {
                        key: slot.key,
                        at: time(frame),
                    });
                }
            }
            Note::Back(deck, left) => self.back(&deck, left),
            Note::Shaped(rack) => {
                drop(rack);
                self.shapes = false;
                // It may have been on its way when another shape was asked for.
                self.send_shape();
            }
            Note::Mono(mono) => self.tell(Event::Mono(mono)),
        }
    }

    /// The mixer went on to a song that was taken back a moment too late. It is the current one,
    /// unless another was loaded meanwhile, for which the mixer is about to give it back.
    fn settle_on(&mut self, id: u64) {
        if self.current.is_some() {
            return;
        }
        if let Some(at) = self
            .leaving
            .iter()
            .position(|leaving| leaving.slot.id == id)
        {
            self.current = Some(self.leaving.swap_remove(at).slot);
        }
    }

    fn back(&mut self, deck: &Deck, left: Left) {
        let finished = matches!(left, Left::Ended(_));
        let place = self
            .leaving
            .iter()
            .position(|leaving| leaving.slot.id == deck.id);
        if let Some(place) = place {
            let Leaving { slot, fate } = self.leaving.swap_remove(place);
            let heard = slot.before + deck.played;
            match fate {
                Fate::Continued => self.credit(slot.key, deck.played),
                Fate::Unheard if deck.played == 0 => {}
                Fate::Unheard | Fate::Over => self.over(slot.key, heard, finished),
            }
        } else if self.current.as_ref().is_some_and(|slot| slot.id == deck.id) {
            // A seek that was under way has lost its song.
            self.seeking = None;
            if let Some(slot) = self.current.take() {
                if left == Left::Broke {
                    self.tell(Event::Broken {
                        key: slot.key,
                        at: time(deck.frame()),
                        error: slot.error.unwrap_or(Error::Cut),
                    });
                }
                self.over(slot.key, slot.before + deck.played, finished);
            }
        }
        if let Left::Ended(Some(now)) = left {
            self.go_on_with(now);
        }
    }

    /// The mixer went on with this one by itself.
    fn go_on_with(&mut self, id: u64) {
        if self.next.as_ref().is_some_and(|slot| slot.id == id) {
            self.current = self.next.take();
        } else {
            self.settle_on(id);
        }
    }

    /// Adds what was heard before a seek to the slot that plays on, or that did last.
    fn credit(&mut self, key: Key, played: u64) {
        let leaving = self
            .leaving
            .iter_mut()
            .filter(|leaving| leaving.fate != Fate::Continued)
            .map(|leaving| &mut leaving.slot);
        if let Some(slot) = self
            .current
            .iter_mut()
            .chain(leaving)
            .find(|slot| slot.key == key)
        {
            slot.before += played;
        }
    }

    fn order(&mut self, order: Order) {
        if self.running {
            if let Err(rtrb::PushError::Full(order)) = self.orders.push(order) {
                // The device has stopped asking without saying so.
                self.render.obey(Some(order));
            }
        } else {
            self.render.obey(Some(order));
        }
    }

    // The stream.

    /// Makes the stream ask for samples if something may sound.
    fn run_stream(&mut self) {
        if self.running || !self.playing {
            return;
        }
        if self.stream.is_none() {
            self.stream = match self.open_stream() {
                Ok(stream) => Some(stream),
                Err(error) => return self.no_output(error),
            };
        }
        match self.stream.as_ref().map(|stream| stream.play()) {
            Some(Err(error)) => {
                self.stream = None;
                self.no_output(error);
            }
            _ => self.running = true,
        }
    }

    fn open_stream(&mut self) -> Result<Box<dyn Stream>, Error> {
        self.opened += 1;
        let number = self.opened;
        let mut open = |device: Option<&str>| {
            let post = self.post.clone();
            let lost = Box::new(move || post.send(Message::Lost(number)));
            self.output.open(device, self.render.clone(), lost)
        };
        let chosen = self.device.as_deref().map(|chosen| open(Some(chosen)));
        self.substitute = matches!(chosen, Some(Err(_)));
        match chosen {
            Some(Ok(stream)) => Ok(stream),
            _ => open(None),
        }
    }

    fn no_output(&mut self, error: Error) {
        self.playing = false;
        self.order(Order::Pause);
        self.tell(Event::NoOutput(error));
    }

    /// Closes the stream, and opens the right one if something sounds.
    fn reopen(&mut self) {
        // Closing it first means that nobody renders while it is not running.
        self.stream = None;
        self.running = false;
        self.render.obey(None);
        self.run_stream();
        if self.running {
            self.order(Order::Play);
        }
    }

    fn lost(&mut self, number: u64) {
        if number == self.opened && self.stream.is_some() {
            let had = self.device.is_some() && !self.substitute;
            self.reopen();
            // Also where nothing tells what happens to the outputs.
            if had && self.substitute {
                self.tell(Event::Unplugged);
            }
            self.list_devices();
        }
    }

    /// An output cannot be heard any more where it was. It may be told a moment after its stream
    /// was lost.
    fn pulled(&self, id: &str, system: bool) {
        let follows = self.device.is_none() || self.substitute;
        if self.device.as_deref() == Some(id) || follows && system {
            self.tell(Event::Unplugged);
        }
    }

    /// Tells which outputs there are. If the chosen one is back the sound returns to it.
    fn list_devices(&mut self) {
        self.list = None;
        let devices = self.output.devices();
        let back = self.substitute
            && devices
                .iter()
                .any(|device| Some(&device.id) == self.device.as_ref());
        self.tell(Event::Devices(devices));
        if back {
            self.reopen();
        }
    }

    /// Pauses the stream a little after the last sound.
    fn rest_stream(&mut self) {
        let sounds = self.playing && self.current.is_some();
        if sounds || !self.running {
            self.rest = None;
            return;
        }
        let at = *self.rest.get_or_insert_with(|| Instant::now() + REST);
        if Instant::now() >= at {
            self.rest = None;
            self.running = false;
            if let Some(stream) = &self.stream
                && stream.pause().is_err()
            {
                self.stream = None;
            }
            self.render.obey(None);
            self.post.thread.unpark();
        }
    }
}

/// The factor for a volume as heard. `PulseAudio` and `PipeWire` put a cube between the two
/// (`pa_sw_volume_to_linear`), which makes equal steps of a slider sound equal.
fn amplitude(heard: f32) -> f32 {
    heard.clamp(0.0, 1.0).powi(3)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command as Program;
    use std::sync::mpsc::channel;

    use parking_lot::Mutex;

    use super::*;
    use crate::{Input, Tape};

    fn tone(directory: &Path) -> Input {
        let path = directory.join("a.wav");
        let made = Program::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
            .arg("sine=440:r=48000:d=0.3")
            .arg(&path)
            .status();
        assert!(made.unwrap().success());
        Input::File(path)
    }

    /// Two songs join in the mixer, and before the control thread hears of it another is loaded.
    #[test]
    fn a_song_loaded_during_a_join_is_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let input = tone(dir.path());
        let song = |key| Song::new(key, input.clone());
        let over = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&over);
        let tape = Tape::default();
        let (sender, inbox) = channel();
        let post = Post::new(sender, std::thread::current(), Arc::default());
        let event = move |event| {
            if let Event::Over { key, .. } = event {
                told.lock().push(key);
            }
        };
        let mut control = Control::new(
            Box::new(tape.clone()),
            Box::new(event),
            post,
            Arc::new(Scope::new()),
        );
        let decoded = |control: &mut Control, songs: usize| {
            for _ in 0..songs * 2 {
                let Ok(Message::Decoder(id, progress)) = inbox.recv() else {
                    panic!("not from a decoder");
                };
                control.progress(id, progress);
            }
        };
        control.command(Command::Load(song(1)));
        control.command(Command::Prepare(Some(song(2))));
        control.command(Command::Play);
        decoded(&mut control, 2);
        // The first song is 30 of these, so this ends within the second.
        for _ in 0..40 {
            assert!(tape.pull(480).iter().any(|sample| *sample != 0.0));
        }
        control.command(Command::Load(song(3)));
        decoded(&mut control, 1);
        for _ in 0..4 {
            tape.pull(480);
            while let Ok(note) = control.notes.pop() {
                control.note(note);
            }
        }
        assert_eq!(control.current.as_ref().map(|slot| slot.key), Some(3));
        control.quit();
        assert_eq!(*over.lock(), [1, 2, 3]);
    }
}
