//! Where a menu stands, and what it does to what is beside its button.

use rune::{Color, Cx, Direction, El, Icon, Key, Tx};
use rusty_glass::components::{Button, IconButton, Menu, MenuItem, Opener, SplitButton};
use rusty_glass::material3::{Scheme, Seed};
use rusty_glass::{Env, Stage};

use crate::history::Bare;
use crate::rig::grey;

const WINDOW: [f32; 2] = [420.0, 460.0];
/// What Rune keeps free at the edge of the window, and what lies between a menu and its button.
const EDGE: f32 = 8.0;

static SIGN: Icon = Icon {
    name: "sign",
    view: 24.0,
    body: "<path d='M4 4h16v16h-16z'/>",
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Icon,
    Words,
    Split,
}

#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a window that a test turns this way and that"
)]
struct App {
    glass: Stage,
    kind: Kind,
    /// Whether the button has a menu at all.
    plain: bool,
    open: bool,
    at: [f32; 2],
    lines: usize,
    start: bool,
    above: bool,
    backward: bool,
    zoom: f32,
    /// Which line is in force.
    force: Option<usize>,
    chosen: Option<usize>,
    /// Whether a card comes after the row in the view, and lies where the menu opens.
    card: bool,
    /// Whether all of it is in a card with round corners that cuts off what leaves it.
    round: bool,
    swept: String,
}

fn scheme() -> Scheme {
    Seed::new(Color::srgb(0x0067_50a4)).scheme(false)
}

fn opener<'a>(app: &App, scheme: &'a Scheme) -> Opener<'a> {
    let open = |app: &mut App| app.open = true;
    match app.kind {
        Kind::Icon => IconButton::new(scheme, "opener", &SIGN, "More")
            .on_press(open)
            .into(),
        Kind::Words => Button::new(scheme, "opener", "Sort").on_press(open).into(),
        Kind::Split => SplitButton::new(scheme, "opener", "Send", "More ways")
            .on_more(open)
            .into(),
    }
}

/// A button, a menu and another button in a row, somewhere in the window.
fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.glass.set_env(Env::of(cx, Color::BLACK));
    if app.zoom > 0.0 {
        cx.zoom(app.zoom);
    }
    let scheme = scheme();
    let mut group = app.glass.group("group");
    let beside = |key: &str| IconButton::new(&scheme, key, &SIGN, key).on_press(|_: &mut App| {});
    let before = beside("before").el(&mut group);
    let mut menu = Menu::new(&scheme, "menu", opener(app, &scheme), app.open)
        .on_choose(|app: &mut App, index, _| app.chosen = Some(index))
        .on_dismiss(|app: &mut App| app.open = false);
    for line in 0..app.lines {
        let item = MenuItem::new(format!("line {line}"));
        menu = menu.item(match app.force {
            Some(force) => item.checked(line == force),
            None => item,
        });
    }
    if app.start {
        menu = menu.at_start();
    }
    if app.above {
        menu = menu.above();
    }
    let middle = if app.plain {
        match app.kind {
            Kind::Icon => IconButton::new(&scheme, "opener", &SIGN, "More").el(&mut group),
            Kind::Words => Button::new(&scheme, "opener", "Sort").el(&mut group),
            Kind::Split => SplitButton::new(&scheme, "opener", "Send", "More ways").el(&mut group),
        }
    } else {
        menu.el(&mut group)
    };
    let after = beside("after").el(&mut group);
    let row = rune::row()
        .gap(8.0)
        .child(before)
        .child(middle)
        .child(after);
    let row = group.sweep(row, |app: &mut App, key, _: &mut Tx| {
        key.clone_into(&mut app.swept);
    });
    let [x, y] = app.at;
    let direction = if app.backward {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    let mut page = rune::el().w_full().h_full().fill(grey(0.6));
    if app.round {
        page = page.clip_rounded(24.0);
    }
    page.dir(direction)
        .child(group.el(row).absolute(x, y))
        .children(app.card.then(|| {
            let card = rune::el().absolute(0.0, 100.0).size(420.0, 300.0);
            let press = |app: &mut App| app.chosen = Some(100);
            card.fill(grey(0.3)).key("card").on_press(press)
        }))
}

fn window(app: App) -> Bare<App> {
    let mut rig = Bare::sized(WINDOW.into(), app, view, |app| &app.glass);
    rig.rest();
    rig
}

/// Where it is in the window.
fn place(rig: &Bare<App>, key: &str) -> [f32; 4] {
    let all = rig.runtime.elements();
    let found = all.iter().find(|el| el.key.as_deref() == Some(key));
    let zoom = rig.runtime.state.zoom;
    let rect = found.unwrap_or_else(|| panic!("no {key}")).rect;
    rect.map(|points| points * if zoom > 0.0 { zoom } else { 1.0 })
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.6)
}

/// Every way to write a menu, at every edge of the window.
fn each(mut look: impl FnMut(&mut Bare<App>, App)) {
    let mut rig = window(App::default());
    for kind in [Kind::Icon, Kind::Words, Kind::Split] {
        for ways in 0..8 {
            for x in [4.0, 100.0, 200.0] {
                for y in [4.0, 200.0, 400.0] {
                    let app = App {
                        glass: rig.runtime.state.glass.clone(),
                        kind,
                        at: [x, y],
                        lines: 3,
                        start: ways & 1 > 0,
                        above: ways & 2 > 0,
                        backward: ways & 4 > 0,
                        ..App::default()
                    };
                    look(&mut rig, app);
                }
            }
        }
    }
}

fn show(rig: &mut Bare<App>, app: App) {
    rig.runtime.update(|state, _| *state = app);
    rig.rest();
}

/// How light the picture of the window is at a point of it, from 0 to 255.
fn level(picture: &[u8], point: [f32; 2]) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a point in a small window"
    )]
    let [across, down, width] = [point[0], point[1], WINDOW[0]].map(|v| v as usize);
    f32::from(picture[(down * width + across) * 4])
}

/// A menu takes the room of its button, open or closed.
#[test]
fn a_menu_leaves_what_is_beside_it_where_it_is() {
    each(|rig, app| {
        // The row does not know where in the window it is.
        if (app.at[1] - 200.0).abs() > 0.5 {
            return;
        }
        let mut places = Vec::new();
        for (plain, open) in [(true, false), (false, false), (false, true)] {
            let app = App {
                plain,
                open,
                ..app.clone()
            };
            show(rig, app);
            places.push(["before", "opener", "after"].map(|key| place(rig, key)));
        }
        for (what, now) in ["closed", "open"].into_iter().zip(&places[1..]) {
            for (now, was) in now.iter().zip(places[0]) {
                assert!(near(*now, was), "{what} {app:?}: {now:?} was {was:?}");
            }
        }
    });
}

/// It stands under its button, or over it, wherever there is room for it, and at an end of it.
#[test]
fn a_menu_turns_to_where_the_window_has_room() {
    let (mut turned, mut kept) = ([0; 2], [0; 2]);
    each(|rig, app| {
        show(
            rig,
            App {
                open: true,
                ..app.clone()
            },
        );
        let menu = place(rig, "menu");
        let part = if app.kind == Kind::Split {
            "opener/more"
        } else {
            "opener"
        };
        let (first, last) = (place(rig, "opener"), place(rig, part));
        let [x, y, w, h] = menu;
        let about = format!("{app:?}: {menu:?} at {first:?} {last:?}");
        assert!(
            x >= EDGE - 0.1 && x + w <= WINDOW[0] - EDGE + 0.1,
            "{about}"
        );
        assert!(
            y >= EDGE - 0.1 && y + h <= WINDOW[1] - EDGE + 0.1,
            "{about}"
        );
        // The target of a button is 48 high and its glass 40.
        let (top, foot) = (first[1] - 4.0 - EDGE, first[1] + first[3] + 4.0 + EDGE);
        let (over, under) = ((y + h - top).abs() < 0.6, (y - foot).abs() < 0.6);
        assert!(over || under, "{about}");
        let side = usize::from(over != app.above);
        (if side == 1 { &mut turned } else { &mut kept })[0] += 1;
        assert!((h - 152.0).abs() < 0.6, "all three lines: {about}");
        // Ends of what is pressed, from left to right.
        let low = first[0].min(last[0]);
        let high = (first[0] + first[2]).max(last[0] + last[2]);
        // The target may be wider than the glass.
        let (left, right) = ((x - low).abs() < 4.6, (x + w - high).abs() < 4.6);
        let wants_left = app.start != app.backward;
        let wanted = if wants_left { left } else { right };
        if wanted {
            kept[1] += 1;
        } else {
            turned[1] += 1;
            let fits = if wants_left {
                low + w <= WINDOW[0] - EDGE
            } else {
                high - w >= EDGE
            };
            assert!(!fits, "it had room: {about}");
        }
    });
    assert!(
        turned.iter().chain(&kept).all(|n| *n > 20),
        "{turned:?} {kept:?}"
    );
}

/// The glass is as large as the menu, however far that is from the row its button stands in.
#[test]
fn a_menu_has_glass_under_all_of_it() {
    let (mut count, mut painted) = (0, 0);
    each(|rig, app| {
        // Glass is painted alike for all buttons, and a picture takes its time.
        count += 1;
        if app.kind != Kind::Icon || count % 5 > 0 {
            return;
        }
        painted += 1;
        let zoom = [1.0, 1.25][count % 2];
        let app = App {
            zoom,
            open: true,
            at: app.at.map(|v| v / zoom),
            ..app
        };
        show(rig, app);
        let [x, y, w, h] = place(rig, "menu");
        let picture = rig.paint(0.0, true);
        let page = 0.6 * 255.0;
        for across in [0.08, 0.5, 0.92] {
            for down in [0.08, 0.5, 0.92] {
                let point = [x + w * across, y + h * down];
                let now = level(&picture, point);
                let about = [x, y, w, h];
                assert!((now - page).abs() > 12.0, "{point:?} of {about:?}: {now}");
            }
        }
    });
    assert!(painted > 10, "{painted}");
}

/// Rune cuts round corners out of a layer of its own, and glass sees nothing outside of that.
#[test]
fn a_menu_keeps_its_glass_in_a_card_with_round_corners() {
    let paint = |round| {
        let mut rig = window(App {
            at: [100.0, 44.0],
            lines: 3,
            open: true,
            round,
            ..App::default()
        });
        let [x, y, w, h] = place(&rig, "menu");
        let picture = rig.paint(0.0, true);
        level(&picture, [x + w * 0.8, y + h * 0.5])
    };
    let [open, card] = [paint(false), paint(true)];
    assert!((open - card).abs() < 2.0, "{open} and in a card {card}");
    assert!((card - 0.6 * 255.0).abs() > 12.0, "no glass: {card}");
}

/// What comes after it in the view would else hide it, and take its presses.
#[test]
fn an_open_menu_lies_over_what_comes_later() {
    let mut rig = window(App {
        at: [100.0, 44.0],
        lines: 3,
        open: true,
        card: true,
        ..App::default()
    });
    let [x, y, w, h] = place(&rig, "menu");
    let picture = rig.paint(0.0, true);
    let now = level(&picture, [x + w * 0.8, y + h * 0.5]);
    assert!(now > 0.45 * 255.0, "the card is there and no glass: {now}");
    let [x, y, w, h] = place(&rig, "menu/1");
    let (x, y) = (x + w * 0.5, y + h * 0.5);
    rig.runtime.pointer_move(x, y);
    rig.runtime.pointer_down(x, y);
    rig.runtime.pointer_up(x, y);
    rig.rest();
    assert_eq!(rig.runtime.state.chosen, Some(1));
}

/// A window that is lower than the menu gives it the larger side of its button, and it scrolls.
#[test]
fn a_menu_fits_a_low_window() {
    let mut rig = window(App::default());
    for (y, above) in [(20.0, false), (20.0, true), (380.0, false), (180.0, false)] {
        for (lines, force) in [(20, 0), (20, 11), (12, 11)] {
            let app = App {
                glass: rig.runtime.state.glass.clone(),
                at: [100.0, y],
                lines,
                above,
                force: Some(force),
                ..App::default()
            };
            show(&mut rig, app);
            let button = place(&rig, "opener");
            rig.runtime.update(|app, _| app.open = true);
            rig.rest();
            let [_, top, _, high] = place(&rig, "menu");
            let about = format!("{top} {high} at {button:?}, {lines} lines, {force}");
            assert!(
                top >= EDGE - 0.1 && top + high <= WINDOW[1] - EDGE + 0.1,
                "{about}"
            );
            let over = top + high <= button[1] - EDGE;
            assert!(over || top >= button[1] + button[3] + EDGE, "{about}");
            assert_eq!(over, y > 200.0, "the larger side: {about}");
            let seen = |rig: &Bare<App>, line: usize| {
                let [_, y, _, h] = place(rig, &format!("menu/{line}"));
                y >= top - 0.1 && y + h <= top + high + 0.1
            };
            assert!(seen(&rig, force), "{about}");
            rig.key(Key::Home);
            for line in 0..lines {
                rig.rest();
                assert!(seen(&rig, line), "{line}: {about}");
                rig.key(Key::Down);
            }
        }
    }
}

/// A finger that sweeps over the row finds the button under it, although the glass of the group
/// begins far from the row.
#[test]
fn a_sweep_knows_its_row_beside_a_menu() {
    for (zoom, open_once) in [(1.0, false), (1.0, true), (1.5, true)] {
        let mut rig = window(App {
            at: [60.0, 60.0],
            lines: 3,
            zoom,
            open: open_once,
            ..App::default()
        });
        rig.runtime.update(|app, _| app.open = false);
        // The pointer is told in the points of the view, which are larger ones in a zoomed window.
        let place = |rig: &Bare<App>, key: &str| place(rig, key).map(|v| v / zoom);
        let middle = |rig: &Bare<App>, key: &str| {
            let [x, y, w, h] = place(rig, key);
            [x + w * 0.5, y + h * 0.5]
        };
        // The view runs while the menu still goes.
        rig.frame(crate::history::FRAME);
        let from = middle(&rig, "before");
        for key in ["after", "opener", "before"] {
            let to = middle(&rig, key);
            // Between two buttons, where neither has the press.
            let gap = place(&rig, "before");
            let start = [gap[0] + gap[2] + 8.0, from[1]];
            rig.runtime.pointer_move(start[0], start[1]);
            rig.runtime.pointer_down(start[0], start[1]);
            rig.frame(crate::history::FRAME);
            rig.runtime.pointer_move(to[0], to[1]);
            rig.frame(crate::history::FRAME);
            rig.runtime.pointer_up(to[0], to[1]);
            rig.frame(crate::history::FRAME);
            assert_eq!(rig.runtime.state.swept, key, "{zoom} {open_once}");
        }
    }
}
