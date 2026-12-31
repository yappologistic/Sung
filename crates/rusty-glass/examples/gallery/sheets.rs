//! One sheet for each family of components, with every state that needs no pointer and the odd
//! cases beside the usual ones: long words, one choice and many, little room.

use rune::{Direction, El, TextEdit};
use rusty_glass::components::{
    Badge, Button, ButtonGroup, Checkbox, Fab, Ground, IconButton, Menu, MenuItem, NavigationBar,
    NavigationRail, Progress, RadioGroup, SearchBar, Segments, Size, Slider, Snackbar, SplitButton,
    Switch, Toolbar, Width,
};
use rusty_glass::material3::{Fill, Role, Scheme};

use crate::{State, icons, parts};

/// What a sheet shows.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sheet {
    Buttons,
    Controls,
    Choices,
    Places,
    Menus,
    Messages,
    Groups,
    Fields,
    Progress,
}

const LONG: &str = "Benachrichtigungseinstellungen";

pub(crate) fn sheet(sheet: Sheet, state: &State, scheme: &Scheme) -> El {
    let lines = match sheet {
        Sheet::Buttons => buttons(state, scheme),
        Sheet::Controls => controls(state, scheme),
        Sheet::Choices => choices(state, scheme),
        Sheet::Places => places(state, scheme),
        Sheet::Menus => menus(state, scheme),
        Sheet::Messages => messages(state, scheme),
        Sheet::Groups => groups(state, scheme),
        Sheet::Fields => fields(state, scheme),
        Sheet::Progress => progress(state, scheme),
    };
    rune::col()
        .absolute(40.0, 40.0)
        .gap(24.0)
        .items_start()
        .children(lines)
}

fn nothing(_: &mut State) {}

fn line() -> El {
    rune::row().gap(16.0).items_center()
}

/// The states of a button that a view decides: a function of its number.
fn states() -> [&'static str; 6] {
    ["rest", "off", "on", "square", "square on", "disabled"]
}

fn icon_button<'a>(scheme: &'a Scheme, key: &str, state: &str) -> IconButton<'a> {
    let button = IconButton::new(
        scheme,
        &format!("{key} {state}"),
        &icons::HEART_LINE,
        "Like",
    )
    .icon_checked(&icons::HEART)
    .on_press(nothing);
    match state {
        "off" => button.checked(false),
        "on" => button.checked(true),
        "square" => button.square(),
        "square on" => button.square().checked(true),
        "disabled" => button.disabled(true),
        _ => button,
    }
}

fn button<'a>(scheme: &'a Scheme, key: &str, state: &str) -> Button<'a> {
    let button = Button::new(scheme, &format!("{key} {state}"), "Follow")
        .icon(&icons::PLUS)
        .on_press(nothing);
    match state {
        "off" => button.checked(false),
        "on" => button.checked(true),
        "square" => button.square(),
        "square on" => button.square().checked(true),
        "disabled" => button.disabled(true),
        _ => button,
    }
}

const ROLES: [(&str, Role); 5] = [
    ("surface", Role::Surface),
    ("primary", Role::Primary),
    ("tonal", Role::SecondaryContainer),
    ("tertiary", Role::TertiaryContainer),
    ("error", Role::Error),
];

fn buttons(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut lines = vec![];
    for (name, role) in ROLES {
        let mut group = state.glass.group(name);
        let mut content = line();
        for each in states() {
            content = content.child(
                icon_button(scheme, name, each)
                    .color(role)
                    .size(Size::Medium)
                    .el(&mut group),
            );
        }
        for each in ["rest", "off", "on", "disabled"] {
            content = content.child(
                button(scheme, &format!("{name} words"), each)
                    .color(role)
                    .el(&mut group),
            );
        }
        lines.push(group.el(content));
    }
    let mut group = state.glass.group("odd");
    let content = line()
        .child(
            Button::new(scheme, "long", LONG)
                .size(Size::Medium)
                .on_press(nothing)
                .el(&mut group),
        )
        .child(
            Button::new(scheme, "short", "OK")
                .size(Size::ExtraSmall)
                .on_press(nothing)
                .el(&mut group),
        )
        .child(
            rune::row().w(160.0).child(
                Button::new(scheme, "tight", LONG)
                    .icon(&icons::PLUS)
                    .on_press(nothing)
                    .el(&mut group),
            ),
        )
        .children([Width::Narrow, Width::Uniform, Width::Wide].map(|width| {
            IconButton::new(scheme, &format!("{width:?}"), &icons::PLAY, "Play")
                .size(Size::Large)
                .width(width)
                .on_press(nothing)
                .el(&mut group)
        }));
    lines.push(group.el(content));
    lines
}

fn controls(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut lines = vec![];
    for (name, role) in ROLES {
        let mut group = state.glass.group(name);
        let mut bar = Toolbar::new(scheme, name, name);
        for each in states() {
            bar = bar.item(icon_button(scheme, name, each).color(role));
        }
        for each in ["rest", "on", "disabled"] {
            let words = button(scheme, &format!("{name} words"), each).color(role);
            bar = bar.child(|ground| words.on(ground));
        }
        let bar = bar.el(&mut group);
        lines.push(group.el(rune::row().child(bar)));
    }
    for (key, value, step, disabled) in [
        ("slider", state.volume, None, false),
        (
            "steps",
            (state.volume * 5.0).round() / 5.0,
            Some(0.2),
            false,
        ),
        ("ends", 0.0, None, false),
        ("full", 1.0, Some(0.25), false),
        ("greyed", 0.4, Some(0.2), true),
    ] {
        let mut group = state.glass.group(key);
        let mut slider = Slider::new(key, key, value)
            .width(280.0)
            .disabled(disabled)
            .on_change(|state: &mut State, volume, _| state.volume = volume);
        if let Some(step) = step {
            slider = slider.step(step);
        }
        let switches = [true, false].map(|on| {
            Switch::new(&format!("{key} {on}"), "Switch", on == state.liked)
                .disabled(disabled)
                .on_press(|state: &mut State| state.liked = !state.liked)
        });
        let mut bar = Toolbar::new(scheme, key, key)
            .child(|ground| rune::row().px(8.0).child(slider.on(ground)));
        for switch in switches {
            bar = bar.child(|ground| switch.on(ground));
        }
        let bar = bar.el(&mut group);
        lines.push(group.el(rune::row().child(bar)));
    }
    // The place in a song that plays, in one that does not, at both ends, and standing.
    for (key, value, runs) in [
        ("plays", state.volume, true),
        ("rests", state.volume, false),
        ("begins", 0.03, true),
        ("ends", 1.0, true),
    ] {
        let key = format!("wavy {key}");
        let mut group = state.glass.group(&key);
        let slider = Slider::new(&key, &*key, value)
            .width(280.0)
            .wavy(runs)
            .on_change(|state: &mut State, volume, _| state.volume = volume);
        let bar = Toolbar::new(scheme, &key, &*key)
            .child(|ground| rune::row().px(8.0).child(slider.on(ground)))
            .el(&mut group);
        lines.push(group.el(rune::row().child(bar)));
    }
    lines
}

/// Known and unknown work, on glass and on a card, and sizes beside the usual ones.
fn progress(state: &State, scheme: &Scheme) -> Vec<El> {
    const DONE: [Option<f32>; 6] = [
        Some(0.0),
        Some(0.02),
        Some(0.4),
        Some(0.98),
        Some(1.0),
        None,
    ];
    let waves = |progress: Progress, wavy: bool| if wavy { progress.wavy() } else { progress };
    let bar = |name: &str, value: Option<f32>| {
        Progress::linear(&format!("{name} bar {value:?}"), "Download").value(value)
    };
    let ring = |name: &str, value: Option<f32>| {
        Progress::circular(&format!("{name} ring {value:?}"), "Download").value(value)
    };
    let column = |name: &str, wavy: bool, ground: &Ground<'_>| {
        let on = |progress| waves(progress, wavy).on(ground);
        let other = format!("{name} other");
        let sizes = [
            ring(&other, Some(0.6)).size(24.0),
            ring(&other, None).size(16.0),
            ring(&other, Some(0.7)).size(96.0),
            bar(&other, Some(0.5)).size(64.0),
        ];
        rune::col()
            .gap(28.0)
            .child(
                rune::col()
                    .gap(20.0)
                    .children(DONE.map(|value| on(bar(name, value)))),
            )
            .child(line().children(DONE.map(|value| on(ring(name, value)))))
            .child(line().children(sizes.map(on)))
    };
    let all = |name: &str, ground: &Ground<'_>| {
        rune::row()
            .padding(28.0)
            .gap(36.0)
            .items_start()
            .child(column(name, false, ground))
            .child(column(&format!("{name} wavy"), true, ground))
    };
    let mut group = state.glass.group("progress");
    let piece = group.piece("card", scheme.glass()).radius(28.0);
    let ground = Ground::of(scheme, &piece);
    let content = all("glass", &ground);
    let glass = piece.child(content).el();
    let page = Fill {
        color: scheme.surface,
        ink: scheme.on_surface,
    };
    let solid = Ground::solid(scheme, &state.glass, page);
    let card = rune::row()
        .radius(28.0)
        .fill(page.color)
        .child(all("page", &solid));
    vec![group.el(rune::row().child(glass)), card]
}

/// One of several and each by itself, on glass and on a card.
fn choices(state: &State, scheme: &Scheme) -> Vec<El> {
    let all = |name: &str, ground: &Ground<'_>| {
        let radio = |key: &str| {
            RadioGroup::new(&format!("{name} {key}"), "Sort by", state.span)
                .item("Title")
                .item("Date added")
                .item(LONG)
                .on_choose(|state: &mut State, span, _| state.span = span)
        };
        let check = |key: &str, words: &str, on: bool| {
            Checkbox::new(&format!("{name} {key}"), words, on)
                .on_press(|state: &mut State| state.liked = !state.liked)
        };
        let radios = rune::row()
            .gap(24.0)
            .items_start()
            .child(radio("sort").on(ground))
            .child(radio("greyed").disabled(true).on(ground).w(180.0));
        let checks = rune::row()
            .gap(24.0)
            .child(check("on", "Liked", state.liked).on(ground))
            .child(check("off", "Played", !state.liked).on(ground))
            .child(check("greyed", "Mine", true).disabled(true).on(ground))
            .child(check("none", "Lent", false).disabled(true).on(ground));
        rune::col()
            .padding(28.0)
            .gap(16.0)
            .child(radios)
            .child(checks)
    };
    let mut group = state.glass.group("choices");
    let piece = group.piece("card", scheme.glass()).radius(28.0);
    let ground = Ground::of(scheme, &piece);
    let content = all("glass", &ground);
    let glass = piece.child(content).el();
    let page = Fill {
        color: scheme.surface,
        ink: scheme.on_surface,
    };
    let solid = Ground::solid(scheme, &state.glass, page);
    let card = rune::row()
        .radius(28.0)
        .fill(page.color)
        .child(all("page", &solid));
    vec![group.el(rune::row().child(glass)), card]
}

/// Badges on buttons of glass and on a bar, chosen or not, small and large, both ways.
fn badges(state: &State, scheme: &Scheme) -> El {
    let button = |key: &str, count: u32| {
        let badge = match count {
            0 => Badge::dot("New"),
            count => Badge::count(count, format!("{count} new")),
        };
        IconButton::new(scheme, key, &icons::LIST, "Queue")
            .badge(badge)
            .on_press(|_: &mut State| {})
    };
    let mut content = line();
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut group = state.glass.group(&format!("badges {direction:?}"));
        let bar = Toolbar::new(scheme, "bar", "Queues")
            .item(button("dot", 0))
            .item(button("some", 12))
            .item(button("on", 4).checked(true))
            .item(button("dot on", 0).checked(true))
            .item(button("off", 7).disabled(true))
            .el(&mut group);
        let row = rune::row().gap(8.0).dir(direction).items_center();
        let row = row
            .child(bar)
            .child(button("glass", 0).el(&mut group))
            .child(button("large", 100).size(Size::Medium).el(&mut group))
            .child(button("red", 1).color(Role::Error).el(&mut group));
        content = content.child(group.el(row));
    }
    content
}

fn places(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut lines = vec![];
    let names = ["Home", "Search", "Albums", LONG, "You", "Radio", "More"];
    let signs = [
        &icons::HOME_LINE,
        &icons::SEARCH,
        &icons::DISC_LINE,
        &icons::HEART_LINE,
        &icons::PERSON_LINE,
        &icons::SOUND,
        &icons::MORE,
    ];
    let mut content = line();
    for count in [1, 3, 5] {
        let mut group = state.glass.group(&format!("bar {count}"));
        let mut bar = NavigationBar::new(scheme, "bar", "Places", state.place);
        for (name, icon) in names.into_iter().zip(signs).take(count) {
            bar = bar.item(icon, icon, name);
            bar = match name {
                "Home" => bar.badge(Badge::dot("Something new")),
                "Search" => bar.badge(Badge::count(3, "3 found")),
                "Albums" => bar.badge(Badge::count(128, "128 new")),
                _ => bar.badge(Badge::count(0, "Nothing new")),
            };
        }
        let bar = bar.on_choose(&mut group, |state: &mut State, place, _| {
            state.place = place;
        });
        content = content.child(group.el(rune::row().child(bar)));
    }
    lines.push(content);
    lines.push(badges(state, scheme));
    for (key, names, width) in [
        ("two", &["Day", "Week"][..], 96.0),
        ("five", &["New", "Played", "Liked", "Mine", "All"][..], 72.0),
        ("long", &[LONG, "Kurz", LONG][..], 140.0),
        ("one", &["Alone"][..], 96.0),
    ] {
        let mut group = state.glass.group(key);
        let mut spans = Segments::new(scheme, key, key, state.span).item_width(width);
        for (index, name) in names.iter().enumerate() {
            spans = if index == 1 {
                spans.icon_item(&icons::LIST, *name)
            } else {
                spans.item(*name)
            };
        }
        let spans = spans.on_choose(&mut group, |state: &mut State, span, _| state.span = span);
        lines.push(group.el(rune::row().child(spans)));
    }
    let mut content = line();
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut group = state.glass.group(&format!("rail {direction:?}"));
        let mut rail = NavigationRail::new(scheme, "rail", "Places", state.place);
        for (name, icon) in names.into_iter().zip(signs).take(4) {
            rail = rail.item(icon, icon, name);
        }
        let rail = rail.badge(Badge::count(5, "5 new")).on_choose(
            &mut group,
            |state: &mut State, place, _| {
                state.place = place;
            },
        );
        content = content.child(group.el(rune::row().dir(direction).child(rail)));
    }
    lines.push(content);
    lines
}

fn menus(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut group = state.glass.group("menus");
    let button = |key: &str| {
        IconButton::new(scheme, key, &icons::MORE, "More")
            .size(Size::Medium)
            .on_press(|state: &mut State| state.more = !state.more)
    };
    let menu = |key: &str| {
        Menu::new(
            scheme,
            &format!("{key} menu"),
            button(key),
            state.more && !state.panel,
        )
        .at_start()
        .on_choose(|state: &mut State, place, _| state.place = place)
        .on_dismiss(|state: &mut State| state.more = false)
    };
    let plain = menu("plain")
        .item(MenuItem::new("Rename").hint("F2"))
        .item(MenuItem::new("Move").disabled(true))
        .item(MenuItem::new(LONG).hint("Ctrl+Shift+B"))
        .item(MenuItem::new("Delete").apart())
        .el(&mut group);
    let icons = menu("icons")
        .item(
            MenuItem::new("Albums")
                .icon(&icons::DISC)
                .checked(state.place == 0),
        )
        .item(MenuItem::new("Songs").checked(state.place == 1).hint("S"))
        .item(
            MenuItem::new("Lists")
                .icon(&icons::LIST)
                .checked(state.place == 2)
                .disabled(true),
        )
        .item(MenuItem::new("Refresh").apart().hint("R"))
        .el(&mut group);
    let mut long = menu("long").max_height(264.0);
    for index in 0..9 {
        let name = format!("Chapter {}", index + 1);
        long = long.item(MenuItem::new(name).checked(state.place == index));
    }
    let long = long.el(&mut group);
    let mut up = menu("up").above();
    for (icon, name) in [(&icons::LIST, "Queue"), (&icons::DISC, "Album")] {
        up = up.item(MenuItem::new(name).icon(icon));
    }
    let up = up.el(&mut group);
    // A menu takes the room of its button alone. All are open here, so each gets room below it.
    let row = |menus: [El; 2], height: f32| {
        let places = menus.map(|menu| rune::row().size(224.0, height).items_start().child(menu));
        line().items_start().children(places)
    };
    let all = rune::col()
        .gap(32.0)
        .child(row([plain, icons], 274.0))
        .child(row([long, up.pt(112.0)], 292.0));
    vec![group.el(all)]
}

fn messages(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut lines = vec![];
    let long = "The conversation was moved to the archive, and can be found there for thirty days";
    for (key, words, action, close, width) in [
        ("plain", "Saved", None, false, 344.0),
        ("answer", "Added to the queue", Some("Undo"), true, 344.0),
        ("long", long, Some("Undo"), true, 344.0),
        ("german", long, Some("Rückgängig machen"), false, 344.0),
        ("narrow", long, Some("Undo"), true, 240.0),
    ] {
        let mut group = state.glass.group(key);
        let mut message = Snackbar::new(scheme, key, words, true).width(width);
        if let Some(action) = action {
            message = message.action(action, nothing);
        }
        if close {
            message = message.dismiss("Dismiss", nothing);
        }
        let message = message.el(&mut group);
        lines.push(group.el(rune::row().child(message)));
    }
    let mut group = state.glass.group("fabs");
    let fab = Fab::new(scheme, "fab", &icons::EDIT, LONG)
        .extended()
        .on_press(nothing)
        .el(&mut group);
    lines.push(group.el(rune::row().child(fab)));
    lines.push(parts::create(state, scheme));
    lines
}

fn fields(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut lines = vec![];
    let person = |key: &str| {
        IconButton::new(scheme, key, &icons::PERSON, "Account")
            .color(Role::Primary)
            .on_press(nothing)
    };
    let back = IconButton::new(scheme, "back", &icons::BACK, "Back").on_press(nothing);
    let bar = |key: &str, label: &str| {
        SearchBar::new(scheme, key, label, &state.words)
            .on_edit(|state: &mut State| &mut state.words)
            .clear("Clear")
    };
    let empty = TextEdit::default();
    let bars = [
        bar("own", "Search in music"),
        bar("account", "Search in music").trailing(person("person")),
        bar("narrow", LONG).leading(back).width(240.0),
        SearchBar::new(scheme, "empty", "Search in music", &empty),
        SearchBar::new(scheme, "long", LONG, &empty)
            .trailing(person("other person"))
            .width(240.0),
    ];
    for (index, bar) in bars.into_iter().enumerate() {
        let mut group = state.glass.group(&format!("search {index}"));
        let bar = bar.el(&mut group);
        lines.push(group.el(rune::row().child(bar)));
    }
    lines
}

fn groups(state: &State, scheme: &Scheme) -> Vec<El> {
    let mut lines = vec![];
    for size in [
        Size::ExtraSmall,
        Size::Small,
        Size::Medium,
        Size::Large,
        Size::ExtraLarge,
    ] {
        let mut group = state.glass.group(&format!("{size:?}"));
        let name = |what: &str| format!("{size:?} {what}");
        let buttons = ButtonGroup::new("Actions")
            .size(size)
            .item(icon_button(scheme, &name("row"), "rest"))
            .item(icon_button(scheme, &name("row"), "on"))
            .item(icon_button(scheme, &name("row"), "square").width(Width::Narrow))
            .el(&mut group);
        let split = |key: &str| {
            SplitButton::new(scheme, &name(key), "Send", "More ways")
                .icon(&icons::EDIT)
                .size(size)
                .on_press(nothing)
                .on_more(|state: &mut State| state.more = !state.more)
        };
        let quiet = split("quiet").el(&mut group);
        let greyed = split("greyed").disabled(true).el(&mut group);
        let mut content = line().gap(32.0).child(buttons).child(quiet).child(greyed);
        if size == Size::Small {
            let menu = Menu::new(
                scheme,
                "ways",
                split("open").color(Role::Primary),
                state.more,
            )
            .item(MenuItem::new("Tomorrow"))
            .item(MenuItem::new("On Monday"))
            .on_dismiss(|state: &mut State| state.more = false)
            .el(&mut group);
            content = content.child(menu);
        }
        lines.push(group.el(content));
    }
    // A group for each size: one of glass has sixteen pieces.
    let [small, large] = [
        &[Size::ExtraSmall, Size::Small, Size::Medium][..],
        &[Size::Large, Size::ExtraLarge],
    ]
    .map(|sizes| line().children(sizes.iter().map(|size| connected(state, scheme, *size))));
    lines.push(small);
    lines.push(large);
    lines
}

/// A choice and a row of tools, as buttons that together have the shape of one.
fn connected(state: &State, scheme: &Scheme, size: Size) -> El {
    let mut group = state.glass.group(&format!("{size:?} connected"));
    let key = |what: &str| format!("{size:?} {what}");
    let mut speeds = ButtonGroup::new("Speed").size(size).connected().choice();
    for (index, speed) in ["1x", "1.5x", "2x"].into_iter().enumerate() {
        speeds = speeds.button(
            Button::new(scheme, &key(speed), speed)
                .checked(state.span == index)
                .on_press(move |state: &mut State| state.span = index),
        );
    }
    let like = IconButton::new(scheme, &key("like"), &icons::HEART_LINE, "Like")
        .icon_checked(&icons::HEART)
        .checked(state.liked)
        .on_press(|state: &mut State| state.liked = !state.liked);
    let rate = IconButton::new(scheme, &key("rate"), &icons::STAR_LINE, "Rate")
        .icon_checked(&icons::STAR)
        .checked(state.rated)
        .on_press(|state: &mut State| state.rated = !state.rated);
    let queue = IconButton::new(scheme, &key("queue"), &icons::LIST, "Queue").on_press(nothing);
    let tools = ButtonGroup::new("Song")
        .size(size)
        .connected()
        .item(like)
        .item(rate)
        .item(queue)
        .el(&mut group);
    let mut content = line();
    // Both of the largest are wider than the window.
    if size != Size::ExtraLarge {
        content = content.child(speeds.el(&mut group));
    }
    group.el(content.child(tools))
}
