//! Radio buttons and check boxes, on glass and on a page.

use rune::a11y::{Role, Toggled};
use rune::{Color, Cx, Direction, El, Key, KeyEvent, Mods};
use rusty_glass::components::{Checkbox, Dialog, Ground, RadioGroup};
use rusty_glass::material3::{Fill, Scheme, Seed};
use rusty_glass::{Env, Stage};

use crate::history::{Bare, FRAME};

const WINDOW: [f32; 2] = [420.0, 1200.0];
const NAMES: [&str; 4] = [
    "Title",
    "In the order in which the books were lent to somebody else",
    "Benachrichtigungseinstellungen-Benachrichtigungseinstellungen",
    "المؤلف",
];

/// Where they stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Page,
    Glass,
    Dialog,
}

#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a window that a test turns this way and that"
)]
struct App {
    glass: Stage,
    place: Place,
    dark: bool,
    backward: bool,
    out: bool,
    zoom: f32,
    count: usize,
    chosen: usize,
    on: bool,
    told: usize,
}

fn scheme(app: &App) -> Scheme {
    Seed::new(Color::srgb(0x0067_50a4)).scheme(app.dark)
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.glass.set_env(Env::of(cx, Color::BLACK));
    cx.zoom(1.0 + app.zoom);
    let scheme = scheme(app);
    let radios = NAMES.iter().take(app.count).fold(
        RadioGroup::new("by", "Sort by", app.chosen).disabled(app.out),
        |radios, name| radios.item(*name),
    );
    let radios = radios.on_choose(|app: &mut App, index, _| {
        app.chosen = index;
        app.told += 1;
    });
    let check = Checkbox::new("check", "Lent ones first", app.on)
        .disabled(app.out)
        .on_press(|app: &mut App| {
            app.on = !app.on;
            app.told += 1;
        });
    let both = |ground: &Ground<'_>| {
        let radios = radios.on(ground);
        let both = rune::col().w(200.0).max_w_full();
        both.child(radios).child(check.on(ground))
    };
    let page = Fill {
        color: scheme.surface,
        ink: scheme.on_surface,
    };
    let content = match app.place {
        Place::Page => both(&Ground::solid(&scheme, &app.glass, page)).absolute(40.0, 40.0),
        Place::Glass => {
            let mut group = app.glass.group("group");
            let piece = group.piece("card", scheme.glass()).radius(20.0);
            let content = both(&Ground::of(&scheme, &piece));
            let content = rune::row().padding(20.0).child(content);
            let card = piece.child(content).el();
            group.el(rune::row().absolute(20.0, 20.0).child(card))
        }
        Place::Dialog => Dialog::new(&scheme, &app.glass, "ask", "Sort", true)
            .child(both)
            .on_dismiss(|_: &mut App| {})
            .el(),
    };
    let direction = if app.backward {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    rune::el()
        .w_full()
        .h_full()
        .fill(scheme.surface)
        .dir(direction)
        .child(content)
}

fn window(app: App) -> Bare<App> {
    let mut rig = Bare::sized((WINDOW[0], WINDOW[1]), app, view, |app| &app.glass);
    rig.rest();
    rig
}

fn key(rig: &mut Bare<App>, key: Key) {
    let mods = Mods::default();
    rig.runtime.key(KeyEvent { key, mods });
    rig.rest();
}

fn focused(rig: &Bare<App>) -> Option<String> {
    let all = rig.runtime.elements();
    let el = all.into_iter().find(|el| el.focused);
    el.and_then(|el| el.accessible_name)
}

/// Every place, light and dark, both directions, and words of the usual size and of twice that.
fn each(mut look: impl FnMut(Bare<App>, &str)) {
    for place in [Place::Page, Place::Glass, Place::Dialog] {
        for ways in 0..8 {
            let app = App {
                place,
                dark: ways & 1 > 0,
                backward: ways & 2 > 0,
                zoom: if ways & 4 > 0 { 0.6 } else { 0.0 },
                count: 4,
                chosen: 1,
                ..App::default()
            };
            look(window(app), &format!("{place:?} {ways}"));
        }
    }
}

/// The words are a part of the target, which is never lower than a finger, and all of them can be
/// read, however long they are.
#[test]
fn the_words_of_a_choice_are_a_part_of_its_target() {
    each(|mut rig, tell| {
        let all = rig.runtime.elements();
        let targets: Vec<_> = (all.iter())
            .filter(|el| el.role == "radio" || el.role == "checkbox")
            .collect();
        assert_eq!(targets.len(), 5, "{tell}");
        let mut starts = Vec::new();
        for target in &targets {
            let name = target.accessible_name.clone().unwrap();
            let [x, y, w, h] = target.rect;
            assert!(h > 47.9 && w <= 200.5, "{tell}: {:?}", target.rect);
            let words = all.iter().find(|el| el.text.as_deref() == Some(&*name));
            let words = words.unwrap();
            let [left, top, wide, room] = words.rect;
            let [long, high] = words.text_size.unwrap();
            assert!(long <= wide + 0.5, "{tell}: {name} is {long} long");
            let top = top + (room - high) * 0.5;
            assert!(left >= x - 0.5 && left + wide <= x + w + 0.5, "{tell}");
            // Clear of the ring, which is 4 to 6 points inside.
            assert!(top >= y + 5.5 && top + high <= y + h - 5.5, "{tell}");
            starts.push(if rig.runtime.state.backward {
                x + w - left - wide
            } else {
                left - x
            });
        }
        // The words of a box stand under those of the buttons.
        assert!(
            starts.iter().all(|at| (at - 36.0).abs() < 0.6),
            "{starts:?}"
        );
        let rects: Vec<_> = targets.iter().map(|el| el.rect).collect();
        for (index, [x, y, w, h]) in rects.into_iter().enumerate() {
            let at = if rig.runtime.state.backward {
                x + w - 50.0
            } else {
                x + 50.0
            };
            let before = rig.runtime.state.told;
            rig.runtime.pointer_move(at, y + h * 0.5);
            rig.runtime.pointer_down(at, y + h * 0.5);
            rig.runtime.pointer_up(at, y + h * 0.5);
            rig.rest();
            let state = &rig.runtime.state;
            assert_eq!(state.told, before + 1, "{tell}: {index}");
            assert!(state.on || state.chosen == index, "{tell}: {index}");
        }
        assert!(rig.runtime.state.on, "{tell}");
    });
}

/// One stop for Tab, which is the one that is chosen. The arrow keys choose and go around, and Tab
/// goes on to the box, which Space turns
/// (<https://www.w3.org/WAI/ARIA/apg/patterns/radio/>, <https://www.w3.org/WAI/ARIA/apg/patterns/checkbox/>).
#[test]
fn the_keyboard_chooses() {
    let mut rig = window(App {
        count: 3,
        chosen: 1,
        ..App::default()
    });
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some(NAMES[1]));
    for (press, chosen) in [
        (Key::Down, 2),
        (Key::Down, 0),
        (Key::Up, 2),
        (Key::Left, 1),
        (Key::Right, 2),
    ] {
        key(&mut rig, press.clone());
        assert_eq!(rig.runtime.state.chosen, chosen, "{press:?}");
        assert_eq!(focused(&rig).as_deref(), Some(NAMES[chosen]), "{press:?}");
    }
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("Lent ones first"));
    key(&mut rig, Key::Text(" ".to_owned()));
    rig.let_go_of_space();
    rig.rest();
    assert!(rig.runtime.state.on);
    assert_eq!(rig.runtime.state.chosen, 2);
}

#[test]
fn a_screen_reader_hears_what_is_chosen() {
    for out in [false, true] {
        let mut rig = window(App {
            count: 3,
            chosen: 1,
            on: true,
            out,
            ..App::default()
        });
        let all = rig.runtime.elements();
        let group = all.iter().find(|el| el.role == "radiogroup").unwrap();
        assert_eq!(group.accessible_name.as_deref(), Some("Sort by"));
        let said: Vec<_> = (rig.runtime.accessibility_tree().nodes.iter())
            .filter(|(_, node)| matches!(node.role(), Role::RadioButton | Role::CheckBox))
            .map(|(_, node)| (node.role(), node.toggled(), node.is_disabled()))
            .collect();
        let (off, on, radio) = (Toggled::False, Toggled::True, Role::RadioButton);
        let wanted = [
            (radio, off),
            (radio, on),
            (radio, off),
            (Role::CheckBox, on),
        ];
        let wanted = wanted.map(|(role, on)| (role, Some(on), out));
        assert_eq!(said, wanted);
        if out {
            // What cannot be used does not answer.
            let [x, y, _, h] = all.iter().find(|el| el.role == "radio").unwrap().rect;
            rig.runtime.pointer_move(x + 10.0, y + h * 0.5);
            rig.runtime.pointer_down(x + 10.0, y + h * 0.5);
            rig.runtime.pointer_up(x + 10.0, y + h * 0.5);
            rig.rest();
            assert_eq!(rig.runtime.state.told, 0);
        }
    }
}

/// The circle around a sign is as wide as Material's, and the ring of the keyboard goes around the
/// words as well. Neither is cut off, not even at the edge of a dialog.
#[test]
fn the_ring_of_a_choice_is_whole() {
    each(|rig, tell| {
        let all = rig.runtime.elements();
        let mut seen = [0; 2];
        for target in all.iter().filter(|el| el.role == "radio") {
            let [x, y, w, h] = target.rect;
            let start = if rig.runtime.state.backward {
                x + w - 30.0
            } else {
                x - 10.0
            };
            let circle = [start, y + h * 0.5 - 20.0, 40.0, 40.0];
            let ring = [x - 10.0, y + 4.0, w + 20.0, h - 8.0];
            for (count, wanted) in seen.iter_mut().zip([circle, ring]) {
                let near =
                    |rect: [f32; 4]| rect.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.6);
                let found = all.iter().find(|el| near(el.rect));
                let found = found.unwrap_or_else(|| panic!("{tell}: {wanted:?}"));
                assert!(
                    near(found.visible),
                    "{tell}: {wanted:?}, {:?}",
                    found.visible
                );
                *count += 1;
            }
        }
        assert_eq!(seen, [4, 4], "{tell}");
    });
}

/// No choice, none that is chosen, and more than there are.
#[test]
fn odd_numbers_of_choices_are_no_trouble() {
    for count in [0, 1, 4] {
        for chosen in [0, 3, usize::MAX] {
            let mut rig = window(App {
                count,
                chosen,
                ..App::default()
            });
            for press in [Key::Tab, Key::Down, Key::Up, Key::Down] {
                key(&mut rig, press);
                rig.frame(FRAME);
            }
            let state = &rig.runtime.state;
            assert!(state.chosen < count.max(1) || state.told == 0, "{state:?}");
        }
    }
}
