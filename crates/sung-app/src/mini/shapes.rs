//! The other shapes of the mini player: the cover alone, one low line, and the line that is sung.
//!
//! Each has a window of its own size, and that the size it was last drawn at. The buttons that lie
//! over a cover or over words are on glass and come out for a pointer and for the keyboard; before
//! the pointer has been there once they are out, or nobody would know of them.

use rune::{El, KeyEvent, Tx, col, el, icon, row};
use rusty_glass::{Glass, Group};
use sung_assets::{EXPAND, Glyph, MINI};
use sung_language::{mark, tr};
use sung_model::{Command, MiniShape, Setting, Staged, Status, Track};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::{Button, IconButton, Look, line, segmented};

use crate::App;
use crate::parts::{Slot, song_cover};
use crate::player::{self, Buttons};
use crate::{stage, words};

/// How large the window of a shape is, 1 being as designed.
pub(crate) fn size_of(shape: MiniShape) -> (f32, f32) {
    match shape {
        MiniShape::Card => metrics::MINI,
        MiniShape::Square => metrics::MINI_SQUARE,
        MiniShape::Strip => metrics::MINI_STRIP,
        MiniShape::Words => metrics::MINI_WORDS,
    }
}

impl App {
    /// The shape the mini player has.
    pub(crate) fn mini_shape(&self) -> MiniShape {
        self.now.settings.stage.mini
    }

    /// Chooses the shape of the mini player.
    pub(crate) fn set_mini_shape(&self, shape: MiniShape) {
        self.send(Command::Set(Setting::Stage(Staged::Mini(shape))));
    }

    /// The keys that make this shape larger or smaller. Returns whether it was one.
    pub(super) fn mini_size_key(&self, key: &KeyEvent) -> bool {
        let Some(size) = crate::sizing::asked_by(key, self.mini.size) else {
            return false;
        };
        let shape = self.mini_shape();
        self.send(Command::Set(Setting::Stage(Staged::MiniSize(shape, size))));
        true
    }

    /// Opens or closes the choice of shapes that lies over the mini player.
    pub(super) fn turn_shapes(&mut self, open: bool, tx: &mut Tx) {
        self.mini.choosing = open;
        if open {
            let at = MiniShape::ALL
                .iter()
                .position(|one| *one == self.mini_shape());
            tx.focus_when_shown(format!("mini shape/{}", at.unwrap_or(0)), tx.by_keys());
        }
        tx.animated();
    }
}

/// The choice of shapes, over all of it: this window has no room for a menu beside anything.
pub(super) fn choice(app: &App, t: &Theme, (wide, high): (f32, f32)) -> El {
    let names: Vec<&str> = MiniShape::ALL.iter().map(|one| tr(one.name())).collect();
    let now = app.mini_shape();
    let chosen = MiniShape::ALL.iter().position(|one| *one == now);
    let pick = |i: usize| {
        move |app: &mut App, tx: &mut Tx| {
            if let Some(shape) = MiniShape::ALL.get(i) {
                app.set_mini_shape(*shape);
            }
            app.turn_shapes(false, tx);
        }
    };
    let chosen = chosen.unwrap_or(0);
    let room = wide - 2.0 * space::S;
    let buttons = if room < metrics::FACES * 3.0 {
        // Too narrow for all of them side by side, and high enough for one under the other.
        let all = names.iter().enumerate().map(|(i, name)| {
            let look = if i == chosen {
                Look::Filled
            } else {
                Look::Tonal
            };
            Button::new(t, format!("mini shape/{i}"), *name, look)
                .build()
                .w(metrics::FACES)
                .role("radio")
                .checked(i == chosen)
                .on_press(pick(i))
        });
        col()
            .role("radiogroup")
            .label(tr!("Shape"))
            .focus_group()
            .children(all)
    } else {
        segmented(t, "mini shape", tr!("Shape"), &names, chosen, |el, i| {
            el.on_press(pick(i))
        })
        .w(room.min(metrics::FACES * 4.0))
    };
    el().key("mini shapes")
        .absolute(0.0, 0.0)
        .size(wide, high)
        .fill(t.surface)
        .center()
        .transition(motion::fade())
        .role("dialog")
        .label(tr!("Shape"))
        .on_press(|app: &mut App, tx: &mut Tx| app.turn_shapes(false, tx))
        .child(buttons)
}

/// A round piece of glass with a glyph.
fn round(
    group: &mut Group,
    glass: Glass,
    (key, glyph, label): (&'static str, &'static Glyph, &'static str),
    shown: bool,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    group
        .piece(key, glass)
        .size(metrics::TARGET, metrics::TARGET)
        .pill()
        .label(tr(label))
        .on_press(press)
        .inked(icon(glyph.at(metrics::GLYPH), metrics::GLYPH))
        .shown(shown)
        .el()
}

/// The two buttons that change the window: its shape, and the whole one.
const WINDOWS: [(&str, &Glyph, &str); 2] = [
    ("mini shape button", &MINI, mark!("Shape")),
    ("mini large", &EXPAND, mark!("Show the whole window")),
];

/// The buttons for the music on a pill of glass.
fn controls(app: &App, group: &mut Group, glass: Glass, on_glass: &Theme, shown: bool) -> El {
    let buttons = Buttons {
        app,
        t: on_glass,
        page: false,
    };
    let row = row()
        .size(CONTROLS, metrics::MINI_CONTROLS)
        .center_y()
        .justify_between()
        .px(space::S)
        .role("toolbar")
        .label(tr!("Player"))
        .child(buttons.previous())
        .child(buttons.play())
        .child(buttons.next());
    let row = if shown {
        row
    } else {
        row.inert().a11y_hidden()
    };
    group
        .piece("mini controls", glass)
        .size(CONTROLS, metrics::MINI_CONTROLS)
        .pill()
        .shown(shown)
        .child(row)
        .el()
}

/// The width of that pill: three targets and the gaps around them.
const CONTROLS: f32 = 3.0 * metrics::TARGET + 4.0 * space::S;

/// The cover alone.
pub(super) fn square(app: &App, t: &Theme, track: &Track) -> El {
    let (wide, high) = metrics::MINI_SQUARE;
    let shown = app.mini.near;
    let cover = song_cover(app, track.art.as_ref(), wide, Slot::Page)
        .radius(0.0)
        .build()
        .key("mini cover")
        .role("img")
        .label(format!("{}, {}", track.title, track.artist_line()))
        .children(app.film());
    let (glass, on_glass) = player::glass(app);
    let mut group = app.mini.stage.group("mini");
    let [shape, large] = WINDOWS;
    let turn = |app: &mut App, tx: &mut Tx| app.turn_shapes(true, tx);
    let shape = round(&mut group, glass, shape, shown, turn);
    let whole = |app: &mut App, _: &mut Tx| app.leave_mini();
    let large = round(&mut group, glass, large, shown, whole);
    let controls = controls(app, &mut group, glass, &on_glass, shown);
    // What went wrong is said on the cover, or a square that is silent would be all there is.
    let problem = if let Status::Failed(problem) = &app.now.player.status {
        Some(
            group
                .piece("mini problem", glass)
                .size(wide - 2.0 * space::S, metrics::MINI_CONTROLS)
                .radius(shape::EXTRA_LARGE)
                .child(
                    row()
                        .size(wide - 2.0 * space::S, metrics::MINI_CONTROLS)
                        .center_y()
                        .px(space::L)
                        .child(
                            line(
                                words::song_problem(problem),
                                type_scale::BODY_MEDIUM,
                                on_glass.on_surface,
                            )
                            .w_full(),
                        ),
                )
                .el()
                .absolute(space::S, high * 0.5 - metrics::MINI_CONTROLS * 0.5),
        )
    } else {
        None
    };
    let on = el()
        .w_full()
        .h_full()
        .child(shape.absolute(space::S, space::S))
        .child(large.absolute(wide - space::S - metrics::TARGET, space::S))
        .children(problem)
        .child(controls.absolute(
            (wide - CONTROLS) * 0.5,
            high - space::S - metrics::MINI_CONTROLS,
        ));
    el().w_full()
        .h_full()
        .fill(t.surface)
        .child(cover.absolute(0.0, 0.0))
        .child(group.el(on))
}

/// One low line: the cover, the words, the buttons, and how far the song is along its lower edge.
pub(super) fn strip(app: &App, t: &Theme, track: &Track) -> El {
    let (wide, _) = metrics::MINI_STRIP;
    let side = metrics::PLAYER_COVER;
    let cover = song_cover(app, track.art.as_ref(), side, Slot::Bar)
        .radius(shape::MEDIUM)
        .build()
        .key("mini cover");
    let (second, ink) = match &app.now.player.status {
        Status::Failed(problem) => (words::song_problem(problem), t.on_surface),
        _ => (track.artist_line(), t.on_surface_variant),
    };
    let names = col()
        .key(format!("mini words {}", track.id.0))
        .transition(motion::through())
        .absolute(0.0, 0.0)
        .w_full()
        .child(line(
            &*track.title,
            type_scale::BODY_MEDIUM_NOW,
            t.on_surface,
        ))
        .child(player::unseen(
            app,
            t,
            line(second, type_scale::BODY_SMALL, ink),
        ));
    let buttons = Buttons {
        app,
        t,
        page: false,
    };
    let window = |(key, glyph, label): (&'static str, &'static Glyph, &'static str)| {
        IconButton::new(t, key, glyph, label).build()
    };
    let [shape, large] = WINDOWS;
    let words = type_scale::BODY_MEDIUM_NOW.line_height + type_scale::BODY_SMALL.line_height;
    let row = row()
        .w_full()
        .h_full()
        .center_y()
        .pl(space::S)
        .pr(space::XS)
        .child(cover)
        .child(el().w(space::M))
        .child(el().grow(1.0).min_w(0.0).h(words).child(names))
        .child(el().w(space::S))
        .child(buttons.previous())
        .child(buttons.play())
        .child(buttons.next())
        .child(window(shape).on_press(|app: &mut App, tx: &mut Tx| app.turn_shapes(true, tx)))
        .child(window(large).on_press(App::leave_mini));
    let gone = el()
        .pin(Some(0.0), None, None, Some(0.0))
        .w(wide)
        .h(metrics::PROGRESS)
        .fill(t.on_surface.alpha(sung_ui::REST))
        .a11y_hidden()
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(t.accent)
                .origin(0.0, 0.5)
                .live_w_frac(&app.transport.share),
        );
    el().w_full().h_full().child(row).child(gone)
}

/// The line that is sung, as large as fits, and the next one beneath it.
pub(super) fn sung(app: &App, t: &Theme, track: &Track) -> El {
    let (wide, high) = metrics::MINI_WORDS;
    let shown = app.mini.near;
    // The buttons are all in a row at the foot, where the line that comes next can be done without.
    let y = high - space::S - metrics::MINI_CONTROLS;
    let mut area = stage::Area {
        left: space::XL,
        top: 0.0,
        width: wide - 2.0 * space::XL,
        height: y - space::XS,
        next: (type_scale::TITLE_SMALL.size, 2.0),
        around: space::M,
        between: space::S,
    };
    // The one that is sung ends above them, however long it is.
    area.height += area.around + area.between + area.below();
    let (glass, on_glass) = player::glass(app);
    let mut group = app.mini.stage.group("mini");
    let [shape, large] = WINDOWS;
    let turn = |app: &mut App, tx: &mut Tx| app.turn_shapes(true, tx);
    let shape = round(&mut group, glass, shape, shown, turn);
    let whole = |app: &mut App, _: &mut Tx| app.leave_mini();
    let large = round(&mut group, glass, large, shown, whole);
    let controls = controls(app, &mut group, glass, &on_glass, shown);
    let small = y + (metrics::MINI_CONTROLS - metrics::TARGET) * 0.5;
    let on = el()
        .w_full()
        .h_full()
        .child(shape.absolute(wide - 2.0 * (space::S + metrics::TARGET), small))
        .child(large.absolute(wide - space::S - metrics::TARGET, small))
        .child(controls.absolute((wide - CONTROLS) * 0.5, y));
    el().w_full()
        .h_full()
        .child(stage::sung(app, t, track, &area).absolute(0.0, 0.0))
        .child(group.el(on))
}
