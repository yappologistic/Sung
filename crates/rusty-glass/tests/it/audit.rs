//! What an app may do to a component that nobody thought of. Most of it runs without a graphics card.

use rune::{Color, Cx, El, ElementInfo, Icon, Key, TextEdit};
use rusty_glass::Stage;
use rusty_glass::components::{
    Button, FabMenu, IconButton, Menu, MenuItem, NavigationBar, SearchBar, Segments, Size, Slider,
    Snackbar, Toolbar,
};
use rusty_glass::material3::{Scheme, Seed};

use crate::history::{Bare, FRAME, SIZE};
use crate::rig::grey;

pub(crate) static SIGN: Icon = Icon {
    name: "sign",
    view: 24.0,
    body: r#"<path d="M5 5h14v14H5z"/>"#,
};

pub(crate) fn scheme(dark: bool) -> Scheme {
    Seed::new(Color::srgb(0x0067_50a4)).scheme(dark)
}

pub(crate) fn focused<S>(rig: &Bare<S>) -> Option<String> {
    let mut all = rig.runtime.elements().into_iter();
    all.find(|el| el.focused).and_then(|el| el.accessible_name)
}

pub(crate) fn rect<S>(rig: &Bare<S>, role: &str, name: &str) -> [f32; 4] {
    rig.runtime
        .find_by_role(role, name)
        .unwrap_or_else(|_| panic!("no {role} {name}"))
        .rect
}

/// Red, green and blue at a point of a picture.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a point in a small window"
)]
pub(crate) fn at(pixels: &[u8], x: f32, y: f32) -> [u8; 3] {
    let at = (y as usize * SIZE.0 as usize + x as usize) * 4;
    [pixels[at + 2], pixels[at + 1], pixels[at]]
}

/// Whether two pictures are the same left of the middle, and right of it.
fn halves(a: &[u8], b: &[u8]) -> [bool; 2] {
    let same = |from: usize, to: usize| {
        let [a, b] = [a, b].map(|all| all.as_chunks::<{ 360 * 4 }>().0);
        let part = from * 4..to * 4;
        a.iter()
            .zip(b)
            .all(|(a, b)| a[part.clone()] == b[part.clone()])
    };
    [same(0, 180), same(180, 360)]
}

#[derive(Default)]
struct Twins {
    stage: Stage,
    page: usize,
    open: usize,
}

/// Two groups that are the same but for their own keys: a toolbar, a button of glass, three choices
/// and a menu each. `page` is the choice of the first, and the second stays at its last one.
fn twins(state: &Twins, _: &mut Cx<Twins>) -> El {
    let scheme = scheme(false);
    let mut page = rune::el().w_full().h_full().fill(grey(0.6));
    for (index, name) in ["left", "right"].into_iter().enumerate() {
        let chosen = [state.page, 2][index];
        let mut group = state.stage.group(name);
        let button = |key: &str| {
            IconButton::new(&scheme, key, &SIGN, format!("{key} {name}"))
                .on_press(|_: &mut Twins| {})
        };
        let bar = Toolbar::new(&scheme, "bar", "Bar").item(button("tool"));
        let bar = bar.el(&mut group);
        let glass = button("glass").el(&mut group);
        let spans = Segments::new(&scheme, "span", "Span", chosen)
            .item(format!("a {name}"))
            .item(format!("b {name}"))
            .item(format!("c {name}"))
            .item_width(50.0)
            .on_choose(&mut group, |state: &mut Twins, page, _| state.page = page);
        let more = button("more").on_press(move |state: &mut Twins| state.open = index + 1);
        let menu = Menu::new(&scheme, "menu", more, state.open == index + 1)
            .width(140.0)
            .item(MenuItem::new(format!("line {name}")))
            .on_dismiss(|state: &mut Twins| state.open = 0)
            .el(&mut group);
        let row = rune::row().gap(16.0).child(bar).child(glass);
        let column = rune::col().gap(8.0).child(row).child(spans).child(menu);
        let left = [10.0, 190.0][index];
        page = page.child(rune::row().absolute(left, 8.0).child(group.el(column)));
    }
    page
}

/// A key tells a piece from the others in its group, and need not be the only one in the window.
#[test]
fn groups_may_use_the_same_keys() {
    let mut rig = Bare::new(Twins::default(), twins, |state| &state.stage);
    rig.rest();
    let rest = rig.paint(0.0, true);
    // The markers stand where each of them says.
    let marker = |name: &str| {
        let [x, y, w, h] = rect(&rig, "radio", name);
        at(&rest, x + w * 0.5, y + h * 0.5 - 14.0)
    };
    assert_eq!(marker("a left"), marker("c right"));
    assert_ne!(marker("a left"), marker("c left"));
    // The keyboard and the pointer show in one of the two.
    for side in 0..2 {
        for name in ["tool", "glass", "choice", "more"] {
            rig.key(Key::Tab);
            rig.rest();
            let same = halves(&rest, &rig.paint(0.0, true));
            assert_eq!(same, [side == 1, side == 0], "the ring of {name}");
        }
    }
    let [_, y, _, h] = rect(&rig, "radio", "b left");
    rig.runtime.pointer_move(350.0, 230.0);
    rig.runtime.pointer_down(350.0, 230.0);
    rig.runtime.pointer_up(350.0, 230.0);
    rig.rest();
    let still = rig.paint(0.0, true);
    for (name, same) in [("b left", [false, true]), ("b right", [true, false])] {
        let [x, _, w, _] = rect(&rig, "radio", name);
        rig.runtime.pointer_move(x + w * 0.5, y + h * 0.5);
        rig.rest();
        let picture = rig.paint(0.0, true);
        assert_eq!(halves(&still, &picture), same, "the pointer on {name}");
    }
}

#[test]
fn a_menu_gives_the_keyboard_back_to_its_own_button() {
    let mut rig = Bare::new(Twins::default(), twins, |state| &state.stage);
    rig.rest();
    for _ in 0..8 {
        rig.key(Key::Tab);
        rig.frame(FRAME);
    }
    assert_eq!(focused(&rig).as_deref(), Some("more right"));
    rig.key(Key::Enter);
    rig.rest();
    assert_eq!(focused(&rig).as_deref(), Some("line right"));
    rig.key(Key::Escape);
    rig.rest();
    assert_eq!(focused(&rig).as_deref(), Some("more right"));
}

#[derive(Default)]
struct Speed {
    stage: Stage,
    open: bool,
    chosen: Vec<usize>,
}

/// A floating button with two actions, and another button after it.
fn speed(state: &Speed, _: &mut Cx<Speed>) -> El {
    let scheme = scheme(false);
    let mut group = state.stage.group("speed");
    let menu = FabMenu::new(&scheme, "create", &SIGN, "Create", state.open)
        .item(&SIGN, "Text")
        .item(&SIGN, "Drawing")
        .on_toggle(|state: &mut Speed| state.open = !state.open)
        .on_choose(|state: &mut Speed, index, _| {
            state.chosen.push(index);
            state.open = false;
        })
        .el(&mut group);
    let other = Button::new(&scheme, "other", "Other").on_press(|_: &mut Speed| {});
    let other = other.el(&mut group);
    rune::row().child(group.el(rune::row().child(menu).child(other)))
}

/// Whatever closes the menu, the keyboard is on something that is there, and one that was taken
/// elsewhere in the meantime stays there. Closed, the menu is not there for a screen reader.
#[test]
fn the_actions_of_a_floating_button_take_the_keyboard_and_give_it_back() {
    let told = |rig: &Bare<Speed>| rig.runtime.find_by_role("menu", "Create").is_ok();
    let ways: [(&[Key], &str); 5] = [
        (&[Key::Escape], "Create"),
        (&[Key::Enter], "Create"),
        (&[Key::Down, Key::Enter], "Create"),
        (&[Key::Tab, Key::Enter], "Create"),
        (&[Key::Tab, Key::Tab], "Other"),
    ];
    for (keys, end) in ways {
        let mut rig = Bare::new(Speed::default(), speed, |state| &state.stage);
        rig.rest();
        assert!(!told(&rig), "a closed menu is told");
        rig.key(Key::Tab);
        rig.key(Key::Enter);
        rig.rest();
        assert!(told(&rig));
        assert_eq!(focused(&rig).as_deref(), Some("Text"));
        for key in keys {
            rig.key(key.clone());
            rig.rest();
        }
        rig.runtime.update(|state, _| state.open = false);
        rig.rest();
        assert_eq!(focused(&rig).as_deref(), Some(end), "after {keys:?}");
        assert!(!told(&rig));
    }
    // A press with the pointer opens it without the keyboard.
    let mut rig = Bare::new(Speed::default(), speed, |state| &state.stage);
    rig.rest();
    let [x, y, w, h] = rect(&rig, "button", "Create");
    rig.runtime.pointer_move(x + w * 0.5, y + h * 0.5);
    rig.runtime.pointer_down(x + w * 0.5, y + h * 0.5);
    rig.runtime.pointer_up(x + w * 0.5, y + h * 0.5);
    rig.rest();
    assert!(told(&rig));
    assert_ne!(focused(&rig).as_deref(), Some("Text"));
}

#[derive(Default)]
struct Dial {
    stage: Stage,
    value: f32,
    range: [f32; 2],
    step: Option<f32>,
    width: f32,
    heard: Vec<f32>,
}

impl Dial {
    fn new(value: f32, range: [f32; 2], step: Option<f32>) -> Self {
        Self {
            stage: Stage::default(),
            value,
            range,
            step,
            width: 100.0,
            heard: Vec::new(),
        }
    }
}

fn dial(state: &Dial, _: &mut Cx<Dial>) -> El {
    let scheme = scheme(false);
    let mut group = state.stage.group("dial");
    let mut slider = Slider::new("level", "Level", state.value)
        .range(state.range[0], state.range[1])
        .width(state.width)
        .on_change(|state: &mut Dial, value, _| {
            state.value = value;
            state.heard.push(value);
        });
    if let Some(step) = state.step {
        slider = slider.step(step);
    }
    let bar = Toolbar::new(&scheme, "bar", "Bar")
        .child(|ground| slider.on(ground))
        .el(&mut group);
    rune::row()
        .w_full()
        .fill(grey(0.6))
        .child(group.el(rune::row().child(bar)))
}

/// Each key once, the pointer at both ends, and what the slider made of it.
fn turned(state: Dial) -> Vec<f32> {
    let mut rig = Bare::new(state, dial, |state| &state.stage);
    rig.rest();
    rig.key(Key::Tab);
    rig.frame(FRAME);
    for key in [
        Key::Right,
        Key::Left,
        Key::Left,
        Key::End,
        Key::Home,
        Key::PageUp,
    ] {
        rig.key(key);
        rig.frame(FRAME);
    }
    let [x, y, w, h] = rect(&rig, "slider", "Level");
    for share in [0.0, 0.5, 1.0] {
        rig.runtime.pointer_move(x + w * share, y + h * 0.5);
        rig.runtime.pointer_down(x + w * share, y + h * 0.5);
        rig.frame(FRAME);
        rig.runtime.pointer_up(x + w * share, y + h * 0.5);
        rig.frame(FRAME);
    }
    for el in rig.runtime.elements() {
        assert!(el.rect.iter().all(|v| v.is_finite()), "{el:?}");
    }
    rig.runtime.state.heard.clone()
}

#[test]
fn a_slider_makes_a_number_of_any_range() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        2.0,
        -3.0,
        f32::MAX,
    ];
    for low in odd {
        for high in odd {
            for step in [
                None,
                Some(f32::NAN),
                Some(0.25),
                Some(f32::INFINITY),
                Some(-1.0),
            ] {
                let heard = turned(Dial::new(0.5, [low, high], step));
                let sound = heard.iter().all(|v| v.is_finite());
                assert!(sound, "{heard:?} of {low}..{high} by {step:?}");
                if low < high && low.is_finite() && high.is_finite() {
                    assert!(heard.iter().all(|v| (low..=high).contains(v)));
                }
            }
        }
    }
}

/// The arrow keys go on from where the handle is drawn, and not from a value beyond the end.
#[test]
fn the_keyboard_moves_a_slider_whose_value_lies_beyond_its_end() {
    for (value, key, wanted) in [
        (7.0, Key::Left, 0.99),
        (-7.0, Key::Right, 0.01),
        (f32::NAN, Key::Right, 0.01),
        (f32::INFINITY, Key::Left, 0.99),
    ] {
        let mut rig = Bare::new(Dial::new(value, [0.0, 1.0], None), dial, |s| &s.stage);
        rig.rest();
        rig.key(Key::Tab);
        rig.frame(FRAME);
        rig.key(key);
        rig.frame(FRAME);
        let new = rig.runtime.state.value;
        assert!((new - wanted).abs() < 1e-5, "{new} from {value}");
    }
}

/// Steps that do not go into the range evenly end at the last one, whichever way there.
#[test]
fn a_slider_stands_on_its_steps_alone() {
    for (range, step) in [
        ([0.0, 1.0], 0.6),
        ([0.0, 1.0], 0.7),
        ([0.0, 5.0], 3.0),
        ([1.0, 2.0], 5.0),
        ([0.0, 0.3], 0.1),
        ([-1.0, 1.0], 0.1),
    ] {
        for value in turned(Dial::new(range[0], range, Some(step))) {
            let steps = (value - range[0]) / step;
            assert!(
                (steps - steps.round()).abs() < 1e-4,
                "{value} of {range:?} by {step}"
            );
        }
    }
    let last = turned(Dial::new(0.0, [0.0, 0.3], Some(0.1)));
    assert!(last.iter().any(|v| (v - 0.3).abs() < 1e-6), "{last:?}");
}

#[test]
fn a_length_that_is_no_number_is_none() {
    for width in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 0.0] {
        let mut state = Dial::new(0.5, [0.0, 1.0], None);
        state.width = width;
        turned(state);
        let mut state = Dial::new(0.5, [0.0, 1.0], None);
        state.width = width;
        let mut rig = Bare::new(state, sized, |state| &state.stage);
        rig.rest();
        let elements = rig.runtime.elements();
        let sound = |el: &ElementInfo| el.rect.iter().all(|v| v.is_finite());
        let bad = elements.iter().find(|el| !sound(el));
        assert!(bad.is_none(), "{width}: {bad:?}");
        for name in ["a", "b", "c", "d", "e", "g"] {
            let there = elements
                .iter()
                .any(|el| el.accessible_name.as_deref() == Some(name));
            assert!(there, "{name} at {width}");
        }
    }
}

/// One of each component that takes a length, as wide as the app says.
fn sized(state: &Dial, _: &mut Cx<Dial>) -> El {
    let (scheme, width) = (scheme(false), state.width);
    let mut group = state.stage.group("sized");
    let spans = Segments::new(&scheme, "span", "Span", 0)
        .item("a")
        .item("b")
        .item_width(width)
        .on_choose(&mut group, |_: &mut Dial, _, _| {});
    let tabs = NavigationBar::new(&scheme, "tabs", "Tabs", 0)
        .item(&SIGN, &SIGN, "c")
        .item(&SIGN, &SIGN, "d")
        .item_width(width)
        .on_choose(&mut group, |_: &mut Dial, _, _| {});
    let more = IconButton::new(&scheme, "more", &SIGN, "More").on_press(|_: &mut Dial| {});
    let menu = Menu::new(&scheme, "menu", more, true)
        .width(width)
        .max_height(width)
        .item(MenuItem::new("e"))
        .item(MenuItem::new("h"))
        .el(&mut group);
    let empty = TextEdit::default();
    let search = SearchBar::new(&scheme, "search", "g", &empty)
        .width(width)
        .el(&mut group);
    let bar = Snackbar::new(&scheme, "snack", "Words", true)
        .width(width)
        .el(&mut group);
    let glass = group
        .piece("plain", scheme.glass())
        .size(width, width)
        .radius(width)
        .child(rune::text("f"))
        .el();
    let column = rune::col().child(spans).child(tabs).child(menu).child(bar);
    group.el(column.child(search).child(glass))
}

/// Names that are too long for their place, three to a bar.
fn wordy(state: &Dial, _: &mut Cx<Dial>) -> El {
    let scheme = scheme(false);
    let mut group = state.stage.group("wordy");
    let name = |index: usize| format!("{index} Bezirksschornsteinfegermeister");
    let mut spans = Segments::new(&scheme, "span", "Span", 0).icon_item(&SIGN, name(0));
    let mut tabs = NavigationBar::new(&scheme, "tabs", "Tabs", 0);
    for index in 1..4 {
        spans = spans.item(name(index));
        tabs = tabs.item(&SIGN, &SIGN, name(index));
    }
    let spans = spans.on_choose(&mut group, |_: &mut Dial, _, _| {});
    let tabs = tabs.on_choose(&mut group, |_: &mut Dial, _, _| {});
    group.el(rune::col().child(spans).child(tabs))
}

#[test]
fn a_long_name_stays_in_its_place() {
    let mut rig = Bare::new(Dial::default(), wordy, |state| &state.stage);
    rig.rest();
    let elements = rig.runtime.elements();
    let places: Vec<_> = (elements.iter())
        .filter(|el| ["radio", "tab"].contains(&el.role))
        .collect();
    // Every name, and that of the choice in force once more on its marker.
    let words = elements.iter().filter(|el| el.visible[2] > 0.0);
    let words: Vec<_> = words.filter(|el| el.text.is_some()).collect();
    assert_eq!((places.len(), words.len()), (7, 9));
    for word in words {
        let [x, _, w, _] = word.rect;
        let within =
            |place: &&&ElementInfo| x >= place.rect[0] && x + w <= place.rect[0] + place.rect[2];
        assert!(
            w > 10.0 && places.iter().any(|place| within(&place)),
            "{:?} {:?}",
            word.text,
            word.rect
        );
    }
}

/// One small button of glass with its room.
fn small(state: &Twins, _: &mut Cx<Twins>) -> El {
    let scheme = scheme(false);
    let mut group = state.stage.group("small");
    let button = IconButton::new(&scheme, "tiny", &SIGN, "tiny")
        .size(Size::ExtraSmall)
        .on_press(|state: &mut Twins| state.open += 1)
        .el(&mut group);
    rune::el()
        .w_full()
        .h_full()
        .fill(grey(0.6))
        .child(rune::row().absolute(40.0, 40.0).child(group.el(button)))
}

/// The pointer comes over the room around a small button first. From there on to the glass nothing
/// may go dark, and a press that begins in the room is one of the button.
#[test]
fn the_room_around_a_button_is_a_part_of_it() {
    let mut rig = Bare::new(Twins::default(), small, |state| &state.stage);
    rig.rest();
    let gone = rig.paint(0.0, true);
    let [x, y, w, h] = rect(&rig, "button", "tiny");
    let (left, middle, line) = (x - 5.0, x + w * 0.5, y + h * 0.5);
    let mut seen = vec![];
    for path in [
        vec![middle],
        vec![left],
        vec![left, middle],
        vec![middle, left],
    ] {
        rig.runtime.pointer_leave();
        rig.rest();
        for x in path {
            rig.runtime.pointer_move(x, line);
            rig.frame(FRAME);
        }
        rig.rest();
        seen.push(rig.paint(0.0, true));
    }
    assert!(seen[0] != gone, "nothing shows the pointer");
    for (index, one) in seen.iter().enumerate() {
        assert!(*one == seen[0], "way {index} looks different");
    }
    let mut held = vec![];
    for x in [middle, left] {
        rig.runtime.pointer_move(x, line);
        rig.runtime.pointer_down(x, line);
        rig.rest();
        held.push(rig.paint(0.0, true));
        rig.runtime.pointer_up(x, line);
        rig.rest();
    }
    assert!(
        held[0] != seen[0] && held[1] != seen[0],
        "nothing shows the press"
    );
    assert_eq!(rig.runtime.state.open, 2);
}

const HOLE: [f32; 4] = [30.0, 50.0, 220.0, 120.0];

/// A tall list of glass, 40 points up. It is seen through a hole, or as it is where `open` is 1.
fn cut(state: &Twins, _: &mut Cx<Twins>) -> El {
    let scheme = scheme(false);
    let mut group = state.stage.group("cut");
    let mut list = rune::col().gap(12.0);
    for index in 0..5 {
        let name = format!("tool {index}");
        let button = Button::new(&scheme, &name, &*name).on_press(|_: &mut Twins| {});
        list = list.child(button.el(&mut group));
    }
    let list = group.el(list);
    let [x, y, w, h] = HOLE;
    let mut hole = rune::el().absolute(x, y).size(w, h);
    if state.open == 0 {
        hole = hole.clip_rounded(0.0);
    }
    let hole = hole.child(rune::row().absolute(20.0, -40.0).child(list));
    rune::el().w_full().h_full().fill(grey(0.6)).child(hole)
}

#[test]
fn glass_in_a_hole_is_cut_and_not_changed() {
    let picture = |open| {
        let state = Twins {
            open,
            ..Twins::default()
        };
        let mut rig = Bare::new(state, cut, |state| &state.stage);
        rig.rest();
        rig.paint(0.0, true)
    };
    let (cut, whole) = (picture(0), picture(1));
    let [left, top, wide, high] = HOLE;
    let page = at(&cut, 0.0, 0.0);
    let (mut most, mut inside, mut outside) = (0, 0, 0);
    for row in 0..240_u8 {
        for column in 0..360_u16 {
            let (x, y) = (f32::from(column), f32::from(row));
            let seen = at(&cut, x, y);
            let shows = usize::from(seen != page);
            if x >= left && y >= top && x < left + wide && y < top + high {
                let all = seen.iter().zip(at(&whole, x, y));
                most = all.map(|(a, b)| a.abs_diff(b)).fold(most, u8::max);
                inside += shows;
            } else {
                outside += shows;
            }
        }
    }
    assert!(
        most < 2 && outside == 0 && inside > 5000,
        "{most} {outside} {inside}"
    );
}

#[derive(Default)]
struct Mail {
    stage: Stage,
    words: [TextEdit; 2],
    open: usize,
}

/// Two groups with one search bar and one menu of twenty lines each, under the same keys.
fn mail(state: &Mail, _: &mut Cx<Mail>) -> El {
    let scheme = scheme(false);
    let mut page = rune::el().w_full().h_full().fill(grey(0.6));
    for (index, name) in ["left", "right"].into_iter().enumerate() {
        let mut group = state.stage.group(name);
        let search = SearchBar::new(&scheme, "search", name, &state.words[index])
            .width(170.0)
            .on_edit(move |state: &mut Mail| &mut state.words[index])
            .clear(format!("clear {name}"))
            .el(&mut group);
        let more = IconButton::new(&scheme, "more", &SIGN, format!("more {name}"))
            .on_press(move |state: &mut Mail| state.open = index + 1);
        let mut menu = Menu::new(&scheme, "menu", more, state.open == index + 1)
            .width(140.0)
            .max_height(110.0);
        for line in 0..20 {
            menu = menu.item(MenuItem::new(format!("{line} {name}")).checked(line == 15));
        }
        let menu = menu.on_dismiss(|state: &mut Mail| state.open = 0);
        let column = rune::col().child(search).child(menu.el(&mut group));
        let left = [5.0, 185.0][index];
        page = page.child(rune::row().absolute(left, 5.0).child(group.el(column)));
    }
    page
}

#[test]
fn a_field_and_a_long_menu_know_their_own() {
    let mut rig = Bare::new(Mail::default(), mail, |state| &state.stage);
    rig.runtime
        .update(|state, _| state.words = [(); 2].map(|()| TextEdit::new("words")));
    rig.rest();
    let find = |rig: &Bare<Mail>, name: &str| {
        let mut all = rig.runtime.elements().into_iter();
        all.find(|el| el.focusable && el.accessible_name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no {name}"))
            .rect
    };
    let click = |rig: &mut Bare<Mail>, name: &str| {
        let [x, y, w, h] = find(rig, name);
        let (x, y) = (x + w * 0.5, y + h * 0.5);
        rig.runtime.pointer_move(x, y);
        rig.runtime.pointer_down(x, y);
        rig.runtime.pointer_up(x, y);
        rig.rest();
    };
    click(&mut rig, "clear right");
    let words = &rig.runtime.state.words;
    assert_eq!([&*words[0].text, &*words[1].text], ["words", ""]);
    assert_eq!(focused(&rig).as_deref(), Some("right"));
    for (name, line) in [("more left", "15 left"), ("more right", "15 right")] {
        let [_, top, _, _] = find(&rig, name);
        click(&mut rig, name);
        let [_, y, _, _] = find(&rig, line);
        assert!(y > top + 40.0 && y < top + 160.0, "{line} stands at {y}");
        rig.key(Key::Escape);
        rig.rest();
    }
}
