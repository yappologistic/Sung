//! The components, driven by pointer and keys and read back as pixels.

use rune::{Color, Direction, El, Icon, Key, KeyEvent, Mods};
use rusty_glass::Env;
use rusty_glass::components::{
    Badge, Fab, FabMenu, Ground, IconButton, Menu, MenuItem, NavigationBar, Segments, Size, Slider,
    Snackbar, Switch, TARGET, Toolbar,
};
use rusty_glass::material3::{Role, Scheme, Seed};

use crate::rig::{Picture, Rig, State, contrast, grey, near};

pub(crate) static SIGN: Icon = Icon {
    name: "sign",
    view: 24.0,
    body: r#"<path d="M5 5h14v14H5z"/>"#,
};

/// Theme and page of these windows are read from the state: an odd `round` is dark.
pub(crate) fn scheme(state: &State) -> Scheme {
    Seed::new(Color::srgb(0x0067_50a4)).scheme(state.round % 2 == 1)
}

pub(crate) type View = fn(&State) -> El;

/// A handler that writes down `word`.
pub(crate) fn note(word: &'static str) -> impl Fn(&mut State) + 'static {
    move |state| state.log.push(word.to_owned())
}

pub(crate) fn key(rig: &mut Rig, key: Key) {
    rig.stepper.runtime_mut().key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rig.frames(2);
}

pub(crate) fn log(rig: &mut Rig) -> Vec<String> {
    rig.frames(2);
    std::mem::take(&mut rig.stepper.runtime_mut().state.log)
}

pub(crate) fn focused(rig: &Rig) -> Option<String> {
    let mut all = rig.stepper.runtime().elements().into_iter();
    all.find(|el| el.focused).and_then(|el| el.accessible_name)
}

pub(crate) fn rect(rig: &Rig, role: &str, name: &str) -> [f32; 4] {
    rig.stepper
        .runtime()
        .find_by_role(role, name)
        .unwrap_or_else(|_| panic!("no {role} {name}"))
        .rect
}

pub(crate) fn click_at(rig: &mut Rig, x: f32, y: f32) {
    let runtime = rig.stepper.runtime_mut();
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    rig.frames(1);
    rig.stepper.runtime_mut().pointer_up(x, y);
}

pub(crate) fn click(rig: &mut Rig, role: &str, name: &str) {
    let [x, y, w, h] = rect(rig, role, name);
    click_at(rig, x + w * 0.5, y + h * 0.5);
}

fn tools(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("tools");
    let like = IconButton::new(&scheme, "like", &SIGN, "Like")
        .checked(state.out)
        .on_press(|state: &mut State| state.out = !state.out);
    let next = IconButton::new(&scheme, "next", &SIGN, "Next").on_press(note("next"));
    let gone = IconButton::new(&scheme, "gone", &SIGN, "Gone")
        .disabled(true)
        .on_press(note("gone"));
    let add = Fab::new(&scheme, "add", &SIGN, "Add").on_press(note("add"));
    let bar = Toolbar::new(&scheme, "bar", "Tools")
        .item(like)
        .item(gone)
        .item(next)
        .action(add, state.out)
        .el(&mut group);
    group.el(rune::row().child(bar))
}

fn navigation(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("navigation");
    let bar = NavigationBar::new(&scheme, "pages", "Pages", state.page)
        .item(&SIGN, &SIGN, "Home")
        .item(&SIGN, &SIGN, "Search")
        .item(&SIGN, &SIGN, "You")
        .right_to_left(state.out)
        .on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    group.el(rune::row().child(bar))
}

fn more(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("more");
    let button = IconButton::new(&scheme, "more", &SIGN, "More")
        .size(Size::Medium)
        .on_press(|state: &mut State| state.out = true);
    let menu = Menu::new(&scheme, "menu", button, state.out)
        .item(MenuItem::new("Rename").hint("F2"))
        .item(MenuItem::new("Move").disabled(true))
        .item(MenuItem::new("Delete").apart().icon(&SIGN))
        .on_choose(|state: &mut State, index, _| {
            state.log.push(format!("line {index}"));
            state.out = false;
        })
        .on_dismiss(|state: &mut State| {
            state.log.push("away".to_owned());
            state.out = false;
        })
        .el(&mut group);
    group.el(rune::row().child(menu))
}

fn create(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("create");
    let menu = FabMenu::new(&scheme, "create", &SIGN, "Create", state.out)
        .item(&SIGN, "Text")
        .item(&SIGN, "Drawing")
        .on_toggle(|state: &mut State| state.out = !state.out)
        .on_choose(|state: &mut State, index, _| state.log.push(format!("item {index}")))
        .el(&mut group);
    group.el(rune::row().child(menu))
}

fn message(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("message");
    let message = Snackbar::new(&scheme, "message", "Moved to the archive", state.out)
        .action("Undo", note("undo"))
        .dismiss("Dismiss", |state: &mut State| state.out = false)
        .el(&mut group);
    group.el(rune::row().child(message))
}

/// A slider from 0 to 10 and a switch, on a bar. The value is `page`.
fn controls(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("controls");
    #[expect(clippy::cast_precision_loss, reason = "0 to 10")]
    let slider = Slider::new("level", "Volume", state.page as f32)
        .range(0.0, 10.0)
        .step(1.0)
        .width(204.0)
        .on_change(|state: &mut State, value, done| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0 to 10"
            )]
            let page = value.round() as usize;
            state.page = page;
            if done {
                state.log.push(format!("{page}"));
            }
        });
    let grid =
        Switch::new("grid", "Grid", state.out).on_press(|state: &mut State| state.out = !state.out);
    let bar = Toolbar::new(&scheme, "bar", "Controls")
        .child(|ground| rune::row().px(8.0).child(slider.on(ground)))
        .child(|ground| grid.on(ground))
        .el(&mut group);
    group.el(rune::row().child(bar))
}

pub(crate) fn rig(view: fn(&State) -> El, setup: impl FnOnce(&mut State)) -> Option<Rig> {
    let mut rig = Rig::new((800.0, 900.0), 1.0, |state| {
        state.view = view;
        setup(state);
    })?;
    rig.settle();
    Some(rig)
}

pub(crate) fn page(content: El) -> El {
    rune::el()
        .w_full()
        .h_full()
        .fill(grey(0.6))
        .child(rune::row().absolute(200.0, 200.0).child(content))
}

#[test]
fn a_toolbar_answers_and_its_action_parts_from_it() {
    let Some(mut rig) = rig(|state| page(tools(state)), |_| {}) else {
        return;
    };
    click(&mut rig, "button", "Next");
    assert_eq!(log(&mut rig), ["next"]);
    click(&mut rig, "button", "Gone");
    assert!(log(&mut rig).is_empty(), "a disabled button answers");
    assert!(rig.stepper.runtime().find_by_role("button", "Add").is_err());
    // The switch is on, and the action comes out.
    click(&mut rig, "button", "Like");
    rig.frames(2);
    assert!(rig.moving());
    rig.settle();
    let [bar, _, wide, _] = rect(&rig, "toolbar", "Tools");
    assert!(rect(&rig, "button", "Add")[0] >= bar + wide + 7.9);
    click(&mut rig, "button", "Add");
    assert_eq!(log(&mut rig), ["add"]);
    // One stop for Tab, and the arrow keys go on, past what is disabled.
    click_at(&mut rig, 700.0, 700.0);
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("Like"));
    key(&mut rig, Key::Right);
    assert_eq!(focused(&rig).as_deref(), Some("Next"));
    key(&mut rig, Key::Enter);
    assert_eq!(log(&mut rig), ["next"]);
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("Add"));
}

#[test]
fn navigation_counts_from_the_side_reading_starts_at() {
    for backward in [false, true] {
        let Some(mut rig) = rig(
            |state| page(navigation(state)),
            |state| state.out = backward,
        ) else {
            return;
        };
        let home = rect(&rig, "tab", "Home")[0];
        let you = rect(&rig, "tab", "You")[0];
        assert_eq!(home > you, backward);
        click(&mut rig, "tab", "You");
        rig.settle();
        assert_eq!(rig.stepper.runtime_mut().state.page, 2);
        key(&mut rig, if backward { Key::Right } else { Key::Left });
        assert_eq!(rig.stepper.runtime_mut().state.page, 1);
        assert_eq!(focused(&rig).as_deref(), Some("Search"));
        // The marker lies under the one that is chosen, and nowhere else.
        rig.settle();
        let picture = rig.picture();
        let corner = |name: &str| {
            let [x, y, _, h] = rect(&rig, "tab", name);
            picture.at(x + 10.0, y + h * 0.5)
        };
        assert_ne!(corner("Search"), corner("You"));
        assert_ne!(corner("Search"), corner("Home"));
    }
}

#[test]
fn a_choice_counts_from_the_side_reading_starts_at() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("spans");
        let spans = Segments::new(&scheme, "span", "Span", state.page)
            .item("Day")
            .item("Week")
            .item("Month")
            .right_to_left(state.out)
            .on_choose(&mut group, |state: &mut State, page, _| state.page = page);
        page(group.el(rune::row().child(spans)))
    };
    for backward in [false, true] {
        let Some(mut rig) = rig(view, |state| state.out = backward) else {
            return;
        };
        let day = rect(&rig, "radio", "Day")[0];
        assert_eq!(day > rect(&rig, "radio", "Month")[0], backward);
        for (name, page) in [("Month", 2), ("Day", 0)] {
            click(&mut rig, "radio", name);
            rig.settle();
            assert_eq!(rig.stepper.runtime_mut().state.page, page);
        }
    }
}

/// A bar and connected buttons, in a part of the page that runs from right to left or told to.
fn in_a_corner(state: &State, told: bool) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("corner");
    let mut bar = NavigationBar::new(&scheme, "bar", "Places", state.page)
        .item(&SIGN, &SIGN, "Home")
        .item(&SIGN, &SIGN, "Search")
        .item(&SIGN, &SIGN, "You");
    let mut spans = Segments::new(&scheme, "span", "Span", state.page)
        .item("Day")
        .item("Week")
        .item("Whole month");
    if told {
        (bar, spans) = (bar.right_to_left(true), spans.right_to_left(true));
    }
    let bar = bar.on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    let spans = spans.on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    let direction = if told { Direction::Ltr } else { Direction::Rtl };
    let both = [bar, spans].map(|el| rune::row().shrink().dir(direction).child(el));
    page(group.el(rune::col().gap(20.0).items_start().children(both)))
}

/// Nobody has to tell a component in which direction its window is read. It learns that where it is
/// laid out, so it is right from the first frame on and in every one of the marker's way.
#[test]
fn a_choice_sees_the_direction_it_is_laid_out_in() {
    let (Some(mut told), Some(mut sees)) = (
        rig(|state| in_a_corner(state, true), |_| ()),
        rig(|state| in_a_corner(state, false), |_| ()),
    ) else {
        return;
    };
    assert!(told.picture() == sees.picture(), "at rest");
    let day = rect(&sees, "radio", "Day")[0];
    assert!(day > rect(&sees, "radio", "Whole month")[0]);
    for (role, name) in [("tab", "You"), ("radio", "Day"), ("radio", "Whole month")] {
        for rig in [&mut told, &mut sees] {
            click(rig, role, name);
        }
        for frame in 0..30 {
            told.frames(1);
            sees.frames(1);
            assert!(told.picture() == sees.picture(), "{name}, frame {frame}");
        }
        assert_eq!(
            sees.stepper.runtime_mut().state.page,
            usize::from(name != "Day") * 2
        );
    }
    // The next one lies to the left, for the keys as well.
    click(&mut sees, "radio", "Day");
    key(&mut sees, Key::Left);
    assert_eq!(sees.stepper.runtime_mut().state.page, 1);
}

#[test]
fn a_slider_follows_the_hand_and_the_keys() {
    let Some(mut rig) = rig(|state| page(controls(state)), |state| state.page = 5) else {
        return;
    };
    let [x, y, w, h] = rect(&rig, "slider", "Volume");
    assert!((w - 204.0).abs() < 0.1 && h >= TARGET, "{w} x {h}");
    let middle = y + h * 0.5;
    // Its middle goes from 2 to 202, so that 20 points are one step.
    let at = |value: f32| x + 2.0 + value * 20.0;
    let value = |rig: &mut Rig| {
        rig.frames(2);
        rig.stepper.runtime_mut().state.page
    };
    // Taken a little beside its middle, it does not jump, and keeps that distance.
    rig.stepper
        .runtime_mut()
        .pointer_move(at(5.0) + 7.0, middle);
    rig.stepper
        .runtime_mut()
        .pointer_down(at(5.0) + 7.0, middle);
    assert_eq!(value(&mut rig), 5);
    rig.stepper
        .runtime_mut()
        .pointer_move(at(8.0) + 12.0, middle);
    assert_eq!(value(&mut rig), 8, "the distance is kept");
    assert!(log(&mut rig).is_empty(), "it is still held");
    rig.stepper.runtime_mut().pointer_up(at(8.0) + 12.0, middle);
    assert_eq!(log(&mut rig), ["8"]);
    // A press beside it brings it there.
    click_at(&mut rig, at(2.0), middle);
    assert_eq!(log(&mut rig), ["2"]);
    // Escape takes a drag back.
    rig.stepper.runtime_mut().pointer_down(at(6.0), middle);
    assert_eq!(value(&mut rig), 6);
    key(&mut rig, Key::Escape);
    assert_eq!(value(&mut rig), 2);
    rig.stepper.runtime_mut().pointer_up(at(6.0), middle);
    rig.frames(2);
    for (pressed, wanted) in [
        (Key::Right, 3),
        (Key::Up, 4),
        (Key::Left, 3),
        (Key::End, 10),
        (Key::Right, 10),
        (Key::Home, 0),
    ] {
        key(&mut rig, pressed.clone());
        assert_eq!(value(&mut rig), wanted, "{pressed:?}");
    }
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("Grid"));
    key(&mut rig, Key::Text(" ".to_owned()));
    assert!(rig.stepper.runtime_mut().state.out, "the switch is on");
}

#[test]
fn a_slider_begins_at_the_right_where_reading_does() {
    let view = |state: &State| page(rune::row().dir(Direction::Rtl).child(controls(state)));
    let Some(mut rig) = rig(view, |state| state.page = 2) else {
        return;
    };
    let [x, y, w, h] = rect(&rig, "slider", "Volume");
    // Drawn: the strong part of the track is at the right.
    let picture = rig.picture();
    // Beside the line on which the ticks are.
    let level = |share: f32| picture.level(x + w * share, y + h * 0.5 - 5.0);
    assert!(
        level(0.9) + 40.0 < level(0.5),
        "{} {}",
        level(0.9),
        level(0.5)
    );
    click_at(&mut rig, x + w * 0.2, y + h * 0.5);
    rig.frames(2);
    assert_eq!(rig.stepper.runtime_mut().state.page, 8);
    key(&mut rig, Key::Left);
    assert_eq!(rig.stepper.runtime_mut().state.page, 9);
}

#[test]
fn a_menu_takes_the_keys_and_gives_them_back() {
    let Some(mut rig) = rig(|state| page(more(state)), |_| {}) else {
        return;
    };
    assert!(rig.stepper.runtime().find_by_role("menu", "").is_err());
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("More"));
    key(&mut rig, Key::Enter);
    rig.settle();
    assert_eq!(focused(&rig).as_deref(), Some("Rename"));
    // Past the line that is disabled.
    key(&mut rig, Key::Down);
    assert_eq!(focused(&rig).as_deref(), Some("Delete"));
    key(&mut rig, Key::Enter);
    assert_eq!(log(&mut rig), ["line 2"]);
    rig.settle();
    assert_eq!(focused(&rig).as_deref(), Some("More"));
    key(&mut rig, Key::Enter);
    rig.settle();
    key(&mut rig, Key::Escape);
    assert_eq!(log(&mut rig), ["away"]);
    rig.settle();
    assert_eq!(focused(&rig).as_deref(), Some("More"));
    // A press beside it closes it as well, and one on a disabled line does nothing.
    click(&mut rig, "button", "More");
    rig.settle();
    click(&mut rig, "menuitem", "Move");
    assert_eq!(log(&mut rig), [""; 0]);
    click_at(&mut rig, 700.0, 700.0);
    assert_eq!(log(&mut rig), ["away"]);
    rig.settle();
    assert!(!rig.stepper.runtime_mut().state.out);
}

#[test]
fn the_actions_of_a_floating_button_come_and_go() {
    let Some(mut rig) = rig(|state| page(create(state)), |_| {}) else {
        return;
    };
    assert!(
        rig.stepper
            .runtime()
            .find_by_role("menuitem", "Text")
            .is_err()
    );
    click(&mut rig, "button", "Create");
    rig.settle();
    click(&mut rig, "menuitem", "Text");
    assert_eq!(log(&mut rig), ["item 0"]);
    let [_, first, _, high] = rect(&rig, "menuitem", "Text");
    let [_, second, ..] = rect(&rig, "menuitem", "Drawing");
    assert!((second - first - high - 8.0).abs() < 0.1);
    key(&mut rig, Key::Escape);
    assert!(!rig.stepper.runtime_mut().state.out);
    rig.settle();
    assert!(
        rig.stepper
            .runtime()
            .find_by_role("menuitem", "Text")
            .is_err()
    );
}

/// Material's own menu is out within about a quarter of a second (see `FabMenu`).
#[test]
fn the_actions_of_a_floating_button_do_not_keep_one_waiting() {
    let Some(mut rig) = rig(|state| page(create(state)), |_| {}) else {
        return;
    };
    let before = rig.picture();
    click(&mut rig, "button", "Create");
    rig.stepper.runtime_mut().pointer_move(700.0, 700.0);
    rig.frames(20);
    let soon = rig.picture();
    rig.settle();
    let end = rig.picture();
    let mut worst = 0;
    for name in ["Text", "Drawing"] {
        let [x, y, w, h] = rect(&rig, "menuitem", name);
        let points = (1_u8..8).map(|step| x + w * f32::from(step) / 8.0);
        for x in points {
            let at = |picture: &Picture| picture.at(x, y + h * 0.25);
            let far = |a: [u8; 3], b: [u8; 3]| {
                a.iter()
                    .zip(b)
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap_or(0)
            };
            assert!(far(at(&before), at(&end)) > 4, "{name} is not there");
            worst = worst.max(far(at(&soon), at(&end)));
        }
    }
    assert!(
        worst <= 6,
        "a third of a second later it is still {worst} off"
    );
}

#[test]
fn a_message_is_heard_answered_and_gone() {
    let Some(mut rig) = rig(|state| page(message(state)), |state| state.out = true) else {
        return;
    };
    let mut all = rig.stepper.runtime().elements().into_iter();
    let status = all.find(|el| el.role == "status").unwrap();
    let [_, _, _, high] = status.rect;
    assert!((high - 48.0).abs() < 0.1, "{high}");
    click(&mut rig, "button", "Undo");
    assert_eq!(log(&mut rig), ["undo"]);
    click(&mut rig, "button", "Dismiss");
    rig.settle();
    assert!(
        rig.stepper
            .runtime()
            .find_by_role("button", "Undo")
            .is_err()
    );
}

/// The least contrast between what is drawn at a point and around it.
pub(crate) fn stands_out(picture: &Picture, at: [f32; 2], around: &[[f32; 2]]) -> f32 {
    let own = picture.colour(at[0], at[1]);
    around
        .iter()
        .map(|[x, y]| contrast(own, picture.colour(at[0] + x, at[1] + y)))
        .fold(f32::MAX, f32::min)
}

#[test]
fn what_lies_on_glass_can_be_seen_over_white_and_over_black() {
    let white = |state: &State| page(controls(state)).fill(Color::WHITE);
    let black = |state: &State| page(controls(state)).fill(Color::BLACK);
    let views: [fn(&State) -> El; 2] = [white, black];
    for view in views {
        for round in [0, 1] {
            for strength in [0.0, 0.5, 1.0] {
                for increased_contrast in [false, true] {
                    let env = Env {
                        strength,
                        increased_contrast,
                        ..Env::default()
                    };
                    let Some(mut rig) = rig(view, |state| {
                        state.env = Some(env);
                        state.round = round;
                        state.page = 5;
                    }) else {
                        return;
                    };
                    let [x, y, w, h] = rect(&rig, "slider", "Volume");
                    let (middle, line) = (x + w * 0.5, y + h * 0.5);
                    let picture = rig.picture();
                    let handle = stands_out(&picture, [middle, line], &[[-5.0, 0.0], [5.0, 0.0]]);
                    let track =
                        stands_out(&picture, [x + 40.0, line], &[[0.0, -14.0], [0.0, 14.0]]);
                    let [x, y, w, h] = rect(&rig, "switch", "Grid");
                    let outline =
                        stands_out(&picture, [x + w * 0.5, y + h * 0.5 - 15.0], &[[0.0, -5.0]]);
                    for (name, seen) in [("handle", handle), ("track", track), ("outline", outline)]
                    {
                        assert!(
                            seen >= 3.0,
                            "{name}: {seen} at {strength}, theme {round}, {increased_contrast}"
                        );
                    }
                }
            }
        }
    }
}

/// Steps from what is drawn now to rest. Where both pictures are the same, the ones in between have
/// to be so too: what fades keeps to its place, and what travels is seen on its way. A single pixel
/// proves nothing: the rim of a dark button can have the colour of the light one that it becomes.
fn fades(rig: &mut Rig, change: impl FnOnce(&mut State) + 'static, name: &str) {
    let before = rig.picture();
    rig.stepper.update(|state, _| change(state));
    let mut film = vec![];
    for _ in 0..12 {
        rig.frames(1);
        film.push(rig.picture());
    }
    rig.settle();
    let after = rig.picture();
    assert!(before != after, "{name}: nothing happens");
    let same = |x: usize, y: usize| {
        let mut around = (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)));
        around.all(|(x, y)| near(before.pixel(x, y), after.pixel(x, y), 2))
    };
    for (frame, picture) in film.iter().enumerate() {
        // Where `page` puts it.
        for y in 180..520 {
            for x in 180..600 {
                let (a, now) = (before.pixel(x, y), picture.pixel(x, y));
                assert!(
                    near(now, a, 30) || !same(x, y),
                    "{name}: {a:?} was {now:?} at {x}, {y} in frame {frame}"
                );
            }
        }
    }
}

/// Rune moves what stands on the glass, and knows only what the system wants.
#[test]
fn a_switch_glides_unless_the_app_asks_for_less_motion() {
    for reduced_motion in [false, true] {
        let Some(mut rig) = rig(
            |state| page(controls(state)),
            |state| {
                state.env = Some(Env {
                    reduced_motion,
                    ..Env::default()
                });
            },
        ) else {
            return;
        };
        let [x, y, _, h] = rect(&rig, "switch", "Grid");
        click(&mut rig, "switch", "Grid");
        rig.stepper.runtime_mut().pointer_move(700.0, 700.0);
        rig.frames(2);
        // Where the handle was there is track already, or it is still on its way. Colours fade.
        let picture = rig.picture();
        let [handle, track] = [12.0, 4.0].map(|along| picture.at(x + along, y + h * 0.5));
        let gone = near(handle, track, 3);
        assert_eq!(gone, reduced_motion);
    }
}

#[test]
fn nothing_travels_where_motion_is_reduced() {
    let spans = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("spans");
        let spans = Segments::new(&scheme, "span", "Span", state.page)
            .item("Day")
            .item("Week")
            .on_choose(&mut group, |state: &mut State, page, _| state.page = page);
        page(group.el(rune::row().child(spans)))
    };
    let views: [(&str, View); 7] = [
        ("toolbar", |state| page(tools(state))),
        ("navigation", |state| page(navigation(state))),
        ("menu", |state| page(more(state))),
        ("actions", |state| page(create(state))),
        ("message", |state| page(message(state))),
        ("controls", |state| page(controls(state))),
        ("segments", spans),
    ];
    for (name, view) in views {
        let Some(mut rig) = rig(view, |state| {
            state.env = Some(Env {
                reduced_motion: true,
                ..Env::default()
            });
        }) else {
            return;
        };
        if name != "segments" && name != "navigation" {
            fades(&mut rig, |state| state.out = true, name);
            fades(&mut rig, |state| state.out = false, name);
        }
        if ["segments", "navigation", "controls"].contains(&name) {
            fades(&mut rig, |state| state.page = 1, name);
        }
    }
}

/// The arrow of a split button turns round as its menu opens, and with reduced motion it has turned.
#[test]
fn an_arrow_turns_unless_the_app_asks_for_less_motion() {
    for reduced_motion in [false, true] {
        let Some(mut rig) = rig(crate::controls::split, |state| {
            state.page = 2;
            state.env = Some(Env {
                reduced_motion,
                ..Env::default()
            });
        }) else {
            return;
        };
        let [x, y, w, h] = rect(&rig, "button", "More ways to send");
        click(&mut rig, "button", "More ways to send");
        let mut film = vec![];
        for _ in 0..8 {
            rig.frames(1);
            film.push(rig.picture());
        }
        rig.settle();
        let rest = rig.picture();
        // Pixels of the arrow that are not where they come to rest.
        let apart = |picture: &Picture| {
            let (mut count, (x, y)) = (0_u32, (x + w * 0.5, y + h * 0.5));
            for down in -8..=8_i16 {
                for along in -8..=8_i16 {
                    let at = (x + f32::from(along), y + f32::from(down));
                    let pair = [picture, &rest].map(|p| p.level(at.0, at.1));
                    count += u32::from((pair[0] - pair[1]).abs() > 60.0);
                }
            }
            count
        };
        // The first frames hear of the click.
        let most = film.iter().skip(2).map(apart).max().unwrap();
        assert_eq!(
            most > 0,
            !reduced_motion,
            "{:?}, {reduced_motion}",
            film.iter().map(apart).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_place_answers_the_pointer_before_it_is_pressed() {
    for round in [0, 1] {
        for increased_contrast in [false, true] {
            let Some(mut rig) = rig(
                |state| page(navigation(state)),
                |state| {
                    state.round = round;
                    state.env = Some(Env {
                        increased_contrast,
                        ..Env::default()
                    });
                },
            ) else {
                return;
            };
            let before = rig.picture();
            let spot = |rig: &Rig, name: &str| {
                let [x, y, _, h] = rect(rig, "tab", name);
                (x + 10.0, y + h * 0.5)
            };
            let (home, search) = (spot(&rig, "Home"), spot(&rig, "Search"));
            // The one that is chosen answers as well as the others.
            for over in [home, search] {
                rig.stepper.runtime_mut().pointer_move(over.0, over.1);
                rig.frames(30);
                let picture = rig.picture();
                assert_ne!(picture.at(over.0, over.1), before.at(over.0, over.1));
            }
            // The icon is a square of the ink, and is still read.
            let picture = rig.picture();
            let [x, y, w, _] = rect(&rig, "tab", "Search");
            let seen = stands_out(
                &picture,
                [x + w * 0.5, y + 18.0],
                &[[-20.0, 0.0], [20.0, 0.0]],
            );
            assert!(seen >= 4.5, "{seen}");
            // The film lets the glass through, and that is dithered.
            let [here, there] = [search.0, x + w - 10.0].map(|x| picture.at(x, search.1));
            assert!(near(here, there, 3), "{here:?} beside {there:?}");
            rig.stepper.runtime_mut().pointer_move(700.0, 700.0);
            rig.frames(30);
            assert!(rig.picture() == before, "it does not go back");
        }
    }
}

#[test]
fn a_message_is_in_strong_ink() {
    for dark in [false, true] {
        for seed in [0x0067_50a4, 0x0038_6a20, 0x00ff_e000] {
            let scheme = Seed::new(Color::srgb(seed)).scheme(dark);
            for (name, ink, least) in [
                ("words", scheme.surface, 12.0),
                ("action", scheme.inverse_primary, 5.0),
            ] {
                let seen = contrast(ink, scheme.inverse_surface);
                assert!(seen >= least, "{name}: {seen}, {seed:x}, {dark}");
            }
        }
    }
    let views: [fn(&State) -> El; 2] = [
        |state| page(message(state)).fill(Color::WHITE),
        |state| page(message(state)).fill(Color::BLACK),
    ];
    for view in views {
        for round in [0, 1] {
            let Some(mut rig) = rig(view, |state| {
                state.out = true;
                state.round = round;
            }) else {
                return;
            };
            let undo = rect(&rig, "button", "Undo");
            let picture = rig.picture();
            // The strongest pixel of the words against the glass beside them.
            let strongest = |[x, y, w, h]: [f32; 4]| {
                let ground = picture.colour(x + w * 0.5, y + 6.0);
                let mut best = 0.0_f32;
                for row in 10..38_u8 {
                    for step in 0..200_u8 {
                        let at = x + w * (f32::from(step) + 0.5) / 200.0;
                        let ink = picture.colour(at, y + h * 0.5 - 24.0 + f32::from(row));
                        best = best.max(contrast(ground, ink));
                    }
                }
                best
            };
            let words = strongest([undo[0] - 180.0, undo[1], 120.0, undo[3]]);
            let action = strongest([undo[0] + 12.0, undo[1], undo[2] - 24.0, undo[3]]);
            eprintln!("{round}: words {words}, action {action}");
            assert!(words > 7.0, "{words}");
            assert!(action > 5.0 && action < words - 1.0, "{action}");
        }
    }
}

/// A navigation bar and connected buttons, dark in an odd `round`.
fn choices(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("choices");
    let bar = NavigationBar::new(&scheme, "bar", "Places", state.page)
        .item(&SIGN, &SIGN, "Home")
        .item(&SIGN, &SIGN, "Search")
        .item(&SIGN, &SIGN, "You")
        .on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    let spans = Segments::new(&scheme, "span", "Span", state.page)
        .item("Day")
        .item("Week")
        .item("Month")
        .on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    page(group.el(rune::col().gap(20.0).items_start().child(bar).child(spans)))
}

/// Everything that can be pressed answers the pointer before that, also what is chosen already. The
/// layer covers the whole marker, leaves with the pointer, and goes on to where the marker goes.
#[test]
fn what_is_chosen_answers_the_pointer_too() {
    // Rune's own movements in ten steps, and then the glass at once.
    let rest = |rig: &mut Rig| {
        for _ in 0..10 {
            rig.stepper.step_by(0.05).unwrap();
        }
        rig.arrive();
        rig.frames(2);
    };
    for round in 0..2 {
        let Some(mut rig) = rig(choices, |state| state.round = round) else {
            return;
        };
        for (role, names) in [
            ("tab", ["Home", "Search", "You"]),
            ("radio", ["Day", "Week", "Month"]),
        ] {
            for (index, name) in names.into_iter().enumerate() {
                rig.stepper.update(move |state, _| state.page = index);
                rig.stepper.runtime_mut().pointer_move(700.0, 700.0);
                rest(&mut rig);
                let still = rig.picture();
                let [x, y, w, h] = rect(&rig, role, name);
                rig.stepper
                    .runtime_mut()
                    .pointer_move(x + w * 0.5, y + h * 0.5);
                rest(&mut rig);
                let over = rig.picture();
                // Inside the marker, beside what stands on it, at both of its ends.
                for along in [0.12, 0.88] {
                    let at = (x + w * along, y + h * 0.5);
                    let seen = contrast(still.colour(at.0, at.1), over.colour(at.0, at.1));
                    assert!(
                        (1.05..1.5).contains(&seen),
                        "{round} {name} at {along}: {seen}"
                    );
                }
                rig.stepper.runtime_mut().pointer_move(700.0, 700.0);
                rest(&mut rig);
                assert!(rig.picture() == still, "{round} {name} does not go back");
            }
        }
    }
}

/// In the dark, where Material's container is too deep to be seen on glass, a place that is chosen
/// has the colour of every other choice, and not one of its own.
#[test]
fn a_place_in_the_dark_is_marked_as_other_choices_are() {
    let Some(mut rig) = rig(choices, |state| state.round = 1) else {
        return;
    };
    let picture = rig.picture();
    let marks = [("tab", "Home"), ("radio", "Day")].map(|(role, name)| {
        let [x, y, w, h] = rect(&rig, role, name);
        picture.at(x + w * 0.12, y + h * 0.5)
    });
    assert_eq!(marks[0], marks[1]);
}

/// The ground of a piece must not be translucent under words, whatever is asked of it.
#[test]
fn a_ground_is_solid() {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let state = State::default();
    let ink = rune::Live::new(Color::BLACK);
    let ground = Ground::new(&scheme, &state.glass, scheme.glass(), &ink);
    let (fill, on) = ground.chosen(Role::Secondary);
    for color in [ground.fill(0.1), ground.quiet(), ground.line(), fill, on] {
        assert!((color.a - 1.0).abs() < 1e-6);
    }
}

/// What a badge says is said after the name of what it stands on, once, and its number alone never.
#[test]
fn a_badge_is_heard_with_the_name() {
    fn view(state: &State) -> El {
        let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
        let mut group = state.glass.group("bar");
        let button = |key: &str| IconButton::new(&scheme, key, &SIGN, "Queue");
        let bar = NavigationBar::new(&scheme, "bar", "Places", 0)
            // There is no place yet that it could be on.
            .badge(Badge::dot("Nowhere"))
            .item(&SIGN, &SIGN, "Home")
            .badge(Badge::count(3, "3 unread"))
            .item(&SIGN, &SIGN, "Search")
            .badge(Badge::count(0, "None"))
            .on_choose(&mut group, |_: &mut State, _, _| {});
        let glass = button("glass").badge(Badge::dot("New")).el(&mut group);
        let tools = Toolbar::new(&scheme, "tools", "Tools")
            .item(button("more").badge(Badge::count(120, "Many")))
            .item(button("none").badge(Badge::dot("")))
            .el(&mut group);
        group.el(rune::row().child(bar).child(glass).child(tools))
    }
    let Some(mut rig) = Rig::new((640.0, 100.0), 1.0, |s| s.view = view) else {
        return;
    };
    rig.settle();
    let runtime = rig.stepper.runtime_mut();
    let nodes = runtime.accessibility_tree().nodes;
    let said = nodes.iter().filter_map(|(_, node)| node.label());
    let mut said: Vec<_> = said.map(str::to_owned).collect();
    said.sort();
    let whole = said.join("|");
    for name in [
        "Home, 3 unread",
        "Search",
        "Queue, New",
        "Queue, Many",
        "Queue",
    ] {
        let times = said.iter().filter(|heard| *heard == name).count();
        assert_eq!(times, 1, "{name} in {whole}");
    }
    for alone in ["3", "99+", "Nowhere", "None"] {
        assert!(
            !said.iter().any(|heard| heard == alone),
            "{alone} in {whole}"
        );
    }
}
