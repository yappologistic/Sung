//! What each component looks like and does in the states that `components.rs` does not go through.

use rune::{Color, Cx, Direction, El, ElementInfo, Key, KeyEvent, Mods, TouchPhase};
use rusty_glass::Stage;
use rusty_glass::components::{
    Button, ButtonGroup, Fab, Ground, IconButton, Menu, MenuItem, SearchBar, Segments, Size,
    Slider, Snackbar, SplitButton, Switch, Toolbar, Width, tooltip,
};
use rusty_glass::material3::{Fill, Role, Seed};

use crate::components::{SIGN, click, click_at, focused, key, log, note, page, rect, rig, scheme};
use crate::history::Bare;
use crate::rig::{Picture, Rig, State, contrast, near};

/// How much more blue than green there is: the scheme of these tests is violet.
fn violet([_, g, b]: [u8; 3]) -> i32 {
    i32::from(b) - i32::from(g)
}

/// What is on looks the same on a bar and on glass of its own, and the accent is that of the one
/// main action.
#[test]
fn a_button_that_is_on_is_quieter_than_the_main_one() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("buttons");
        let button =
            |name: &str| IconButton::new(&scheme, name, &SIGN, name).on_press(note("pressed"));
        let main = button("main").color(Role::Primary).el(&mut group);
        let own = button("own").checked(true).el(&mut group);
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .item(button("on it").checked(true))
            .item(button("asked").color(Role::Primary).checked(true))
            .el(&mut group);
        let all = rune::row().gap(24.0).child(main).child(own).child(bar);
        page(group.el(all))
    };
    for round in [0, 1] {
        let Some(mut rig) = rig(view, |state| state.round = round) else {
            return;
        };
        let picture = rig.picture();
        let [main, own, on, asked] = ["main", "own", "on it", "asked"].map(|name| {
            let [x, y, _, h] = rect(&rig, "button", name);
            violet(picture.at(x + 9.0, y + h * 0.5))
        });
        let tell = format!("{round}: {main}, {own}, {on}, {asked}");
        assert!(3 * own < 2 * main && 3 * on < 2 * asked, "{tell}");
        assert!((own - on).abs() < 14 && own > 0 && on > 0, "{tell}");
    }
}

#[test]
fn a_button_that_cannot_be_used_has_no_colour() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("buttons");
        let button = |name: &str| {
            IconButton::new(&scheme, name, &SIGN, name)
                .color(Role::Primary)
                .disabled(state.out)
                .on_press(note("pressed"))
        };
        let own = button("own").el(&mut group);
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .item(button("filled"))
            .item(button("switched").color(Role::Surface).checked(true))
            .item(button("bare").color(Role::Surface))
            .el(&mut group);
        page(group.el(rune::row().gap(24.0).child(own).child(bar)))
    };
    for round in [0, 1] {
        let picture = |out: bool| {
            let mut rig = rig(view, |state| {
                state.out = out;
                state.round = round;
            })?;
            let picture = rig.picture();
            Some(["own", "filled", "switched", "bare"].map(|name| {
                let [x, y, _, h] = rect(&rig, "button", name);
                picture.at(x + 9.0, y + h * 0.5)
            }))
        };
        let (Some(usable), Some(greyed)) = (picture(false), picture(true)) else {
            return;
        };
        for colour in &usable[..2] {
            assert!(violet(*colour) > 20, "{colour:?}");
        }
        for (index, colour) in greyed.into_iter().enumerate() {
            assert!(violet(colour) < 18, "{index}: {colour:?}, {round}");
        }
        // On a bar the grey fill stays, and what had none gets none.
        let [_, filled, switched, bare] = greyed;
        assert!(near(filled, switched, 2), "{filled:?} {switched:?}");
        assert!(!near(filled, bare, 4), "{filled:?} {bare:?}");
    }
}

/// What is not solid on a bar lets the glass through: the fill of a button that cannot be used, the
/// empty part of a slider, a switch that is off, and the place under the pointer.
#[test]
fn the_glass_goes_on_under_what_is_not_solid() {
    fn parts(state: &State) -> El {
        let scheme = scheme(state);
        let mut group = state.glass.group("parts");
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .item(IconButton::new(&scheme, "held", &SIGN, "Held").on_press(note("pressed")))
            .item(
                IconButton::new(&scheme, "out", &SIGN, "Out")
                    .color(Role::Primary)
                    .disabled(true),
            )
            .child(|ground| {
                let slider = Slider::new("slider", "Level", 0.0);
                slider.on(ground).w(160.0)
            })
            .child(|ground| Switch::new("switch", "Off", false).on(ground))
            .el(&mut group);
        let ground = if state.page == 0 {
            Color::BLACK
        } else {
            Color::srgb(0x00ff_a030)
        };
        page(group.el(rune::row().child(bar))).fill(ground)
    }
    for round in [0, 1] {
        let seen = |page: usize| {
            let mut rig = rig(parts, |state| {
                state.page = page;
                state.round = round;
            })?;
            let [x, y, _, h] = rect(&rig, "button", "Held");
            rig.stepper.runtime_mut().pointer_move(x + 9.0, y + h * 0.5);
            rig.frames(30);
            let picture = rig.picture();
            let at = |role: &str, name: &str, along: f32| {
                let [x, y, _, h] = rect(&rig, role, name);
                picture.level(x + along, y + h * 0.5)
            };
            Some([
                at("button", "Held", 9.0),
                at("button", "Out", 9.0),
                at("slider", "Level", 100.0),
                at("switch", "Off", 38.0),
            ])
        };
        let (Some(black), Some(orange)) = (seen(0), seen(1)) else {
            return;
        };
        for (index, (black, orange)) in black.into_iter().zip(orange).enumerate() {
            assert!(
                orange > black + 20.0,
                "{index}: {orange} and {black}, {round}"
            );
        }
    }
}

#[test]
fn long_words_stay_on_their_glass() {
    const LONG: &str = "Benachrichtigungseinstellungen";
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("long");
        let tight = |el: El| rune::row().w(120.0).child(el);
        let own = Button::new(&scheme, "own", LONG).icon(&SIGN).el(&mut group);
        let fab = Fab::new(&scheme, "fab", &SIGN, LONG)
            .extended()
            .el(&mut group);
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .child(|ground| tight(Button::new(&scheme, "on", LONG).on(ground)))
            .el(&mut group);
        let spans = Segments::new(&scheme, "span", "Span", 0)
            .item(LONG)
            .icon_item(&SIGN, LONG)
            .on_choose(&mut group, |_: &mut State, _, _| {});
        let all = rune::col()
            .gap(16.0)
            .items_start()
            .child(tight(own))
            .child(tight(fab))
            .child(bar)
            .child(spans);
        page(group.el(all))
    };
    let Some(rig) = rig(view, |_| {}) else {
        return;
    };
    let all = rig.stepper.runtime().elements();
    let words: Vec<_> = all
        .iter()
        .filter(|el| el.text.as_deref() == Some(LONG) && el.visible[2] > 0.0)
        .collect();
    // The choice in force is there twice: in the ink of the glass, and in that of the marker.
    assert_eq!(words.len(), 6);
    for el in words {
        let [_, _, width, _] = el.rect;
        assert!((20.0..=96.0).contains(&width), "{}: {width}", el.path);
    }
    for role in ["button", "radio"] {
        for el in all.iter().filter(|el| el.role == role) {
            let [x, _, width, _] = el.rect;
            assert!(width <= 120.1 && x >= 199.9, "{}: {:?}", el.path, el.rect);
        }
    }
}

fn stepped(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("stepped");
    let slider = Slider::new("level", "Level", 0.5)
        .step(0.25)
        .width(200.0)
        .on_change(|_: &mut State, _, _| {});
    let on = Switch::new("on", "On", true).on_press(note("on"));
    let off = Switch::new("off", "Off", false).on_press(note("off"));
    let bar = Toolbar::new(&scheme, "bar", "Bar")
        .child(|ground| rune::row().px(8.0).child(slider.on(ground)))
        .child(|ground| on.on(ground))
        .child(|ground| off.on(ground))
        .el(&mut group);
    page(group.el(rune::row().child(bar)))
}

#[test]
fn a_slider_shows_its_steps_and_who_holds_it() {
    let Some(mut rig) = Rig::new((800.0, 400.0), 2.0, |state| state.view = stepped) else {
        return;
    };
    rig.settle();
    let [x, y, _, h] = rect(&rig, "slider", "Level");
    let line = y + h * 0.5;
    let picture = rig.picture();
    // Between the middles of the round ends, at 8 and 192, in quarters. The handle is on one.
    for tick in [8.0, 54.0, 146.0, 192.0] {
        let seen = contrast(
            picture.colour(x + tick, line),
            picture.colour(x + tick, line - 5.0),
        );
        assert!(seen > 3.0, "{tick}: {seen}");
    }
    let track = picture.colour(x + 30.0, line);
    assert_eq!(track, picture.colour(x + 70.0, line));
    // The handle is 4 wide, and 2 while the keyboard has it, with a ring around it.
    let dark = |picture: &Picture, at: f32| {
        contrast(
            picture.colour(x + 100.0 + at, y + 12.0),
            picture.colour(x + 30.0, y + 12.0),
        ) > 3.0
    };
    assert!(dark(&picture, 0.0) && dark(&picture, 1.6) && !dark(&picture, 4.9));
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("Level"));
    rig.frames(30);
    let picture = rig.picture();
    assert!(dark(&picture, 0.0) && !dark(&picture, 1.6) && dark(&picture, 4.9));
}

#[test]
fn the_handle_of_a_switch_answers_the_pointer() {
    let Some(mut rig) = rig(stepped, |_| {}) else {
        return;
    };
    let before = rig.picture();
    for (name, handle, track) in [("On", 36.0, 12.0), ("Off", 16.0, 38.0)] {
        let [x, y, w, h] = rect(&rig, "switch", name);
        let at = |along: f32| (x + along, y + h * 0.5);
        rig.stepper
            .runtime_mut()
            .pointer_move(x + w * 0.5, y + h * 0.5);
        rig.frames(30);
        let picture = rig.picture();
        let (handle, track) = (at(handle), at(track));
        assert_ne!(
            picture.at(handle.0, handle.1),
            before.at(handle.0, handle.1),
            "{name}"
        );
        let seen = contrast(
            picture.colour(handle.0, handle.1),
            picture.colour(track.0, track.1),
        );
        assert!(seen >= 3.0, "{name}: {seen}");
        rig.stepper.runtime_mut().pointer_move(700.0, 700.0);
        rig.frames(30);
        assert!(rig.picture() == before, "{name} does not go back");
    }
}

const CHAPTERS: [&str; 9] = [
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
];

/// A menu of nine lines in the room of five. It opens upward on an odd `page`.
fn chapters(state: &State) -> El {
    chapters_in(state, 248.0)
}

/// The same in another room.
fn chapters_in(state: &State, room: f32) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("chapters");
    let button = IconButton::new(&scheme, "button", &SIGN, "Chapters")
        .on_press(|state: &mut State| state.out = true);
    let mut menu = Menu::new(&scheme, "menu", button, state.out)
        .max_height(room)
        .on_choose(|state: &mut State, index, _| state.log.push(index.to_string()))
        .on_dismiss(|state: &mut State| state.out = false);
    if state.page == 1 {
        menu = menu.above();
    }
    for (index, name) in CHAPTERS.into_iter().enumerate() {
        menu = menu.item(MenuItem::new(name).checked(index == 7));
    }
    let menu = menu.el(&mut group);
    page(group.el(rune::row().child(menu)))
}

/// Where the glass of the menu is.
fn panel(rig: &Rig) -> [f32; 4] {
    let mut all = rig.stepper.runtime().elements().into_iter();
    all.find(|el| el.path.ends_with("/menu")).unwrap().rect
}

/// The lines of the open menu that can be seen in full.
fn in_sight(rig: &Rig) -> Vec<String> {
    let panel = panel(rig);
    let all = rig.stepper.runtime().elements().into_iter();
    all.filter(|el| el.role == "menuitemradio")
        .filter(|el| {
            let [_, y, _, h] = el.rect;
            y >= panel[1] - 0.1 && y + h <= panel[1] + panel[3] + 0.1
        })
        .filter_map(|el| el.accessible_name)
        .collect()
}

#[test]
fn a_long_menu_scrolls_to_what_the_keys_reach() {
    let Some(mut rig) = rig(chapters, |_| {}) else {
        return;
    };
    key(&mut rig, Key::Tab);
    key(&mut rig, Key::Enter);
    rig.settle();
    let panel = panel(&rig);
    // The room is 248 high. An edge goes through the words of a line, which shows that there are
    // more: here the upper one, because the line in force is near the end.
    let words = rig.stepper.runtime().elements().into_iter();
    let words = words.filter(|el| {
        el.text
            .as_deref()
            .is_some_and(|text| CHAPTERS.contains(&text))
    });
    let cut = |el: &ElementInfo| {
        let through = |edge: f32| el.rect[1] + 4.0 < edge && edge < el.rect[1] + el.rect[3];
        through(panel[1]) || through(panel[1] + panel[3])
    };
    assert_eq!(words.filter(cut).count(), 1, "{panel:?}");
    assert!((200.0..=248.0).contains(&panel[3]), "{panel:?}");
    // It opens at the line that is in force.
    for (pressed, wanted) in [
        (None, "Eight"),
        (Some(Key::Home), "One"),
        (Some(Key::End), "Nine"),
        (Some(Key::Down), "One"),
        (Some(Key::Up), "Nine"),
        (Some(Key::Text("t".to_owned())), "Two"),
        (Some(Key::Text("h".to_owned())), "Three"),
    ] {
        if let Some(pressed) = pressed {
            key(&mut rig, pressed);
        }
        assert_eq!(focused(&rig).as_deref(), Some(wanted));
        rig.frames(40);
        let seen = in_sight(&rig);
        assert!(seen.iter().any(|name| name == wanted), "{wanted}: {seen:?}");
        assert!(seen.len() <= 5, "{seen:?}");
    }
    key(&mut rig, Key::Enter);
    assert_eq!(log(&mut rig), ["2"]);
    // The part below the edge is not there for the pointer.
    click_at(&mut rig, panel[0] + 20.0, panel[1] + panel[3] + 30.0);
    rig.settle();
    assert_eq!(log(&mut rig), [""; 0]);
    assert!(!rig.stepper.runtime_mut().state.out);
}

/// Whatever room an application gives, by the arithmetic of a small window too.
#[test]
fn every_line_of_a_menu_can_be_reached_in_any_room() {
    const ROOMS: [f32; 8] = [f32::NAN, -9.0, 0.0, 60.0, 90.0, 137.0, 400.0, f32::INFINITY];
    for (index, room) in ROOMS.into_iter().enumerate() {
        let state = State {
            page: index,
            ..State::default()
        };
        let view = |state: &State, _: &mut Cx<State>| chapters_in(state, ROOMS[state.page]);
        let mut rig = Bare::new(state, view, |state| &state.glass);
        rig.rest();
        for pressed in [Key::Tab, Key::Enter] {
            rig.key(pressed);
            rig.rest();
        }
        let all = rig.runtime.elements();
        let panel = all.iter().find(|el| el.path.ends_with("/menu")).unwrap();
        let [_, top, _, high] = panel.rect;
        assert!(high >= 48.0 && high <= room.max(48.0), "{high} in {room}");
        rig.key(Key::Home);
        for name in CHAPTERS {
            rig.rest();
            assert_eq!(crate::audit::focused(&rig).as_deref(), Some(name));
            let [_, y, _, h] = crate::audit::rect(&rig, "menuitemradio", name);
            let whole = y >= top - 0.1 && y + h <= top + high + 0.1;
            assert!(whole, "{name} in {room}: {y} {h} in {top} {high}");
            rig.key(Key::Down);
        }
    }
}

#[test]
fn a_menu_can_open_upward() {
    // Lower than what is over the button, or it would turn to the other side.
    let low = |state: &State| chapters_in(state, 160.0);
    let Some(mut rig) = rig(low, |state| state.page = 1) else {
        return;
    };
    let button = rect(&rig, "button", "Chapters");
    click(&mut rig, "button", "Chapters");
    rig.settle();
    let [_, y, _, h] = panel(&rig);
    // The button has a target of 48 around its 40.
    assert!(
        (button[1] - 4.0 - (y + h) - 8.0).abs() < 0.1,
        "{y} {h} {button:?}"
    );
    key(&mut rig, Key::Escape);
    rig.settle();
    assert_eq!(rect(&rig, "button", "Chapters"), button);
}

/// Not by its colour alone: in the place of the icon there is a check, and nothing in the others.
#[test]
fn the_line_in_force_has_a_check() {
    let Some(mut rig) = rig(chapters, |state| state.out = true) else {
        return;
    };
    rig.frames(40);
    let picture = rig.picture();
    let marks = |name: &str| {
        let [x, y, _, h] = rect(&rig, "menuitemradio", name);
        let ground = picture.colour(x + 6.0, y + h * 0.5);
        (0..20_u8)
            .flat_map(|across| (0..20_u8).map(move |down| (across, down)))
            .filter(|(across, down)| {
                let at = picture.colour(
                    x + 12.0 + f32::from(*across),
                    y + h * 0.5 - 10.0 + f32::from(*down),
                );
                contrast(at, ground) > 3.0
            })
            .count()
    };
    let seen = in_sight(&rig);
    assert!(seen.iter().any(|name| name == "Eight"), "{seen:?}");
    assert!(marks("Eight") > 15, "{}", marks("Eight"));
    let other = seen.iter().find(|name| *name != "Eight").unwrap();
    assert_eq!(marks(other), 0);
}

const SIZES: [(Size, f32); 5] = [
    (Size::ExtraSmall, 18.0),
    (Size::Small, 12.0),
    (Size::Medium, 8.0),
    (Size::Large, 8.0),
    (Size::ExtraLarge, 8.0),
];

/// Three buttons of the size number `page`.
pub(crate) fn grouped(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("grouped");
    let button = |name: &str| IconButton::new(&scheme, name, &SIGN, name);
    let actions = ButtonGroup::new("Actions")
        .size(SIZES[state.page].0)
        .item(button("one").on_press(note("one")))
        .button(Button::new(&scheme, "two", "two").on_press(note("two")))
        .item(button("three").width(Width::Wide).on_press(note("three")))
        .el(&mut group);
    page(group.el(rune::row().child(actions)))
}

#[test]
fn grouped_buttons_keep_the_distance_of_their_size() {
    for (index, (size, between)) in SIZES.into_iter().enumerate() {
        let Some(mut rig) = rig(grouped, |state| state.page = index) else {
            return;
        };
        let all = ["one", "two", "three"].map(|name| rect(&rig, "button", name));
        for pair in all.windows(2) {
            let gap = pair[1][0] - pair[0][0] - pair[0][2];
            assert!((gap - between).abs() < 0.1, "{size:?}: {gap}");
        }
        assert!((all[0][3] - size.height()).abs() < 0.1);
        rect(&rig, "group", "Actions");
        for name in ["one", "two", "three"] {
            click(&mut rig, "button", name);
            assert_eq!(log(&mut rig), [name]);
            rig.settle();
        }
    }
}

/// A button with a second part and its menu, of the size number `page`.
pub(crate) fn split(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("split");
    let button = SplitButton::new(&scheme, "send", "Send", "More ways to send")
        .size(SIZES[state.page].0)
        .on_press(note("send"))
        .on_more(|state: &mut State| state.out = true);
    let menu = Menu::new(&scheme, "ways", button, state.out)
        .item(MenuItem::new("Tomorrow"))
        .item(MenuItem::new("On Monday"))
        .on_choose(|state: &mut State, index, _| {
            state.log.push(index.to_string());
            state.out = false;
        })
        .on_dismiss(|state: &mut State| state.out = false)
        .el(&mut group);
    page(group.el(rune::row().child(menu)))
}

#[test]
fn a_split_button_acts_and_opens() {
    let Some(mut rig) = rig(split, |state| state.page = 1) else {
        return;
    };
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("Send"));
    key(&mut rig, Key::Enter);
    assert_eq!(log(&mut rig), ["send"]);
    key(&mut rig, Key::Tab);
    assert_eq!(focused(&rig).as_deref(), Some("More ways to send"));
    key(&mut rig, Key::Enter);
    rig.settle();
    assert_eq!(focused(&rig).as_deref(), Some("Tomorrow"));
    key(&mut rig, Key::Down);
    key(&mut rig, Key::Enter);
    assert_eq!(log(&mut rig), ["1"]);
    rig.settle();
    assert_eq!(focused(&rig).as_deref(), Some("More ways to send"));
    let issues = rig.stepper.runtime().a11y_audit();
    assert!(issues.is_empty(), "{issues:?}");
}

/// The round ends are the outer ones, in glass and in either direction: nobody tells the button.
#[test]
fn a_split_button_is_round_at_both_ends_in_either_direction() {
    for (direction, view) in [
        (Direction::Ltr, split as fn(&State) -> El),
        (Direction::Rtl, |state| split(state).dir(Direction::Rtl)),
    ] {
        let Some(mut rig) = rig(view, |state| state.page = 3) else {
            return;
        };
        let page = rig.picture().at(20.0, 20.0);
        let filled = |rig: &mut Rig, [x, y]: [f32; 2]| {
            let apart = rig.picture().at(x, y).map(|v| v.abs_diff(page[0]));
            apart.into_iter().max() > Some(24)
        };
        let names = ["Send", "More ways to send"];
        let mut ends = names.map(|name| rect(&rig, "button", name));
        if direction == Direction::Rtl {
            ends.reverse();
        }
        // So near to the corner of its box a pill of 96 has nothing, and a corner of 16 all.
        for (index, [x, y, w, h]) in ends.into_iter().enumerate() {
            for low in [y + 7.0, y + h - 7.0] {
                let [left, right] = [x + 7.0, x + w - 7.0].map(|x| filled(&mut rig, [x, low]));
                assert_eq!(
                    [left, right],
                    [index == 1, index == 0],
                    "{direction:?} {index}"
                );
            }
        }
    }
}

/// Three points are little for glass that grows under a press.
#[test]
fn the_parts_of_a_split_button_stay_two() {
    for index in [1, 3] {
        let Some(mut rig) = Rig::new((520.0, 320.0), 2.0, |state| {
            state.view = split;
            state.page = index;
        }) else {
            return;
        };
        rig.arrive();
        let send = rect(&rig, "button", "Send");
        let more = rect(&rig, "button", "More ways to send");
        let edge = send[0] + send[2];
        assert!((more[0] - edge - 3.0).abs() < 0.1, "{send:?} {more:?}");
        assert!(more[2] >= 47.9);
        let (between, middle) = (edge + 1.5, send[1] + send[3] * 0.5);
        for name in [None, Some("Send"), Some("More ways to send")] {
            if let Some(name) = name {
                let [x, y, w, h] = rect(&rig, "button", name);
                let runtime = rig.stepper.runtime_mut();
                runtime.pointer_move(x + w * 0.5, y + h * 0.5);
                runtime.pointer_down(x + w * 0.5, y + h * 0.5);
                rig.arrive();
            }
            // The page is a darker grey than the glass on it. A part that is held is not larger: there
            // is no room for it.
            let picture = rig.picture();
            let page = picture.level(between, middle);
            let glass = picture.level(send[0] + send[2] * 0.12 + 4.0, middle);
            assert!(page + 12.0 < glass, "{index} {name:?}: {page} {glass}");
            if let Some(name) = name {
                rig.release(if name == "Send" { "send" } else { "send/more" });
                rig.stepper.update(|state, _| state.out = false);
                rig.arrive();
            }
        }
    }
}

pub(crate) fn search(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("search");
    let bar = SearchBar::new(&scheme, "search", "Search in mail", &state.words)
        .trailing(IconButton::new(&scheme, "you", &SIGN, "Account").on_press(note("you")))
        .on_edit(|state: &mut State| &mut state.words)
        .on_submit(|state: &mut State| {
            let words = state.words.text.clone();
            state.log.push(words);
        })
        .clear("Clear")
        .el(&mut group);
    page(group.el(rune::row().child(bar)))
}

#[test]
fn a_search_bar_takes_words_and_gives_them_up() {
    let Some(mut rig) = rig(search, |_| {}) else {
        return;
    };
    let words = |rig: &mut Rig| {
        rig.frames(2);
        rig.stepper.runtime_mut().state.words.text.clone()
    };
    let [x, y, w, h] = rect(&rig, "searchbox", "Search in mail");
    assert!(w > 200.0 && h > 15.0, "{w} x {h}");
    let empty = |rig: &Rig| {
        rig.stepper
            .runtime()
            .find_by_role("button", "Clear")
            .is_err()
    };
    assert!(empty(&rig), "there is nothing to clear");
    // The sign belongs to the field, and so does the height of the bar above the words.
    for at in [[x - 28.0, y + h * 0.5], [x + 40.0, 228.0]] {
        click_at(&mut rig, at[0], at[1]);
        rig.frames(2);
        assert_eq!(focused(&rig).as_deref(), Some("Search in mail"), "{at:?}");
        click_at(&mut rig, 700.0, 700.0);
        rig.frames(2);
        assert_eq!(focused(&rig), None);
    }
    key(&mut rig, Key::Tab);
    for letter in ["h", "u", "t"] {
        key(&mut rig, Key::Text(letter.to_owned()));
    }
    assert_eq!(words(&mut rig), "hut");
    // Under the words there is nothing but the caret, and then the ground of what is selected.
    let below = |rig: &mut Rig| {
        let picture = rig.picture();
        (0..200_u8)
            .map(|x| picture.level(f32::from(x) * 0.5 + 250.0, 218.0))
            .collect::<Vec<_>>()
    };
    let caret = below(&mut rig);
    rig.stepper.runtime_mut().key(KeyEvent {
        key: Key::Text("a".to_owned()),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    rig.frames(2);
    let selected = below(&mut rig);
    let dark = |row: &[f32], by: f32| row.iter().filter(|level| **level < 202.0 - by).count();
    assert_eq!(dark(&caret, 40.0), 4, "2 points");
    assert!(dark(&selected, 10.0) > 40 && dark(&selected, 40.0) == 0);
    key(&mut rig, Key::Enter);
    assert_eq!(log(&mut rig), ["hut"]);
    let issues = rig.stepper.runtime().a11y_audit();
    assert!(issues.is_empty(), "{issues:?}");
    // The order of a screen reader and of Tab is that of the eye.
    for name in ["Clear", "Account"] {
        key(&mut rig, Key::Tab);
        assert_eq!(focused(&rig).as_deref(), Some(name));
    }
    click(&mut rig, "button", "Clear");
    assert_eq!(words(&mut rig), "");
    assert!(empty(&rig));
    assert_eq!(focused(&rig).as_deref(), Some("Search in mail"));
}

#[test]
fn a_tooltip_can_be_read() {
    for seed in [0x0067_50a4, 0x00ff_e000, 0x0000_7a3d] {
        for dark in [false, true] {
            let scheme = Seed::new(Color::srgb(seed)).scheme(dark);
            let look = tooltip(&scheme);
            assert_eq!(look, look.fill(scheme.inverse_surface), "its fill");
            let seen = contrast(look.ink, scheme.inverse_surface);
            assert!(seen >= 7.0, "{seed:x} {dark}: {seen}");
        }
    }
}

#[test]
fn a_slider_stands_up_in_a_standing_bar() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("standing");
        #[expect(clippy::cast_precision_loss, reason = "from 0 to 10")]
        let slider = Slider::new("level", "Level", state.page as f32)
            .range(0.0, 10.0)
            .step(1.0)
            .width(160.0)
            .on_change(|state: &mut State, value, _| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "steps"
                )]
                let value = value as usize;
                state.page = value;
            });
        let tool = IconButton::new(&scheme, "tool", &SIGN, "Tool").on_press(note("pressed"));
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .vertical()
            .item(tool)
            .child(|ground| slider.on(ground))
            .el(&mut group);
        page(group.el(rune::row().child(bar)))
    };
    let Some(mut rig) = rig(view, |state| state.page = 2) else {
        return;
    };
    let [x, y, w, h] = rect(&rig, "slider", "Level");
    let [left, top, wide, high] = rect(&rig, "toolbar", "Bar");
    assert!(
        x >= left && x + w <= left + wide && y >= top && y + h <= top + high,
        "{:?} is not in {:?}",
        [x, y, w, h],
        [left, top, wide, high]
    );
    assert!((h - 160.0).abs() < 0.5 && w < 64.0, "{w} {h}");
    // Drawn: the strong part of the track is at the foot. Beside the line on which the ticks are.
    let picture = rig.picture();
    let level = |share: f32| picture.level(x + w * 0.5 - 5.0, y + h * share);
    assert!(
        level(0.92) + 40.0 < level(0.5),
        "{} {}",
        level(0.92),
        level(0.5)
    );
    // Up is more, for the hand and for the keys.
    click_at(&mut rig, x + w * 0.5, y + h * 0.2);
    rig.frames(2);
    assert_eq!(rig.stepper.runtime_mut().state.page, 8);
    for (pressed, value) in [(Key::Up, 9), (Key::Down, 8), (Key::End, 10), (Key::Home, 0)] {
        let name = format!("{pressed:?}");
        key(&mut rig, pressed);
        assert_eq!(rig.stepper.runtime_mut().state.page, value, "{name}");
    }
}

/// A finger that goes across a slider moves the page under it, and one that goes along it moves the
/// value and leaves the page alone.
#[test]
fn a_finger_scrolls_past_a_slider_and_moves_it_only_along() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("page");
        let mut bar = Toolbar::new(&scheme, "bar", "Bar");
        if state.out {
            bar = bar.vertical();
        }
        let slider = Slider::new("volume", "Volume", 0.5)
            .on_change(|state: &mut State, value, _| state.log.push(format!("{value:.2}")));
        let bar = bar.child(|ground| slider.on(ground)).el(&mut group);
        let bar = rune::row().absolute(300.0, 400.0).child(group.el(bar));
        let sheet = rune::el().size(2000.0, 2000.0).child(bar);
        rune::el()
            .w_full()
            .h_full()
            .key("sheet")
            .scroll_xy()
            .child(sheet)
    };
    for stands in [false, true] {
        for along in [false, true] {
            let Some(mut rig) = rig(view, |state| state.out = stands) else {
                return;
            };
            rig.settle();
            let [x, y, w, h] = rect(&rig, "slider", "Volume");
            let from = [x + w * 0.5, y + h * 0.5];
            log(&mut rig);
            let mut clock = 1.0;
            let far = [60.0, 0.0];
            // To the left, or up.
            let [dx, dy] = if stands == along {
                [far[1], far[0]]
            } else {
                far
            };
            for step in 0..=6_u8 {
                let phase = [TouchPhase::Started, TouchPhase::Moved][usize::from(step > 0)];
                let part = f32::from(step) / 6.0;
                let runtime = rig.stepper.runtime_mut();
                runtime.touch(1, phase, from[0] - dx * part, from[1] - dy * part, clock);
                clock += 0.03;
                rig.frames(2);
            }
            let runtime = rig.stepper.runtime_mut();
            runtime.touch(1, TouchPhase::Ended, from[0] - dx, from[1] - dy, clock);
            rig.frames(2);
            let now = rect(&rig, "slider", "Volume");
            let panned = (now[0] - x).abs() + (now[1] - y).abs() > 20.0;
            let heard = log(&mut rig);
            let last = heard.last().map_or("0.50", |last| last.as_str());
            assert_eq!(
                (last != "0.50", panned),
                (along, !along),
                "standing {stands}, along {along}: {heard:?} {now:?}"
            );
        }
    }
}

/// In a dialog a button without a fill is told from the text around it by its colour, as Material's
/// is. On glass it has the ink of the glass, which can be read there, and so has one that is greyed.
#[test]
fn a_text_button_has_the_accent_on_a_page_alone() {
    let ink = |solid: bool, disabled: bool| {
        let mut rig = Bare::new((solid, disabled, Stage::new()), dialog, |app| &app.2);
        rig.rest();
        let all = rig.runtime.elements();
        let words = all.iter().find(|el| el.text.as_deref() == Some("Later"));
        words.and_then(|el| el.text_color).unwrap().hex()
    };
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    assert_eq!(ink(true, false), scheme.primary.hex());
    assert_eq!(ink(true, true), scheme.on_surface.hex());
    assert_eq!(ink(false, false), scheme.glass().ink().hex());
}

fn dialog((solid, disabled, stage): &(bool, bool, Stage), _: &mut Cx<(bool, bool, Stage)>) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let later = Button::new(&scheme, "later", "Later").disabled(*disabled);
    if *solid {
        let fill = Fill {
            color: scheme.surface_container_high,
            ink: scheme.on_surface,
        };
        return later.on(&Ground::solid(&scheme, stage, fill));
    }
    let mut group = stage.group("bar");
    let bar = Toolbar::new(&scheme, "bar", "Bar").child(|ground| later.on(ground));
    let bar = bar.el(&mut group);
    group.el(rune::row().child(bar))
}

/// Middle of what in `rect` has nearly the strongest contrast to `ground` there is, and that
/// contrast.
fn mark(picture: &Picture, [x, y, w, h]: [f32; 4], ground: Color) -> ([f32; 2], f32) {
    let steps = |length: f32| {
        std::iter::successors(Some(0.25_f32), |at| Some(at + 0.5))
            .take_while(move |at| *at < length)
    };
    let points: Vec<([f32; 2], f32)> = steps(w)
        .flat_map(|dx| steps(h).map(move |dy| [x + dx, y + dy]))
        .map(|at| (at, contrast(picture.colour(at[0], at[1]), ground)))
        .collect();
    let best = points.iter().map(|(_, seen)| *seen).fold(0.0, f32::max);
    let strong = points.iter().filter(|(_, seen)| *seen > best * 0.8);
    let (sum, count) = strong.fold(([0.0; 2], 0.0), |([a, b], n), ([x, y], _)| {
        ([a + x, b + y], n + 1.0)
    });
    (sum.map(|v| v / count), best)
}

#[test]
fn a_slider_and_a_switch_that_cannot_be_used_have_no_colour() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("controls");
        let slider = Slider::new("level", "Volume", 1.0)
            .width(204.0)
            .disabled(state.out)
            .on_change(|_: &mut State, _, _| {});
        let switch = Switch::new("grid", "Grid", true)
            .disabled(state.out)
            .on_press(|_: &mut State| {});
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .child(|ground| slider.on(ground))
            .child(|ground| switch.on(ground))
            .el(&mut group);
        page(group.el(rune::row().child(bar)))
    };
    for round in [0, 1] {
        for out in [false, true] {
            let Some(mut rig) = rig(view, |state| {
                state.out = out;
                state.round = round;
            }) else {
                return;
            };
            let picture = rig.picture();
            let [x, y, w, h] = rect(&rig, "slider", "Volume");
            let track = picture.at(x + w * 0.5, y + h * 0.5);
            let [x, y, _, h] = rect(&rig, "switch", "Grid");
            let on = picture.at(x + 10.0, y + h * 0.5);
            for colour in [track, on] {
                assert_eq!(violet(colour) < 18, out, "{colour:?}, {round}");
            }
        }
    }
}

/// The arrow has the ink of the words beside it, and stands off the middle, away from the round
/// end. While the menu is open that part is round on both sides, and the arrow is in the middle.
#[test]
fn the_arrow_of_a_split_button_is_in_ink_and_looks_centred() {
    for (toward, view) in [
        (-1.0, split as fn(&State) -> El),
        (1.0, |state| split(state).dir(Direction::Rtl)),
    ] {
        for round in [0, 1] {
            let Some(mut rig) = rig(view, |state| {
                state.page = 4;
                state.round = round;
            }) else {
                return;
            };
            // While the menu is open the button is out of reach, and its place is the same.
            let [words, part] =
                ["Send", "More ways to send"].map(|name| rect(&rig, "button", name));
            for open in [false, true] {
                rig.stepper.update(move |state, _| state.out = open);
                rig.settle();
                let picture = rig.picture();
                let inner = |[x, y, w, h]: [f32; 4]| [x + w * 0.2, y + h * 0.25, w * 0.6, h * 0.5];
                let ground = picture.colour(part[0] + part[2] * 0.5, part[1] + part[3] * 0.2);
                let (_, said) = mark(&picture, inner(words), ground);
                let (at, seen) = mark(&picture, inner(part), ground);
                assert!(seen > said * 0.85, "{seen} beside {said}, {round} {open}");
                // `ExtraLarge` has corners of 12 and 68.
                let off = if open { 0.0 } else { toward * 0.11 * 56.0 };
                let from = at[0] - part[0] - part[2] * 0.5;
                assert!((from - off).abs() < 0.8, "{from} and not {off}, {round}");
            }
        }
    }
}

/// `SnackbarTokens` leaves nothing beside the target of the cross, so it stands where the round end
/// has its middle.
#[test]
fn the_cross_of_a_message_is_in_the_middle_of_its_round_end() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("message");
        let message = Snackbar::new(&scheme, "message", "Moved", true)
            .dismiss("Dismiss", |_: &mut State| {})
            .el(&mut group);
        page(group.el(rune::row().child(message)))
    };
    let Some(mut rig) = rig(view, |_| {}) else {
        return;
    };
    rig.settle();
    let mut all = rig.stepper.runtime().elements().into_iter();
    let [x, _, w, h] = all.find(|el| el.path.ends_with("/message")).unwrap().rect;
    let [cx, _, cw, _] = rect(&rig, "button", "Dismiss");
    let left = x + w - (cx + cw * 0.5);
    assert!((left - h * 0.5).abs() < 0.6, "{left} from the end of {h}");
}

/// A line that is in force and cannot be chosen is fainter than one that can, words and fill.
#[test]
fn a_line_in_force_that_cannot_be_chosen_is_faint() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("lines");
        let button = IconButton::new(&scheme, "button", &SIGN, "Lines");
        let menu = Menu::new(&scheme, "menu", button, true)
            .item(MenuItem::new("One").checked(true).disabled(state.out))
            .item(MenuItem::new("Two").checked(false))
            .on_choose(|_: &mut State, _, _| {})
            .on_dismiss(|_: &mut State| {})
            .el(&mut group);
        page(group.el(rune::row().child(menu)))
    };
    for round in [0, 1] {
        let fill = |out: bool| {
            let mut rig = rig(view, |state| {
                state.out = out;
                state.round = round;
            })?;
            rig.settle();
            let picture = rig.picture();
            let [own, other] = ["One", "Two"].map(|name| {
                let [x, y, w, h] = rect(&rig, "menuitemradio", name);
                picture.at(x + w * 0.8, y + h * 0.5)
            });
            Some(
                (0..3)
                    .map(|c| u32::from(own[c].abs_diff(other[c])))
                    .sum::<u32>(),
            )
        };
        let (Some(usable), Some(greyed)) = (fill(false), fill(true)) else {
            return;
        };
        assert!(greyed > 0 && greyed * 2 < usable, "{greyed} of {usable}");
    }
}

/// Buttons with words keep as far from the end of their bar as buttons with a symbol.
#[test]
fn a_bar_leaves_the_same_room_at_both_ends() {
    let view = |state: &State| {
        let scheme = scheme(state);
        let mut group = state.glass.group("ends");
        let bar = Toolbar::new(&scheme, "bar", "Bar")
            .item(IconButton::new(&scheme, "like", &SIGN, "Like").color(Role::Primary))
            .child(|ground| {
                Button::new(&scheme, "follow", "Follow")
                    .color(Role::Primary)
                    .on(ground)
            })
            .el(&mut group);
        page(group.el(rune::row().child(bar)))
    };
    let Some(mut rig) = rig(view, |_| {}) else {
        return;
    };
    let mut all = rig.stepper.runtime().elements().into_iter();
    let [x, y, w, h] = all.find(|el| el.path.ends_with("/bar")).unwrap().rect;
    let picture = rig.picture();
    let ends = [1.0_f32, -1.0].map(|side| {
        let from = if side > 0.0 { x } else { x + w };
        (8..160_u8)
            .map(|step| f32::from(step) * 0.25)
            .find(|step| violet(picture.at(from + side * step, y + h * 0.5)) > 30)
            .unwrap()
    });
    // The words are of a font of the system, so the far end may be anywhere within a pixel.
    assert!((ends[0] - ends[1]).abs() < 1.0, "{ends:?}");
}

/// A colour says the same on every button of glass, whatever stands on it and lies behind it.
#[test]
fn a_symbol_and_words_stand_on_the_same_colour() {
    fn view(state: &State) -> El {
        let scheme = scheme(state);
        let mut group = state.glass.group("colours");
        let sign = IconButton::new(&scheme, "sign", &SIGN, "Sign")
            .color(Role::Primary)
            .on_press(note(""));
        let words = Button::new(&scheme, "words", "Words")
            .color(Role::Primary)
            .on_press(note(""));
        let fab = Fab::new(&scheme, "fab", &SIGN, "New")
            .color(Role::Primary)
            .on_press(note(""));
        let row = rune::row()
            .gap(24.0)
            .items_center()
            .child(sign.el(&mut group))
            .child(words.el(&mut group))
            .child(fab.el(&mut group));
        page(group.el(row))
    }
    for view in [
        (|state| view(state).fill(Color::WHITE)) as fn(&State) -> El,
        |state| view(state).fill(Color::BLACK),
    ] {
        for round in [0, 1] {
            let Some(mut rig) = rig(view, |state| state.round = round) else {
                return;
            };
            let picture = rig.picture();
            let [sign, words, fab] = ["Sign", "Words", "New"].map(|name| {
                let [x, y, w, h] = rect(&rig, "button", name);
                picture.at(x + w * 0.5, y + h * 0.27)
            });
            assert!(near(sign, words, 8), "{sign:?} {words:?} {round}");
            assert!(near(fab, words, 8), "{fab:?} {words:?} {round}");
        }
    }
}
