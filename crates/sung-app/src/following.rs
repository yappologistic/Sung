//! Following artists and podcasts: the button on their page, and the page with all of them.

use std::sync::Arc;

use rune::El;
use sung_assets::{CHECK, PERSON, PLUS};
use sung_language::{mark, tr};
use sung_model::{Collection, Command};
use sung_ui::{Button, Item, Look, blank};

use crate::App;
use crate::nav::Page;
use crate::overlays::Act;
use crate::parts::{grid, page};

/// What the page and the line that leads to it are called.
pub(crate) const NAME: &str = mark!("Following");

/// The button that follows a group, or does so no more. Nothing for a group that has no news.
///
/// It asks for something while it is off, as Play does beside it, and has done its work once it is
/// on. Then it steps back and says so in words, with a check (M `/components/buttons/guidelines`: a
/// button is as loud as what it does is important).
pub(crate) fn button(app: &App, group: &Collection, large: bool) -> Option<El> {
    if !group.id.can_be_followed() {
        return None;
    }
    let on = app.now.follows.has(&group.id);
    let title = &group.title;
    let (words, whom, glyph, look) = if on {
        let whom = tr!("Following {title}", title);
        (tr!("Following"), whom, &CHECK, Look::Text)
    } else {
        let whom = tr!("Follow {title}", title);
        (tr!("Follow"), whom, &PLUS, Look::Tonal)
    };
    let group = group.clone();
    let button = Button::new(&app.theme(), "follow", words, look)
        .glyph(glyph)
        .large(large)
        .build()
        .label(whom)
        .checked(on)
        .on_press(move |app: &mut App| app.send(Command::Follow(group.clone(), !on)));
    Some(button)
}

/// The line of a menu that does the same.
pub(crate) fn line(app: &App, group: &Collection) -> Option<(Item, Act)> {
    if !group.id.can_be_followed() {
        return None;
    }
    let on = app.now.follows.has(&group.id);
    let (words, glyph) = if on {
        (tr!("Stop following"), &CHECK)
    } else {
        (tr!("Follow"), &PLUS)
    };
    let item = Item::new("follow", glyph, words);
    Some((item, Act::Send(Command::Follow(group.clone(), !on))))
}

/// The line that leads to the page.
pub(crate) fn lead() -> (Item, Act) {
    let item = Item::new("following", &PERSON, tr(NAME)).apart();
    (item, Act::Open(Page::Following))
}

/// All of them.
pub(crate) fn following(app: &App, width: f32) -> El {
    let groups = &app.now.follows.groups;
    if groups.is_empty() {
        let none = blank(
            &app.theme(),
            &PERSON,
            tr!("You follow nobody yet"),
            Some(tr!(
                "Press Follow on the page of an artist or a podcast, and Home shows what is new"
            )),
            None,
        );
        return page(app, none);
    }
    page(
        app,
        grid(app, "following", tr(NAME), &Arc::clone(groups), width),
    )
}
