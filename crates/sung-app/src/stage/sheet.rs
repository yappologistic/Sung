//! The choice of a setting and of what lies behind it: small drawn pictures, on glass that grows out
//! of a button on the page, and the same in Settings.

use rune::{Color, El, Tx, col, el, icon, row};
use rusty_glass::{Glass, Group};
use sung_language::{mark, tr};
use sung_model::{Backdrop, MiniShape, Scene, Season, Setting, Shortcut, Staged, Video};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{Item, ring_on};

use crate::App;
use crate::overlays::Act;
use crate::settings::{self, Entry, entry_over};
use crate::sliders::{self, Slid};

/// The button on the page.
const BUTTON: &str = "page stages";
/// The glass that grows out of it.
const PANEL: &str = "stages";
/// A picture on that glass. It shows a window that is 16 to 10.
const CARD: [f32; 2] = [96.0, 60.0];
/// From the picture to its name, and the name.
const NAME: f32 = space::XS + 16.0;
/// The gap between two of them.
const GAP: f32 = space::M;
/// Around all of them.
const PAD: f32 = space::L;

/// Whether the page has the button: where it is too narrow the line in its menu does the same.
pub(crate) fn has_button(app: &App) -> bool {
    !app.layout.get().compact()
}

/// What the choice comes out of, and what the keyboard goes back to.
fn opener(app: &App) -> &'static str {
    if has_button(app) {
        BUTTON
    } else {
        "playing more"
    }
}

/// The button, beside More.
pub(crate) fn button(app: &App, group: &mut Group, glass: Glass, x: f32) -> El {
    group
        .piece(BUTTON, glass)
        .size(metrics::TARGET, metrics::TARGET)
        .pill()
        .label(tr!("Stage"))
        .shown(app.has_controls())
        .on_press(|app: &mut App, tx: &mut Tx| app.toggle_stages(tx))
        .inked(icon(sung_assets::STAGE.at(metrics::GLYPH), metrics::GLYPH))
        .el()
        .has_popup(rune::HasPopup::Dialog)
        .expanded(app.scenery.sheet)
        .absolute(x, space::S)
}

/// What fills the screen with the page is called, and its glyph.
fn filling(app: &App) -> (&'static str, &'static sung_assets::Glyph) {
    if app.fills() {
        (tr!("Give the screen back"), &sung_assets::UNFILL)
    } else {
        (tr!("Fill the screen"), &sung_assets::FILL)
    }
}

/// The button for that, beside the other.
pub(crate) fn fill_button(app: &App, group: &mut Group, glass: Glass, x: f32) -> El {
    let (label, glyph) = filling(app);
    group
        .piece("page fill", glass)
        .size(metrics::TARGET, metrics::TARGET)
        .pill()
        .label(label)
        .shown(app.has_controls())
        .on_press(App::turn_filling)
        .inked(icon(glyph.at(metrics::GLYPH), metrics::GLYPH))
        .el()
        .absolute(x, space::S)
}

/// How many pictures stand in a row, and how large the glass is.
fn sized(app: &App) -> (usize, [f32; 2]) {
    let layout = app.layout.get();
    let room = layout.width - 2.0 * metrics::PANE_GAP - 2.0 * PAD;
    let all = Scene::ALL.len();
    let fits = |count: &usize| {
        let count = f32::from(u16::try_from(*count).unwrap_or(u16::MAX));
        count * (CARD[0] + GAP) - GAP <= room
    };
    let count = (2..=all).rev().find(fits).unwrap_or(2);
    let rows = f32::from(u16::try_from(all.div_ceil(count)).unwrap_or(u16::MAX));
    let wide = f32::from(u16::try_from(count).unwrap_or(u16::MAX));
    let block = rows * (CARD[1] + NAME + GAP) - GAP;
    let size = [
        2.0 * PAD + wide * (CARD[0] + GAP) - GAP,
        2.0 * PAD + 2.0 * block + space::L,
    ];
    (count, size)
}

/// The room for it below the controls at the page's top: none until it is asked for, because all of
/// that is drawn again wherever the glass moves.
pub(crate) fn panel_room(app: &App) -> f32 {
    if app.scenery.unfolded {
        sized(app).1[1] + space::L
    } else {
        0.0
    }
}

/// The glass with the pictures. It has to be written before it opens, and stay to go back.
pub(crate) fn panel(app: &App, group: &mut Group, glass: Glass, t: &Theme) -> El {
    let (count, [wide, high]) = sized(app);
    let layout = app.layout.get();
    let stage = &app.now.settings.stage;
    let behind = opener(app);
    let block = |label: &str, cards: Vec<El>| {
        let mut rows: Vec<El> = Vec::new();
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            rows.push(row().gap(GAP).children(cards.by_ref().take(count)));
        }
        col()
            .gap(GAP)
            .role("radiogroup")
            .label(label)
            .focus_group()
            .children(rows)
    };
    let scenes = Scene::ALL.iter().map(|scene| {
        let to = *scene;
        card(
            t,
            "stage of",
            to.name(),
            to == stage.scene,
            CARD,
            scene_sketch(t, to, CARD),
        )
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.set_scene(to);
            app.bring_words(to, tx);
            tx.animated();
        })
    });
    let backdrops = Backdrop::ALL.iter().map(|backdrop| {
        let to = *backdrop;
        card(
            t,
            "backdrop of",
            to.name(),
            to == stage.backdrop,
            CARD,
            backdrop_sketch(app, t, to, CARD),
        )
        .on_press(move |app: &mut App, tx: &mut Tx| app.pick_backdrop(to, tx))
    });
    if !app.scenery.unfolded {
        // Nobody has asked for it, so there is nothing in it yet.
        let glass = group
            .piece(PANEL, glass)
            .size(wide, high)
            .radius(shape::EXTRA_LARGE);
        return hung(
            glass.behind(behind).opens().shown(false).el(),
            &layout,
            wide,
        );
    }
    let content = col()
        .key("stage choice")
        .size(wide, high)
        .padding(PAD)
        .gap(space::L)
        .role("dialog")
        .label(tr!("Stage"))
        .child(block(tr!("Stage"), scenes.collect()))
        .child(block(tr!("Backdrop"), backdrops.collect()));
    let content = if app.scenery.sheet {
        content
    } else {
        content.inert().a11y_hidden()
    };
    let glass = group
        .piece(PANEL, glass)
        .size(wide, high)
        .radius(shape::EXTRA_LARGE)
        .behind(behind)
        .opens()
        .shown(app.scenery.sheet)
        .child(content)
        .el();
    hung(glass, &layout, wide)
}

/// The glass where it opens: below the buttons, at the side they are on.
fn hung(glass: El, layout: &crate::layout::Layout, wide: f32) -> El {
    glass.absolute(layout.width - metrics::PANE_GAP - wide, metrics::HEADER)
}

/// A choice as a picture with its name.
/// One of the pictures to choose from. `name` is the English one, which its key is made of.
fn card(t: &Theme, set: &str, name: &'static str, on: bool, size: [f32; 2], sketch: El) -> El {
    let key = format!("{set} {name}");
    let edge = if on { t.accent } else { t.outline_variant };
    let wide = if on {
        metrics::CARD_CHOSEN
    } else {
        metrics::HAIRLINE
    };
    let face = el()
        .w_full()
        .h(size[1])
        .radius(shape::MEDIUM)
        .clip_rounded(shape::MEDIUM)
        .child(sketch)
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(shape::MEDIUM)
                .motion(motion::FAST_EFFECTS)
                .border(wide, edge)
                .group_fill(state::hover(t.on_surface))
                .group_press()
                .press_fill(state::press(t.on_surface)),
        );
    let ink = if on {
        t.on_surface
    } else {
        t.on_surface_variant
    };
    col()
        .key(key.clone())
        .w(size[0])
        .gap(space::XS)
        .items_center()
        .role("radio")
        .label(tr(name))
        .checked(on)
        .focusable(true)
        .focus_selected(on)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(
            el().w_full()
                .child(face)
                .child(ring_on(t, &key, shape::MEDIUM)),
        )
        .child(sung_ui::line(tr(name), type_scale::LABEL_MEDIUM, ink))
}

/// A place in a sketch, in shares of it.
fn at(size: [f32; 2], [x, y, w, h]: [f32; 4], ink: Color, radius: f32) -> El {
    el().absolute(x * size[0], y * size[1])
        .size(w * size[0], h * size[1])
        .radius(radius)
        .fill(ink)
}

/// A setting in small.
fn scene_sketch(t: &Theme, scene: Scene, size: [f32; 2]) -> El {
    let ground = t.surface_container;
    let (loud, mid, quiet) = (t.accent, t.on_surface_variant, t.outline_variant);
    let bar = at(size, [0.2, 0.83, 0.6, 0.09], quiet, PILL);
    let shapes: Vec<El> = match scene {
        Scene::Cover => vec![
            at(size, [0.12, 0.18, 0.4, 0.64], loud, 3.0),
            at(size, [0.6, 0.28, 0.28, 0.07], mid, PILL),
            at(size, [0.6, 0.45, 0.22, 0.07], quiet, PILL),
            at(size, [0.6, 0.62, 0.26, 0.07], quiet, PILL),
        ],
        Scene::Flow => vec![
            at(size, [0.0, 0.0, 1.0, 1.0], loud.alpha(0.35), 0.0),
            at(size, [0.12, 0.2, 0.28, 0.45], loud, 3.0),
            at(size, [0.12, 0.7, 0.2, 0.06], mid, PILL),
            at(size, [0.5, 0.26, 0.38, 0.1], mid, PILL),
            at(size, [0.5, 0.44, 0.3, 0.1], quiet, PILL),
            at(size, [0.5, 0.62, 0.34, 0.1], quiet, PILL),
        ],
        Scene::Records => vec![
            at(size, [0.06, 0.3, 0.1, 0.34], quiet, 1.0),
            at(size, [0.19, 0.26, 0.12, 0.42], quiet, 1.0),
            at(size, [0.76, 0.26, 0.12, 0.42], quiet, 1.0),
            at(size, [0.9, 0.3, 0.1, 0.34], quiet, 1.0),
            at(size, [0.42, 0.22, 0.3, 0.48], mid, PILL),
            at(size, [0.34, 0.2, 0.32, 0.52], loud, 2.0),
            bar,
        ],
        Scene::Words => vec![
            at(size, [0.1, 0.2, 0.74, 0.15], loud, PILL),
            at(size, [0.1, 0.41, 0.5, 0.15], loud, PILL),
            at(size, [0.1, 0.66, 0.36, 0.06], quiet, PILL),
            bar,
        ],
        Scene::Horizon => vec![
            at(size, [0.36, 0.14, 0.28, 0.45], loud, PILL),
            at(size, [0.0, 0.5, 1.0, 0.5], ground, 0.0),
            at(size, [0.0, 0.5, 1.0, 0.02], mid, 0.0),
            at(size, [0.0, 0.57, 1.0, 0.02], mid, 0.0),
            at(size, [0.0, 0.67, 1.0, 0.02], mid, 0.0),
            at(size, [0.0, 0.8, 1.0, 0.02], mid, 0.0),
        ],
        Scene::Wide => vec![
            at(size, [0.0, 0.0, 1.0, 0.7], loud, 0.0),
            at(size, [0.08, 0.74, 0.3, 0.06], mid, PILL),
            bar,
        ],
        Scene::Film => vec![
            at(size, [0.12, 0.12, 0.76, 0.62], loud, 3.0),
            icon(sung_assets::PLAY.at(PLAYS), PLAYS)
                .color(t.on_accent)
                .absolute((size[0] - PLAYS) * 0.5, size[1] * 0.43 - PLAYS * 0.5),
            bar,
        ],
    };
    el().w_full()
        .h_full()
        .fill(ground)
        .a11y_hidden()
        .children(shapes)
}

/// A shape of the mini player in small.
fn mini_sketch(t: &Theme, shape: MiniShape, size: [f32; 2]) -> El {
    let (loud, mid, quiet) = (t.accent, t.on_surface_variant, t.outline_variant);
    let window = |[x, y, w, h]: [f32; 4]| at(size, [x, y, w, h], t.surface_bright, 4.0);
    let shapes = match shape {
        MiniShape::Card => vec![
            window([0.17, 0.22, 0.66, 0.56]),
            at(size, [0.21, 0.29, 0.2, 0.32], loud, 3.0),
            at(size, [0.46, 0.31, 0.24, 0.06], mid, PILL),
            at(size, [0.46, 0.42, 0.16, 0.05], quiet, PILL),
            at(size, [0.46, 0.52, 0.32, 0.09], quiet, PILL),
            at(size, [0.21, 0.69, 0.57, 0.03], mid, PILL),
        ],
        MiniShape::Square => vec![at(size, [0.34, 0.24, 0.32, 0.52], loud, 4.0)],
        MiniShape::Strip => vec![
            window([0.12, 0.4, 0.76, 0.2]),
            at(size, [0.14, 0.435, 0.08, 0.13], loud, 2.0),
            at(size, [0.26, 0.45, 0.2, 0.05], mid, PILL),
            at(size, [0.26, 0.53, 0.14, 0.03], quiet, PILL),
            at(size, [0.62, 0.45, 0.06, 0.1], mid, PILL),
            at(size, [0.72, 0.45, 0.06, 0.1], mid, PILL),
        ],
        MiniShape::Words => vec![
            window([0.12, 0.28, 0.76, 0.44]),
            at(size, [0.18, 0.37, 0.56, 0.1], loud, PILL),
            at(size, [0.18, 0.52, 0.34, 0.1], loud, PILL),
        ],
    };
    el().w_full()
        .h_full()
        .fill(t.surface_container)
        .a11y_hidden()
        .children(shapes)
}

/// What lies behind a page in small, in the colours it has now.
fn backdrop_sketch(app: &App, t: &Theme, backdrop: Backdrop, size: [f32; 2]) -> El {
    let track = app.now.player.track.as_ref();
    let art = track.and_then(|track| track.art.as_ref());
    let picture = |address: &str| {
        let image = app.covers.get(address, CARD[0], app.scale.get());
        el().w_full()
            .h_full()
            .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
    };
    let base = el().w_full().h_full().a11y_hidden();
    match backdrop {
        Backdrop::Black => base.fill(Color::BLACK),
        Backdrop::Quiet => {
            let background = app.background.borrow();
            let base = base.fill(t.surface);
            match background.picture() {
                Some((_, pixels)) => base.pixels_fit(pixels, rune::SurfaceFit::Stretch),
                None => base,
            }
        }
        Backdrop::Drift => {
            let Some([ground, left, right, ..]) = art.and_then(|art| app.fields(art, t.dark))
            else {
                return base.fill(t.surface_container_high);
            };
            // As a round gradient and not as a soft disc: the first thing the graphics card makes
            // soft holds the window for more than a second.
            let field = |colour: Color, middle, reach: f32| {
                let stops = FALLS.map(|[at, there]| (at, colour.alpha(there)));
                el().absolute(0.0, 0.0).w_full().h_full().radial_gradient(
                    middle,
                    reach * size[0],
                    stops,
                )
            };
            base.fill(ground)
                .child(field(left, [0.14, 0.3], 0.62))
                .child(field(right, [0.9, 0.85], 0.5))
        }
        Backdrop::Cover => match art.and_then(|art| app.softly(art, t.dark)) {
            Some(soft) => base.pixels_fit(&soft, rune::SurfaceFit::Fill),
            None => base.fill(t.surface_container_high),
        },
        Backdrop::Picture => {
            let file = app.now.settings.stage.picture.as_ref();
            match file.and_then(|file| sung_model::Art::own("", file)) {
                Some(art) => base.child(picture(&art.0)),
                None => base.fill(t.surface_container_high).center().child(
                    icon(sung_assets::PICTURE.at(metrics::GLYPH), metrics::GLYPH)
                        .color(t.on_surface_variant),
                ),
            }
        }
    }
}

/// More than half of anything in a sketch: its ends are round.
const PILL: f32 = 100.0;

/// The glyph in the sketch of a video.
const PLAYS: f32 = 20.0;

/// How a field of light in a sketch gets weaker: how far from its middle, and what is left there.
const FALLS: [[f32; 2]; 5] = [
    [0.0, 1.0],
    [0.3, 0.82],
    [0.55, 0.42],
    [0.8, 0.1],
    [1.0, 0.0],
];

impl App {
    /// Opens the choice, or closes it.
    pub(crate) fn toggle_stages(&mut self, tx: &mut Tx) {
        self.scenery.sheet = !self.scenery.sheet;
        self.scenery.unfolded = true;
        if !tx.by_keys() {
            return;
        }
        if self.scenery.sheet {
            tx.focus_when_shown(format!("stage of {}", self.chosen_scene().name()), true);
        } else {
            tx.focus(opener(self), true);
        }
    }

    /// Closes the choice. Returns whether it was open.
    pub(crate) fn close_stages(&mut self, tx: &mut Tx) -> bool {
        let open = std::mem::take(&mut self.scenery.sheet);
        if open && tx.by_keys() {
            tx.focus(opener(self), true);
        }
        open
    }

    /// Chooses what lies behind the page. A picture has to be one first.
    pub(crate) fn pick_backdrop(&mut self, to: Backdrop, tx: &mut Tx) {
        let stage = &self.now.settings.stage;
        let again = stage.backdrop == Backdrop::Picture || stage.picture.is_none();
        if to == Backdrop::Picture && again {
            crate::files::choose(crate::files::Purpose::Backdrop, tx);
        } else {
            self.set_backdrop(to);
        }
        tx.animated();
    }
}

/// The rows in Settings, `room` wide.
pub(crate) fn rows(app: &App, room: f32) -> Vec<Entry> {
    let t = &app.theme();
    let stage = &app.now.settings.stage;
    // Three beside each other, or all of them.
    let size = |all: f32| {
        let count = if room < metrics::LEVEL_BESIDE {
            3.0
        } else {
            all
        };
        let wide = ((room - 2.0 * space::L - (count - 1.0) * GAP) / count).floor();
        [wide.min(CARD[0]), CARD[1]]
    };
    let (size, of_six, of_seven) = (size(5.0), size(6.0), size(7.0));
    let holder = |label: &'static str, cards: Vec<El>| {
        row()
            .key(format!("set {label}"))
            .w_full()
            .pt(space::XS)
            .gap(GAP)
            .flex_wrap()
            .role("radiogroup")
            .label(tr(label))
            .focus_group()
            .children(cards)
    };
    let scenes = Scene::ALL.iter().map(|scene| {
        let to = *scene;
        card(
            t,
            "choose Stage",
            to.name(),
            to == stage.scene,
            of_seven,
            scene_sketch(t, to, of_seven),
        )
        .on_press(move |app: &mut App| app.set_scene(to))
    });
    let backdrops = Backdrop::ALL.iter().map(|backdrop| {
        let to = *backdrop;
        card(
            t,
            "choose Backdrop",
            to.name(),
            to == stage.backdrop,
            size,
            backdrop_sketch(app, t, to, size),
        )
        .on_press(move |app: &mut App, tx: &mut Tx| app.pick_backdrop(to, tx))
    });
    let seasons = Season::ALL.iter().map(|season| {
        let to = *season;
        let ground = el()
            .w_full()
            .h_full()
            .fill(t.surface_container)
            .a11y_hidden();
        let sketch = match to {
            Season::Off => ground,
            Season::Calendar => ground
                .child(crate::season::sketch(app.in_season(), t.dark, of_six))
                .child(
                    icon(sung_assets::CALENDAR.at(metrics::GLYPH), metrics::GLYPH)
                        .color(t.on_surface)
                        .absolute(
                            (of_six[0] - metrics::GLYPH) * 0.5,
                            (of_six[1] - metrics::GLYPH) * 0.5,
                        ),
                ),
            one => ground.child(crate::season::sketch(one, t.dark, of_six)),
        };
        card(
            t,
            "choose Weather",
            to.name(),
            to == stage.season,
            of_six,
            sketch,
        )
        .on_press(move |app: &mut App| app.set_season(to))
    });
    let shapes = MiniShape::ALL.iter().map(|shape| {
        let to = *shape;
        card(
            t,
            "choose Mini player",
            to.name(),
            to == stage.mini,
            size,
            mini_sketch(t, to, size),
        )
        .on_press(move |app: &mut App| app.set_mini_shape(to))
    });
    let shape_names: Vec<_> = MiniShape::ALL.iter().map(|one| tr(one.name())).collect();
    let names = |all: &[&'static str]| all.join(" ");
    let season_names: Vec<_> = Season::ALL.iter().map(|one| tr(one.name())).collect();
    let scene_names: Vec<_> = Scene::ALL.iter().map(|one| tr(one.name())).collect();
    let backdrop_names: Vec<_> = Backdrop::ALL.iter().map(|one| tr(one.name())).collect();
    let mut rows = vec![
        entry_over(t, mark!("Stage"), None, holder("Stage", scenes.collect()))
            .with(&[&names(&scene_names)]),
        entry_over(
            t,
            mark!("Backdrop"),
            None,
            holder("Backdrop", backdrops.collect()),
        )
        .with(&[&names(&backdrop_names)]),
    ];
    // Only a picture of one's own can be too bright, and there is nothing to darken without one.
    if stage.backdrop == Backdrop::Picture {
        rows.push(sliders::row_of(app, Slid::Shade, room));
        rows.push(sliders::row_of(app, Slid::Softness, room));
    }
    if stage.backdrop.is_of_cover() {
        rows.push(sliders::row_of(app, Slid::Strength, room));
        rows.push(settings::toggle(
            app,
            mark!("Behind every page"),
            Some(tr!(
                "The backdrop goes on behind Home and the lists while the window is in use"
            )),
            stage.everywhere,
            |on| Setting::Stage(Staged::Everywhere(on)),
        ));
    }
    rows.push(settings::toggle(
        app,
        mark!("Open filling the screen"),
        Some(tr!("The now playing page, without the desktop around it")),
        stage.fill,
        |on| Setting::Stage(Staged::Fill(on)),
    ));
    rows.push(settings::toggle(
        app,
        mark!("Glow behind the cover"),
        None,
        stage.glow,
        |on| Setting::Stage(Staged::Glow(on)),
    ));
    rows.push(settings::toggle(
        app,
        mark!("Wave follows the music"),
        Some(tr!(
            "The wave of the seek bar is as high as the song is loud"
        )),
        stage.lively_wave,
        |on| Setting::Stage(Staged::LivelyWave(on)),
    ));
    rows.push(settings::toggle(
        app,
        mark!("Songs fly to their place"),
        Some(tr!("A song you like or queue sends its cover there")),
        stage.flights,
        |on| Setting::Stage(Staged::Flights(on)),
    ));
    let why = tr!("Rests while another window is in use");
    rows.push(
        entry_over(
            t,
            mark!("Weather"),
            Some(why),
            holder("Weather", seasons.collect()),
        )
        .with(&[&names(&season_names)]),
    );
    rows.push(
        entry_over(
            t,
            mark!("Mini player"),
            None,
            holder("Mini player", shapes.collect()),
        )
        .with(&[&names(&shape_names)]),
    );
    if app.now.settings.moving_covers {
        rows.push(settings::toggle(
            app,
            MINI_MOVES,
            Some(tr!("Takes more of the processor while a song plays")),
            stage.mini_moves,
            |on| Setting::Stage(Staged::MiniMoves(on)),
        ));
    }
    rows
}

/// The switch that is there only while covers may move at all.
pub(crate) const MINI_MOVES: &str = mark!("Moving cover in the mini player");

/// What quick actions have of it: every setting, and every backdrop while the page is open.
pub(crate) fn actions(app: &App) -> Vec<(Item, Act)> {
    let mut all = Vec::new();
    // Without a song there is no page to show them on.
    let has_song = app.now.player.track.is_some();
    for scene in Scene::ALL.iter().filter(|_| has_song) {
        let name = scene.name();
        let (key, words, glyph) = match scene {
            // Only for a song that has one, as far as that is known.
            Scene::Film if app.now.player.video == Video::None => continue,
            Scene::Film => (
                "act Watch the video".to_owned(),
                tr!("Watch the video").to_owned(),
                &sung_assets::FILM,
            ),
            _ => (
                format!("act Stage: {name}"),
                tr!("Stage: {name}", name = tr(name)),
                &sung_assets::STAGE,
            ),
        };
        let item = Item::new(key, glyph, words);
        all.push((item, Act::Stage(*scene)));
    }
    for season in Season::ALL {
        let name = season.name();
        let words = tr!("Weather: {name}", name = tr(name));
        let item = Item::new(format!("act Weather: {name}"), &sung_assets::STAGE, words);
        all.push((item, Act::Weather(*season)));
    }
    for shape in MiniShape::ALL {
        let name = shape.name();
        let words = tr!("Mini player: {name}", name = tr(name));
        let item = Item::new(
            format!("act Mini player: {name}"),
            &sung_assets::MINI,
            words,
        );
        all.push((item, Act::Shape(*shape)));
    }
    if app.full.is_some() {
        let (label, glyph) = filling(app);
        let key = app.now.settings.desk.keys.told(Shortcut::FillScreen);
        all.push((Item::new("act fill", glyph, label).now(key), Act::Fill));
        for backdrop in Backdrop::ALL {
            let name = backdrop.name();
            let words = tr!("Backdrop: {name}", name = tr(name));
            let item = Item::new(format!("act Backdrop: {name}"), &sung_assets::STAGE, words);
            all.push((item, Act::Backdrop(*backdrop)));
        }
    }
    all
}

/// The lines in the menu of the page, where its top has no room for the buttons.
pub(crate) fn line(app: &App) -> Vec<(Item, Act)> {
    if has_button(app) {
        return Vec::new();
    }
    let stage = Item::new("menu stages", &sung_assets::STAGE, tr!("Stage"));
    let (label, glyph) = filling(app);
    vec![
        (stage.now(tr(app.chosen_scene().name())), Act::Stages),
        (Item::new("menu fill", glyph, label), Act::Fill),
    ]
}
