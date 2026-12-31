//! The components that move, each in a group of its own.

use rune::{Color, El};
use rusty_glass::components::{
    Button, ButtonGroup, Dialog, Fab, FabMenu, IconButton, Menu, MenuItem, NavigationBar, Progress,
    SearchBar, Segments, Size, Slider, Snackbar, SplitButton, Switch, Toolbar,
};
use rusty_glass::material3::Seed;

use crate::{State, icons};

/// A round button with four actions over it.
pub(crate) fn fab(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("fab");
    let menu = FabMenu::new(&scheme, "main", &icons::PLUS, "Create", state.out)
        .item(&icons::DISC, "Album")
        .item(&icons::LIST, "Playlist")
        .item(&icons::PHOTO, "Cover")
        .item(&icons::EDIT, "Note")
        .on_toggle(|state: &mut State| state.out = !state.out)
        .on_choose(|_: &mut State, _, _| {})
        .el(&mut group);
    group.el(rune::row().child(menu))
}

/// A bar whose action parts from it, and a message that comes out over it.
pub(crate) fn bar(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("bar");
    let toggle = IconButton::new(&scheme, "main", &icons::HEART, "Like")
        .on_press(|state: &mut State| state.out = !state.out);
    let quiet =
        |key, icon, label| IconButton::new(&scheme, key, icon, label).on_press(|_: &mut State| {});
    let edit = Fab::new(&scheme, "edit", &icons::EDIT, "Edit").on_press(|_: &mut State| {});
    let bar = Toolbar::new(&scheme, "bar", "Tools")
        .item(toggle)
        .item(quiet("list", &icons::LIST, "List"))
        .item(quiet("sound", &icons::SOUND, "Sound"))
        .action(edit, state.out)
        .el(&mut group);
    let message = Snackbar::new(&scheme, "message", "Added to your songs", state.out)
        .width(248.0)
        .behind("bar")
        .action("Undo", |_: &mut State| {})
        .el(&mut group);
    group.el(rune::col()
        .items_center()
        .gap(8.0)
        .child(message)
        .child(bar))
}

/// A menu that opens as one panel.
pub(crate) fn panel(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("panel");
    let button = IconButton::new(&scheme, "main", &icons::MORE, "More")
        .on_press(|state: &mut State| state.out = !state.out);
    let menu = Menu::new(&scheme, "lines", button, state.out)
        .item(MenuItem::new("Add to queue").icon(&icons::LIST))
        .item(MenuItem::new("Go to album").icon(&icons::DISC))
        .item(MenuItem::new("Appearance").icon(&icons::PALETTE).apart())
        .on_choose(|_: &mut State, _, _| {})
        .on_dismiss(|state: &mut State| state.out = false)
        .el(&mut group);
    group.el(rune::row().child(menu))
}

/// Buttons that give way to the one that is pressed.
pub(crate) fn row(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("row");
    let button =
        |key, icon, label| IconButton::new(&scheme, key, icon, label).on_press(|_: &mut State| {});
    let row = ButtonGroup::new("Song")
        .size(Size::Medium)
        .item(button("first", &icons::HEART, "Like"))
        .item(button("second", &icons::LIST, "List"))
        .item(button("third", &icons::SOUND, "Sound"))
        .item(button("fourth", &icons::EDIT, "Edit"))
        .el(&mut group);
    group.el(rune::row().child(row))
}

/// A choice whose buttons have the shape of one, and keep their places under a press.
pub(crate) fn speeds(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("speeds");
    let mut speeds = ButtonGroup::new("Speed").connected().choice();
    for (index, name) in ["1x", "1.5x", "2x"].into_iter().enumerate() {
        speeds = speeds.button(
            Button::new(&scheme, name, name)
                .checked(state.page == index)
                .on_press(move |state: &mut State| state.page = index),
        );
    }
    let speeds = speeds.el(&mut group);
    group.el(rune::row().child(speeds))
}

/// What lies on glass: three choices, and a bar with a switch and a slider.
pub(crate) fn controls(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("controls");
    let spans = Segments::new(&scheme, "span", "Span", state.page)
        .item("Day")
        .item("Week")
        .item("Month")
        .on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    let bar = Toolbar::new(&scheme, "options", "Options")
        .child(|ground| {
            let switch = Switch::new("switch", "Grid", state.out);
            let switch = switch.on_press(|state: &mut State| state.out = !state.out);
            switch.on(ground)
        })
        .child(|ground| {
            let slider = Slider::new("slider", "Volume", state.level).width(160.0);
            let slider = slider.on_change(|state: &mut State, level, _| state.level = level);
            slider.on(ground)
        })
        .el(&mut group);
    group.el(rune::col().gap(12.0).child(spans).child(bar))
}

/// A message that is as wide as the bar it comes out of, with two buttons.
pub(crate) fn message(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("message");
    let toggle = IconButton::new(&scheme, "main", &icons::HEART, "Like")
        .on_press(|state: &mut State| state.out = !state.out);
    let mut bar = Toolbar::new(&scheme, "bar", "Tools").item(toggle);
    for (key, icon) in [
        ("list", &icons::LIST),
        ("sound", &icons::SOUND),
        ("note", &icons::EDIT),
        ("disc", &icons::DISC),
    ] {
        bar = bar.item(IconButton::new(&scheme, key, icon, key).on_press(|_: &mut State| {}));
    }
    let bar = bar.el(&mut group);
    let message = Snackbar::new(&scheme, "message", "Song removed", state.out)
        .width(264.0)
        .behind("bar")
        .action("Undo", |_: &mut State| {})
        .dismiss("Close", |state: &mut State| state.out = false)
        .el(&mut group);
    group.el(rune::col()
        .items_center()
        .gap(8.0)
        .child(message)
        .child(bar))
}

pub(crate) fn places(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("places");
    let mut bar = NavigationBar::new(&scheme, "places", "Places", state.page);
    for (icon, name) in [
        (&icons::LIST, "Songs"),
        (&icons::DISC, "Albums"),
        (&icons::STAR, "Artists"),
        (&icons::HEART, "Mixes"),
    ] {
        bar = bar.item(icon, icon, name);
    }
    let bar = bar.on_choose(&mut group, |state: &mut State, page, _| state.page = page);
    group.el(rune::row().child(bar))
}

/// A button, and the question it leads to.
pub(crate) fn question(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("question");
    let button = Button::new(&scheme, "main", "Remove").on_press(|state: &mut State| {
        state.out = true;
    });
    let button = button.el(&mut group);
    let answer = |key, words| {
        Button::new(&scheme, key, words).on_press(|state: &mut State| state.out = false)
    };
    let question = Dialog::new(
        &scheme,
        &state.glass,
        "ask",
        "Remove this album?",
        state.out,
    )
    .text("Its twelve songs leave this device.")
    .action(answer("keep", "Keep it"))
    .action(answer("remove", "Remove"))
    .on_dismiss(|state: &mut State| state.out = false)
    .el();
    let button = group.el(rune::row().child(button));
    rune::el()
        .w_full()
        .h_full()
        .child(rune::row().absolute(16.0, 16.0).child(button))
        .child(question)
}

/// Two buttons in one, and the menu of the second.
pub(crate) fn split(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("split");
    let button = SplitButton::new(&scheme, "song", "Play", "More")
        .icon(&icons::PLAY)
        .on_press(|_: &mut State| {})
        .on_more(|state: &mut State| state.out = !state.out);
    let menu = Menu::new(&scheme, "lines", button, state.out)
        .item(MenuItem::new("Play next").icon(&icons::LIST))
        .item(MenuItem::new("Shuffle").icon(&icons::DISC))
        .on_choose(|_: &mut State, _, _| {})
        .on_dismiss(|state: &mut State| state.out = false)
        .el(&mut group);
    group.el(rune::row().child(menu))
}

/// Work that takes a while, as a bar and as a ring.
pub(crate) fn work(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("work");
    let bar = Toolbar::new(&scheme, "bar", "Work")
        .child(|ground| {
            let line = Progress::linear("line", "Download").value(state.done);
            line.size(160.0).on(ground)
        })
        .child(|ground| {
            let ring = Progress::circular("ring", "Download").value(state.done);
            ring.on(ground)
        })
        .el(&mut group);
    group.el(rune::row().child(bar))
}

/// Waves: the place in a song that plays while it is `out`, and work.
pub(crate) fn waves(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("waves");
    let sign = if state.out {
        &icons::PAUSE
    } else {
        &icons::PLAY
    };
    let play = IconButton::new(&scheme, "main", sign, "Play")
        .on_press(|state: &mut State| state.out = !state.out);
    let place = Slider::new("slider", "Place in the song", state.level)
        .width(188.0)
        .wavy(state.out)
        .on_change(|state: &mut State, level, _| state.level = level);
    let player = Toolbar::new(&scheme, "player", "Player")
        .item(play)
        .child(|ground| rune::row().px(8.0).child(place.on(ground)))
        .el(&mut group);
    let work = Toolbar::new(&scheme, "bar", "Work")
        .child(|ground| {
            let line = Progress::linear("line", "Download").value(state.done);
            line.size(160.0).wavy().on(ground)
        })
        .child(|ground| {
            let ring = Progress::circular("ring", "Download").value(state.done);
            ring.wavy().on(ground)
        })
        .el(&mut group);
    group.el(rune::col().gap(12.0).child(player).child(work))
}

pub(crate) fn search(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(state.dark);
    let mut group = state.glass.group("search");
    let bar = SearchBar::new(&scheme, "search", "Search in music", &state.words)
        .width(280.0)
        .on_edit(|state: &mut State| &mut state.words)
        .clear("Clear")
        .el(&mut group);
    group.el(rune::row().child(bar))
}
