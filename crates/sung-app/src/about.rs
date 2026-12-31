//! What a page says of an artist or an album beyond their songs: who they are, how many listen,
//! their videos, and the other versions of an album.

use std::sync::Arc;

use rune::{El, SurfaceFit, Tx, col, el, text};
use sung_language::{mark, tr};
use sung_model::{
    Album, Artist, Collection, CollectionId, CollectionKind, Command, Extra, Find, Loadable,
    PageBody, PageRequest, Setting, Shelf, Track,
};
use sung_theme::{metrics, shape, space, state, type_scale};
use sung_ui::{Button, Item, Look, dialog, line as words_of, paragraph, ring, scrolls, weighed};

use crate::App;
use crate::app::Overlay;
use crate::discover::{over, reel};
use crate::finds::Asks;
use crate::overlays::Act;
use crate::pages::shelf_list;
use crate::sinking::sinks;
use crate::songs::List;

/// The name of the shelf with other versions of an album.
pub(crate) const VERSIONS: &str = mark!("Other versions");

/// What stands under the songs of an album.
pub(crate) fn under_album(app: &App, album: &Album, from: &PageRequest) -> Option<El> {
    let extra = &album.extra;
    let versions = (!extra.versions.is_empty()).then(|| {
        let shelf = Shelf {
            title: VERSIONS.into(),
            items: Arc::clone(&extra.versions),
        };
        shelf_list(app, "versions", &Arc::from([shelf]), from)
    });
    let about = about(app, &album.summary, extra);
    (versions.is_some() || about.is_some()).then(|| {
        col()
            .w_full()
            .pt(space::L)
            .gap(space::L)
            .children(versions)
            .children(about)
    })
}

/// The videos of an artist.
pub(crate) fn videos(app: &App, person: &Artist, from: &PageRequest) -> Option<El> {
    let videos = &person.extra.videos;
    (!videos.is_empty()).then(|| {
        col()
            .w_full()
            .pt(space::M)
            .child(over(app, mark!("Videos"), None))
            .child(reel(
                app,
                mark!("Videos"),
                videos,
                &List::Videos(from.clone()),
            ))
    })
}

/// Who somebody is: how many listen and the beginning of the text. A press shows all of it.
pub(crate) fn about(app: &App, who: &Collection, extra: &Arc<Extra>) -> Option<El> {
    const KEY: &str = "about";
    const LINES: usize = 4;
    /// More than that many lines hold.
    const WORDS: usize = 120;
    if extra.about.is_empty() && extra.audience.is_empty() {
        return None;
    }
    let t = &app.theme();
    let audience = (!extra.audience.is_empty())
        .then(|| words_of(&*extra.audience, type_scale::TITLE_MEDIUM, t.on_surface));
    let words = (!extra.about.is_empty()).then(|| {
        // An empty line between two parts would be one of the few there are.
        let words: Vec<&str> = extra.about.split_whitespace().take(WORDS).collect();
        text(words.join(" "))
            .font(weighed(type_scale::BODY_MEDIUM))
            .color(t.on_surface_variant)
            .max_lines(LINES)
            .w_full()
    });
    // A card with nothing behind it cannot be pressed (S `Card.kt`).
    let has_more = !extra.about.is_empty();
    let card = col()
        .key(KEY)
        .w_full()
        .max_w(metrics::LYRICS_MAX)
        .min_h(metrics::TARGET)
        .justify_center()
        .gap(space::XS)
        .padding(space::L)
        .radius(shape::LARGE)
        .fill(t.surface_container_low)
        .children(audience)
        .children(words);
    let card = if has_more {
        let asks = Asks::About {
            who: who.clone(),
            extra: Arc::clone(extra),
        };
        ring(
            t,
            card.role("button")
                .focusable(true)
                .hover_fill(state::hovered(t.surface_container_low, t.on_surface))
                .press_fill(state::pressed(t.surface_container_low, t.on_surface))
                .on_press(move |app: &mut App, _: &mut Tx| {
                    app.overlay = Some(Overlay::Finds(asks.clone()));
                }),
        )
    } else {
        card
    };
    let margin = app.layout.get().class.margin();
    Some(
        col()
            .w_full()
            .child(over(app, mark!("About"), None))
            .child(sinks(app, KEY, el().w_full().px(margin).child(card))),
    )
}

/// All of it, under the picture.
pub(crate) fn dialog_of(app: &App, who: &Collection, extra: &Extra) -> El {
    let t = &app.theme();
    let room = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    // Artists are photographed wide, and albums have covers.
    let is_person = who.id.kind == CollectionKind::Artist;
    let wide = crate::tuning::room(app);
    let high = if is_person {
        wide * 9.0 / 16.0
    } else {
        wide * 0.5
    };
    // In a low window it would leave no room for the words.
    let picture = who.art.as_ref().filter(|_| room >= high * 2.0).map(|art| {
        let image = app.covers.get(&art.0, wide, app.scale.get());
        let width = if is_person { wide } else { high };
        el().size(width, high.round())
            .shrink_by(0.0)
            .radius(shape::LARGE)
            .fill(t.surface_container_highest)
            .pixels_fit(image.pixels(), SurfaceFit::Fill)
            .a11y_hidden()
    });
    let audience = (!extra.audience.is_empty())
        .then(|| words_of(&*extra.audience, type_scale::TITLE_MEDIUM, t.on_surface));
    let words = paragraph(&*extra.about, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let body = col()
        .w_full()
        .max_h(room)
        .gap(space::L)
        .children(picture)
        .children(audience)
        .child(words);
    let close = Button::new(t, "close about", tr!("Close"), Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", &who.title, scrolls(body), vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}

/// How often a song of a page was played, if the person wants to see that and somebody says it.
pub(crate) fn plays(app: &App, list: &List, track: &Track) -> Option<Arc<str>> {
    let said = extra(app, list).filter(|_| app.now.settings.finds.plays)?;
    said.plays.get(&track.id).cloned()
}

/// What the page that a list is on says beyond it.
pub(crate) fn extra<'a>(app: &'a App, list: &List) -> Option<&'a Extra> {
    let List::Page(request) = list else {
        return None;
    };
    match app.now.page(request)? {
        Loadable::Ready(PageBody::Album(album)) => Some(&album.extra),
        Loadable::Ready(PageBody::Artist(person)) => Some(&person.extra),
        _ => None,
    }
}

/// The line in the menu of a page that says how often songs were played: a switch for it.
pub(crate) fn line(app: &App, id: &CollectionId) -> Option<(Item, Act)> {
    let list = List::Page(PageRequest::Collection(id.clone()));
    let said = extra(app, &list).filter(|extra| !extra.plays.is_empty());
    said.map(|_| {
        let on = app.now.settings.finds.plays;
        let mut item =
            Item::new("menu plays", &sung_assets::CHART, tr!("Show play counts")).apart();
        item.checked = on;
        (
            item,
            Act::Send(Command::Set(Setting::Finds(Find::Plays(!on)))),
        )
    })
}
