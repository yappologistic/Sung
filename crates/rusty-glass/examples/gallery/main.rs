//! Everything the crate does, in one window, over a wall of pictures.
//!
//! `cargo run -p rusty-glass --example gallery`
//!
//! Keys: `d` dark and light, `m` reduced motion, `t` reduced transparency, `c` more contrast,
//! `l` leaves instead of covers, `-` and `=` less and more glass.

mod covers;
mod icons;
mod leaves;
mod menu;

use icons::icon;
use menu::Item;
use rune::{
    App, AppSpec, Color, Cx, El, Key, KeyEvent, Pixels, ScrollSpec, SurfaceFit, TextStyle, Tx,
};
use rusty_glass::{Edge, Env, Glass, GlassCompositor, Selection, Stage, scroll_edge};

/// What the wall is made of.
#[derive(Clone, Copy, PartialEq)]
enum Wall {
    Covers,
    Leaves,
    Plain(f32),
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "every one is a switch of the window"
)]
struct State {
    glass: Stage,
    covers: Vec<Pixels>,
    leaves: Pixels,
    wall: Wall,
    dark: bool,
    still: bool,
    solid: bool,
    strength: f32,
    contrast: bool,
    page: usize,
    playing: bool,
    open: bool,
    liked: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            glass: Stage::new(),
            covers: covers::all(),
            leaves: leaves::picture(),
            wall: Wall::Covers,
            dark: false,
            still: false,
            solid: false,
            strength: 0.5,
            contrast: false,
            page: 0,
            playing: true,
            open: false,
            liked: false,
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

/// A neutral theme: the glass gets its colour from what is behind it.
struct Theme {
    page: Color,
    /// For text.
    quiet: Glass,
    /// For buttons with an icon.
    icon: Glass,
    loud: Glass,
    strong: Color,
    on_strong: Color,
    ink: Color,
}

impl Theme {
    fn of(dark: bool) -> Self {
        let (page, tone, ink, strong, on_strong) = if dark {
            (0.05, 0.15, 0.94, 0.93, 0.07)
        } else {
            (0.97, 0.97, 0.09, 0.09, 1.0)
        };
        let [page, tone, ink, strong, on_strong] = [page, tone, ink, strong, on_strong].map(grey);
        Self {
            page,
            quiet: Glass::regular(tone, ink),
            icon: Glass::icon(tone, ink),
            loud: Glass::icon(strong, on_strong).prominent(),
            strong,
            on_strong,
            ink,
        }
    }
}

const COLUMNS: usize = 5;
const PAGES: [&str; 4] = ["Songs", "Albums", "Artists", "Mixes"];
const ITEMS: [Item; 4] = [
    Item {
        icon: &icons::LIST,
        name: "Add to queue",
    },
    Item {
        icon: &icons::PLUS,
        name: "Add to playlist",
    },
    Item {
        icon: &icons::DISC,
        name: "Go to album",
    },
    Item {
        icon: &icons::STAR,
        name: "Rate",
    },
];

fn wall(state: &State) -> El {
    let area = rune::el().absolute(0.0, 0.0).w_full().h_full();
    match state.wall {
        Wall::Plain(v) => return area.fill(grey(v)),
        Wall::Leaves => return area.pixels_fit(&state.leaves, SurfaceFit::Fill),
        Wall::Covers => {}
    }
    let rows = (0..8).map(|row| {
        rune::row()
            .w_full()
            .gap(16.0)
            .children((0..COLUMNS).filter_map(move |column| {
                let picture = state
                    .covers
                    .get((row * 5 + column * 4 + row / 3) % covers::COUNT)?;
                Some(
                    rune::el()
                        .grow(1.0)
                        .h(208.0)
                        .radius(18.0)
                        .pixels_fit(picture, SurfaceFit::Fill),
                )
            }))
    });
    area.child(
        rune::col()
            .key("wall")
            .w_full()
            .h_full()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(
                rune::col()
                    .w_full()
                    .px(16.0)
                    .py(16.0)
                    .gap(16.0)
                    .children(rows),
            ),
    )
}

fn toolbar(state: &State, theme: &Theme) -> El {
    let mut group = state.glass.group("toolbar");
    let bar = group.piece("toolbar", theme.quiet);
    let mut pages = Selection::new(&state.glass, "pages", Some(state.page), &bar.ink())
        .thickness(40.0)
        .marker(theme.strong, theme.on_strong);
    for name in PAGES {
        pages = pages.cell(84.0, name, move |ink| {
            rune::text(name)
                .font(TextStyle::new(14.0, 550.0))
                .live_text_color(ink)
        });
    }
    let pages = pages.on_choose(|state: &mut State, page, _| state.page = page);
    let bar = bar.size(352.0, 52.0).pill().child(pages).el();
    // On the first page there is nothing to add, so the button is away.
    let add = group
        .piece("add", theme.loud)
        .size(52.0, 52.0)
        .pill()
        .behind("toolbar")
        .shown(state.page != 0)
        .label("New")
        .on_press(|state: &mut State| state.page = 0)
        .inked(icon(&icons::PLUS, 22.0))
        .el();
    group.el(rune::row().gap(8.0).child(bar).child(add))
}

fn transport(state: &State, theme: &Theme) -> El {
    let mut group = state.glass.group("transport");
    let side = |group: &mut rusty_glass::Group, key, label, sign| {
        group
            .piece(key, theme.icon)
            .size(64.0, 88.0)
            .pill()
            .behind("play")
            .shown(state.playing)
            .label(label)
            .on_press(|_: &mut State| {})
            .inked(icon(sign, 26.0))
            .el()
    };
    let back = side(&mut group, "back", "Previous", &icons::BACK);
    let next = side(&mut group, "next", "Next", &icons::NEXT);
    let sign = if state.playing {
        &icons::PAUSE
    } else {
        &icons::PLAY
    };
    let play = group
        .piece("play", theme.loud)
        .size(120.0, 88.0)
        .radius(28.0)
        .label(if state.playing { "Pause" } else { "Play" })
        .on_press(|state: &mut State| state.playing = !state.playing)
        .inked(icon(sign, 34.0))
        .el();
    group.el(rune::row().gap(8.0).child(back).child(play).child(next))
}

fn buttons(state: &State, theme: &Theme) -> El {
    let mut group = state.glass.group("buttons");
    let like = if state.liked { theme.loud } else { theme.icon };
    let mut row = rune::row().gap(8.0);
    row = row.child(
        group
            .piece("like", like)
            .size(56.0, 56.0)
            .pill()
            .label("Like")
            .on_press(|state: &mut State| state.liked = !state.liked)
            .inked(icon(&icons::HEART, 24.0))
            .el(),
    );
    row = row.child(
        group
            .piece("queue", theme.icon)
            .size(56.0, 56.0)
            .pill()
            .label("Queue")
            .on_press(|_: &mut State| {})
            .inked(icon(&icons::LIST, 24.0))
            .el(),
    );
    row = row.child(
        group
            .piece("album", theme.icon)
            .size(56.0, 56.0)
            .pill()
            .label("Album")
            .disabled(true)
            .on_press(|_: &mut State| {})
            .inked(icon(&icons::DISC, 24.0))
            .el(),
    );
    group.el(row)
}

fn clear(state: &State) -> El {
    let mut group = state.glass.group("clear");
    let button = group
        .piece("expand", Glass::clear())
        .size(64.0, 64.0)
        .pill()
        .label("Full screen")
        .on_press(|_: &mut State| {})
        .inked(icon(&icons::EXPAND, 26.0))
        .el();
    group.el(rune::row().child(button))
}

fn panel(state: &State, theme: &Theme) -> El {
    let mut group = state.glass.group("panel");
    let quieter = state.glass.env().ink_at(&theme.quiet, 0.62);
    let ink = theme.quiet.ink();
    let words = rune::col()
        .w_full()
        .px(24.0)
        .gap(6.0)
        .child(
            rune::text("Slow Light")
                .font(TextStyle::new(22.0, 650.0))
                .color(ink),
        )
        .child(
            rune::text("The Tidewater Quartet, 2019")
                .font(TextStyle::new(14.0, 500.0))
                .color(quieter),
        )
        .child(
            rune::text(
                "Recorded over nine nights in an empty swimming pool. The long decay between \
                 the notes is the room, not a machine.",
            )
            .font(TextStyle::new(14.0, 400.0))
            .wrap()
            .w_full()
            .color(ink),
        );
    let panel = group
        .piece("panel", theme.quiet)
        .size(420.0, 168.0)
        .radius(32.0)
        .child(words)
        .el();
    group.el(rune::row().child(panel))
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let theme = Theme::of(state.dark);
    let mut env = Env::of(cx, theme.ink);
    env.reduced_motion |= state.still;
    env.reduced_transparency |= state.solid;
    env.strength = state.strength;
    env.increased_contrast |= state.contrast;
    state.glass.set_env(env);
    let bottom = rune::row()
        .pin(Some(0.0), None, Some(0.0), Some(28.0))
        .justify_center()
        .items_center();
    rune::el()
        .w_full()
        .h_full()
        .fill(theme.page)
        .child(wall(state))
        .child(scroll_edge(Edge::Top, theme.page, 104.0, 24.0))
        .child(
            rune::row()
                .absolute(28.0, 24.0)
                .child(toolbar(state, &theme)),
        )
        .child(
            rune::row()
                .absolute(40.0, 420.0)
                .child(panel(state, &theme)),
        )
        .child(rune::row().absolute(560.0, 200.0).child(clear(state)))
        .child(bottom.child(transport(state, &theme)))
        .child(
            rune::row()
                .pin(Some(40.0), None, None, Some(44.0))
                .child(buttons(state, &theme)),
        )
        .child(
            rune::row()
                .pin(None, Some(24.0), Some(28.0), None)
                .child(menu::menu(
                    &state.glass,
                    theme.quiet,
                    state.open,
                    &ITEMS,
                    |state: &mut State| state.open = !state.open,
                    |state, _| state.open = false,
                )),
        )
}

fn key(state: &mut State, event: &KeyEvent, _: &mut Tx) -> bool {
    let Key::Text(text) = &event.key else {
        return false;
    };
    match text.as_str() {
        "d" => state.dark = !state.dark,
        "m" => state.still = !state.still,
        "t" => state.solid = !state.solid,
        "-" => state.strength = (state.strength - 0.05).max(0.0),
        "=" | "+" => state.strength = (state.strength + 0.05).min(1.0),
        "c" => state.contrast = !state.contrast,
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

fn main() {
    App::new(AppSpec::<State> {
        on_key: Some(key),
        scenes: &[
            ("light", |_| {}),
            ("dark", |s| s.dark = true),
            ("light-open", |s| {
                s.open = true;
                s.page = 1;
            }),
            ("dark-open", |s| {
                s.dark = true;
                s.open = true;
                s.page = 2;
                s.liked = true;
            }),
            ("light-leaves", |s| {
                s.wall = Wall::Leaves;
                s.open = true;
                s.page = 1;
            }),
            ("dark-leaves", |s| {
                s.wall = Wall::Leaves;
                s.dark = true;
                s.open = true;
                s.page = 2;
            }),
            ("white", |s| {
                s.wall = Wall::Plain(1.0);
                s.open = true;
                s.page = 1;
            }),
            ("black", |s| {
                s.wall = Wall::Plain(0.0);
                s.dark = true;
                s.open = true;
                s.page = 1;
            }),
            ("light-on-black", |s| {
                s.wall = Wall::Plain(0.02);
                s.open = true;
            }),
            ("dark-on-white", |s| {
                s.wall = Wall::Plain(1.0);
                s.dark = true;
                s.open = true;
            }),
            ("light-full", |s| {
                s.strength = 1.0;
                s.open = true;
            }),
            ("dark-full", |s| {
                s.strength = 1.0;
                s.dark = true;
                s.wall = Wall::Leaves;
                s.open = true;
            }),
            ("solid", |s| s.solid = true),
            ("contrast", |s| s.contrast = true),
        ],
        ..AppSpec::new("rusty-glass", (1120.0, 760.0), State::default, view)
    })
    .compositor(GlassCompositor::new(|state: &State| &state.glass))
    .run();
}
