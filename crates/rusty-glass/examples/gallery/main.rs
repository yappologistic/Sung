//! Material 3 and glass in one window, over a wall of pictures. All colours come from one seed.
//!
//! `cargo run --example gallery`
//!
//! Keys: `d` dark and light, `s` the next seed, `m` reduced motion, `t` reduced transparency,
//! `c` more contrast, `l` leaves instead of covers, `-` and `=` less and more glass, `q` a question,
//! `o` an order to choose and `r` something longer to read, each in a dialog.
//!
//! Pictures without a window: `cargo run --example gallery -- --snap light.png --scene light
//! --scale 2`. `--list-scenes` names the scenes. `phone` is made for `--size 412x860`,
//! and `sizes` shows every size of the buttons.

mod covers;
mod icons;
mod leaves;
mod parts;
mod sheets;
mod wall;

use rune::{App, AppSpec, Color, Cx, Direction, El, Key, KeyEvent, TextEdit, Tx};
use rusty_glass::components::tooltip;
use rusty_glass::material3::{Scheme, Seed, WindowClass};
use rusty_glass::{Edge, Env, GlassCompositor, Stage, scroll_edge};

use sheets::Sheet;
use wall::{Pictures, Wall};

/// Between the edge of the window and what floats at it.
const EDGE: f32 = 24.0;
/// The same in a narrow window: Material's margin there (`WindowClass::margin`), at which the
/// covers begin as well.
const NARROW_EDGE: f32 = 16.0;

/// Seeds to choose from.
const SEEDS: [(u32, &str); 5] = [
    (0x0067_50a4, "Violet"),
    (0x0000_6c84, "Lagoon"),
    (0x0038_6a20, "Moss"),
    (0x00b3_3b15, "Rust"),
    (0x00a8_2f6b, "Berry"),
];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    App,
    Sizes,
    Sheet(Sheet),
}

/// What the dialog is about.
#[derive(Clone, Copy, PartialEq)]
enum Asks {
    Nothing,
    Question,
    Sorting,
    Terms,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "every one is a switch of the window"
)]
struct State {
    glass: Stage,
    pictures: Pictures,
    wall: Wall,
    page: Page,
    backward: bool,
    panel: bool,
    seed: usize,
    dark: bool,
    still: bool,
    solid: bool,
    contrast: bool,
    borders: bool,
    strength: f32,
    place: usize,
    span: usize,
    volume: f32,
    playing: bool,
    liked: bool,
    rated: bool,
    more: bool,
    create: bool,
    told: bool,
    asks: Asks,
    /// What is searched for.
    words: TextEdit,
}

impl Default for State {
    /// Words behind the arguments change the look of any scene: `dark`, `white`, `black`,
    /// `leaves`, `solid`, `clear`, `contrast`, `borders`, `still` and `backward`.
    fn default() -> Self {
        let mut state = Self::fresh();
        for word in rune::tooling::extra_args() {
            match word.as_str() {
                "dark" => state.dark = true,
                "white" => state.wall = Wall::Plain(1.0),
                "black" => state.wall = Wall::Plain(0.0),
                "leaves" => state.wall = Wall::Leaves,
                "solid" => state.strength = 0.0,
                "clear" => state.strength = 1.0,
                "contrast" => state.contrast = true,
                "borders" => state.borders = true,
                "still" => state.still = true,
                "backward" => state.backward = true,
                _ => {}
            }
        }
        state
    }
}

impl State {
    fn fresh() -> Self {
        Self {
            glass: Stage::new(),
            pictures: Pictures::new(),
            wall: Wall::Covers,
            page: Page::App,
            backward: false,
            panel: false,
            seed: 0,
            dark: false,
            still: false,
            solid: false,
            contrast: false,
            borders: false,
            strength: 0.5,
            place: 0,
            span: 0,
            volume: 0.6,
            playing: true,
            liked: true,
            rated: false,
            more: false,
            create: false,
            told: false,
            asks: Asks::Nothing,
            words: TextEdit::default(),
        }
    }
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let width = cx.window_width();
    let (seed, _) = SEEDS.get(state.seed).copied().unwrap_or_default();
    let more = state.contrast || cx.system_increased_contrast();
    let scheme = Seed::new(Color::srgb(seed))
        .contrast(if more { 1.0 } else { 0.0 })
        .scheme(state.dark);
    let mut env = Env::of(cx, scheme.on_surface);
    env.reduced_motion |= state.still;
    env.reduced_transparency |= state.solid;
    env.increased_contrast |= state.contrast;
    env.show_borders |= state.borders;
    env.strength = state.strength;
    state.glass.set_env(env);

    cx.help_look(tooltip(&scheme));
    // Larger text of the system makes the whole page larger, so that no label is cut for it.
    cx.zoom(cx.system_text_scale());

    let direction = if state.backward {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    let window = rune::el()
        .w_full()
        .h_full()
        .dir(direction)
        .fill(scheme.surface)
        .child(wall::wall(state.wall, &state.pictures, width));
    let page = match state.page {
        Page::App if WindowClass::of(width) == WindowClass::Compact => {
            narrow(window, state, &scheme)
        }
        Page::App => wide(window, state, &scheme),
        Page::Sheet(sheet) => window.child(sheets::sheet(sheet, state, &scheme)),
        Page::Sizes => window.child(middle(parts::sizes(state, &scheme))),
    };
    page.child(parts::sorting(state, &scheme))
        .child(parts::question(state, &scheme))
        .child(parts::terms(state, &scheme))
}

/// A row over the whole width with its content in the middle, at the head or the foot of the
/// window.
fn across(top: Option<f32>, bottom: Option<f32>, content: El) -> El {
    rune::row()
        .pin(Some(0.0), top, Some(0.0), bottom)
        .justify_center()
        .child(content)
}

/// In the middle of the window.
fn middle(content: El) -> El {
    across(Some(0.0), Some(0.0), content).items_center()
}

/// At the end of the line, right in most languages.
fn end(edge: f32, top: Option<f32>, bottom: Option<f32>, content: El) -> El {
    rune::row()
        .pin(None, top, Some(edge), bottom)
        .child(content)
}

/// A phone: places at the foot, under the thumb. What it has in common with a desktop has the same
/// key there, because a window goes from one to the other.
fn narrow(window: El, state: &State, scheme: &Scheme) -> El {
    // The button makes way for the message.
    let above = if state.told { 168.0 } else { 112.0 };
    window
        .child(scroll_edge(Edge::Top, scheme.surface, 116.0, 0.0).key("top"))
        .child(across(Some(320.0), None, parts::transport(state, scheme)).key("transport place"))
        .child(
            rune::row()
                .key("spans place")
                .absolute(NARROW_EDGE, 28.0)
                .child(parts::spans(state, scheme)),
        )
        .child(across(None, Some(EDGE), parts::bar(state, scheme)).key("bar place"))
        .child(
            end(NARROW_EDGE, None, Some(above), parts::create(state, scheme)).key("create place"),
        )
        .child(end(NARROW_EDGE, Some(EDGE), None, parts::more(state, scheme)).key("more place"))
}

/// A desktop. Everything stands on the lines through the middle of the window, or at its edge and
/// always as far from it.
fn wide(window: El, state: &State, scheme: &Scheme) -> El {
    window
        .child(scroll_edge(Edge::Top, scheme.surface, 116.0, 0.0).key("top"))
        .child(
            rune::col()
                .key("rail place")
                .pin(Some(EDGE), Some(0.0), None, Some(0.0))
                .justify_center()
                .child(parts::rail(state, scheme)),
        )
        .child(across(Some(28.0), None, parts::spans(state, scheme)).key("spans place"))
        .child(middle(parts::transport(state, scheme)).key("transport place"))
        .child(across(None, Some(EDGE), parts::tools(state, scheme)).key("tools place"))
        .child(
            rune::row()
                .key("expand place")
                .pin(Some(EDGE), None, None, Some(28.0))
                .child(parts::expand(state, scheme)),
        )
        .child(end(EDGE, None, Some(28.0), parts::create(state, scheme)).key("create place"))
        .child(end(EDGE, Some(EDGE), None, parts::more(state, scheme)).key("more place"))
}

fn key(state: &mut State, event: &KeyEvent, _: &mut Tx) -> bool {
    let Key::Text(text) = &event.key else {
        return false;
    };
    match text.as_str() {
        "d" => state.dark = !state.dark,
        "s" => state.seed = (state.seed + 1) % SEEDS.len(),
        "m" => state.still = !state.still,
        "t" => state.solid = !state.solid,
        "q" => state.asks = Asks::Question,
        "o" => state.asks = Asks::Sorting,
        "r" => state.asks = Asks::Terms,
        "c" => state.contrast = !state.contrast,
        "-" => state.strength = (state.strength - 0.05).max(0.0),
        "=" | "+" => state.strength = (state.strength + 0.05).min(1.0),
        "l" => {
            state.wall = match state.wall {
                Wall::Leaves => Wall::Covers,
                Wall::Covers | Wall::Plain(_) => Wall::Leaves,
            };
        }
        _ => return false,
    }
    true
}

/// The switches are out, and a message has come.
fn hero(state: &mut State) {
    state.panel = true;
    state.told = true;
}

/// Everything else that opens is open.
fn open(state: &mut State) {
    state.more = true;
    state.create = true;
    state.told = true;
    state.place = 2;
    state.span = 1;
}

fn main() {
    App::new(AppSpec::<State> {
        on_key: Some(key),
        scenes: &[
            ("light", hero),
            ("dark", |s| {
                hero(s);
                s.dark = true;
            }),
            ("phone", |s| s.told = true),
            ("phone-dark", |s| {
                s.told = true;
                s.dark = true;
            }),
            ("sizes", |s| {
                s.page = Page::Sizes;
                s.wall = Wall::Covers;
            }),
            ("sizes-dark", |s| {
                s.page = Page::Sizes;
                s.wall = Wall::Leaves;
                s.dark = true;
            }),
            ("buttons", |s| s.page = Page::Sheet(Sheet::Buttons)),
            ("controls", |s| s.page = Page::Sheet(Sheet::Controls)),
            ("choices", |s| s.page = Page::Sheet(Sheet::Choices)),
            ("places", |s| s.page = Page::Sheet(Sheet::Places)),
            ("menus", |s| {
                s.page = Page::Sheet(Sheet::Menus);
                s.more = true;
            }),
            ("fields", |s| {
                s.page = Page::Sheet(Sheet::Fields);
                s.words.insert("Benachrichtigung");
            }),
            ("groups", |s| s.page = Page::Sheet(Sheet::Groups)),
            ("groups-open", |s| {
                s.page = Page::Sheet(Sheet::Groups);
                s.more = true;
            }),
            ("progress", |s| s.page = Page::Sheet(Sheet::Progress)),
            ("messages", |s| {
                s.page = Page::Sheet(Sheet::Messages);
                s.create = true;
            }),
            ("question", |s| s.asks = Asks::Question),
            ("question-dark", |s| {
                s.asks = Asks::Question;
                s.dark = true;
            }),
            ("sorting", |s| s.asks = Asks::Sorting),
            ("terms", |s| s.asks = Asks::Terms),
            ("right-to-left", |s| {
                hero(s);
                s.backward = true;
            }),
            ("right-to-left-open", |s| {
                open(s);
                s.backward = true;
                s.dark = true;
            }),
            ("light-open", open),
            ("dark-open", |s| {
                open(s);
                s.dark = true;
            }),
            ("light-leaves", |s| {
                open(s);
                s.wall = Wall::Leaves;
                s.seed = 2;
            }),
            ("dark-leaves", |s| {
                open(s);
                s.wall = Wall::Leaves;
                s.dark = true;
                s.seed = 3;
            }),
            ("light-solid", |s| {
                open(s);
                s.strength = 0.0;
            }),
            ("dark-solid", |s| {
                open(s);
                s.strength = 0.0;
                s.dark = true;
            }),
            ("light-full", |s| {
                open(s);
                s.strength = 1.0;
                s.seed = 1;
            }),
            ("dark-full", |s| {
                open(s);
                s.strength = 1.0;
                s.dark = true;
                s.seed = 4;
            }),
            ("white", |s| {
                open(s);
                s.wall = Wall::Plain(1.0);
            }),
            ("black", |s| {
                open(s);
                s.wall = Wall::Plain(0.0);
                s.dark = true;
            }),
            ("light-contrast", |s| {
                open(s);
                s.contrast = true;
            }),
            ("dark-contrast", |s| {
                open(s);
                s.contrast = true;
                s.dark = true;
            }),
            ("dark-borders", |s| {
                open(s);
                s.borders = true;
                s.dark = true;
            }),
            ("transparency", |s| {
                open(s);
                s.solid = true;
            }),
        ],
        ..AppSpec::new("rusty-glass", (1200.0, 800.0), State::default, view)
    })
    .compositor(GlassCompositor::new(|state: &State| &state.glass))
    .run();
}
