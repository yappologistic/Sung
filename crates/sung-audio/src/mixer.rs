//! What runs inside the output's callback.
//!
//! [`Mixer::render`] fills a buffer from the current song and goes on with the next one in the
//! middle of the buffer when the current one ends. It never waits: a song without data is
//! silence. It frees nothing either: a song it is done with goes back to the control thread in a
//! note, and there is always room for that one: while there is little, orders wait and other notes
//! are lost.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::Thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rtrb::{Consumer, Producer};

use crate::blend::{Blend, Swap};
use crate::control::Work;
use crate::decoder::{PREBUFFER, Samples};
use crate::effects::{Curve, Rack, Shape};
use crate::spectrum::Pen;
use crate::{CHANNELS, RATE, Song, frames, time};

/// The length of every fade, in samples: 10 ms. Shorter clicks, longer is felt as delay.
const FADE: usize = RATE as usize / 100 * CHANNELS;
/// Samples mixed in one go while two songs sound.
const SIDE: usize = 1024;
/// Where the guard against distortion begins: -1 dB below full scale.
const KNEE: f32 = 0.891;
/// Notes there is always room for, so that every song in here can go back: the four it may hold and
/// one that an order brings. An order may bring effects instead.
const ROOM: usize = 8;
/// How much must be there to go on after running dry: 1 s, so that a slow line does not stutter.
const REFILL: usize = RATE as usize * CHANNELS;

/// A song in the mixer.
#[derive(Debug)]
pub(crate) struct Deck {
    pub(crate) id: u64,
    /// The first frame of the song that is in the ring.
    pub(crate) start: u64,
    /// Frames played since.
    pub(crate) played: u64,
    /// Frames of the song in one that is played.
    pace: f64,
    /// Frames for which it sounds together with the one before it.
    overlap: u64,
    /// How the two change places then.
    blend: Blend,
    /// Begins where the song it replaces is by then, not at `start`.
    pub(crate) joins: bool,
    /// The song's own factor.
    pub(crate) gain: Ramp,
    samples: Samples,
    /// Samples needed before it may sound. 0 while it does.
    needs: usize,
    /// It was told that it is waited for, which is said once each time.
    late: bool,
    /// The reader was woken for this half of the ring.
    woken: bool,
}

impl Deck {
    pub(crate) fn new(id: u64, song: &Song, samples: Samples) -> Self {
        Self {
            id,
            start: frames(song.start),
            played: 0,
            pace: f64::from(song.pace.speed),
            overlap: frames(song.overlap),
            blend: song.blend,
            joins: false,
            gain: Ramp::at(song.gain),
            samples,
            needs: PREBUFFER,
            late: false,
            woken: false,
        }
    }

    /// Whether it can begin without a word from its decoder.
    pub(crate) fn begins(&self) -> bool {
        self.samples.begins
    }

    /// Where it is in the song.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "exact for longer than any song, and never negative"
    )]
    pub(crate) fn frame(&self) -> u64 {
        self.start + (self.played as f64 * self.pace).round() as u64
    }

    /// How many samples it is behind `other`, if it has those and enough to go on with.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a moment, counted in frames"
    )]
    fn behind(&self, other: &Self) -> Option<usize> {
        let behind = other.frame().saturating_sub(self.start);
        let skip = (behind as f64 / self.pace).round() as usize * CHANNELS;
        let gone = self.samples.ring.is_abandoned();
        (self.ready() >= skip + PREBUFFER || gone).then(|| skip.min(self.ready()))
    }

    /// Moves on to where `other` is, unheard, if it has come as far. Returns whether it did.
    fn catch_up(&mut self, other: &Self) -> bool {
        let Some(skip) = self.behind(other) else {
            return false;
        };
        if let Ok(chunk) = self.samples.ring.read_chunk(skip) {
            chunk.commit_all();
            self.played = (skip / CHANNELS) as u64;
            self.start = self.frame();
            self.played = 0;
        }
        true
    }

    /// Whether everything that is left of it is in the ring.
    fn is_whole(&self) -> bool {
        self.samples.whole.load(Ordering::Acquire)
    }

    /// Whole frames to be had, in samples.
    fn ready(&self) -> usize {
        let ready = self.samples.ring.slots();
        ready - ready % CHANNELS
    }

    /// Takes samples into `out` and returns how many.
    fn take(&mut self, out: &mut [f32]) -> usize {
        let most = self.ready().min(out.len());
        let out = out.get_mut(..most).unwrap_or_default();
        let taken = self.samples.ring.pop_partial_slice(out).0.len();
        self.played += (taken / CHANNELS) as u64;
        let low = self.samples.ring.slots() < self.samples.low;
        if low && !self.woken {
            self.samples.reader.unpark();
        }
        self.woken = low;
        taken
    }

    /// Adds its next moment to `tail`, fading out from `level`.
    fn add_to_tail(&mut self, tail: &mut [f32], level: f32) {
        let mut last = [0.0; FADE];
        let taken = self.take(&mut last);
        let mut close = Ramp::at(1.0);
        close.go(0.0);
        let from = last.as_chunks::<CHANNELS>().0;
        for (to, from) in tail.as_chunks_mut::<CHANNELS>().0.iter_mut().zip(from) {
            let gain = close.next() * level;
            for (to, from) in to.iter_mut().zip(from) {
                *to += from * gain;
            }
        }
        // What was taken for the fade was half heard at best; it does not count.
        self.played -= (taken / CHANNELS) as u64;
    }
}

/// What the control thread asks for.
#[expect(
    clippy::large_enum_variant,
    reason = "a box for the curve would have to be freed in the output's callback, and 64 of these \
              are 30 KB"
)]
#[derive(Debug)]
pub(crate) enum Order {
    /// Make this the current song.
    Begin(Box<Deck>),
    /// The current song is about to be begun at another place, which may be decoded after it has
    /// ended here. It is waited for then.
    Await,
    /// Choose what follows it.
    Follow(Option<Box<Deck>>),
    /// Go on with what follows, now.
    Skip,
    Play,
    Pause,
    /// Forget both songs.
    Stop,
    /// The factor for each sample.
    Volume(f32),
    /// The second factor, and in how many frames it gets there.
    Dim(f32, u64),
    /// The factor for the samples of one song.
    Gain(u64, f32),
    /// What is done to the sound, with the filters for its tone and the memory for all of it if the
    /// mixer has none.
    Shape(Shape, Curve, Option<Box<Rack>>),
    /// The sound as it was, to compare, or not any more.
    Original(bool),
}

/// Why a song left the mixer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Left {
    /// It played to its end. The song that took over, if one did.
    Ended(Option<u64>),
    /// Its decoder broke off.
    Broke,
    /// It was replaced.
    Replaced,
}

/// What the control thread is told.
#[derive(Debug)]
pub(crate) enum Note {
    /// A song sounds from this frame on, heard at that time.
    Sounding(u64, u64, Instant),
    /// The end of the first song and the beginning of the second sound together from here on.
    Overlapping(u64, u64),
    /// A song ran dry at this frame.
    Waiting(u64, u64),
    /// Fell silent after [`Order::Pause`]: the song and its frame.
    Paused(Option<(u64, u64)>),
    /// Here is a song back.
    Back(Box<Deck>, Left),
    /// Here are the effects back. Nothing is heard of them any more.
    Shaped(Box<Rack>),
    /// The song that sounds has turned out to be one in mono, or not to be.
    Mono(bool),
}

/// A value that moves in a straight line, a step per frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    from: f32,
    to: f32,
    done: u64,
    frames: u64,
}

impl Ramp {
    pub(crate) fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            done: 0,
            frames: 0,
        }
    }

    fn go(&mut self, to: f32) {
        self.go_in(to, (FADE / CHANNELS) as u64);
    }

    pub(crate) fn go_in(&mut self, to: f32, frames: u64) {
        *self = Self {
            from: self.now(),
            to,
            done: 0,
            frames,
        };
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "the part of a fade does not need every digit"
    )]
    fn now(self) -> f32 {
        if self.done >= self.frames {
            self.to
        } else {
            self.from + (self.to - self.from) * (self.done as f32 / self.frames as f32)
        }
    }

    /// Where it will stay.
    pub(crate) fn goal(self) -> f32 {
        self.to
    }

    #[inline]
    pub(crate) fn next(&mut self) -> f32 {
        let now = self.now();
        self.done = (self.done + 1).min(self.frames);
        now
    }

    /// Exactly silent and staying so.
    pub(crate) fn is_silent(self) -> bool {
        self.now() <= 0.0 && self.to <= 0.0
    }
}

/// The end of a song under the beginning of the next.
#[derive(Debug)]
struct Fading {
    deck: Box<Deck>,
    /// Frames of the overlap that were heard.
    at: u64,
    /// Its length in frames.
    frames: u64,
    blend: Blend,
}

impl Fading {
    /// How far the overlap is, so many frames ahead.
    #[expect(
        clippy::cast_precision_loss,
        reason = "the part of a fade does not need every digit"
    )]
    fn part(&self, ahead: u64) -> f32 {
        ((self.at + ahead) as f32 / self.frames as f32).min(1.0)
    }
}

/// Bends what is close to full scale so that it never gets past it. Below the knee, where nearly
/// all of any song is, nothing changes.
fn guard(sample: f32) -> f32 {
    let over = sample.abs() - KNEE;
    if over <= 0.0 {
        return sample;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * (over / room).tanh()).copysign(sample)
}

/// The same for a part of the way, while the limiter of the effects takes over or gives back.
fn guard_by(sample: f32, part: f32) -> f32 {
    if part >= 1.0 {
        return guard(sample);
    }
    sample + (guard(sample) - sample) * part
}

/// Two songs, the volume and the fades.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is about something else, and all sixteen combinations occur"
)]
#[derive(Debug)]
pub(crate) struct Mixer {
    current: Option<Box<Deck>>,
    next: Option<Box<Deck>>,
    /// The current song at another speed, until it has caught up with it.
    joining: Option<Box<Deck>>,
    /// The current song goes on from another place and does not end before that.
    awaits: bool,
    /// The song before the current one, while its end still sounds.
    fading: Option<Fading>,
    /// Hands the bass over.
    swap: Swap,
    /// The samples of that song, for a moment.
    side: Box<[f32]>,
    playing: bool,
    /// Whether the end of playing was told.
    quiet: bool,
    /// The person's volume.
    volume: Ramp,
    /// Turns the music down slowly, for the sleep timer.
    dim: Ramp,
    /// Opens on play, closes on pause.
    gate: Ramp,
    /// The last moment of a song that was cut off, faded out, and how much of it is mixed in.
    tail: Box<[f32]>,
    tail_from: usize,
    /// The next sound is a new beginning and is told.
    announce: bool,
    /// What is done to the sound, if anything is.
    rack: Option<Box<Rack>>,
    /// How much of the guard there is: none while the effects have a better one.
    guards: Ramp,
    /// The song that sounded last.
    sounded: u64,
    /// Writes down what is played, for whoever looks at it.
    pen: Pen,
    orders: Consumer<Order>,
    notes: Producer<Note>,
    owner: (Thread, Arc<Work>),
}

impl Mixer {
    pub(crate) fn new(
        orders: Consumer<Order>,
        notes: Producer<Note>,
        pen: Pen,
        owner: (Thread, Arc<Work>),
    ) -> Self {
        Self {
            current: None,
            next: None,
            joining: None,
            awaits: false,
            fading: None,
            swap: Swap::new(),
            side: vec![0.0; SIDE].into(),
            playing: false,
            quiet: true,
            volume: Ramp::at(1.0),
            dim: Ramp::at(1.0),
            gate: Ramp::at(0.0),
            tail: vec![0.0; FADE].into(),
            tail_from: FADE,
            announce: true,
            rack: None,
            guards: Ramp::at(1.0),
            sounded: 0,
            pen,
            orders,
            notes,
            owner,
        }
    }

    /// Whether the next song could follow at once.
    fn is_followed(&mut self) -> bool {
        self.take_orders();
        let begins = |deck: &Deck| deck.ready() >= deck.needs || deck.is_whole();
        self.next.as_deref().is_some_and(begins)
    }

    /// Whether so many samples can be taken without a song running dry that its reader still
    /// works on, and whether everything that was asked for has been done.
    fn reaches(&mut self, samples: usize) -> bool {
        self.take_orders();
        if !self.owner.1.is_done() {
            return false;
        }
        let has = |deck: &Deck| {
            let is_over = || deck.is_whole() || deck.samples.ring.is_abandoned();
            deck.ready() >= deck.samples.tail + samples.max(deck.needs) || is_over()
        };
        let begins = |deck: &Deck| deck.ready() >= deck.needs || deck.is_whole();
        let fading = self.fading.as_ref().is_none_or(|fading| has(&fading.deck));
        // Another speed that comes late would find the song over.
        let joining = self.joining.as_ref().zip(self.current.as_ref());
        let joined = joining.is_none_or(|(new, old)| new.behind(old).is_some());
        fading
            && joined
            && self.current.as_deref().is_none_or(|deck| {
                // Where it ends, or they overlap, the next one has to be ready.
                has(deck)
                    && self.next.as_deref().is_none_or(|next| {
                        let overlap = usize::try_from(next.overlap).unwrap_or(usize::MAX);
                        let last = overlap.saturating_mul(CHANNELS).saturating_add(samples);
                        !deck.is_whole() || deck.ready() >= last || begins(next)
                    })
            })
    }

    /// Fills `out`, whose first frame is heard at `heard`.
    pub(crate) fn render(&mut self, out: &mut [f32], heard: Instant) {
        // An order sends back at most what is in here and what it brings, and that has room.
        while self.notes.slots() > ROOM
            && let Ok(order) = self.orders.pop()
        {
            self.obey(order);
        }
        out.fill(0.0);
        let mut done = 0;
        let rings = self.tail_from < self.tail.len();
        while done < out.len() {
            let room = out.get_mut(done..).unwrap_or_default();
            let offset = time((done / CHANNELS) as u64);
            let played = self.play_into(room, heard + offset);
            if played == 0 {
                break;
            }
            done += played;
        }
        if self.tail_from < self.tail.len() {
            let tail = self.tail.get(self.tail_from..).unwrap_or_default();
            for (sample, old) in out.iter_mut().zip(tail) {
                *sample += old;
            }
            self.tail_from += out.len().min(tail.len());
        }
        if let Some(rack) = &mut self.rack {
            rack.work(out, done > 0 || rings);
            if let Some(mono) = rack.mono() {
                self.tell(Note::Mono(mono));
            }
            self.give_back();
        }
        self.tell_quiet();
    }

    /// Sends the effects back once nothing is heard of them.
    fn give_back(&mut self) {
        let leaves = self.rack.as_ref().is_none_or(|rack| rack.is_leaving());
        if leaves != (self.guards.goal() > 0.0) {
            self.guards.go(if leaves { 1.0 } else { 0.0 });
        }
        // Without room it goes next time.
        if self.notes.slots() > ROOM
            && let Some(rack) = self.rack.take_if(|rack| rack.is_over())
        {
            self.guards = Ramp::at(1.0);
            self.tell(Note::Shaped(rack));
        }
    }

    /// Plays from the current song into the start of `room` and returns how many samples. 0 when
    /// there is nothing to play now.
    fn play_into(&mut self, room: &mut [f32], heard: Instant) -> usize {
        loop {
            if !self.playing && self.gate.is_silent() {
                return 0;
            }
            self.try_to_join();
            let Some(deck) = &mut self.current else {
                return 0;
            };
            // In this order: whatever was written before the end was said, or before the producer
            // went, is seen after it.
            let gone = deck.is_whole() || deck.samples.ring.is_abandoned();
            let ready = deck.ready();
            if ready == 0 && gone && self.awaits {
                return 0;
            }
            if ready == 0 && gone {
                self.end_current();
                continue;
            }
            if deck.needs > 0 {
                if ready < deck.needs && !gone {
                    // It follows and is late.
                    if !std::mem::replace(&mut deck.late, true) {
                        let note = Note::Waiting(deck.id, deck.frame());
                        self.tell(note);
                    }
                    return 0;
                }
                deck.needs = 0;
                deck.late = false;
                self.announce = true;
            }
            if ready == 0 {
                deck.needs = REFILL;
                deck.late = true;
                let note = Note::Waiting(deck.id, deck.frame());
                self.tell(note);
                return 0;
            }
            if self.announce {
                self.announce = false;
                let note = Note::Sounding(deck.id, deck.frame(), heard);
                if std::mem::replace(&mut self.sounded, deck.id) != deck.id
                    && let Some(rack) = &mut self.rack
                {
                    rack.begin();
                }
                self.tell(note);
                continue;
            }
            if self.may_overlap() {
                continue;
            }
            // Borrowed again, because the lines above needed all of `self`.
            let Some(deck) = &mut self.current else {
                return 0;
            };
            // While the gate closes no more is taken than is heard, so that going on later
            // misses nothing.
            let most = if self.playing {
                room.len()
            } else {
                FADE.min(room.len())
            };
            // No further than to where the next song sets in.
            let most = match (&self.next, &self.fading) {
                (Some(next), None) if next.overlap > 0 && deck.is_whole() => {
                    let left = usize::try_from(next.overlap).unwrap_or(usize::MAX);
                    let alone = deck.ready().saturating_sub(left.saturating_mul(CHANNELS));
                    if alone > 0 { most.min(alone) } else { most }
                }
                (_, Some(_)) => most.min(SIDE),
                _ => most,
            };
            let taken = deck.take(room.get_mut(..most).unwrap_or_default());
            let frames = room.get_mut(..taken).unwrap_or_default();
            let frames = frames.as_chunks_mut::<CHANNELS>().0;
            match &mut self.fading {
                None => {
                    for frame in frames {
                        let own = deck.gain.next();
                        let gate = self.gate.next();
                        // Before the volume, so that quiet music does not look like none.
                        self.pen.write(*frame, own * gate);
                        let all = self.volume.next() * self.dim.next() * gate;
                        let guards = self.guards.next();
                        for sample in frame {
                            *sample *= own * all;
                            if own > 1.0 {
                                *sample = guard_by(*sample, guards);
                            }
                        }
                    }
                }
                Some(fading) => {
                    let side = self.side.get_mut(..taken).unwrap_or_default();
                    side.fill(0.0);
                    let left = fading.deck.take(side);
                    let side = side.as_chunks_mut::<CHANNELS>().0;
                    for (ahead, (frame, old)) in (0..).zip(frames.iter_mut().zip(side)) {
                        let part = fading.part(ahead);
                        self.swap.work(&fading.blend, part, old, frame);
                        let (goes, comes) = fading.blend.factors(part);
                        let goes = goes * fading.deck.gain.next();
                        let comes = comes * deck.gain.next();
                        let gate = self.gate.next();
                        for (sample, old) in frame.iter_mut().zip(old) {
                            *sample = *sample * comes + *old * goes;
                        }
                        self.pen.write(*frame, gate);
                        let all = self.volume.next() * self.dim.next() * gate;
                        let guards = self.guards.next();
                        for sample in frame {
                            *sample = guard_by(*sample * all, guards);
                        }
                    }
                    fading.at += (taken / CHANNELS) as u64;
                    if left < taken || fading.at >= fading.frames {
                        self.end_fading();
                    }
                }
            }
            self.pen.lift(heard + time((taken / CHANNELS) as u64));
            return taken;
        }
    }

    /// Lets the next song set in if the current one has no more left than their overlap. Returns
    /// whether it did.
    fn may_overlap(&mut self) -> bool {
        let (Some(deck), Some(next), None) = (&self.current, &self.next, &self.fading) else {
            return false;
        };
        if self.joining.is_some() || self.awaits {
            return false;
        }
        let left = (deck.ready() / CHANNELS) as u64;
        let here = next.ready() >= next.needs || next.samples.ring.is_abandoned();
        if left == 0 || left > next.overlap || !deck.is_whole() || !here || !self.playing {
            return false;
        }
        let (Some(old), Some(new)) = (self.current.take(), self.next.take()) else {
            return false;
        };
        self.tell(Note::Overlapping(old.id, new.id));
        self.swap.clear();
        self.fading = Some(Fading {
            deck: old,
            at: 0,
            frames: left,
            blend: new.blend,
        });
        self.current = Some(new);
        self.announce = true;
        true
    }

    /// Goes on with the current song at another speed if that has come as far.
    fn try_to_join(&mut self) {
        let (Some(joining), Some(current)) = (&mut self.joining, &self.current) else {
            return;
        };
        if joining.catch_up(current) {
            let joining = self.joining.take();
            self.cut_off();
            self.current = joining;
        }
    }

    /// The song before the current one is over.
    fn end_fading(&mut self) {
        if let Some(Fading { deck, .. }) = self.fading.take() {
            self.tell(Note::Back(deck, Left::Ended(None)));
        }
    }

    /// The current song has no more samples and gets none.
    fn end_current(&mut self) {
        let Some(deck) = self.current.take() else {
            return;
        };
        let whole = deck.is_whole();
        // Another speed did not come in time. If this was the end of the song, it is over in
        // both; if it only broke off, the other one goes on.
        let deck = match self.joining.take() {
            Some(joining) => {
                self.tell(Note::Back(deck, Left::Replaced));
                if !whole {
                    self.current = Some(joining);
                    self.announce = true;
                    return;
                }
                joining
            }
            None => deck,
        };
        let left = if whole {
            self.current = self.next.take();
            self.announce = true;
            Left::Ended(self.current.as_ref().map(|deck| deck.id))
        } else {
            Left::Broke
        };
        self.tell(Note::Back(deck, left));
    }

    /// Carries out all orders. For other threads than the output's: those have read the notes.
    pub(crate) fn take_orders(&mut self) {
        while let Ok(order) = self.orders.pop() {
            self.obey(order);
        }
    }

    pub(crate) fn obey(&mut self, order: Order) {
        match order {
            Order::Begin(deck) if deck.joins && self.current.is_some() => {
                if let Some(old) = self.joining.replace(deck) {
                    self.tell(Note::Back(old, Left::Replaced));
                }
            }
            Order::Begin(deck) => {
                self.cut_off();
                self.current = Some(deck);
            }
            Order::Await => self.awaits = self.current.is_some(),
            Order::Follow(deck) => {
                if let Some(old) = std::mem::replace(&mut self.next, deck) {
                    self.tell(Note::Back(old, Left::Replaced));
                }
            }
            Order::Skip => {
                self.cut_off();
                self.current = self.next.take();
            }
            Order::Stop => {
                self.cut_off();
                self.obey(Order::Follow(None));
                self.playing = false;
                self.gate = Ramp::at(0.0);
            }
            Order::Play => {
                self.playing = true;
                self.quiet = false;
                self.announce = true;
                // A song that has not begun starts with its first sample as it is. One that was
                // paused comes back softly.
                if self.current.as_ref().is_some_and(|deck| deck.frame() > 0) {
                    self.gate.go(1.0);
                } else {
                    self.gate = Ramp::at(1.0);
                }
            }
            Order::Pause => {
                self.playing = false;
                if self.is_heard() {
                    self.gate.go(0.0);
                } else {
                    self.gate = Ramp::at(0.0);
                }
            }
            Order::Volume(volume) if self.is_heard() => self.volume.go(volume),
            // The next sound begins with it.
            Order::Volume(volume) => self.volume = Ramp::at(volume),
            Order::Dim(to, frames) => self.dim.go_in(to, frames),
            Order::Shape(shape, curve, rack) => {
                let heard = self.is_heard();
                if let Some(rack) = rack {
                    match &self.rack {
                        Some(_) => self.tell(Note::Shaped(rack)),
                        None => self.rack = Some(rack),
                    }
                }
                if let Some(rack) = &mut self.rack {
                    rack.set(&shape, &curve, heard);
                }
                if !heard {
                    self.give_back();
                }
            }
            Order::Original(on) => {
                if let Some(rack) = &mut self.rack {
                    rack.original(on);
                }
            }
            Order::Gain(id, factor) => {
                let decks = [&mut self.current, &mut self.next];
                let fading = self.fading.as_mut().map(|fading| &mut fading.deck);
                let others = fading.into_iter().chain(&mut self.joining);
                let mut decks = decks.into_iter().flatten().chain(others);
                if let Some(deck) = decks.find(|deck| deck.id == id) {
                    // One that has not begun starts with it.
                    if deck.played > 0 {
                        deck.gain.go(factor);
                    } else {
                        deck.gain = Ramp::at(factor);
                    }
                }
            }
        }
    }

    /// Whether something sounds, so that a change has to be gradual.
    fn is_heard(&self) -> bool {
        let current = self.current.as_ref();
        !self.gate.is_silent() && current.is_some_and(|deck| deck.needs == 0 && deck.played > 0)
    }

    /// Takes the current song away, and what is left of the one before. If they were sounding,
    /// their next moment is faded out in `tail`, and what comes instead fades in.
    fn cut_off(&mut self) {
        self.awaits = false;
        self.announce = true;
        let heard = !self.gate.is_silent() && self.current.as_ref().is_some_and(|d| d.needs == 0);
        let all = self.volume.now() * self.dim.now() * self.gate.now();
        if heard {
            self.tail.fill(0.0);
            self.tail_from = 0;
            if self.playing {
                self.gate = Ramp::at(0.0);
                self.gate.go(1.0);
            }
        }
        let (goes, comes) = self
            .fading
            .as_ref()
            .map_or((0.0, 1.0), |fading| fading.blend.factors(fading.part(0)));
        if let Some(fading) = &mut self.fading
            && heard
        {
            let level = all * goes * fading.deck.gain.now();
            fading.deck.add_to_tail(&mut self.tail, level);
        }
        self.end_fading();
        if let Some(deck) = self.joining.take() {
            self.tell(Note::Back(deck, Left::Replaced));
        }
        if let Some(mut deck) = self.current.take() {
            if heard {
                let level = all * comes * deck.gain.now();
                deck.add_to_tail(&mut self.tail, level);
            }
            self.tell(Note::Back(deck, Left::Replaced));
        }
    }

    /// Tells once that a pause is complete.
    pub(crate) fn tell_quiet(&mut self) {
        if !self.playing && self.gate.is_silent() && !self.quiet {
            self.quiet = true;
            let place = self.current.as_ref().map(|deck| (deck.id, deck.frame()));
            self.tell(Note::Paused(place));
        }
    }

    fn tell(&mut self, note: Note) {
        // The ring holds far more notes than a buffer can cause. If the control thread is stuck
        // for seconds a note is lost, which is better than waiting here. A song is not: it would
        // be freed here, and never be over.
        let (thread, work) = &self.owner;
        let whole = matches!(note, Note::Back(..) | Note::Shaped(_));
        let fits = whole || self.notes.slots() > ROOM;
        if fits && self.notes.push(note).is_ok() {
            work.add();
        }
        thread.unpark();
    }
}

/// Makes the sound. An [`Output`](crate::Output) calls [`Self::fill`] whenever its device wants
/// more.
#[derive(Clone, Debug)]
pub struct Render(Arc<Mutex<Mixer>>);

impl Render {
    pub(crate) fn new(mixer: Mixer) -> Self {
        Self(Arc::new(Mutex::new(mixer)))
    }

    /// Fills `out` with interleaved stereo at [`RATE`]. `delay` is the time until its first frame
    /// is heard.
    ///
    /// Never waits. The lock is only ever held by another thread while no stream runs, which is
    /// when orders are carried out for it; a buffer asked for at that moment is silence.
    pub fn fill(&self, out: &mut [f32], delay: Duration) {
        match self.0.try_lock() {
            Some(mut mixer) => {
                let now = Instant::now();
                mixer.pen.look_up(now);
                mixer.render(out, now + delay);
            }
            None => out.fill(0.0),
        }
    }

    /// Whether so many frames are there already, for a [`Tape`](crate::Tape) that is pulled faster
    /// than a device would.
    pub(crate) fn reaches(&self, frames: usize) -> bool {
        self.0.lock().reaches(frames * CHANNELS)
    }

    /// Whether a song follows the current one and could do so at once.
    pub(crate) fn is_followed(&self) -> bool {
        self.0.lock().is_followed()
    }

    /// Carries out orders while no stream runs.
    pub(crate) fn obey(&self, order: Option<Order>) {
        let mut mixer = self.0.lock();
        mixer.take_orders();
        if let Some(order) = order {
            mixer.obey(order);
        }
        // Nobody hears a fade now.
        if !mixer.playing {
            mixer.gate = Ramp::at(0.0);
        }
        mixer.tail_from = mixer.tail.len();
        if let Some(rack) = &mut mixer.rack {
            rack.clear();
        }
        mixer.tell_quiet();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use rtrb::RingBuffer;

    use super::*;
    use crate::Input;
    use crate::spectrum::Scope;

    /// A song that has ended without a sample.
    fn deck(id: u64) -> Box<Deck> {
        let (_, ring) = RingBuffer::new(CHANNELS);
        let samples = Samples {
            ring,
            whole: Arc::new(AtomicBool::new(false)),
            reader: std::thread::current(),
            tail: 0,
            low: 0,
            begins: false,
        };
        let song = Song::new(id, Input::File("/none".into()));
        Box::new(Deck::new(id, &song, samples))
    }

    /// The song has all it needs, and its other speed is still being decoded.
    #[test]
    fn a_tape_waits_for_another_speed() {
        let (mut orders, to_mixer) = RingBuffer::new(4);
        let (from_mixer, _notes) = RingBuffer::new(16);
        let owner = (std::thread::current(), Arc::default());
        let pen = Pen::new(Arc::new(Scope::new()));
        let mut mixer = Mixer::new(to_mixer, from_mixer, pen, owner);
        let mut playing = deck(1);
        let (mut samples, ring) = RingBuffer::new(PREBUFFER);
        playing.samples.ring = ring;
        playing.samples.whole = Arc::new(AtomicBool::new(true));
        assert_eq!(samples.push_entire_slice(&vec![0.5; PREBUFFER]), Ok(()));
        orders.push(Order::Begin(playing)).unwrap();
        assert!(mixer.reaches(CHANNELS));
        let mut faster = deck(2);
        let (mut samples, ring) = RingBuffer::new(PREBUFFER);
        faster.samples.ring = ring;
        faster.joins = true;
        orders.push(Order::Begin(faster)).unwrap();
        assert!(!mixer.reaches(CHANNELS), "it is not there yet");
        assert_eq!(samples.push_entire_slice(&vec![0.5; PREBUFFER]), Ok(()));
        assert!(mixer.reaches(CHANNELS));
    }

    /// Another thread is in there at that moment.
    #[test]
    fn a_buffer_is_silence_rather_than_late() {
        let (_, to_mixer) = RingBuffer::new(1);
        let (from_mixer, _notes) = RingBuffer::new(1);
        let owner = (std::thread::current(), Arc::default());
        let pen = Pen::new(Arc::new(Scope::new()));
        let render = Render::new(Mixer::new(to_mixer, from_mixer, pen, owner));
        let (done, filled) = std::sync::mpsc::channel();
        let theirs = render.clone();
        let held = render.0.lock();
        std::thread::spawn(move || {
            let mut out = [1.0; 64];
            theirs.fill(&mut out, Duration::ZERO);
            done.send(out).ok();
        });
        let out = filled.recv_timeout(Duration::from_secs(20));
        drop(held);
        assert_eq!(out.ok(), Some([0.0; 64]));
    }

    /// The control thread is held up while the output goes on asking.
    #[test]
    fn every_song_comes_back_however_late_the_notes_are_read() {
        let (mut orders, to_mixer) = RingBuffer::new(16);
        let (from_mixer, mut notes) = RingBuffer::new(16);
        let owner = (std::thread::current(), Arc::default());
        let pen = Pen::new(Arc::new(Scope::new()));
        let mut mixer = Mixer::new(to_mixer, from_mixer, pen, owner);
        let (mut id, mut out) = (0, [0.0; 64]);
        for _ in 0..20 {
            while !orders.is_full() {
                let order = match id % 4 {
                    0 => Order::Play,
                    1 => Order::Follow(Some(deck(id))),
                    2 => Order::Pause,
                    _ => Order::Begin(deck(id)),
                };
                assert!(orders.push(order).is_ok());
                id += 1;
            }
            mixer.render(&mut out, Instant::now());
        }
        let mut back = Vec::new();
        while !(orders.slots() == 16 && notes.is_empty()) {
            while let Ok(note) = notes.pop() {
                if let Note::Back(deck, _) = note {
                    back.push(deck.id);
                }
            }
            mixer.render(&mut out, Instant::now());
        }
        let kept = [&mixer.current, &mixer.next].into_iter().flatten();
        back.extend(kept.map(|deck| deck.id));
        back.sort_unstable();
        assert!(back.iter().copied().eq((0..id).filter(|id| id % 2 == 1)));
    }
}
