//! The light that runs through the line that is sung, through each of its words and letters, as
//! long as the singer needs for them.
//!
//! [`Times`] says when a letter is sung and [`Path`] where it stands. The two together say how far
//! the light has come at any moment of the song, and nothing here remembers a moment before: a
//! seek, a pause, another speed or a late picture change where the light is and nothing else. A
//! shader draws it over the line as it is set, so the line keeps its letters, and only it is drawn
//! again. No other line has a shader, no view is built and nothing is laid out while a line is
//! sung.
//!
//! The light has a soft edge. It is a wide one where the times of letters are an estimate, because
//! nobody knows them then and a sharp one would say so.

mod path;
mod times;

use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use rune::text::TextSystem;
use rune::{Color, Cx, El, ElementShader, Live, ShaderSpec, Tx, WakeKey};
use sung_model::{LightUp, Loadable, LyricLine, Lyrics, Status};

use crate::App;

use path::Path;
pub(crate) use path::{Piece, Setting};
use times::Times;
pub(crate) use times::sung;

static LIGHT: LazyLock<ShaderSpec> =
    LazyLock::new(|| ShaderSpec::new(include_str!("sweep/sweep.wgsl")));

/// How long the edge of the light is, in heights of its letters: where the source has the times of
/// words, and where they are an estimate.
const EDGE: [f32; 2] = [1.1, 2.6];

/// From one picture to the next, in seconds: a little under one of a screen with 60 a second. The
/// light goes by less than a tenth of a letter in that time, so a faster screen shows no more.
const STEP: f64 = 0.0155;

/// As many pieces of rows fit into what a shader is told.
const PIECES: usize = 8;
/// So many of them are those before the one the light is in.
const BEHIND: usize = 3;
/// Farther than any line reaches, in points.
const NOWHERE: f32 = 1e6;

/// Where a line stands that is sung. The same one can be in several places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// In the pane beside the page, or on the now playing page if `full`.
    List { full: bool },
    /// Large on the stage of words, or in the mini player.
    Stage,
}

/// Which words of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Which {
    pub(crate) place: Place,
    pub(crate) line: usize,
    /// Those in brackets, where they are set as a second voice, or those that are not.
    pub(crate) voice: Option<Voice>,
}

/// One of the two voices of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Voice {
    Main,
    Second,
}

/// What a shader is told, as it stands now.
#[derive(Debug)]
struct Told([Live<[f32; 4]>; 14]);

impl Told {
    fn new() -> Self {
        // Nothing is lit until it is known where the letters stand.
        let told = Self(std::array::from_fn(|_| Live::new([0.0; 4])));
        told.dark();
        told
    }

    fn set(&self, at: usize, to: [f32; 4]) {
        if let Some(live) = self.0.get(at) {
            live.set(to);
        }
    }

    fn dark(&self) {
        self.set(1, [-NOWHERE, -NOWHERE, NOWHERE, 0.0]);
    }

    /// Tells it that the light is `front` far on its way, with an edge so long. Below `low` nobody
    /// sings.
    fn light(&self, path: &Path, low: f32, front: f32, edge: f32) {
        // Rows that do not fit are lit if they come before these, and not if they come after.
        let all = path.runs.len();
        let first = path.run_at(front).saturating_sub(BEHIND);
        let first = first.min(all.saturating_sub(PIECES));
        let shown = path.runs.iter().skip(first).take(PIECES);
        let mut count = 0.0;
        let mut ways = [0.0; PIECES];
        for ((run, way), at) in shown.clone().zip(&mut ways).zip(4..) {
            self.set(at, run.sides);
            let one = run.from + 1.0;
            *way = if run.is_leftward { -one } else { one };
            count += 1.0;
        }
        for (four, at) in ways.as_chunks::<4>().0.iter().zip(12..) {
            self.set(at, *four);
        }
        let above = shown.clone().next().filter(|_| first > 0);
        let below = shown.clone().next_back().filter(|_| first + PIECES < all);
        let above = above.map_or(-NOWHERE, |run| run.sides[2]);
        let below = below.map_or(NOWHERE, |run| run.sides[3]);
        self.set(1, [above, below, low, 0.0]);
        self.set(0, [front, edge, count, 0.0]);
    }
}

/// The light in some words.
#[derive(Debug)]
struct Beam {
    which: Which,
    /// The words as they are set there, without those beneath that nobody sings.
    words: String,
    /// Whether there are such.
    has_more: bool,
    /// For each letter of the line where it ends in these words, in bytes: a second voice is taken
    /// out from between the others.
    ends: Vec<usize>,
    times: Rc<Times>,
    setting: Setting,
    /// Their width once they were laid out, and the pixels to a point.
    room: [f32; 2],
    path: Option<Path>,
    told: Told,
}

/// All the light there is: that of the line that is sung, wherever it is seen.
#[derive(Default)]
pub(crate) struct Sweep {
    /// Few: one for each place, and one more for a second voice there.
    beams: Vec<Beam>,
    /// How wide the words were in each place the last time. The next line is as wide, so its light
    /// is where it belongs from the first picture on.
    widths: Vec<(Place, f32)>,
    /// Sets the words once more to see where their letters are.
    fonts: Option<Box<TextSystem>>,
    /// Where the song was at the last look.
    at: Duration,
    /// When a letter of the line is sung.
    times: Option<(usize, Option<Rc<Times>>)>,
    /// The lyrics that is about, and how fast they are sung.
    from: Option<(Arc<Loadable<Option<Lyrics>>>, f64)>,
    /// Whether the graphics card does not draw it.
    plain: bool,
    /// Whether the light goes on with the next picture.
    moves: bool,
}

impl std::fmt::Debug for Sweep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sweep")
            .field("beams", &self.beams)
            .field("at", &self.at)
            .field("times", &self.times)
            .finish_non_exhaustive()
    }
}

/// What the shader needs, to have it made before it is wanted.
pub(crate) fn shader() -> ShaderSpec {
    LIGHT.clone()
}

/// How far the edge of the light goes ahead of where it is `far` on its way through a line that is
/// `long`. In the middle of the line it is half past the letter that is sung and half before it.
/// At the beginning it has yet to come in, and at the end all of it is out: before the first letter
/// is sung nothing is lit, and after the last one everything.
fn ahead(far: f32, long: f32, edge: f32) -> f32 {
    let begins = (far / edge).clamp(0.0, 1.0);
    let ends = ((long - far) / edge).clamp(0.0, 1.0);
    edge * 0.5 * (begins + 1.0 - ends)
}

/// How far the front of the light is on its way at `at`, and how long its edge is.
fn front(beam: &Beam, path: &Path, at: Duration) -> (f32, f32) {
    let (lit, share) = beam.times.at(at);
    let end = |count: usize| {
        let last = count.checked_sub(1);
        last.map_or(0, |last| {
            beam.ends.get(last).copied().unwrap_or(beam.words.len())
        })
    };
    let (from, to) = (path.to(end(lit)), path.to(end(lit + 1)));
    let far = from + (to - from) * share;
    let high = beam
        .setting
        .pieces
        .first()
        .map_or(1.0, |piece| piece.style.size);
    let [sharp, soft] = EDGE;
    let edge = high * if beam.times.is_exact() { sharp } else { soft };
    // A short line has no room for a long edge.
    let edge = edge.min(path.long()).max(1.0);
    (far + ahead(far, path.long(), edge), edge)
}

impl Beam {
    /// Looks where the letters are.
    fn find(&mut self, fonts: &mut TextSystem) {
        let [width, scale] = self.room;
        self.path = (width > 0.0)
            .then(|| Path::new(fonts, &self.words, &self.setting, width, scale))
            .filter(|path| !path.runs.is_empty());
    }

    /// Moves the light to where it is at `at`.
    fn go(&self, at: Duration) {
        match &self.path {
            Some(path) => {
                let (front, edge) = front(self, path, at);
                let low = if self.has_more { path.low() } else { NOWHERE };
                self.told.light(path, low, front, edge);
            }
            None => self.told.dark(),
        }
    }
}

/// Where each letter of a line ends in one of its two voices.
fn ends_in(line: &LyricLine, sung: &str, times: &Times, voice: Option<Voice>) -> Vec<usize> {
    let ends = times.letters().iter().map(|letter| letter.end);
    let Some(voice) = voice else {
        // A line may be set without the spaces around it.
        let before = line.text.find(sung).unwrap_or(0);
        let within = |end: usize| end.saturating_sub(before).min(sung.len());
        return ends.map(within).collect();
    };
    let within = |end| {
        line.voices(end).map_or(0, |said| match voice {
            Voice::Main => said.main.1,
            Voice::Second => said.second.1,
        })
    };
    ends.map(within).collect()
}

impl Sweep {
    /// Whether the light goes on with the next picture, and what goes on by itself can go along.
    pub(crate) fn moves(&self) -> bool {
        self.moves
    }

    /// When each letter of a line is sung, if somebody knows.
    fn times(&mut self, lyrics: &Arc<Loadable<Option<Lyrics>>>, line: usize) -> Option<Rc<Times>> {
        let Loadable::Ready(Some(words)) = &**lyrics else {
            return None;
        };
        let known = self
            .from
            .as_ref()
            .filter(|(from, _)| Arc::ptr_eq(from, lyrics));
        let pace = known.map_or_else(|| times::pace(words), |(_, pace)| *pace);
        if known.is_none() {
            (self.beams, self.times) = (Vec::new(), None);
            self.from = Some((Arc::clone(lyrics), pace));
        }
        match &self.times {
            Some((at, times)) if *at == line => times.clone(),
            _ => {
                let times = words.lines.get(line).and_then(|line| Times::of(line, pace));
                let times = times.map(Rc::new);
                self.times = Some((line, times.clone()));
                self.beams.retain(|beam| beam.which.line == line);
                times
            }
        }
    }

    /// Looks again where the letters of some words are, which are laid out so wide now.
    fn laid_out(&mut self, which: Which, width: f32, scale: f32) {
        match self
            .widths
            .iter_mut()
            .find(|(place, _)| *place == which.place)
        {
            Some((_, was)) => *was = width,
            None => self.widths.push((which.place, width)),
        }
        let at = self.at;
        let beam = self.beams.iter_mut().find(|beam| beam.which == which);
        if let (Some(beam), Some(fonts)) = (beam, &mut self.fonts)
            && beam.room.map(f32::to_bits) != [width, scale].map(f32::to_bits)
        {
            beam.room = [width, scale];
            beam.find(fonts);
            beam.go(at);
        }
    }
}

impl App {
    /// Whether light runs through the letters of the line that is sung. Who wants less movement has
    /// none that moves, and neither has a battery that is spared.
    pub(crate) fn sweeps(&self) -> bool {
        let wanted = self.now.settings.finds.looks.light_up == LightUp::Letters;
        wanted && !self.rests() && !self.sweep.borrow().plain
    }

    /// Whether words are lit one after the other: for who chose that, and where light would run
    /// through their letters if it might move.
    pub(crate) fn lights_words(&self) -> bool {
        match self.now.settings.finds.looks.light_up {
            LightUp::Letters => !self.sweeps(),
            LightUp::Words => true,
            LightUp::Lines => false,
        }
    }

    /// Looks whether the graphics card can draw the light.
    pub(crate) fn look_at_sweep(&self, cx: &mut Cx<Self>) {
        if self.now.settings.finds.looks.light_up == LightUp::Letters {
            let is_failed = cx.shader_status(&LIGHT).is_failed();
            self.sweep.borrow_mut().plain = is_failed;
        }
    }

    /// Whether light runs through this line now: it is the one that is sung, and there are times for
    /// its letters.
    pub(crate) fn is_swept(&self, line: usize) -> bool {
        let is_sung = self.line == Some(line) && self.sweeps();
        is_sung
            && self
                .sweep
                .borrow_mut()
                .times(&self.now.lyrics, line)
                .is_some()
    }

    /// Has the light run through some words, which are drawn in the first of `inks`. What is not
    /// sung yet has the second. `said` are the words as they are set, and `setting` is how.
    pub(crate) fn swept(
        &self,
        which: Which,
        said: &str,
        setting: Setting,
        inks: [Color; 2],
        words: El,
    ) -> El {
        let sweep = &mut *self.sweep.borrow_mut();
        let Some(times) = sweep.times(&self.now.lyrics, which.line) else {
            return words;
        };
        let line = crate::verses::words(self).and_then(|words| words.lines.get(which.line));
        let Some(line) = line else {
            return words;
        };
        let scale = self.scale.get();
        let sung = sung(said);
        let fonts = sweep.fonts.get_or_insert_with(|| {
            let waker = self.bell().waker();
            Box::new(crate::ready::like_window(move || waker()))
        });
        let (at, widths) = (sweep.at, &sweep.widths);
        let same = |beam: &&mut Beam| {
            beam.which == which
                && beam.words == sung
                && beam.setting == setting
                && Rc::ptr_eq(&beam.times, &times)
                && beam.room[1].to_bits() == scale.to_bits()
        };
        let known = sweep.beams.iter().position(|beam| beam.which == which);
        let is_same = known
            .and_then(|known| sweep.beams.get_mut(known))
            .as_ref()
            .is_some_and(same);
        if !is_same {
            let width = widths.iter().find(|(place, _)| *place == which.place);
            let mut beam = Beam {
                which,
                words: sung.to_owned(),
                has_more: sung.len() < said.len(),
                ends: ends_in(line, sung, &times, which.voice),
                times,
                setting,
                room: [width.map_or(0.0, |(_, width)| *width), scale],
                path: None,
                told: Told::new(),
            };
            beam.find(fonts);
            beam.go(at);
            sweep.beams.retain(|beam| beam.which != which);
            sweep.beams.push(beam);
        }
        let Some(beam) = sweep.beams.iter().find(|beam| beam.which == which) else {
            return words;
        };
        let [sung, still] = inks;
        let mut shader = ElementShader::new(&*LIGHT);
        for (at, live) in beam.told.0.iter().enumerate() {
            shader = match at {
                2 => shader.uniform_color(sung),
                3 => shader.uniform_color(still),
                _ => shader.live_vec4(live),
            };
        }
        words
            .on_layout_tx(move |app: &mut App, [_, _, width, _], tx: &mut Tx| {
                let scale = app.scale.get();
                app.sweep.get_mut().laid_out(which, width, scale);
                tx.live_only();
            })
            .shader(shader)
    }

    /// Moves the light to where the song is, `at`, and has the window look again when it goes on.
    pub(crate) fn sweep_on(&mut self, clock: f64, at: Duration, key: WakeKey, tx: &mut Tx) {
        let shown = self.lyrics_shown() || self.mini.open;
        let line = self.line.filter(|_| shown && self.sweeps());
        let player = &self.now.player;
        let plays = player.status == Status::Playing && !self.transport.is_held();
        let rate = f64::from(player.clock.rate);
        let sweep = self.sweep.get_mut();
        (sweep.at, sweep.moves) = (at, false);
        let Some(times) = line.and_then(|line| sweep.times(&self.now.lyrics, line)) else {
            return;
        };
        // A font that was on its way is there, and the letters have other places.
        if let Some(fonts) = &mut sweep.fonts
            && fonts.async_fallbacks_unresolved()
        {
            fonts.follow_async_fallbacks();
            for beam in &mut sweep.beams {
                beam.find(fonts);
            }
        }
        for beam in &sweep.beams {
            beam.go(at);
        }
        if !plays || rate <= 0.0 || !tx.window_visible() {
            return;
        }
        if let Some(rests) = times.rests(at) {
            sweep.moves = rests <= 0.0;
            tx.wake_at_key(key, clock + (rests / rate).max(STEP));
        }
    }
}
