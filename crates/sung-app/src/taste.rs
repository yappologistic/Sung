//! What a person thinks of a song beside liking it: that it is not to play by itself, and stars.

use std::sync::Arc;

use rune::{El, HasPopup, row};
use sung_assets::{CHECK, CLOSE, NOT_FOR_ME, PERSON, STAR, STAR_FULL};
use sung_language::{mark, tr, trn};
use sung_model::{
    ArtistRef, Collection, CollectionKind, Command, DeskChoice, Edit, Link, Setting, Track,
    Unwanted,
};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, IconButton, Item, Look, Row, Rows, dialog, paragraph, rows, scrolls};

use crate::App;
use crate::app::{At, Overlay};
use crate::overlays::Act;
use crate::parts::cover;
use crate::settings::{Entry, entry, toggle};
use crate::sources;
use crate::tuning;
use crate::words;

const STARS: &str = mark!("Give songs stars");
const EXPLICIT: &str = mark!("Mark explicit songs");
const UNWANTED: &str = mark!("Not for me");

/// The names of the settings here, for quick actions.
pub(crate) const TITLES: [&str; 3] = [STARS, EXPLICIT, UNWANTED];

/// The settings for it.
pub(crate) fn settings(app: &App) -> [Entry; 3] {
    let left_out = app.now.library.unwanted.list().len();
    let detail = if left_out == 0 {
        tr!("Songs and artists you leave out never play by themselves").to_owned()
    } else {
        trn!(
            left_out,
            "1 song or artist is left out",
            "{count} songs and artists are left out",
            count = words::grouped(left_out)
        )
    };
    let show = Button::new(&app.theme(), "show unwanted", tr!("Show"), Look::Tonal)
        .enabled(left_out > 0)
        .build()
        .has_popup(HasPopup::Dialog);
    let show = if left_out > 0 {
        show.on_press(|app: &mut App| app.overlay = Some(Overlay::Unwanted))
    } else {
        show
    };
    [
        toggle(
            app,
            STARS,
            Some(tr!("From 1 to 5, beside the heart and for smart playlists")),
            app.now.settings.desk.stars,
            |on| Setting::Desk(DeskChoice::Stars(on)),
        ),
        toggle(
            app,
            EXPLICIT,
            Some(tr!("With an E beside their name, where the source says so")),
            app.now.settings.desk.mark_explicit,
            |on| Setting::Desk(DeskChoice::MarkExplicit(on)),
        ),
        entry(&app.theme(), UNWANTED, Some(&detail), show),
    ]
}

/// The line that leaves something out, or lets it back in.
fn line(app: &App, what: Unwanted) -> (Item, Act) {
    let out = app.now.library.unwanted.holds(&what);
    let item = if out {
        Item::new("menu unwanted", &CHECK, tr!("Let it play by itself again"))
    } else {
        Item::new("menu unwanted", &NOT_FOR_ME, tr(UNWANTED))
    };
    (item, Act::Send(Command::Edit(Edit::Avoid(what, !out))))
}

/// The least height of a window whose menu over the bar has room for one line more. There is most
/// to say about the song that is on, and nobody should have to look for a line in its menu.
const ROOM: f32 = 840.0;

/// The lines about a song: its stars, and that it is not for this person. The second is left out
/// of the menu over the bar where there is no room: the page of the song has it, and the quick
/// actions.
pub(crate) fn song_lines(app: &App, track: &Arc<Track>, on: bool) -> Vec<(Item, Act)> {
    let layout = app.layout.get();
    let has_room = !on || app.full.is_some() || layout.compact() || layout.height >= ROOM;
    let rate = app.takes_stars(track).then(|| {
        let mut item = Item::new("menu rate", &STAR, tr!("Rate")).leads();
        if let Some(stars) = app.now.library.stars.get(&track.id) {
            item = item.now(words::stars(*stars));
        }
        (item, Act::Rate(Arc::clone(track)))
    });
    let unwanted = has_room.then(|| line(app, Unwanted::Song(Arc::clone(track))));
    rate.into_iter().chain(unwanted).collect()
}

/// The same as quick actions, for the song that plays.
pub(crate) fn actions(app: &App) -> Vec<(Item, Act)> {
    let Some(track) = &app.now.player.track else {
        return Vec::new();
    };
    let stars = app.takes_stars(track).then(|| sources::stars(app, track));
    let stars = stars.into_iter().flatten().map(|(item, act)| {
        let words = tr!("Rate the song: {stars}", stars = item.label);
        (Item::new(format!("act {}", item.key), &STAR, words), act)
    });
    let (mut unwanted, act) = line(app, Unwanted::Song(Arc::clone(track)));
    "act unwanted".clone_into(&mut unwanted.key);
    stars.chain([(unwanted, act)]).collect()
}

/// The same line for an artist.
pub(crate) fn artist_line(app: &App, group: &Collection) -> Option<(Item, Act)> {
    let is_one = group.id.kind == CollectionKind::Artist && !group.title.trim().is_empty();
    is_one.then(|| {
        let artist = ArtistRef {
            name: Arc::clone(&group.title),
            id: Some(Arc::clone(&group.id.id)),
        };
        line(app, Unwanted::Artist(artist))
    })
}

/// The star beside the heart, where stars are given.
pub(crate) fn star(app: &App, button: IconButton<'_>, key: &str, track: &Arc<Track>) -> El {
    let stars = app.now.library.stars.get(&track.id).copied();
    let open = matches!(
        &app.overlay,
        Some(Overlay::Rate { at: At::Control(at), .. }) if at == key
    );
    let (at, track) = (key.to_owned(), Arc::clone(track));
    button
        .build()
        .a11y_value(stars.map_or_else(|| tr!("No rating").to_owned(), words::stars))
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .on_press(move |app: &mut App| {
            app.overlay = Some(Overlay::Rate {
                track: Arc::clone(&track),
                at: At::Control(at.clone()),
            });
        })
}

/// What the star looks like: full once a song has any.
pub(crate) fn star_glyph(app: &App, track: &Track) -> &'static sung_assets::Glyph {
    if app.now.library.stars.contains_key(&track.id) {
        &STAR_FULL
    } else {
        &STAR
    }
}

impl App {
    /// Whether the music server is there and keeps stars.
    pub(crate) fn gives_stars(&self) -> bool {
        let server = &self.now.sources.server;
        server.rates && server.link == Link::Ready
    }

    /// What is said about a song beside its name: that it is explicit, if that was wished for.
    pub(crate) fn mark_of(&self, track: &Track) -> Option<&'static str> {
        (track.explicit && self.now.settings.desk.mark_explicit).then_some("explicit")
    }

    /// Whether a song can be given stars: any, if that was wished for, and always one whose server
    /// keeps them.
    pub(crate) fn takes_stars(&self, track: &Track) -> bool {
        let there = self.gives_stars() && self.now.sources.server.source == track.source;
        self.now.settings.desk.stars || there
    }
}

/// The dialog with everything that is left out.
pub(crate) fn dialog_of(app: &App) -> El {
    let t = &app.theme();
    let list = app.now.library.unwanted.list();
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let body = if list.is_empty() {
        paragraph(
            tr!("Nothing is left out any more"),
            type_scale::BODY_MEDIUM,
            t.on_surface_variant,
        )
    } else {
        let (keys, items, names) = (Arc::clone(list), Arc::clone(list), Arc::clone(list));
        let ids = list.iter().map(Unwanted::key);
        let list = rows(
            "unwanted",
            tr(UNWANTED),
            Rows {
                count: list.len(),
                height: metrics::ROW,
                version: crate::parts::mark(ids),
                key: move |_: &App, i: usize| key_of(keys.get(i)),
                build: move |app: &App, i: usize| {
                    items.get(i).map_or_else(rune::el, |one| line_of(app, one))
                },
                label: move |_: &App, i: usize| {
                    names
                        .get(i)
                        .map_or_else(String::new, |one| one.name().to_string())
                },
            },
        );
        scrolls(
            rune::col()
                // To the edges of the dialog, so that nothing is cut off beside them.
                .w(tuning::room(app) + 2.0 * space::XL)
                .mx(-space::XL)
                .max_h(most)
                .shrink()
                .child(list),
        )
    };
    let done = Button::new(t, "done", tr!("Done"), Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr(UNWANTED), body, vec![done])
        .modal(true, |app: &mut App| app.overlay = None)
}

fn key_of(one: Option<&Unwanted>) -> String {
    let key = one.and_then(Unwanted::key);
    format!("unwanted {}", key.unwrap_or_default())
}

fn line_of(app: &App, one: &Unwanted) -> El {
    let t = &app.theme();
    let size = metrics::ROW_DENSE_COVER;
    let (picture, detail) = match one {
        Unwanted::Song(track) => (cover(app, track.art.as_ref(), size), track.artist_line()),
        Unwanted::Artist(_) => {
            let glyph = rune::icon(PERSON.at(metrics::GLYPH), metrics::GLYPH);
            let picture = row().size(size, size).center();
            let picture = picture.child(glyph.color(t.on_surface_variant));
            (picture, tr!("Artist").to_owned())
        }
    };
    let name = one.name();
    let label = tr!("Let {name} play by itself again", name);
    let back = Command::Edit(Edit::Avoid(one.clone(), false));
    let back = IconButton::new(t, format!("{}/back", key_of(Some(one))), &CLOSE, label)
        .ink(t.on_surface_variant)
        .quiet()
        .build()
        .on_press(move |app: &mut App| app.send(back.clone()));
    Row::new(t, key_of(Some(one)), &**name)
        .detail(detail)
        .leading(picture.a11y_hidden())
        .margin(space::XL)
        .trailing(back)
        .build()
}
