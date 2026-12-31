//! Podcasts: what a search finds of them, the page of a show, and what is said about an episode.

use std::sync::Arc;

use rune::{El, PointerPress, Tx, col, el, row, text};
use sung_assets::INFO;
use sung_language::{mark, tr, trn};
use sung_model::{
    ArtistRef, Collection, Listened, More, Note, PageRequest, Playlist, SearchResults, Shelf, Show,
    Track,
};
use sung_theme::{metrics, motion, shape, space, state, type_scale};
use sung_ui::{
    Button, IconButton, Look, dialog, heading, line, paragraph, playing_bars, ring_on, scrolls,
    weighed,
};

use crate::App;
use crate::app::{At, Overlay};
use crate::finds::Asks;
use crate::jumping;
use crate::parts::{cover, mark, more_for, shelf};
use crate::sinking::sinks;
use crate::songs::{List, Style, songs};
use crate::words;

/// How high an episode is: a cover beside three lines, of which the last two are what it is about.
const HIGH: f32 = 112.0;
/// Its cover.
const COVER: f32 = 80.0;
/// The line that shows how much of it was heard.
const LEFT: f32 = 4.0;

/// Shows over episodes.
pub(crate) fn found(app: &App, request: &PageRequest, found: &SearchResults, look: Style) -> El {
    let shows = (!found.playlists.is_empty()).then(|| {
        let of = Shelf {
            title: mark!("Podcasts").into(),
            items: Arc::clone(&found.playlists),
        };
        shelf(app, "podcasts", &of, request)
    });
    let episodes = (!found.tracks.is_empty()).then(|| {
        let head = heading(tr!("Episodes"), type_scale::TITLE_LARGE, 2, &app.theme());
        let head = row()
            .w_full()
            .h(metrics::TARGET)
            .px(look.margin)
            .center_y()
            .child(head);
        // The show stands where the artist does, and there is no album to name.
        let look = Style { width: 0.0, ..look }.sized(app);
        let list = List::Page(request.clone());
        col()
            .w_full()
            .child(sinks(app, "episodes head", head))
            .child(songs(app, &list, tr!("Episodes"), look))
    });
    col().w_full().children(shows).children(episodes)
}

/// How much of an episode was heard, in words and as a share of it.
fn heard(app: &App, track: &Track) -> Option<(String, f32)> {
    let how = *app.now.follows.heard.get(&track.id)?;
    match (how, track.duration) {
        (Listened::Whole, _) => Some((tr!("Heard").to_owned(), 1.0)),
        (Listened::Until(at), Some(length)) => {
            let left = words::listened(length.saturating_sub(at));
            Some((
                tr!("{left} left", left),
                at.as_secs_f32() / length.as_secs_f32(),
            ))
        }
        (Listened::Until(_), None) => None,
    }
}

/// "3d ago · 1 hr 20 min", or what is left of it.
fn facts(app: &App, track: &Track, note: &Note) -> String {
    let length = heard(app, track).map_or_else(
        || track.duration.map_or_else(String::new, words::listened),
        |(words, _)| words,
    );
    let parts = [&*note.when, &*length];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" \u{b7} ")
}

/// What a show says about itself, and its episodes.
pub(crate) fn show(app: &App, list: &Playlist, said: &Arc<Show>, from: &PageRequest) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let about = (!said.about.is_empty()).then(|| {
        let words = Asks::Words {
            title: Arc::clone(&list.summary.title),
            text: Arc::clone(&said.about),
        };
        let lines = text(&*said.about)
            .font(weighed(type_scale::BODY_MEDIUM))
            .color(t.on_surface_variant)
            .max_lines(2)
            .w_full();
        let about = el().key("about show").w_full().px(margin).child(
            col()
                .w_full()
                .min_h(metrics::TARGET)
                .justify_center()
                .role("button")
                .focusable(true)
                .radius(shape::SMALL)
                .hover_fill(state::hover(t.on_surface))
                .on_press(move |app: &mut App| {
                    app.overlay = Some(Overlay::Finds(words.clone()));
                })
                .child(lines),
        );
        sinks(app, "about show", about)
    });
    let (tracks, keys) = (Arc::clone(&list.tracks), Arc::clone(&list.tracks));
    let labels = Arc::clone(&list.tracks);
    let (notes, whole) = (Arc::clone(said), List::Page(from.clone()));
    let version = mark(tracks.iter().map(|track| &track.id));
    let count = tracks.len();
    let rows = col()
        .key("episodes")
        .w_full()
        .role("list")
        .label(tr!("Episodes"))
        .focus_group()
        .focus_group_memory(true)
        .growth(rune::GrowthSpec::default())
        .scroll_anchor_off_top()
        .virtual_rows(
            count,
            HIGH,
            move |_: &App, at: usize| {
                // The same episode may be there twice.
                let id = keys.get(at).map_or("", |track| &*track.id.0);
                format!("episode {at} {id}").into()
            },
            move |app: &App, at: usize| match tracks.get(at) {
                Some(track) => {
                    let note = notes.notes.get(at).cloned().unwrap_or_default();
                    episode(app, &whole, track, &note, at)
                }
                None => el(),
            },
        )
        .virtual_rows_version(version)
        .virtual_row_labels(move |_: &App, at: usize| {
            let title = labels.get(at).map_or("", |track| &*track.title);
            title.to_owned().into()
        });
    col()
        .w_full()
        .gap(space::S)
        .children(about)
        .child(rows)
        .children(crate::sources::rest(app, from, list.more, count))
}

/// An episode. A press plays it, from where it was left, and those after it.
fn episode(app: &App, list: &List, track: &Arc<Track>, note: &Note, at: usize) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let key = format!("episode {at} {}", track.id.0);
    let current = app
        .now
        .player
        .track
        .as_ref()
        .is_some_and(|now| now.id == track.id);
    let share = heard(app, track).map(|(_, share)| share);
    let is_done = share.is_some_and(|share| share >= 1.0);
    let title = if is_done {
        t.on_surface_variant
    } else {
        t.on_surface
    };
    // The end of the line that was heard, under the cover it belongs to.
    let bar = share.filter(|_| !is_done).map(|share| {
        el().absolute(space::S, COVER - space::S - LEFT)
            .size(COVER - 2.0 * space::S, LEFT)
            .radius(shape::full(LEFT))
            .fill(rune::Color::BLACK.alpha(0.6))
            .child(
                el().size((COVER - 2.0 * space::S) * share.clamp(0.05, 1.0), LEFT)
                    .radius(shape::full(LEFT))
                    .fill(rune::Color::WHITE),
            )
            .a11y_hidden()
    });
    let picture = el()
        .size(COVER, COVER)
        .child(cover(app, track.art.as_ref(), COVER))
        .children(current.then(|| playing_bars(COVER, shape::MEDIUM)))
        .children(bar);
    let said = facts(app, track, note);
    let lines = col()
        .grow(1.0)
        .min_w(0.0)
        .child(line(&*track.title, type_scale::TITLE_MEDIUM, title).w_full())
        .child(line(&said, type_scale::BODY_SMALL, t.on_surface_variant).w_full())
        .child(
            text(&*note.text.replace('\n', " "))
                .font(weighed(type_scale::BODY_MEDIUM))
                .color(t.on_surface_variant)
                .max_lines(2)
                .w_full(),
        );
    let about = (!note.text.is_empty()).then(|| {
        let words = Asks::Words {
            title: Arc::clone(&track.title),
            text: Arc::clone(&note.text),
        };
        IconButton::new(t, format!("{key}/about"), &INFO, tr!("About this episode"))
            .ink(t.on_surface_variant)
            .quiet()
            .build()
            .focus_group_item(false)
            .focusable(app.is_near(&key))
            .on_press(move |app: &mut App| app.overlay = Some(Overlay::Finds(words.clone())))
    });
    let menu = move |list: List, track: Arc<Track>, spot: At| Overlay::Song {
        track,
        from: Some((list, at)),
        row: None,
        at: spot,
    };
    let more = {
        let (list, song) = (list.clone(), Arc::clone(track));
        more_for(app, &key, &track.title, move |app: &mut App, spot| {
            app.overlay = Some(menu(list.clone(), Arc::clone(&song), spot));
        })
    };
    // Above each other they leave the words of a narrow window twice the room.
    let buttons = if app.layout.get().compact() {
        col()
    } else {
        row()
    };
    let face = row()
        .w_full()
        .h(HIGH)
        .px(margin)
        .gap(space::L)
        .center_y()
        .motion(motion::FAST_EFFECTS)
        .group_fill(state::hover(t.on_surface))
        .group_press()
        .press_fill(state::press(t.on_surface))
        .child(picture)
        .child(lines)
        .child(buttons.children(about).child(more))
        .child(ring_on(t, &key, shape::SMALL));
    let (from, id) = (list.clone(), track.id.clone());
    let (menu_list, menu_track) = (list.clone(), Arc::clone(track));
    let spoken = format!("{}, {said}", track.title);
    let row = row()
        .key(key.clone())
        .w_full()
        .role("listitem")
        .label(spoken)
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(sinks(app, &key, face))
        .on_press(move |app: &mut App, tx: &mut Tx| app.play_from(&from, &id, at, tx))
        .on_secondary_press(move |app: &mut App, press: PointerPress, _: &mut Tx| {
            let spot = At::Point([press.x, press.y]);
            app.overlay = Some(menu(menu_list.clone(), Arc::clone(&menu_track), spot));
        });
    jumping::near(&key, row)
}

/// All that is said about an episode or a show.
pub(crate) fn told(app: &App, title: &str, words: &str) -> El {
    let t = &app.theme();
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let words = col().w_full().max_h(most).child(paragraph(
        words,
        type_scale::BODY_MEDIUM,
        t.on_surface_variant,
    ));
    let close = Button::new(t, "close about", tr!("Close"), Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", title, scrolls(words), vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}

/// What stands beside the name of a show: how many episodes are here, and of what length.
pub(crate) fn count(list: &Playlist) -> String {
    let count = list.tracks.len();
    match (count, list.more) {
        (1, _) | (_, More::End) => trn!(count, "1 episode", "{count} episodes"),
        // There are more than are here, and how many nobody says.
        (count, _) => tr!("The latest {count} episodes", count),
    }
}

/// Whose it is, as an artist.
pub(crate) fn author(group: &Collection, list: &Playlist) -> ArtistRef {
    let page = list.tracks.first().and_then(|track| track.artists.first());
    ArtistRef {
        name: Arc::clone(&group.detail),
        id: page.and_then(|artist| artist.id.clone()),
    }
}
