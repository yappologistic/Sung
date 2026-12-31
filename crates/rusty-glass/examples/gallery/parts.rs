//! What floats over the wall. Every function is one group of glass, made of the crate's components.

use rune::{Color, Direction, El, Tx};
use rusty_glass::components::{
    Button, Checkbox, Dialog, Fab, FabMenu, FabSize, Ground, IconButton, Menu, MenuItem,
    NavigationBar, NavigationRail, RadioGroup, Segments, Size, Slider, Snackbar, Switch, Toolbar,
    Width,
};
use rusty_glass::material3::{Role, Scheme, type_scale};
use rusty_glass::{Glass, Group};

use crate::{Asks, SEEDS, State, icons};

const PLACES: [(&rune::Icon, &rune::Icon, &str); 4] = [
    (&icons::HOME_LINE, &icons::HOME, "Home"),
    (&icons::SEARCH, &icons::SEARCH, "Search"),
    (&icons::DISC_LINE, &icons::DISC, "Albums"),
    (&icons::PERSON_LINE, &icons::PERSON, "You"),
];

/// Where one is, at the side of a wide window.
pub(crate) fn rail(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("rail");
    let mut rail = NavigationRail::new(scheme, "places", "Places", state.place);
    for (line, filled, name) in PLACES {
        rail = rail.item(line, filled, name);
    }
    let rail = rail.on_choose(&mut group, |state: &mut State, place, _| {
        state.place = place;
    });
    group.el(rune::row().child(rail))
}

/// The same at the foot of a narrow one, with the message that comes out of it.
pub(crate) fn bar(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("bar");
    let mut bar = NavigationBar::new(scheme, "places", "Places", state.place);
    for (line, filled, name) in PLACES {
        bar = bar.item(line, filled, name);
    }
    let bar = bar.on_choose(&mut group, |state: &mut State, place, _| {
        state.place = place;
    });
    let message = message(state, scheme)
        .width(328.0)
        .behind("places")
        .el(&mut group);
    group.el(rune::col()
        .items_center()
        .gap(8.0)
        .child(message)
        .child(bar))
}

pub(crate) fn spans(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("spans");
    let spans = Segments::new(scheme, "span", "Sort by", state.span)
        .item("New")
        .item("Played")
        .item("Liked")
        .on_choose(&mut group, |state: &mut State, span, _| state.span = span);
    group.el(rune::row().child(spans))
}

/// A menu, and the switches of the gallery itself, which come out of the same button.
pub(crate) fn more(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("more");
    let button = IconButton::new(scheme, "more", &icons::MORE, "More")
        .size(Size::Medium)
        .on_press(|state: &mut State| {
            state.more = !state.panel;
            state.panel = false;
        });
    let menu = Menu::new(scheme, "more menu", button, state.more)
        .item(MenuItem::new("Add to queue").icon(&icons::LIST).hint("Q"))
        .item(MenuItem::new("Add to playlist").icon(&icons::PLUS))
        .item(
            MenuItem::new("Go to album")
                .icon(&icons::DISC)
                .disabled(true),
        )
        .item(MenuItem::new("Appearance").icon(&icons::PALETTE).apart())
        .on_choose(|state: &mut State, line, _| {
            state.more = false;
            if line == 3 {
                state.panel = true;
            } else {
                state.told = true;
            }
        })
        .on_dismiss(|state: &mut State| state.more = false)
        .el(&mut group);
    let panel = appearance(state, scheme, &mut group);
    // Glass is drawn only within its group, so that has to have room for the panel.
    let content = rune::row()
        .size(320.0, 344.0)
        .justify_end()
        .child(menu)
        .child(panel.pin(None, Some(64.0), Some(0.0), None));
    group.el(content)
}

/// Previous and next come out from behind play.
pub(crate) fn transport(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("transport");
    let side = |key, icon, label| {
        IconButton::new(scheme, key, icon, label)
            .size(Size::Large)
            .width(Width::Narrow)
            .behind("play")
            .shown(state.playing)
            .on_press(|_: &mut State| {})
    };
    let (icon, label) = if state.playing {
        (&icons::PAUSE, "Pause")
    } else {
        (&icons::PLAY, "Play")
    };
    let mut play = IconButton::new(scheme, "play", icon, label)
        .size(Size::Large)
        .width(Width::Wide)
        .color(Role::Primary)
        .on_press(|state: &mut State| state.playing = !state.playing);
    if state.playing {
        play = play.square();
    }
    let back = side("back", &icons::BACK, "Previous").el(&mut group);
    let play = play.el(&mut group);
    let next = side("next", &icons::NEXT, "Next").el(&mut group);
    group.el(rune::row()
            // It is the tape that runs to the right, and not the words.
            .dir(Direction::Ltr)
            .gap(8.0).child(back).child(play).child(next))
}

/// Clear glass is for a bold symbol over a picture.
pub(crate) fn expand(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("expand");
    let button = IconButton::new(scheme, "expand", &icons::EXPAND, "Full screen")
        .size(Size::Medium)
        .glass(Glass::clear())
        .on_press(|_: &mut State| {})
        .el(&mut group);
    group.el(rune::row().child(button))
}

/// Tools for what is chosen, the action that parts from them, and the message out of them.
pub(crate) fn tools(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("tools");
    let like = IconButton::new(scheme, "like", &icons::HEART_LINE, "Like")
        .icon_checked(&icons::HEART)
        .checked(state.liked)
        .on_press(|state: &mut State| state.liked = !state.liked);
    let rate = IconButton::new(scheme, "rate", &icons::STAR_LINE, "Rate")
        .icon_checked(&icons::STAR)
        .checked(state.rated)
        .on_press(|state: &mut State| state.rated = !state.rated);
    let queue =
        IconButton::new(scheme, "queue", &icons::LIST, "Queue").on_press(|_: &mut State| {});
    let album = IconButton::new(scheme, "album", &icons::DISC, "Album")
        .disabled(true)
        .on_press(|_: &mut State| {});
    let volume = Slider::new("volume", "Volume", state.volume)
        .width(168.0)
        .on_change(|state: &mut State, volume, _| state.volume = volume);
    let add = Fab::new(scheme, "add", &icons::LIST_ADD, "Add to the queue").on_press(
        |state: &mut State| {
            state.told = !state.told;
        },
    );
    let bar = Toolbar::new(scheme, "tools", "Song")
        .item(like)
        .item(rate)
        .item(queue)
        .item(album);
    let bar = bar
        .child(|ground| {
            rune::row()
                .items_center()
                .gap(12.0)
                .px(8.0)
                .child(
                    rune::icon(&icons::SOUND, 24.0)
                        .mirror_in_rtl()
                        .live_text_color(ground.ink()),
                )
                .child(volume.on(ground))
        })
        .action(add, state.liked)
        .el(&mut group);
    let message = message(state, scheme).behind("tools").el(&mut group);
    group.el(rune::col()
        .items_center()
        .gap(8.0)
        .child(message)
        .child(bar))
}

fn message<'a>(state: &State, scheme: &'a Scheme) -> Snackbar<'a> {
    Snackbar::new(scheme, "message", "Added to the queue", state.told)
        .action("Undo", |state: &mut State| state.told = false)
        .dismiss("Dismiss", |state: &mut State| state.told = false)
}

pub(crate) fn create(state: &State, scheme: &Scheme) -> El {
    let mut group = state.glass.group("create");
    let menu = FabMenu::new(scheme, "create", &icons::PLUS, "Create", state.create)
        .item(&icons::LIST, "Playlist")
        .item(&icons::PHOTO, "Cover")
        .item(&icons::EDIT, "Note")
        .on_toggle(|state: &mut State| state.create = !state.create)
        .on_choose(|state: &mut State, _, _| state.create = false)
        .el(&mut group);
    group.el(rune::row().child(menu))
}

/// A piece of the app's own, with Material's controls on it.
fn appearance(state: &State, scheme: &Scheme, group: &mut Group) -> El {
    let glass = scheme.glass();
    let piece = group
        .piece("appearance", glass)
        .size(320.0, 280.0)
        .radius(32.0)
        .behind("more")
        .opens()
        .shown(state.panel);
    let ground = Ground::new(scheme, &state.glass, glass, &piece.ink());
    let words = |words: &'static str| {
        rune::text(words)
            .font(type_scale::BODY_LARGE)
            .live_text_color(ground.ink())
    };
    let line = |name: &'static str, control: El| {
        rune::row()
            .w_full()
            .items_center()
            .justify_between()
            .child(words(name))
            .child(control)
    };
    let dark = Switch::new("dark", "Dark theme", state.dark)
        .on_press(|state: &mut State| state.dark = !state.dark);
    let still = Switch::new("still", "Less motion", state.still)
        .on_press(|state: &mut State| state.still = !state.still);
    let amount = Slider::new("strength", "How much glass", state.strength)
        .width(148.0)
        .on_change(|state: &mut State, strength, _| state.strength = strength);
    let seeds = SEEDS.iter().enumerate().map(|(index, seed)| {
        let chosen = state.seed == index;
        rune::row()
            .key(format!("seed {index}"))
            .size(48.0, 48.0)
            .center()
            .role("radio")
            .label(seed.1)
            .checked(chosen)
            .focus_selected(chosen)
            .focusable(true)
            .radius(24.0)
            .focus_ring(2.0, -2.0, ground.line())
            .on_press(move |state: &mut State, _: &mut Tx| state.seed = index)
            .child(
                rune::row()
                    .size(32.0, 32.0)
                    .center()
                    .radius(16.0)
                    .fill(Color::srgb(seed.0))
                    .border(2.0, ground.line())
                    .children(
                        chosen.then(|| rune::el().size(12.0, 12.0).radius(6.0).fill(Color::WHITE)),
                    ),
            )
    });
    // What is seen of them is smaller than their targets, and begins and ends where the lines do.
    let seeds = rune::row()
        .w_full()
        .px(16.0)
        .justify_between()
        .role("radiogroup")
        .label("Seed")
        .focus_group()
        .children(seeds);
    let lines = rune::col()
        .w_full()
        .px(24.0)
        .child(
            rune::row().h(40.0).items_center().child(
                rune::text("Appearance")
                    .font(type_scale::TITLE_LARGE_EMPHASIZED)
                    .live_text_color(ground.ink()),
            ),
        )
        .child(line("Dark theme", dark.on(&ground)))
        .child(line("Less motion", still.on(&ground)))
        .child(line("Glass", amount.on(&ground)));
    let content = rune::col().w_full().py(16.0).child(lines).child(seeds);
    let panel = piece.child(content).el();
    if !state.panel {
        return panel;
    }
    panel
        .role("dialog")
        .label("Appearance")
        .modal(true, |state: &mut State| state.panel = false)
}

/// Every size of the buttons, and a toolbar that stands.
pub(crate) fn sizes(state: &State, scheme: &Scheme) -> El {
    const SIZES: [Size; 5] = [
        Size::ExtraSmall,
        Size::Small,
        Size::Medium,
        Size::Large,
        Size::ExtraLarge,
    ];
    let line = || rune::row().items_center().gap(16.0);
    let mut group = state.glass.group("icon sizes");
    let mut named = state.glass.group("word sizes");
    let mut floating = state.glass.group("fab sizes");
    let (mut round, mut square, mut words, mut fabs) = (line(), line(), line(), line());
    for size in SIZES {
        let name = |what: &str| format!("{size:?} {what}");
        let quiet = IconButton::new(scheme, &name("round"), &icons::HEART, "Like")
            .size(size)
            .on_press(|_: &mut State| {});
        let strong = IconButton::new(scheme, &name("square"), &icons::HEART, "Like")
            .size(size)
            .width(Width::Narrow)
            .color(Role::Primary)
            .square()
            .on_press(|_: &mut State| {});
        let play = Button::new(scheme, &name("words"), "Play")
            .size(size)
            .icon(&icons::PLAY)
            .color(Role::TertiaryContainer)
            .on_press(|_: &mut State| {});
        round = round.child(quiet.el(&mut group));
        square = square.child(strong.el(&mut group));
        words = words.child(play.el(&mut named));
    }
    for size in [FabSize::Baseline, FabSize::Medium, FabSize::Large] {
        let name = |what: &str| format!("{size:?} {what}");
        let fab = Fab::new(scheme, &name("fab"), &icons::EDIT, "Write")
            .size(size)
            .on_press(|_: &mut State| {});
        let wide = Fab::new(scheme, &name("wide fab"), &icons::EDIT, "Write")
            .size(size)
            .color(Role::TertiaryContainer)
            .extended()
            .on_press(|_: &mut State| {});
        fabs = fabs
            .child(fab.el(&mut floating))
            .child(wide.el(&mut floating));
    }
    let tool =
        |key, icon, label| IconButton::new(scheme, key, icon, label).on_press(|_: &mut State| {});
    let mut standing = state.glass.group("standing");
    let volume = Slider::new("volume", "Volume", state.volume)
        .step(0.1)
        .width(160.0)
        .on_change(|state: &mut State, volume, _| state.volume = volume);
    let bar = Toolbar::new(scheme, "standing", "Song")
        .vertical()
        .item(tool("like", &icons::HEART, "Like").checked(true))
        .item(tool("rate", &icons::STAR_LINE, "Rate"))
        .item(tool("queue", &icons::LIST, "Queue"))
        .item(tool("album", &icons::DISC, "Album").disabled(true))
        .child(|ground| rune::col().py(8.0).child(volume.on(ground)))
        .action(Fab::new(scheme, "add", &icons::PLUS, "Add"), true)
        .el(&mut standing);
    let lines = rune::col()
        .gap(24.0)
        .child(group.el(rune::row().gap(48.0).child(round).child(square)))
        .child(named.el(words))
        .child(floating.el(fabs));
    rune::row()
        .gap(48.0)
        .items_center()
        .child(standing.el(bar))
        .child(lines)
}

/// A question with two answers.
pub(crate) fn question(state: &State, scheme: &Scheme) -> El {
    let answer = |key: &str, words: &str| {
        Button::new(scheme, key, words).on_press(|state: &mut State| state.asks = Asks::Nothing)
    };
    let open = state.asks == Asks::Question;
    Dialog::new(scheme, &state.glass, "question", "Remove this album?", open)
        .icon(&icons::DISC)
        .text("Its twelve songs leave this device. What you have rated stays as it is.")
        .action(answer("keep", "Keep it"))
        .action(answer("remove", "Remove"))
        .on_dismiss(|state: &mut State| state.asks = Asks::Nothing)
        .el()
}

/// Choices that take effect with the answer.
pub(crate) fn sorting(state: &State, scheme: &Scheme) -> El {
    let by = RadioGroup::new("by", "Sort by", state.span)
        .item("Title")
        .item("Artist")
        .item("Date added")
        .on_choose(|state: &mut State, span, _| state.span = span);
    let liked = Checkbox::new("first", "What I like comes first", state.liked)
        .on_press(|state: &mut State| state.liked = !state.liked);
    let done = Button::new(scheme, "sorted", "Done")
        .color(Role::Primary)
        .on_press(|state: &mut State| state.asks = Asks::Nothing);
    let open = state.asks == Asks::Sorting;
    Dialog::new(scheme, &state.glass, "sorting", "Sort by", open)
        .child(|ground| by.on(ground))
        .child(|ground| liked.on(ground))
        .action(done)
        .on_dismiss(|state: &mut State| state.asks = Asks::Nothing)
        .el()
}

/// More than a small window holds.
pub(crate) fn terms(state: &State, scheme: &Scheme) -> El {
    const WORDS: &str = "A song can be played as often as you like and at any time of the day. \
        It may be hummed on the way to work, and whistled where nobody minds.";
    let open = state.asks == Asks::Terms;
    let agree = Button::new(scheme, "agree", "Sounds good")
        .color(Role::Primary)
        .on_press(|state: &mut State| state.asks = Asks::Nothing);
    Dialog::new(
        scheme,
        &state.glass,
        "terms",
        "Before the music starts",
        open,
    )
    .text([WORDS; 9].join("\n\n"))
    .action(agree)
    .el()
}
