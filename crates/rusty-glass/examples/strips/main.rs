//! Every motion of the crate, frame by frame, one sheet per motion.
//!
//! `cargo run --example strips -- <directory> [motion] [ground] [scale] [frames a second] [calm]`
//!
//! `--help` names the motions and the grounds. At 60 frames a second unless told otherwise. Pointers
//! come and go at the same moments at any rate, so sheets of two rates can be laid beside each
//! other. With `calm` it is filmed for someone who asked for less motion.
//!
//! It opens no window. Pointer events go through Rune as in an application and the springs run
//! as they do on screen. Sheets are portable pixmaps, which most viewers open.

#[path = "../gallery/covers.rs"]
mod covers;
#[path = "../gallery/icons.rs"]
#[expect(dead_code, reason = "drawn for the gallery, and not all are in a film")]
mod icons;
#[path = "../gallery/leaves.rs"]
mod leaves;
mod menu;
mod parts;

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use rune::tooling::{HeadlessStepper, HeadlessStepperConfig};
use rune::{
    App, AppSpec, Color, Cx, El, Key, KeyEvent, Mods, Pixels, SurfaceFit, TextEdit, TextStyle, icon,
};
use rusty_glass::components::symbol;
use rusty_glass::{Env, Glass, GlassCompositor, Selection, Stage};

/// Points around the glass on every side.
const MARGIN: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    Transport,
    Menu,
    Pages,
    Materials,
    Fab,
    Bar,
    Panel,
    Turn,
    Row,
    Speeds,
    Controls,
    Message,
    Places,
    Question,
    Split,
    Work,
    Waves,
    Search,
}

#[derive(Clone, Copy)]
enum Event {
    Down(&'static str),
    /// A held pointer goes to the middle of this one.
    Over(&'static str),
    Up(&'static str),
    /// A press as far as this to the right of the middle, the pointer that goes there, and one that
    /// lets go where it is.
    Grip(&'static str, f32),
    Slide(&'static str, f32),
    LetGo,
    /// A key that is pressed and let go.
    Tap(fn() -> Key),
    /// The person changes the theme.
    Theme,
    /// How far the work has come.
    Done(Option<f32>),
    /// How much glass, seen at rest.
    Strength(f32),
    /// A page of one grey.
    Page(f32),
}

struct Film {
    name: &'static str,
    motion: Motion,
    /// Whether the pieces are out at the start.
    out: bool,
    size: (f32, f32),
    frames: u32,
    columns: usize,
    events: &'static [(u32, Event)],
}

use Event::{Done, Down, Grip, LetGo, Over, Page, Slide, Strength, Tap, Theme, Up};

const TRANSPORT: (f32, f32) = (272.0 + MARGIN * 2.0, 96.0 + MARGIN * 2.0);
const MENU: (f32, f32) = (196.0 + MARGIN * 2.0, 276.0 + MARGIN * 2.0);
const PAGES: (f32, f32) = (352.0 + MARGIN * 2.0, 52.0 + MARGIN * 2.0);

const MATERIALS: (f32, f32) = (296.0 + MARGIN * 2.0, 164.0 + MARGIN * 2.0);

const FAB: (f32, f32) = (152.0 + MARGIN * 2.0, 312.0 + MARGIN * 2.0);
const BAR: (f32, f32) = (248.0 + MARGIN * 2.0, 120.0 + MARGIN * 2.0);
const TURN: (f32, f32) = (296.0 + MARGIN * 2.0, 56.0 + MARGIN * 2.0);
const ROW: (f32, f32) = (300.0 + MARGIN * 2.0, 56.0 + MARGIN * 2.0);
const SPEEDS: (f32, f32) = (164.0 + MARGIN * 2.0, 48.0 + MARGIN * 2.0);
const CONTROLS: (f32, f32) = (300.0 + MARGIN * 2.0, 128.0 + MARGIN * 2.0);
const MESSAGE: (f32, f32) = (264.0 + MARGIN * 2.0, 120.0 + MARGIN * 2.0);
const PLACES: (f32, f32) = (328.0 + MARGIN * 2.0, 64.0 + MARGIN * 2.0);
const QUESTION: (f32, f32) = (328.0 + MARGIN * 2.0, 240.0 + MARGIN * 2.0);
const SPLIT: (f32, f32) = (224.0 + MARGIN * 2.0, 200.0 + MARGIN * 2.0);
const WORK: (f32, f32) = (264.0 + MARGIN * 2.0, 64.0 + MARGIN * 2.0);
const WAVES: (f32, f32) = (264.0 + MARGIN * 2.0, 140.0 + MARGIN * 2.0);
const SEARCH: (f32, f32) = (280.0 + MARGIN * 2.0, 56.0 + MARGIN * 2.0);
const PANEL: (f32, f32) = (224.0 + MARGIN * 2.0, 217.0 + MARGIN * 2.0);

/// A press on what opens the thing, and nothing after it.
const TAP: &[(u32, Event)] = &[(1, Down("main")), (4, Up("main"))];
/// Another one while it is on its way.
const TWICE: &[(u32, Event)] = &[
    (1, Down("main")),
    (4, Up("main")),
    (11, Down("main")),
    (13, Up("main")),
];

const fn part(
    name: &'static str,
    motion: Motion,
    out: bool,
    size: (f32, f32),
    events: &'static [(u32, Event)],
) -> Film {
    Film {
        name,
        motion,
        out,
        size,
        frames: 48,
        columns: 12,
        events,
    }
}

/// The same with a name of its own, six frames beside each other and as many as it takes.
const fn hand(
    name: &'static str,
    motion: Motion,
    out: bool,
    size: (f32, f32),
    frames: u32,
    events: &'static [(u32, Event)],
) -> Film {
    Film {
        name,
        motion,
        out,
        size,
        frames,
        columns: 6,
        events,
    }
}

const FILMS: [Film; 50] = [
    part("message-open", Motion::Message, false, MESSAGE, TAP),
    part("message-close", Motion::Message, true, MESSAGE, TAP),
    part("message-reversed", Motion::Message, false, MESSAGE, TWICE),
    hand(
        "places",
        Motion::Places,
        false,
        PLACES,
        48,
        &[(1, Down("places/3")), (5, Up("places/3"))],
    ),
    // Another choice while the marker is on its way to the first.
    hand(
        "places-changed",
        Motion::Places,
        false,
        PLACES,
        54,
        &[
            (1, Down("places/3")),
            (4, Up("places/3")),
            (9, Down("places/1")),
            (12, Up("places/1")),
        ],
    ),
    hand(
        "places-thrown",
        Motion::Places,
        false,
        PLACES,
        48,
        &[
            (1, Down("places/0")),
            (4, Slide("places/0", 20.0)),
            (6, Slide("places/0", 60.0)),
            (8, Slide("places/0", 110.0)),
            (10, Slide("places/0", 170.0)),
            (11, LetGo),
        ],
    ),
    part("question-open", Motion::Question, false, QUESTION, TAP),
    part("question-close", Motion::Question, true, QUESTION, {
        &[(1, Down("keep")), (4, Up("keep"))]
    }),
    hand(
        "slider-dragged",
        Motion::Controls,
        false,
        CONTROLS,
        48,
        &[
            (1, Grip("slider", -15.0)),
            (6, Slide("slider", 0.0)),
            (9, Slide("slider", 20.0)),
            (12, Slide("slider", 40.0)),
            (15, Slide("slider", 60.0)),
            (24, LetGo),
        ],
    ),
    hand(
        "slider-pressed",
        Motion::Controls,
        false,
        CONTROLS,
        36,
        &[(1, Grip("slider", 50.0)), (10, LetGo)],
    ),
    hand(
        "slider-keys",
        Motion::Controls,
        false,
        CONTROLS,
        48,
        &[
            (1, Grip("slider", -15.0)),
            (2, LetGo),
            (6, Tap(|| Key::PageUp)),
            (18, Tap(|| Key::End)),
        ],
    ),
    hand(
        "switch-dragged",
        Motion::Controls,
        false,
        CONTROLS,
        48,
        &[
            (1, Grip("switch", -10.0)),
            (6, Slide("switch", -5.0)),
            (9, Slide("switch", 0.0)),
            (12, Slide("switch", 5.0)),
            (15, Slide("switch", 10.0)),
            (24, LetGo),
        ],
    ),
    part("split-open", Motion::Split, false, SPLIT, {
        &[(1, Down("song/more")), (4, Up("song/more"))]
    }),
    part("split-close", Motion::Split, true, SPLIT, {
        &[(1, Down("song/more")), (4, Up("song/more"))]
    }),
    hand("work", Motion::Work, false, WORK, 120, &[]),
    hand(
        "work-known",
        Motion::Work,
        false,
        WORK,
        96,
        &[
            (10, Done(Some(0.3))),
            (50, Done(Some(0.8))),
            (76, Done(None)),
        ],
    ),
    // The song begins and stops, and the size of a download is known after a while.
    hand(
        "waves",
        Motion::Waves,
        false,
        WAVES,
        120,
        &[
            (1, Down("main")),
            (4, Up("main")),
            (30, Done(Some(0.6))),
            (66, Down("main")),
            (69, Up("main")),
            (80, Done(Some(1.0))),
        ],
    ),
    // The wave lies down in a hand and gets up again.
    hand(
        "waves-dragged",
        Motion::Waves,
        true,
        WAVES,
        96,
        &[
            (1, Grip("slider", -17.0)),
            (18, Slide("slider", 0.0)),
            (21, Slide("slider", 20.0)),
            (24, Slide("slider", 40.0)),
            (27, Slide("slider", 60.0)),
            (36, LetGo),
            (66, Tap(|| Key::Home)),
        ],
    ),
    hand(
        "search",
        Motion::Search,
        false,
        SEARCH,
        48,
        &[
            (1, Grip("search", 0.0)),
            (4, LetGo),
            (8, Tap(|| Key::Text("a".to_owned()))),
            (24, Tap(|| Key::Backspace)),
        ],
    ),
    hand(
        "bar-theme",
        Motion::Bar,
        false,
        BAR,
        48,
        &[(1, Down("main")), (4, Up("main")), (12, Theme)],
    ),
    hand(
        "places-theme",
        Motion::Places,
        false,
        PLACES,
        48,
        &[(1, Down("places/3")), (4, Up("places/3")), (9, Theme)],
    ),
    hand(
        "segments-dragged",
        Motion::Controls,
        false,
        CONTROLS,
        48,
        &[
            (1, Down("span/0")),
            (5, Slide("span/0", 30.0)),
            (9, Slide("span/0", 90.0)),
            (13, Slide("span/0", 150.0)),
            (17, Slide("span/0", 100.0)),
            (18, LetGo),
        ],
    ),
    hand(
        "fab-pressed",
        Motion::Fab,
        false,
        FAB,
        48,
        &[(1, Down("main")), (24, Up("main"))],
    ),
    hand(
        "tap-line",
        Motion::Panel,
        true,
        PANEL,
        36,
        &[(1, Down("lines/1")), (4, Up("lines/1"))],
    ),
    // Glass that turns with the page, on whatever ground the film was asked for at first.
    Film {
        name: "turn",
        motion: Motion::Turn,
        out: false,
        size: TURN,
        frames: 72,
        columns: 6,
        events: &[(1, Page(1.0)), (36, Page(0.0))],
    },
    part("fab-open", Motion::Fab, false, FAB, TAP),
    part("fab-close", Motion::Fab, true, FAB, TAP),
    part("fab-reversed", Motion::Fab, false, FAB, TWICE),
    part("bar-open", Motion::Bar, false, BAR, TAP),
    part("bar-close", Motion::Bar, true, BAR, TAP),
    part("panel-open", Motion::Panel, false, PANEL, TAP),
    part("panel-close", Motion::Panel, true, PANEL, TAP),
    part("panel-reversed", Motion::Panel, false, PANEL, TWICE),
    Film {
        name: "split",
        motion: Motion::Transport,
        out: false,
        size: TRANSPORT,
        frames: 64,
        columns: 8,
        events: &[(1, Down("play")), (6, Up("play"))],
    },
    Film {
        name: "tuck",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 56,
        columns: 8,
        events: &[(1, Down("play")), (6, Up("play"))],
    },
    Film {
        name: "press",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 96,
        columns: 8,
        events: &[(1, Down("next")), (44, Up("next"))],
    },
    Film {
        name: "tap",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 64,
        columns: 8,
        events: &[(1, Down("back")), (3, Up("back"))],
    },
    Film {
        name: "split-reversed",
        motion: Motion::Transport,
        out: false,
        size: TRANSPORT,
        frames: 64,
        columns: 8,
        events: &[
            (1, Down("play")),
            (4, Up("play")),
            (20, Down("play")),
            (23, Up("play")),
        ],
    },
    Film {
        name: "pages",
        motion: Motion::Pages,
        out: true,
        size: PAGES,
        frames: 60,
        columns: 6,
        events: &[
            (1, Down("pages/2")),
            (2, Up("pages/2")),
            (30, Down("pages/0")),
            (31, Up("pages/0")),
        ],
    },
    // A hand that takes the marker along, over the end of the bar and back.
    Film {
        name: "pages-dragged",
        motion: Motion::Pages,
        out: true,
        size: PAGES,
        frames: 60,
        columns: 6,
        events: &[
            (1, Down("pages/0")),
            (6, Over("pages/1")),
            (12, Over("pages/2")),
            (18, Over("pages/3")),
            (30, Over("pages/2")),
            (38, Up("pages/2")),
        ],
    },
    // The pointer leaves the button it pressed, comes back and lets go.
    Film {
        name: "press-left",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 72,
        columns: 8,
        events: &[
            (1, Down("back")),
            (16, Over("next")),
            (40, Over("back")),
            (54, Up("back")),
        ],
    },
    Film {
        name: "row",
        motion: Motion::Row,
        out: false,
        size: ROW,
        frames: 60,
        columns: 6,
        events: &[(1, Down("second")), (24, Up("second"))],
    },
    // One is chosen, and the next one held.
    hand(
        "connected",
        Motion::Speeds,
        false,
        SPEEDS,
        60,
        &[
            (1, Down("1.5x")),
            (10, Up("1.5x")),
            (26, Down("2x")),
            (44, Up("2x")),
        ],
    ),
    Film {
        name: "switch",
        motion: Motion::Controls,
        out: false,
        size: CONTROLS,
        frames: 48,
        columns: 6,
        events: &[(1, Down("switch")), (8, Up("switch"))],
    },
    Film {
        name: "switch-off",
        motion: Motion::Controls,
        out: true,
        size: CONTROLS,
        frames: 48,
        columns: 6,
        events: &[(1, Down("switch")), (8, Up("switch"))],
    },
    Film {
        name: "segments",
        motion: Motion::Controls,
        out: false,
        size: CONTROLS,
        frames: 60,
        columns: 6,
        events: &[
            (1, Down("span/2")),
            (6, Up("span/2")),
            (12, Down("span/0")),
            (18, Up("span/0")),
        ],
    },
    Film {
        name: "menu-open",
        motion: Motion::Menu,
        out: false,
        size: MENU,
        frames: 60,
        columns: 10,
        events: &[(1, Down("menu-button")), (4, Up("menu-button"))],
    },
    Film {
        name: "menu-close",
        motion: Motion::Menu,
        out: true,
        size: MENU,
        frames: 60,
        columns: 10,
        events: &[(1, Down("menu-button")), (4, Up("menu-button"))],
    },
    Film {
        name: "menu-reversed",
        motion: Motion::Menu,
        out: false,
        size: MENU,
        frames: 60,
        columns: 10,
        events: &[
            (1, Down("menu-button")),
            (4, Up("menu-button")),
            (20, Down("menu-button")),
            (23, Up("menu-button")),
        ],
    },
    Film {
        name: "strength",
        motion: Motion::Materials,
        out: true,
        size: MATERIALS,
        frames: 5,
        columns: 5,
        events: &[
            (0, Strength(0.0)),
            (1, Strength(0.25)),
            (2, Strength(0.5)),
            (3, Strength(0.75)),
            (4, Strength(1.0)),
        ],
    },
];

#[derive(Clone, Copy)]
enum Ground {
    Cover(usize),
    Leaves,
    Plain(f32),
}

const GROUNDS: [(&str, Ground, bool); 8] = [
    ("light-leaves", Ground::Leaves, false),
    ("dark-leaves", Ground::Leaves, true),
    ("light-cover", Ground::Cover(4), false),
    ("dark-cover", Ground::Cover(5), true),
    ("light-white", Ground::Plain(1.0), false),
    ("light-black", Ground::Plain(0.0), false),
    ("dark-white", Ground::Plain(1.0), true),
    ("dark-black", Ground::Plain(0.0), true),
];

struct State {
    glass: Stage,
    covers: Vec<Pixels>,
    leaves: Pixels,
    ground: Ground,
    dark: bool,
    motion: Motion,
    out: bool,
    page: usize,
    strength: f32,
    /// Where the slider stands.
    level: f32,
    /// How far the work has come, where that is known.
    done: Option<f32>,
    words: TextEdit,
    calm: bool,
    /// Where the pointer was sent last.
    at: (f32, f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            glass: Stage::new(),
            covers: covers::all(),
            leaves: leaves::picture(),
            ground: Ground::Plain(1.0),
            dark: false,
            motion: Motion::Transport,
            out: false,
            page: 0,
            strength: 0.5,
            level: 0.4,
            done: None,
            words: TextEdit::default(),
            calm: false,
            at: (0.0, 0.0),
        }
    }
}

fn grey(encoded: f32) -> Color {
    let v = ((encoded + 0.055) / 1.055).powf(2.4);
    Color {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

fn transport(state: &State, quiet: Glass, loud: Glass) -> El {
    let mut group = state.glass.group("transport");
    let mut row = rune::row().gap(8.0);
    for (key, label, sign, size, radius) in [
        ("back", "Previous", &icons::BACK, 64.0, 32.0),
        ("play", "Play", &icons::PAUSE, 128.0, 28.0),
        ("next", "Next", &icons::NEXT, 64.0, 32.0),
    ] {
        let middle = key == "play";
        // The middle one changes colour with the state, as a toggle does.
        let glass = if middle && state.out { loud } else { quiet };
        let sign = if middle && !state.out {
            &icons::PLAY
        } else {
            sign
        };
        let mut piece = group
            .piece(key, glass)
            .label(label)
            .size(size, 96.0)
            .radius(radius);
        if !middle {
            piece = piece.behind("play").shown(state.out);
        }
        let piece = piece.on_press(move |state: &mut State| {
            if middle {
                state.out = !state.out;
            }
        });
        let sign = symbol(sign, 30.0, &piece.ink());
        row = row.child(piece.child(sign).el());
    }
    group.el(row)
}

fn pages(state: &State, quiet: Glass, strong: (Color, Color)) -> El {
    let mut group = state.glass.group("pages");
    let bar = group.piece("bar", quiet);
    let mut pages = Selection::new(&state.glass, "pages", Some(state.page), &bar.ink())
        .thickness(40.0)
        .marker(strong.0, strong.1);
    for (name, sign) in [
        ("Songs", &icons::LIST),
        ("Albums", &icons::DISC),
        ("Artists", &icons::STAR),
        ("Mixes", &icons::HEART),
    ] {
        pages = pages.cell(84.0, name, move |ink| {
            rune::row()
                .gap(6.0)
                .items_center()
                .child(icon(sign, 18.0).live_text_color(ink))
                .child(
                    rune::text(name)
                        .font(TextStyle::new(12.0, 550.0))
                        .live_text_color(ink),
                )
        });
    }
    let pages = pages.on_choose(|state: &mut State, page, _| state.page = page);
    let bar = bar.size(352.0, 52.0).pill().child(pages).el();
    group.el(rune::row().child(bar))
}

/// Every kind of glass: for text, for symbols, the loud one of each, and clear.
fn materials(state: &State, tone: [Color; 4]) -> El {
    let [tone, ink, strong, on_strong] = tone;
    let mut group = state.glass.group("materials");
    let words = |name: &'static str| rune::text(name).font(TextStyle::new(14.0, 550.0));
    let text = group
        .piece("text", Glass::regular(tone, ink))
        .size(168.0, 56.0)
        .pill()
        .inked(words("Recently played"))
        .el();
    let loud = group
        .piece("loud", Glass::regular(strong, on_strong).prominent())
        .size(120.0, 56.0)
        .pill()
        .inked(words("Play all"))
        .el();
    let mut row = rune::row().gap(8.0);
    for (key, glass, size, sign) in [
        ("icon", Glass::icon(tone, ink), 64.0, &icons::BACK),
        (
            "main",
            Glass::icon(strong, on_strong).prominent(),
            128.0,
            &icons::PAUSE,
        ),
        ("clear", Glass::clear(), 88.0, &icons::HEART),
    ] {
        let piece = group.piece(key, glass).size(size, 96.0).radius(32.0);
        row = row.child(piece.inked(icon(sign, 30.0)).el());
    }
    let above = rune::row().gap(8.0).child(text).child(loud);
    group.el(rune::col().gap(12.0).child(above).child(row))
}

/// Two pieces that turn light and dark by what is behind them.
fn turn(state: &State, own: Glass, other: Glass) -> El {
    let mut group = state.glass.group("turn");
    let words = rune::text("Recently played").font(TextStyle::new(14.0, 550.0));
    let bar = group.piece("bar", own).adapts(other).size(200.0, 56.0);
    let bar = bar.pill().inked(words).el();
    let more = group.piece("more", own).adapts(other).size(88.0, 56.0);
    let more = more.pill().inked(icon(&icons::HEART, 24.0)).el();
    group.el(rune::row().gap(8.0).child(bar).child(more))
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let (tone, ink, strong, on_strong) = if state.dark {
        (0.15, 0.94, 0.93, 0.07)
    } else {
        (0.97, 0.09, 0.09, 1.0)
    };
    let [tone, ink, strong, on_strong] = [tone, ink, strong, on_strong].map(grey);
    state.glass.set_env(Env {
        strength: state.strength,
        reduced_motion: state.calm,
        ..Env::of(cx, ink)
    });
    let quiet = Glass::regular(tone, ink);
    let ground = rune::el().absolute(0.0, 0.0).w_full().h_full();
    let ground = match state.ground {
        Ground::Plain(v) => ground.fill(grey(v)),
        Ground::Leaves => ground.pixels_fit(&state.leaves, SurfaceFit::Fill),
        Ground::Cover(index) => match state.covers.get(index) {
            Some(picture) => ground.pixels_fit(picture, SurfaceFit::Fill),
            None => ground,
        },
    };
    let glass = match state.motion {
        Motion::Transport => transport(
            state,
            Glass::icon(tone, ink),
            Glass::icon(strong, on_strong).prominent(),
        ),
        Motion::Fab => parts::fab(state),
        Motion::Bar => parts::bar(state),
        Motion::Panel => parts::panel(state),
        Motion::Row => parts::row(state),
        Motion::Speeds => parts::speeds(state),
        Motion::Controls => parts::controls(state),
        Motion::Message => parts::message(state),
        Motion::Places => parts::places(state),
        Motion::Question => parts::question(state),
        Motion::Split => parts::split(state),
        Motion::Work => parts::work(state),
        Motion::Waves => parts::waves(state),
        Motion::Search => parts::search(state),
        Motion::Turn => {
            let other = if state.dark {
                [0.97, 0.09]
            } else {
                [0.15, 0.94]
            };
            let [tone, ink] = other.map(grey);
            turn(state, quiet, Glass::regular(tone, ink))
        }
        Motion::Materials => materials(state, [tone, ink, strong, on_strong]),
        Motion::Pages => pages(state, quiet, (strong, on_strong)),
        Motion::Menu => menu::menu(
            &state.glass,
            quiet,
            state.out,
            &[
                menu::Item {
                    icon: &icons::LIST,
                    name: "Add to queue",
                },
                menu::Item {
                    icon: &icons::PLUS,
                    name: "Add to playlist",
                },
                menu::Item {
                    icon: &icons::DISC,
                    name: "Go to album",
                },
                menu::Item {
                    icon: &icons::STAR,
                    name: "Rate",
                },
            ],
            |state: &mut State| state.out = !state.out,
            |_, _| {},
        ),
    };
    rune::el()
        .w_full()
        .h_full()
        .child(ground)
        .child(if state.motion == Motion::Question {
            // It lies over the whole window.
            glass
        } else {
            rune::row().absolute(MARGIN, MARGIN).child(glass)
        })
}

/// What a person or the system does at one moment.
fn happen(stepper: &mut HeadlessStepper<State>, event: Event) -> Result<(), String> {
    let place = |stepper: &mut HeadlessStepper<State>, key: &str, aside: f32| {
        let place = stepper.runtime_mut().find(key);
        let (x, y) = place.ok_or_else(|| format!("no element {key}"))?;
        // Rune says where the pointer is when it lets go.
        stepper.update(|state, _| state.at = (x + aside, y));
        Ok::<_, String>((x + aside, y))
    };
    match event {
        Page(v) => stepper.update(|state, _| state.ground = Ground::Plain(v)),
        Theme => stepper.update(|state, _| state.dark = !state.dark),
        Done(share) => stepper.update(|state, _| state.done = share),
        Strength(strength) => {
            stepper.update(|state, _| state.strength = strength);
            stepper.step_frame()?;
            stepper.runtime_mut().state.glass.settle();
            stepper.step_frame()?;
        }
        Down(key) => happen(stepper, Grip(key, 0.0))?,
        Grip(key, aside) => {
            let (x, y) = place(stepper, key, aside)?;
            stepper.runtime_mut().pointer_move(x, y);
            stepper.runtime_mut().pointer_down(x, y);
        }
        Over(key) => happen(stepper, Slide(key, 0.0))?,
        Slide(key, aside) => {
            let (x, y) = place(stepper, key, aside)?;
            stepper.runtime_mut().pointer_move(x, y);
        }
        Up(key) => {
            let (x, y) = place(stepper, key, 0.0)?;
            stepper.runtime_mut().pointer_up(x, y);
        }
        LetGo => {
            let (x, y) = stepper.state().at;
            stepper.runtime_mut().pointer_up(x, y);
        }
        Tap(key) => stepper.runtime_mut().key(KeyEvent {
            key: key(),
            mods: Mods::default(),
        }),
    }
    Ok(())
}

/// Runs one film and lays its frames out in a sheet.
fn shoot(
    film: &Film,
    ground: Ground,
    dark: bool,
    (scale, rate, calm): (f32, u32, bool),
) -> Result<(usize, usize, Vec<u8>), String> {
    let app = App::new(AppSpec::<State> {
        ..AppSpec::new("strips", film.size, State::default, view)
    })
    .compositor(GlassCompositor::new(|state: &State| &state.glass));
    let config = HeadlessStepperConfig::default()
        .scale(scale)
        .dark(dark)
        .gpu_timestamps(false);
    let mut stepper = app.headless_stepper(config)?;
    let (motion, out) = (film.motion, film.out);
    stepper.update(|state, _| {
        state.ground = ground;
        state.dark = dark;
        state.calm = calm;
        state.motion = motion;
        state.out = out;
    });
    let pace = 1.0 / f64::from(rate);
    for _ in 0..3 {
        stepper.step_by(pace)?;
    }
    let mut sheet = Vec::new();
    let (mut width, mut height) = (0, 0);
    // Events are written in frames of a sixtieth of a second.
    let moment = |at: u32| (at * rate).div_ceil(60);
    let frames = moment(film.frames);
    let rows = (frames as usize).div_ceil(film.columns);
    for frame in 0..frames {
        for (at, event) in film.events {
            if moment(*at) != frame {
                continue;
            }
            happen(&mut stepper, *event)?;
        }
        stepper.step_by(pace)?;
        let picture = stepper.read_rgba_buffer()?;
        (width, height) = (picture.width as usize, picture.height as usize);
        sheet.resize(width * film.columns * height * rows * 3, 0_u8);
        let place = frame as usize;
        let (left, top) = (place % film.columns * width, place / film.columns * height);
        for (y, line) in picture.bytes.chunks_exact(width * 4).enumerate() {
            let from = ((top + y) * width * film.columns + left) * 3;
            let target = sheet.iter_mut().skip(from).take(width * 3);
            let source = line
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| p.iter().take(3));
            for (to, from) in target.zip(source) {
                *to = *from;
            }
        }
    }
    Ok((width * film.columns, height * rows, sheet))
}

fn usage() -> String {
    let motions = FILMS.map(|film| film.name).join(" ");
    let grounds = GROUNDS.map(|(name, ..)| name).join(" ");
    format!(
        "strips <directory> [motion] [ground] [scale] [frames a second] [calm]\n\
         motions: all {motions}\ngrounds: {grounds}"
    )
}

fn main() -> io::Result<()> {
    // There are no options, and no sheet belongs in a directory that is named like one.
    if std::env::args().skip(1).any(|word| word.starts_with('-')) {
        return writeln!(io::stdout(), "{}", usage());
    }
    let mut arguments = std::env::args().skip(1);
    let Some(folder) = arguments.next() else {
        return Err(io::Error::other(usage()));
    };
    let (motion, ground) = (arguments.next(), arguments.next());
    let scale = arguments.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let rate = arguments.next().and_then(|v| v.parse().ok());
    let rate = rate.unwrap_or(60_u32).max(1);
    let calm = arguments.next().is_some_and(|word| word == "calm");
    fs::create_dir_all(&folder)?;
    for film in &FILMS {
        if motion
            .as_ref()
            .is_some_and(|m| m != film.name && m != "all")
        {
            continue;
        }
        for (name, surface, dark) in GROUNDS {
            if ground.as_ref().is_some_and(|g| g != name) {
                continue;
            }
            let (width, height, sheet) =
                shoot(film, surface, dark, (scale, rate, calm)).map_err(io::Error::other)?;
            let path = Path::new(&folder).join(format!("{}-{name}.ppm", film.name));
            let mut file = io::BufWriter::new(fs::File::create(path)?);
            write!(file, "P6\n{width} {height}\n255\n")?;
            file.write_all(&sheet)?;
        }
    }
    Ok(())
}
