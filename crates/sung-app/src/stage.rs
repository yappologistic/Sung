//! The now playing page set up in other ways than the cover with its controls: as records, as one
//! line of the words, as a landscape of the sound, as the cover from edge to edge, and as the video
//! of the song.
//!
//! All of these have the player bar over them, on the glass it always has, so the controls are where
//! they are in the rest of the window and nothing is built twice. The words or the queue stand
//! beside them where there is room for both. The cover is one thing in those that have it whole: it
//! flies from where one has it to where the next one does. From edge to edge it would fly over all
//! controls and hide them, so there it comes and goes where it is.
//!
//! What moves here moves while it is seen, a song plays and nobody asked for less movement. At any
//! other time nothing is counted and nothing is drawn.

mod backdrop;
mod filling;
mod flow;
mod horizon;
mod records;
mod screening;
mod sheet;
mod tints;
mod wide;
mod words;

use std::cell::{Cell, RefCell};

use rune::{Color, Cx, El, Live, TextStyle, Tx, WakeKey, col, el};
use sung_model::{Backdrop, Command, Scene, Season, Setting, Staged, Status, Track, Video};
use sung_theme::{Theme, glow, metrics, motion, shape, space, wash};
use sung_ui::line as line_of;

use crate::App;
use crate::animated::Runs;
use crate::app::Face;
use crate::layout::Layout;
use crate::parts::{COVER, Room, Slot, song_cover};
use crate::ring::Pose;

pub(crate) use backdrop::background;
use backdrop::{beat, ease};
pub(crate) use filling::{Filling, listens, told, veil};
pub(crate) use screening::Screening;
pub(crate) use sheet::{
    MINI_MOVES, actions, button, fill_button, has_button, line, panel, panel_room, rows,
};
pub(crate) use words::{Area, sung};

/// A longer wait than this was no pause between two pictures, and nothing is made up for it.
const LONGEST: f64 = 0.1;

/// From one picture to the next of what turns or flows by itself, in seconds. It is a little under
/// one of a screen with 60 a second, which draws every one, and a faster screen draws every second
/// or third one, always evenly: a disc that turns round in two seconds needs no more, and each
/// picture costs the same however little changes. What a spring or a hand moves goes with every one.
const EVEN: f64 = 0.0155;

/// The same of what has no edges that could be followed: colours that run into one another over all
/// of the window, and need minutes to go round. It is a little under every second picture of a
/// screen with 60 a second.
const SOFT: f64 = 0.03;

/// The same behind the pages where people look for music, which is no more than the light there.
const CALM: f64 = 0.05;

/// How long the next picture of a cover that moves is waited for.
const LATE: f64 = 0.06;

/// A wake may come so much too early.
const HAIR: f64 = 0.002;

/// How soon there is something new to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pace {
    /// Not until something happens.
    Rests,
    /// At this time.
    At(f64),
    /// It goes on by itself.
    Runs,
    /// Something is on its way, with every picture.
    Moves,
}

impl Pace {
    /// The sooner of the two.
    fn or(self, other: Self) -> Self {
        let rank = |pace: Self| match pace {
            Self::Rests => 0,
            Self::At(_) => 1,
            Self::Runs => 2,
            Self::Moves => 3,
        };
        match (self, other) {
            (Self::At(one), Self::At(two)) => Self::At(one.min(two)),
            _ if rank(other) > rank(self) => other,
            _ => self,
        }
    }

    fn moves(self) -> bool {
        matches!(self, Self::Runs | Self::Moves)
    }

    fn next(self, clock: f64) -> Option<f64> {
        match self {
            Self::Rests => None,
            Self::At(time) => Some(time),
            Self::Runs => Some(clock + EVEN),
            // What is due already is due with the next picture of the screen.
            Self::Moves => Some(clock),
        }
    }
}

/// What the page remembers of its setting.
#[derive(Default)]
pub(crate) struct Scenery {
    /// Whether the choice of settings is open on the page.
    pub(crate) sheet: bool,
    /// Whether it was since the page opened. Its glass has to be there to go back into the button.
    unfolded: bool,
    /// Where the cover stands: its middle and its side.
    stand: Stand,
    records: Option<Box<records::Records>>,
    horizon: Option<Box<horizon::Horizon>>,
    drift: Option<Box<backdrop::Drift>>,
    tints: Option<tints::Tints>,
    /// What the cover gives the backdrops.
    drawn: RefCell<backdrop::Drawn>,
    /// Whether the graphics card cannot draw the setting. What can be drawn without it is.
    pub(crate) plain: Cell<bool>,
    /// The colours of the page and of what floats over it, where they are not the window's.
    pub(crate) dark: Cell<Option<Theme>>,
    /// How much of the window's own colour lies over the backdrop behind every page, where there is
    /// one.
    veil: Cell<Option<f32>>,
    /// When it was moved on last, while something moves.
    last: Option<f64>,
}

impl std::fmt::Debug for Scenery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scenery")
            .field("sheet", &self.sheet)
            .field("stand", &self.stand)
            .finish_non_exhaustive()
    }
}

/// Where the cover stands in a setting, in points: its middle and its side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    x: f32,
    y: f32,
    side: f32,
}

/// The same while it moves aside for the words, or comes back.
#[derive(Debug, Default)]
struct Stand {
    to: Place,
    /// The size of the window, and whether something stands beside it.
    of: ([f32; 2], bool, Scene),
    now: [Pose; 3],
    live: Option<[Live<f32>; 3]>,
}

impl Stand {
    /// What a picture follows: the middle and the side.
    fn lives(&self) -> [Live<f32>; 3] {
        let there = [self.to.x, self.to.y, self.to.side];
        self.live.clone().unwrap_or_else(|| there.map(Live::new))
    }

    /// Whether it is where it is to be.
    fn rests(&self) -> bool {
        let to = [self.to.x, self.to.y, self.to.side];
        let far = |(now, to): (&Pose, f32)| (now.at - to).abs() > 0.01;
        !self.now.iter().zip(to).any(far)
    }
}

/// Whether the cover is on its way to its place in `to` once the page goes there from `from`. One
/// setting with a cover of its own size hands it on to the next. To the others, and from them, it
/// comes in where it is.
pub(crate) fn flies(from: Scene, to: Scene) -> bool {
    let is_held = |scene| {
        matches!(
            scene,
            Scene::Cover | Scene::Flow | Scene::Records | Scene::Horizon
        )
    };
    match to {
        Scene::Flow | Scene::Records | Scene::Horizon => is_held(from),
        Scene::Wide => false,
        // The buttons on the cover come after it.
        Scene::Cover | Scene::Words | Scene::Film => true,
    }
}

impl App {
    /// How the now playing page is set up: as was chosen, but as the cover for a song whose video is
    /// not there.
    pub(crate) fn scene(&self) -> Scene {
        match self.chosen_scene() {
            Scene::Film if !self.has_screening() => Scene::Cover,
            chosen => chosen,
        }
    }

    /// The setting that was chosen.
    pub(crate) fn chosen_scene(&self) -> Scene {
        self.now.settings.stage.scene
    }

    /// Goes on to the next one that has something to show, from the one that is seen.
    pub(crate) fn next_scene(&self) {
        let next = self.scene().next();
        let skips = next == Scene::Film && self.now.player.video == Video::None;
        self.set_scene(if skips { next.next() } else { next });
    }

    /// Whether the page is open and shows a setting other than the cover with its controls.
    pub(crate) fn is_staged(&self) -> bool {
        self.full.is_some() && self.scene() != Scene::Cover
    }

    /// The setting that is seen now, if it is one of those here.
    fn seen(&self) -> Option<Scene> {
        let face = self.full?;
        let wide = self.layout.get().class.panes() > 1;
        (self.is_staged() && (wide || face == Face::Cover)).then(|| self.scene())
    }

    /// Whether a setting has the cover of the song that is on, so that the bar has none to give.
    pub(crate) fn has_cover_on_stage(&self) -> bool {
        matches!(
            self.seen(),
            Some(Scene::Flow | Scene::Records | Scene::Horizon | Scene::Wide)
        )
    }

    /// Whether the page shows the words one line at a time.
    pub(crate) fn is_worded(&self) -> bool {
        self.seen() == Some(Scene::Words)
    }

    /// Whether the cover fills the page.
    pub(crate) fn is_cover_wide(&self) -> bool {
        self.seen() == Some(Scene::Wide)
    }

    /// Chooses a setting. The page has to know that somebody asked for what moves now.
    pub(crate) fn set_scene(&self, scene: Scene) {
        self.send(Command::Set(Setting::Stage(Staged::Scene(scene))));
    }

    /// The words belong to one of the settings: who chooses it has them beside the cover where there
    /// is room for both.
    pub(crate) fn bring_words(&mut self, to: Scene, tx: &mut Tx) {
        let has_room = self.layout.get().class.panes() > 1;
        let has_words = crate::verses::words(self).is_some_and(|words| !words.lines.is_empty());
        if to == Scene::Flow && self.full == Some(Face::Cover) && has_room && has_words {
            self.show_full(Face::Lyrics, tx);
        }
    }

    /// What lies behind the page: as was chosen, but one stage is made of the colours that flow.
    pub(crate) fn backdrop(&self) -> Backdrop {
        if self.full.is_some() && self.scene() == Scene::Flow {
            Backdrop::Drift
        } else {
            self.now.settings.stage.backdrop
        }
    }

    /// Chooses what lies behind the page.
    pub(crate) fn set_backdrop(&self, backdrop: Backdrop) {
        self.send(Command::Set(Setting::Stage(Staged::Backdrop(backdrop))));
    }

    /// Chooses the weather.
    pub(crate) fn set_season(&self, season: Season) {
        self.send(Command::Set(Setting::Stage(Staged::Season(season))));
    }

    /// Goes on to the next of them. A picture that was never chosen is passed over.
    pub(crate) fn next_backdrop(&self) {
        let stage = &self.now.settings.stage;
        let next = stage.backdrop.next();
        let skips = next == Backdrop::Picture && stage.picture.is_none();
        self.set_backdrop(if skips { next.next() } else { next });
    }

    /// Whether the now playing page is dark whatever the rest of the window is.
    pub(crate) fn is_page_dark(&self) -> bool {
        self.full.is_some()
            && match self.backdrop() {
                Backdrop::Black | Backdrop::Picture => true,
                Backdrop::Quiet | Backdrop::Drift | Backdrop::Cover => false,
            }
    }

    /// Whether the backdrop of the now playing page lies behind the others too.
    pub(crate) fn is_everywhere(&self) -> bool {
        let stage = &self.now.settings.stage;
        stage.everywhere && self.backdrop().is_of_cover() && self.now.player.track.is_some()
    }

    /// What a pane stands on: the surface, or some of it over what shines through, so that it can
    /// still be told from what is between two of them.
    pub(crate) fn ground(&self) -> Color {
        let surface = self.theme().surface;
        surface.alpha(if self.shines_through() {
            wash::PANE
        } else {
            1.0
        })
    }

    /// What the panes stand on, and with it the whole window.
    pub(crate) fn canvas(&self) -> Color {
        let through = if self.is_clear() && !self.has_veil() {
            f32::from(self.now.settings.transparency) / 100.0
        } else {
            0.0
        };
        self.theme().canvas.alpha(1.0 - through)
    }

    /// Whether the desktop shows through the window, for who chose that and does not need contrast
    /// more.
    pub(crate) fn is_clear(&self) -> bool {
        let settings = &self.now.settings;
        let contrast = settings.high_contrast || self.wishes.get().more_contrast;
        crate::settings::CAN_BE_CLEAR && settings.transparency > 0 && !contrast
    }

    /// Tells the window whether it is one that things show through, when that has changed.
    pub(crate) fn follow_clear(&mut self, tx: &mut Tx) {
        let clear = self.is_clear();
        if std::mem::replace(&mut self.clear, clear) != clear {
            tx.set_window_transparent(clear);
        }
    }

    /// Whether something is seen through the panes: the backdrop or the desktop.
    pub(crate) fn shines_through(&self) -> bool {
        self.has_veil() || self.is_clear()
    }

    /// Whether the panes stand on the backdrop.
    pub(crate) fn has_veil(&self) -> bool {
        self.scenery.veil.get().is_some()
    }

    /// The backdrop behind every page, for who chose that and as far as words can be read on it.
    pub(crate) fn behind(&self) -> El {
        let t = self.theme();
        let whole = || el().absolute(0.0, 0.0).w_full().h_full().inert();
        let there = self.is_everywhere().then(|| background(self, &t)).flatten();
        let veil = there.as_ref().and_then(|_| wash::veil(&t));
        self.scenery.veil.set(veil);
        let place = whole().key("behind").a11y_hidden();
        match (there, veil) {
            (Some(there), Some(veil)) => place
                .child(there)
                .child(whole().key("veil").fill(t.canvas.alpha(veil))),
            _ => place,
        }
    }

    /// What `draw` draws, in the colours of the now playing page while it is open.
    pub(crate) fn on_page<T>(&self, draw: impl FnOnce() -> T) -> T {
        let Some(page) = self.scenery.dark.get() else {
            return draw();
        };
        let window = self.theme.replace(page);
        let drawn = draw();
        self.theme.set(window);
        drawn
    }

    /// Moves the page's setting and what lies behind it on. Returns whether it has to be built
    /// again.
    pub(crate) fn stage(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let seen = self.seen();
        let behind = self.full.is_none() && self.is_everywhere() && !self.mini.open;
        let drifts = (self.full.is_some() || behind) && self.backdrop() == Backdrop::Drift;
        if seen != Some(Scene::Records) {
            self.scenery.records = None;
        }
        if seen != Some(Scene::Horizon) {
            self.scenery.horizon = None;
        }
        if !drifts {
            self.scenery.drift = None;
        }
        if self.full.is_none() {
            // Nothing of it is there, not even between two pictures.
            self.scenery.stand = Stand::default();
            self.scenery.unfolded = false;
            self.scenery.last = None;
            if drifts && let Some(next) = self.drift_behind(clock, tx) {
                tx.wake_at_key(key, next);
            }
            return std::mem::take(&mut self.scenery.sheet);
        }
        if !tx.window_visible() {
            self.scenery.last = None;
            return false;
        }
        let passed = self.scenery.last.map_or(0.0, |last| clock - last);
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let still = self.still();
        // What is only there to be looked at rests on a battery that is to be spared.
        let rests = self.rests();
        let plays = self.now.player.status == Status::Playing;
        // Nothing of it is seen behind a video from edge to edge, where it stays as it is.
        let drifts = drifts && !self.is_video_wide();
        let mut pace = Pace::Rests;
        let mut changed = self.scenery.drawn.get_mut().arrive();
        if let Some(scene @ (Scene::Records | Scene::Horizon)) = seen {
            let stands = self.stand(scene, passed, still);
            let tinted = self.tint(scene, passed, still);
            if stands.0 || tinted.0 {
                pace = Pace::Moves;
            }
            changed |= stands.1 || tinted.1;
        } else {
            // What leaves keeps what it followed, and nothing of it changes any more.
            self.scenery.stand = Stand::default();
            self.scenery.tints = None;
        }
        let runs = |on: bool| if on { Pace::Runs } else { Pace::Rests };
        match seen {
            Some(Scene::Records) => {
                let (goes, other) = self.turn_records(clock, passed, still, rests);
                pace = pace.or(goes);
                changed |= other;
            }
            Some(Scene::Horizon) => {
                let bands = (plays && !rests).then(|| self.engine.bands());
                let horizon = self.scenery.horizon.get_or_insert_default();
                pace = pace.or(runs(horizon.go(bands.as_ref(), passed, rests)));
            }
            Some(Scene::Cover | Scene::Flow | Scene::Words | Scene::Wide | Scene::Film) | None => {}
        }
        if drifts && let Some(next) = self.wander(clock, SOFT, plays && !rests, rests) {
            pace = pace.or(Pace::At(next));
        }
        self.scenery.last = pace.moves().then_some(clock);
        if let Some(next) = pace.next(clock) {
            tx.wake_at_key(key, next);
        }
        changed
    }

    /// The backdrop behind the other pages goes on while the window is in use and no power is to be
    /// saved: it is no more than the light in the room there. Returns when to go on.
    fn drift_behind(&mut self, clock: f64, tx: &Tx) -> Option<f64> {
        let used = tx.window_visible() && self.glass.env().focused && !self.now.saves_power();
        let plays = self.now.player.status == Status::Playing;
        let still = self.still();
        self.wander(clock, CALM, plays && used && !still, still)
            .filter(|_| tx.window_visible())
    }

    /// Moves the wandering colours on, `step` seconds after the last time and no sooner, whoever
    /// else has asked for a picture meanwhile. Before them a cover may move that has some 24
    /// pictures a second: then they go on with each of those and need none in between. Returns
    /// when to go on, unless they rest.
    fn wander(&mut self, clock: f64, step: f64, hears: bool, still: bool) -> Option<f64> {
        let drift = self.scenery.drift.get_or_insert_default();
        let passed = drift.last.map_or(0.0, |last| clock - last);
        let (soonest, latest) = match self.animated.runs {
            Runs::Not => (step, step),
            Runs::On => (LATE, LATE),
            Runs::Next => (step, LATE),
        };
        if passed > 0.0 && passed < soonest - HAIR {
            return Some(clock - passed + latest);
        }
        let bands = hears.then(|| self.engine.bands());
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let goes = drift.go(bands.as_ref(), passed, still);
        drift.last = goes.then_some(clock);
        goes.then_some(clock + latest)
    }

    /// Goes on to where the cover is to stand. A window that changes its size takes it along at
    /// once; it makes way for the words, and comes back, on a spring. Returns whether it is on its
    /// way, and whether the view has to look at it anew.
    fn stand(&mut self, scene: Scene, passed: f32, still: bool) -> (bool, bool) {
        let layout = self.layout.get();
        let beside = beside(&layout, self.full);
        let to = place(scene, &layout, beside);
        let of = ([layout.width, layout.height], beside > 0.0, scene);
        let stand = &mut self.scenery.stand;
        if stand.of.2 != scene {
            // The one that leaves goes on to follow what it followed.
            *stand = Stand::default();
        }
        let to_all = [to.x, to.y, to.side];
        let (size, ..) = stand.of;
        let is_new = stand.live.is_none();
        let jumps = still || size.map(f32::to_bits) != of.0.map(f32::to_bits) || is_new;
        stand.of = of;
        stand.to = to;
        if jumps {
            stand.now = to_all.map(Pose::still);
        }
        let mut moves = false;
        for (now, to) in stand.now.iter_mut().zip(to_all) {
            // The spring counts in shares of its way, and a point is little of a window.
            let mut share = Pose {
                at: now.at / POINTS,
                speed: now.speed / POINTS,
            };
            moves |= share.go(motion::DEFAULT_SPATIAL, to / POINTS, passed);
            *now = Pose {
                at: share.at * POINTS,
                speed: share.speed * POINTS,
            };
        }
        let live = stand.live.get_or_insert_with(|| to_all.map(Live::new));
        for (live, now) in live.iter().zip(stand.now) {
            live.set(now.at);
        }
        (moves, is_new)
    }

    /// Looks whether the graphics card can draw what is chosen.
    pub(crate) fn look_at_stage(&self, cx: &mut Cx<Self>) {
        let spec = match self.seen() {
            Some(Scene::Records) => records::shader(),
            Some(Scene::Horizon) => horizon::shader(),
            _ => return,
        };
        self.scenery.plain.set(cx.shader_status(&spec).is_failed());
    }
}

/// What draws the scenes.
pub(crate) fn shaders() -> [rune::ShaderSpec; 2] {
    [records::shader(), horizon::shader()]
}

/// The light behind the cover with its controls, for who chose it: the cover is `cover` wide and
/// what is seen of it `side`, less where the sound stands around it. A cover without a colour has
/// none.
pub(crate) fn glow(app: &App, t: &Theme, cover: f32, side: f32) -> Option<El> {
    if !app.now.settings.stage.glow {
        return None;
    }
    let seed = app.background.borrow().seed()?;
    let ringed = side < cover;
    let (at, high) = ((cover - side) * 0.5, side - glow::LIFT);
    let radius = if ringed { side * 0.5 } else { shape::LARGE };
    Some(
        el().key("page glow")
            .absolute(at, at)
            .size(side, high)
            .radius(radius)
            .inert()
            .a11y_hidden()
            .motion(motion::SLOW_EFFECTS)
            .transition(motion::over(motion::SLOW_EFFECTS))
            .shadow(0.0, glow::BLUR, glow::glow(seed, t.dark)),
    )
}

/// So many points count as one on the way of the cover: where it rests it is a fifth of a point off
/// at most.
const POINTS: f32 = 100.0;

/// The width of the words or the queue beside a setting, 0 where there are none.
pub(crate) fn beside(layout: &Layout, face: Option<Face>) -> f32 {
    match face {
        Some(Face::Lyrics | Face::Queue) if layout.class.panes() > 1 => {
            ((layout.width - 3.0 * space::HUGE) * 0.42).min(metrics::LYRICS_MAX)
        }
        _ => 0.0,
    }
}

/// What a setting leaves free at its right for what stands `beside` it.
fn taken(beside: f32) -> f32 {
    if beside > 0.0 {
        beside + space::HUGE
    } else {
        0.0
    }
}

/// How far words stand from the edge of the page.
fn edge(layout: &Layout) -> f32 {
    if layout.compact() {
        layout.class.margin()
    } else {
        space::HUGE
    }
}

/// The song, in one line for its title and one for who made it.
fn names(t: &Theme, track: &Track, [title, artist]: [TextStyle; 2]) -> El {
    col()
        .child(line_of(&*track.title, title, t.on_surface))
        .child(line_of(track.artist_line(), artist, t.on_surface_variant))
}

/// Where the cover stands in a setting.
fn place(scene: Scene, layout: &Layout, beside: f32) -> Place {
    let taken = taken(beside);
    // From under the controls at the top to over the bar.
    let room = [
        layout.width - taken,
        layout.height - metrics::HEADER - layout.floating(),
    ];
    match scene {
        Scene::Records => records::place(room),
        Scene::Horizon => horizon::place(layout, room),
        Scene::Wide | Scene::Flow | Scene::Words | Scene::Cover | Scene::Film => Place::default(),
    }
}

/// What the page holds in a setting: that, and the words or the queue beside it.
pub(crate) fn body(app: &App, t: &Theme, track: &Track, text: impl FnOnce(Room) -> El) -> El {
    let layout = app.layout.get();
    let beside = beside(&layout, app.full);
    let scene = app.scene();
    let shown = match scene {
        Scene::Records => records::view(app, t),
        Scene::Horizon => horizon::view(app, t, track),
        Scene::Flow => flow::view(app, t, track, beside),
        Scene::Words => words::view(app, t, track, beside),
        Scene::Wide => wide::view(app, t, track, beside),
        Scene::Film => screening::view(app, track, beside),
        // That one is the page's own.
        Scene::Cover => el(),
    };
    let words = (beside > 0.0).then(|| {
        let room = Room {
            top: 0.0,
            bottom: space::L + crate::notice::room(app),
        };
        col()
            .key("beside stage")
            .absolute(layout.width - beside - space::HUGE, 0.0)
            .w(beside)
            .h_full()
            .pt(metrics::HEADER)
            // They end over the bar. It is glass, and pieces of lines would be read through it.
            .pb(layout.floating())
            .transition(motion::through())
            .child(text(room))
    });
    el().w_full()
        .h_full()
        .child(
            el().key(format!("stage {}", scene.name()))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .transition(motion::fade())
                .child(shown),
        )
        .children(words)
}

/// Pieces of a fade, too short to be told from a curve.
const STOPS: u8 = 7;

/// The stops of a fade from all of it at `from` to nothing at `to`.
fn melting(from: f32, to: f32) -> Vec<(f32, f32)> {
    (0..=STOPS)
        .map(|step| {
            let at = f32::from(step) / f32::from(STOPS);
            let gone = at * at * (3.0 - 2.0 * at);
            ((from + (to - from) * at).clamp(0.0, 1.0), 1.0 - gone)
        })
        .collect()
}

/// A picture as large as the page, which melts toward the words that stand `beside` it. Where they
/// are it is gone, and they are read on what lies behind the page as they are elsewhere.
fn melt(picture: El, layout: &Layout, beside: f32, long: f32) -> El {
    if beside <= 0.0 {
        return picture;
    }
    let ends = 1.0 - (beside + space::HUGE + space::L) / layout.width.max(1.0);
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .mask_linear(std::f32::consts::FRAC_PI_2, melting(ends - long, ends))
        .child(picture)
}

/// The cover of the song that is on, where a setting has it. It flies there and to the next one.
fn flying(app: &App, track: &Track, side: f32, radius: f32) -> El {
    song_cover(app, track.art.as_ref(), side, Slot::Page)
        .radius(radius)
        .build()
        .key("page cover")
        .matched(COVER)
        .matched_motion(motion::DEFAULT_SPATIAL)
}
