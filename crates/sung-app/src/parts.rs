//! What several screens are made of: the frame of a page, covers, cards, tiles, and what stands
//! in a page that has nothing to show.

use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use rune::{DragAutoScroll, El, HasPopup, ScrollFade, ScrollPos, Tx, col, el, row};
use rusty_glass::Glass;
use sung_assets::{CHEVRON, GRIP, LOOK, MORE, PLAY};
use sung_language::tr;
use sung_model::{
    Art, Collection, CollectionId, CollectionKind, Command, Loadable, PageBody, PageRequest,
    Problem, Shelf,
};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{
    Button, Cover, IconButton, Look, Picture, heading, line, loading, message, ring_on, scroll,
};

use crate::App;
use crate::app::{At, Flight, Home, Overlay, Tab};
use crate::moving::Again;
use crate::nav::{Destination, Origin, Page, Visit, Way};
use crate::sinking::{fades, sinks, watched};
use crate::{notice, renewing, tops, words};

/// A cover, loading it if it is not there yet.
pub(crate) fn cover(app: &App, art: Option<&Art>, size: f32) -> El {
    picture(app, art, size).build()
}

/// The same before it is built, to change its corners.
pub(crate) fn picture(app: &App, art: Option<&Art>, size: f32) -> Cover {
    let image = art.map(|art| app.covers.quiet(&art.0, size, app.scale.get()));
    Cover::new(&app.theme(), image, size)
}

/// The room a list leaves at its ends for glass that floats over it. The list runs on beneath.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Room {
    /// Above the first row.
    pub top: f32,
    /// Under the last one.
    pub bottom: f32,
}

impl Room {
    /// How the list goes away at its ends. Over a glass it stays bright, because that is what
    /// the glass has to show, and fades only towards the edge, where a line would be cut in half.
    fn fade(self) -> ScrollFade {
        let along = |room: f32, long: f32| if room > 0.0 { long } else { space::XXL };
        ScrollFade::strength(along(self.top, metrics::FADE_TOP))
            .with_end(ScrollFade::strength(along(self.bottom, metrics::FADE_END)))
    }

    /// Lets `list`, which scrolls by itself, begin and end in this room. What the keyboard brings
    /// into sight stops 8 clear of the glass.
    pub(crate) fn around(self, key: &str, list: El) -> El {
        let list = col().w_full().pt(self.top).child(list);
        scroll(key, self.bottom, list)
            .scroll_margin(self.top.max(self.bottom) + space::S)
            .scroll_fade(self.fade())
    }
}

/// The cover of the song that is on.
///
/// A new song's picture takes the old one's place once it is there to be seen; until then the
/// old one stays, so no empty square flashes between them. While it flies between the bar and
/// the page both show the large picture, or the small one if that is all there is.
pub(crate) fn song_cover(app: &App, art: Option<&Art>, size: f32, slot: Slot) -> Cover {
    let large = crate::playing::cover_size(&app.layout.get());
    let get = |art: &Art| {
        // Asked for in the bar too, so it is there when the page opens.
        let large = app.covers.song(&art.0, large, app.scale.get());
        let small = app
            .covers
            .song(&art.0, metrics::PLAYER_COVER, app.scale.get());
        match slot {
            _ if app.travels() => [large, small],
            Slot::Bar => [small.clone(), small],
            Slot::Page => [large.clone(), large],
        }
    };
    let mut held = app.held.borrow_mut();
    let [bar, page] = &mut *held;
    let held = match slot {
        Slot::Bar => bar,
        Slot::Page => page,
    };
    let images = art.map(get);
    let ready = |images: &[Picture; 2]| images.iter().find(|image| image.is_here()).cloned();
    let shown = images.as_ref().and_then(ready);
    let first = images.map(|[_, small]| small);
    let failed = first.as_ref().is_none_or(|image| image.error().is_some());
    let shown = if shown.is_some() || failed {
        *held = art.cloned();
        shown.or(first)
    } else {
        held.as_ref().map(get).as_ref().and_then(ready).or(first)
    };
    Cover::new(&app.theme(), shown, size).clipped()
}

/// The key of the cover in the tile, card or row of a group.
pub(crate) const COVER_OF: &str = "cover";

/// The name the cover flies under between the player bar and the now playing page.
pub(crate) const COVER: &str = "song cover";

/// Where the cover of the song that is on is shown.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Slot {
    /// In the player bar.
    Bar,
    /// On the now playing page.
    Page,
}

/// The key of the scrolling part of the page shown now.
pub(crate) fn page_key(number: u64) -> String {
    format!("page {number}")
}

/// A page in the main pane, which begins under the controls there.
pub(crate) fn page(app: &App, content: El) -> El {
    page_scroll(app, col().w_full().child(tops::lead(app)).child(content))
}

/// The same with something behind its beginning, controls and all.
pub(crate) fn page_on(app: &App, ground: Option<El>, content: El) -> El {
    page_scroll(
        app,
        col()
            .w_full()
            .children(ground)
            .child(tops::lead(app))
            .child(content),
    )
}

/// The scrolling part of a page. Glass over a page stands beside this and not in it, because
/// glass cannot be faded by what holds it.
pub(crate) fn page_scroll(app: &App, content: El) -> El {
    let content = app.steady(col().w_full()).child(content);
    let bottom = bottom(app);
    scroll(&page_key(app.nav.number()), bottom, content)
        // What the keyboard brings into sight stops clear of the glass at either end.
        .scroll_margin(tops::high(app).max(bottom) + space::S)
        // A slider on a page is dragged as well, and nothing scrolls for that.
        .scroll_drag_auto_scroll(DragAutoScroll::default().on_pointer_drag(app.carries()))
        .on_scroll_offset_state(|app: &mut App, at: ScrollPos, tx: &mut Tx| {
            app.page_scrolled(at, tx);
        })
}

/// The room to leave under the last thing on a page, so it scrolls clear of what floats there.
pub(crate) fn bottom(app: &App) -> f32 {
    let layout = app.layout.get();
    let floating = layout.clear();
    let notice = notice::room(app);
    if floating > 0.0 {
        floating - layout.gutter + space::L + notice
    } else {
        space::XL + notice
    }
}

impl App {
    /// Follows the scrolling of the page: its top changes, and on a compact window the navigation
    /// folds on the way down and unfolds on the way up.
    fn page_scrolled(&mut self, at: ScrollPos, tx: &mut Tx) {
        let [_, offset] = at.offset;
        self.nav.scrolled(offset);
        self.carry_on(offset);
        let top = self.top_at(offset);
        let folded = self.fold.moved(offset);
        if top || folded != self.folded {
            // The page may still be gliding after the wheel, which Rune does not count as input.
            tx.animated();
        } else {
            tx.live_only();
        }
        self.folded = folded;
    }

    /// Goes back one page, to where it was left.
    pub(crate) fn back(&mut self, tx: &mut Tx) {
        let flies = self.flies_home(self.nav.before());
        self.fly_home(flies);
        if let Some(visit) = self.nav.back(flies) {
            self.show(&visit, tx);
        }
    }

    /// Goes into a page.
    pub(crate) fn open(&mut self, page: Page, tx: &mut Tx) {
        self.enter(page, Way::default(), tx);
    }

    /// Goes into a group whose cover, `size` large, stands on the tile or card `key`. The cover
    /// flies there, unless a key was pressed: then nothing points at it, and the page slides in.
    /// `strip` is the row it may be scrolled along in.
    pub(crate) fn open_cover(
        &mut self,
        group: &Collection,
        key: &str,
        size: f32,
        strip: Option<&str>,
        tx: &mut Tx,
    ) {
        let left = self.nav.number();
        if let Some(strip) = strip {
            let key = strip.to_owned();
            tx.read_scroll_offset(strip, move |app: &mut App, at, _| {
                if let Some(at) = at {
                    let [along, _] = at.offset;
                    app.nav.strip_at(left, key, along);
                }
            });
        }
        let cover = (!tx.by_keys()).then(|| Origin {
            key: key.to_owned(),
            name: cover_name(self, key),
            foot: f32::INFINITY,
            size,
            pane: self.pane(),
        });
        let way = Way {
            focus: None,
            known: Some(group.clone()),
            cover,
        };
        self.enter(Page::Collection(group.id.clone()), way, tx);
        let opened = self.nav.number();
        tx.read_presented(key, move |app: &mut App, seen, _| {
            if let Some(([_, top, ..], _)) = seen {
                app.nav.cover_at(opened, top + size);
            }
        });
    }

    /// Goes into a group from its row, which stays where it is.
    pub(crate) fn open_group(&mut self, group: &Collection, tx: &mut Tx) {
        let way = Way {
            known: Some(group.clone()),
            ..Way::default()
        };
        self.enter(Page::Collection(group.id.clone()), way, tx);
    }

    fn enter(&mut self, page: Page, way: Way, tx: &mut Tx) {
        let by_keys = tx.by_keys();
        self.guard(Again::Nothing, tx);
        self.overlay = None;
        let focus = self.leave_inside();
        self.full = None;
        self.flight = way.cover.as_ref().map(|_| Flight::default());
        self.nav.open(
            page,
            Way {
                focus: focus.or_else(|| tx.focused().map(str::to_owned)),
                ..way
            },
        );
        self.scrolled = false;
        self.titled = false;
        self.words_beneath = false;
        self.unfold();
        if by_keys {
            tx.focus_when_shown("back", true);
        }
    }

    /// Where the main pane is: its left edge and width, and the height of the window.
    fn pane(&self) -> [f32; 3] {
        let layout = self.layout.get();
        [layout.main.x, layout.main.width, layout.height]
    }

    /// Sends the cover of the page being shown home to its tile, if it `flies`.
    pub(crate) fn fly_home(&mut self, flies: bool) {
        let visit = self.nav.visit().filter(|_| flies);
        let home = visit.and_then(|visit| {
            let Page::Collection(id) = &visit.page else {
                return None;
            };
            let cover = visit.cover.as_ref()?;
            Some(Home {
                key: cover.key.clone(),
                name: cover.name.clone(),
                size: crate::pages::cover_size(self, id.kind),
            })
        });
        if home.is_none() && self.nav.visit().is_some_and(|visit| visit.cover.is_some()) {
            self.stayed += 1;
        }
        self.flight = home.map(|home| Flight {
            home: Some(home),
            until: None,
        });
    }

    /// Whether the cover that led to the page being shown has its tile in sight on `page`, so
    /// that it can fly home. A page comes back scrolled as it was left, so the tile is in sight if
    /// the pane is the same and the group is still among those on it. One that reaches under the
    /// glass at the top or the foot of the window does not count: a cover flies over everything,
    /// and would lie on the glass until it has landed.
    pub(crate) fn flies_home(&self, page: Option<&Page>) -> bool {
        let Some(visit) = self.nav.visit() else {
            return false;
        };
        let (Some(cover), Page::Collection(id), Some(page)) = (&visit.cover, &visit.page, page)
        else {
            return false;
        };
        let library = &self.now.library;
        let among = |groups: &[Collection]| groups.iter().any(|group| group.id == *id);
        let on = |request: &PageRequest| match self.now.page(request) {
            Some(Loadable::Ready(body)) => holds(body, &among),
            _ => false,
        };
        let there = match page {
            Page::Root(Destination::Home) if cover.key == tile_key(id) => among(&library.recent),
            Page::Root(Destination::Home) => {
                self.home_shelves().iter().any(|shelf| among(&shelf.items))
            }
            Page::Root(Destination::Library) => match self.tab {
                Tab::Playlists => among(&library.playlists),
                Tab::Songs => false,
                Tab::Albums => among(&library.albums),
                Tab::Artists => among(&library.artists),
                Tab::Genres => on(&crate::sources::GENRES),
            },
            Page::Root(Destination::Search) => {
                let own = self.search.own();
                self.search.shown().into_iter().chain(&own).any(on)
            }
            Page::Root(Destination::Discover) => {
                on(&crate::discover::FRONT) || on(&crate::discover::charts_request(self))
            }
            _ => page.request().as_ref().is_some_and(on),
        };
        let layout = self.layout.get();
        let same = cover.pane.iter().zip(self.pane());
        there
            && same.into_iter().all(|(a, b)| a.to_bits() == b.to_bits())
            && cover.foot <= layout.height - layout.floating()
            && cover.foot - cover.size >= layout.gutter + tops::reaches(self, page, &layout)
    }

    /// Puts a page back to how it was when it was left.
    pub(crate) fn show(&mut self, visit: &Visit, tx: &mut Tx) {
        self.titled = false;
        self.top_at(visit.offset);
        self.unfold();
        tx.scroll_to_instant(page_key(visit.number), 0.0, visit.offset);
        if let Some((strip, along)) = &visit.strip {
            tx.scroll_to_instant(strip.clone(), *along, 0.0);
        }
        if let Some(focus) = visit.focus.clone().filter(|_| tx.by_keys()) {
            tx.focus_when_shown(focus, true);
        }
    }

    /// Opens the floating navigation again.
    pub(crate) fn unfold(&mut self) {
        self.fold = Fold::default();
        self.folded = false;
    }

    /// Brings the play button of a cover out, or sends it back.
    fn hover(&mut self, key: &str, on: bool) {
        let [now, before] = &mut self.hovered;
        if on {
            if now.as_deref() != Some(key) {
                *before = now.replace(key.to_owned());
            }
        } else if now.as_deref() == Some(key) {
            *before = now.take();
        }
    }
}

/// Whether a page shows one of the groups looked for.
fn holds(body: &PageBody, among: &impl Fn(&[Collection]) -> bool) -> bool {
    let shelves = |shelves: &[Shelf]| shelves.iter().any(|shelf| among(&shelf.items));
    match body {
        PageBody::Home(all) => shelves(all),
        PageBody::Artist(artist) => shelves(&artist.shelves),
        PageBody::Search(found) => {
            found
                .top
                .as_ref()
                .is_some_and(|top| among(std::slice::from_ref(top)))
                || [&found.albums, &found.artists, &found.playlists]
                    .into_iter()
                    .any(|groups| among(groups))
        }
        PageBody::Explored(page) => page.groups().any(among),
        PageBody::Album(album) => among(&album.extra.versions),
        PageBody::Playlist(_) => false,
    }
}

/// Decides when the navigation of a compact window folds.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fold {
    /// The highest place since the last turn upwards.
    top: f32,
    /// The lowest since the last turn downwards.
    low: f32,
    folded: bool,
}

impl Fold {
    /// Takes a new scroll offset and says whether the navigation is folded there: after 40 down,
    /// until 8 up.
    pub(crate) fn moved(&mut self, offset: f32) -> bool {
        if self.folded {
            self.low = self.low.max(offset);
            if offset < self.low - space::S {
                self.folded = false;
                self.top = offset;
            }
        } else {
            self.top = self.top.min(offset);
            if offset > self.top + metrics::NAV_FOLD {
                self.folded = true;
                self.low = offset;
            }
        }
        self.folded
    }
}

/// What stands where something is still on its way.
pub(crate) fn waiting(app: &App) -> El {
    col()
        .key("waiting")
        .w_full()
        .py(space::HUGE)
        .center()
        .child(loading(&app.theme()))
}

/// What stands where something did not load, with a button to try again.
pub(crate) fn failed(app: &App, problem: &Problem, request: &PageRequest) -> El {
    let (title, detail) = words::page_problem(problem);
    let t = &app.theme();
    let request = request.clone();
    let again = Button::new(t, "try again", tr!("Try again"), Look::Tonal)
        .build()
        .on_press(move |app: &mut App| app.send(Command::Retry(request.clone())));
    let renew = renewing::helps(problem).then(|| renewing::button(app, "renew", tr!("Update")));
    let buttons = row().gap(space::S).children(renew).child(again);
    message(t, &title, detail.as_deref(), Some(buttons))
        .key("failed")
        .py(space::HUGE)
}

/// A group's name for keys.
pub(crate) fn id_key(id: &CollectionId) -> String {
    format!("{:?} {}", id.kind, id.id)
}

/// The key of a tile on Home.
fn tile_key(id: &CollectionId) -> String {
    format!("tile {}", id_key(id))
}

/// The name the cover of the tile or card `key` flies under. It is another in a pane of another
/// width, because a tile may stand in another arrangement there, and its cover is not to fly from
/// the one to the other.
pub(crate) fn cover_name(app: &App, key: &str) -> String {
    if let Some(home) = home_of(app, key) {
        return home.name.clone();
    }
    let width = app.layout.get().main.width;
    format!("cover {} {width} {key}", app.stayed)
}

/// The cover that is on its way to the tile or card `key`.
fn home_of<'a>(app: &'a App, key: &str) -> Option<&'a Home> {
    let home = app.flight.as_ref()?.home.as_ref()?;
    (home.key == key).then_some(home)
}

/// Whether the page being shown was opened by its cover. Then the page does not fade in, because
/// the cover on it would too, but everything [`beside_cover`] does.
pub(crate) fn from_cover(app: &App) -> bool {
    app.nav.visit().is_some_and(|visit| visit.cover.is_some())
}

/// Something beside the cover of a page, which fades in where it is while the cover flies there.
pub(crate) fn beside_cover(app: &App, key: &str, el: El) -> El {
    let el = el.key(key.to_owned());
    if from_cover(app) {
        app.lively(el).transition(motion::through())
    } else {
        el
    }
}

/// Lets a cover fly under `name` between the tile or card it stands on and the page it opens, corners and all,
/// on [`motion::DEFAULT_SPATIAL`]: one picture for the eye to follow (M
/// `/styles/motion/transitions/transition-patterns`, "Container transform").
///
/// What is on a page changes at once, which would also end the flight as soon as the page is
/// loaded or the pointer moves on. So the picture is let off that.
pub(crate) fn flies(app: &App, picture: El, name: &str) -> El {
    app.lively(picture)
        .matched(name)
        .matched_motion(motion::DEFAULT_SPATIAL)
}

/// The cover of a group on the tile or card `key`, which flies to the page it opens. An artist's
/// page darkens its photo at the foot, for the name on it, and that shade flies too: it comes and
/// goes with the photo and is never seen beside it.
pub(crate) fn tile_cover(app: &App, group: &Collection, size: f32, radius: f32, key: &str) -> El {
    let name = cover_name(app, key);
    let picture = tile_picture(app, group.art.as_ref(), size, key).radius(radius);
    let shade = (group.id.kind == CollectionKind::Artist).then(|| {
        let shade = photo_shade().radius(radius).opacity(0.0);
        flies(app, shade, &shade_of(&name))
    });
    // While it is looked into, the picture that flies is the one in the panel.
    let picture = if app.stands_open(key) {
        app.lively(picture.build())
    } else {
        flies(app, picture.build(), &name)
    };
    el().key(COVER_OF)
        .size(size, size)
        .child(picture)
        .children(shade)
}

/// The name the shade on a photo flies under, whose own is `name`.
pub(crate) fn shade_of(name: &str) -> String {
    format!("{name} shade")
}

/// The shade at the foot of an artist's photo: dark enough for white at 4.5:1 over a white photo.
/// The top is left alone.
pub(crate) fn photo_shade() -> El {
    let shade = [
        (0.35, rune::Color::BLACK.alpha(0.0)),
        (1.0, rune::Color::BLACK.alpha(0.72)),
    ];
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .linear_gradient(std::f32::consts::PI, shade)
        .a11y_hidden()
}

/// One state of a part of a page, `key`, taking the place of another when something is loaded or
/// asked for anew. It fades in where it stands and pushes nothing.
pub(crate) fn state_of(app: &App, key: &str, content: El) -> El {
    app.lively(col().key(key.to_owned()).w_full())
        .transition(motion::through())
        .child(app.steady(col().w_full().mount_whole()).child(content))
}

/// The picture of the tile or card `key`. While its cover comes back from a page it is the one
/// from there, which is larger, and the frame cuts it: from a wide photo to a small circle.
fn tile_picture(app: &App, art: Option<&Art>, size: f32, key: &str) -> Cover {
    let own = || picture(app, art, size);
    let Some(home) = home_of(app, key) else {
        return own();
    };
    let large = art.map(|art| app.covers.get(&art.0, home.size, app.scale.get()));
    match large.filter(Picture::is_here) {
        Some(large) => Cover::new(&app.theme(), Some(large), size).clipped(),
        None => own().clipped(),
    }
}

/// Stands where the captions of the covers along `strip` are, `below` over the end of what holds
/// it, and tells all of them at once when they go beneath the glass.
pub(crate) fn captions_of(app: &App, strip: &str, below: f32) -> El {
    let place = el().w_full().h(metrics::CAPTION);
    el().pin(Some(0.0), None, Some(0.0), Some(below))
        .h(metrics::CAPTION)
        .inert()
        .child(watched(app, &captions(strip), place))
}

/// What the captions along a shelf sink by, all together.
pub(crate) fn captions(strip: &str) -> String {
    format!("{strip} captions")
}

/// A cover with two lines under it, on a shelf or in a grid. Under the pointer a play button
/// comes out over the cover. `strip` is the key of the row the card may be scrolled along in.
pub(crate) fn card(
    app: &App,
    scope: &str,
    group: &Collection,
    size: f32,
    strip: Option<&str>,
) -> El {
    card_in(app, scope, group, size, strip, strip)
}

/// The same where captions of one strip stand in several lines: `line` is the key of that of this
/// card, for [`captions_of`].
pub(crate) fn card_in(
    app: &App,
    scope: &str,
    group: &Collection,
    size: f32,
    strip: Option<&str>,
    line_of: Option<&str>,
) -> El {
    let t = &app.theme();
    let key = format!("{scope} {}", id_key(&group.id));
    let person = group.id.kind == CollectionKind::Artist;
    let radius = if person {
        shape::full(size)
    } else {
        shape::MEDIUM
    };
    let picture = tile_cover(app, group, size, radius, &key);
    let layer = el()
        .absolute(0.0, 0.0)
        .size(size, size)
        .radius(radius)
        .group_press()
        .press_fill(state::press(t.on_surface))
        .a11y_hidden()
        .child(ring_on(t, &key, radius));
    let square = el().size(size, size).child(picture).child(layer);
    let square = crate::lifting::lifts(app, square, size).children(
        (!person && app.hovered.iter().flatten().any(|hovered| *hovered == key))
            .then(|| buttons_over(app, &key, group)),
    );
    let align = if person {
        rune::Align::Center
    } else {
        rune::Align::Start
    };
    let caption = col()
        .w_full()
        .pt(space::S)
        .child(
            line(words::title(group), type_scale::TITLE_SMALL, t.on_surface)
                .w_full()
                .align(align),
        )
        .child(
            line(
                words::detail(group),
                type_scale::BODY_SMALL,
                t.on_surface_variant,
            )
            .w_full()
            .align(align),
        );
    let caption = match line_of {
        Some(line) => fades(app, &captions(line), caption),
        None => sinks(app, &key, caption),
    };
    let open = group.clone();
    let strip = strip.map(str::to_owned);
    let (hovered, from) = (key.clone(), key.clone());
    let card = crate::inside::opens(crate::lifting::lifting(app, col()), &key, group);
    let menu = menu_of(group, &key);
    card.key(key)
        .w(size)
        .role("listitem")
        .label(words::group(group))
        .focusable(true)
        .no_focus_ring()
        .press_group()
        .child(square)
        .child(caption)
        .on_hover_change(move |app: &mut App, on, _: &mut Tx| app.hover(&hovered, on))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.open_cover(&open, &from, size, strip.as_deref(), tx);
        })
        .on_secondary_press(menu)
}

/// Opens the menu of a collection where the pointer is. `key` is that of its tile, card or row.
pub(crate) fn menu_of(
    group: &Collection,
    key: &str,
) -> impl Fn(&mut App, rune::PointerPress, &mut Tx) + use<> {
    let (id, key) = (group.id.clone(), key.to_owned());
    move |app: &mut App, at: rune::PointerPress, _: &mut Tx| {
        app.overlay = Some(Overlay::Group {
            id: id.clone(),
            at: At::Point([at.x, at.y]),
            key: Some(key.clone()),
        });
    }
}

/// Look inside and play over a cover: glass, because they stand on a picture, and gone with the
/// pointer. Each has a corner of its own, so that on the smallest cover its middle still leads to
/// the page.
fn buttons_over(app: &App, key: &str, group: &Collection) -> El {
    let [now, _] = &app.hovered;
    let mut pieces = app.glass.group(&format!("over {key}"));
    let name = format!("{key} play");
    let id = group.id.clone();
    let play = pieces
        .piece(&name, Glass::clear())
        .size(metrics::TARGET, metrics::TARGET)
        .pill()
        .shown(now.as_deref() == Some(key))
        .label(tr!("Play {title}", title = words::title(group)))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.play_group(&id, false, tx);
        })
        .inked(rune::icon(PLAY.at(metrics::GLYPH), metrics::GLYPH))
        .el()
        // The keyboard has Enter to open and the page's own button to play.
        .focusable(false);
    let (from, group) = (key.to_owned(), group.clone());
    let look = pieces
        .piece(&format!("{key} look"), Glass::clear())
        .size(metrics::TARGET, metrics::TARGET)
        .pill()
        .shown(now.as_deref() == Some(key))
        .label(tr!("Look inside {title}", title = words::title(&group)))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.look_inside(&group, Some(&from), tx);
        })
        .inked(rune::icon(LOOK.at(metrics::GLYPH), metrics::GLYPH))
        .el()
        // It has Space for that.
        .focusable(false);
    pieces
        .el(row().justify_between().child(look).child(play))
        .pin(Some(space::S), None, Some(space::S), Some(space::S))
}

/// A tile on Home: a small cover and a name, for what was played lately.
pub(crate) fn tile(app: &App, group: &Collection) -> El {
    let t = &app.theme();
    let key = tile_key(&group.id);
    let (open, from) = (group.clone(), key.clone());
    let face = row()
        .grow(1.0)
        .min_w(0.0)
        .h(metrics::TILE)
        .gap(space::M)
        .pr(space::M)
        .center_y()
        .radius(shape::SMALL)
        .motion(motion::FAST_EFFECTS)
        .fill(t.surface_container)
        .group_fill(state::hovered(t.surface_container, t.on_surface))
        .group_press()
        .press_fill(state::pressed(t.surface_container, t.on_surface))
        .child(tile_cover(app, group, metrics::TILE, shape::SMALL, &key))
        .child(
            sinks(
                app,
                &key,
                line(words::title(group), type_scale::TITLE_SMALL, t.on_surface).w_full(),
            )
            .grow(1.0)
            .min_w(0.0),
        )
        .child(ring_on(t, &key, shape::SMALL));
    let menu = menu_of(group, &key);
    crate::inside::opens(row(), &key, group)
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .role("listitem")
        .label(words::group(group))
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(face)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.open_cover(&open, &from, metrics::TILE, None, tx);
        })
        .on_secondary_press(menu)
}

/// The key of each cover on the shelf or in the grid `scope`.
fn keys_of(
    scope: &str,
    groups: &Arc<[Collection]>,
) -> impl Fn(&App, usize) -> Cow<'_, str> + use<> {
    let (scope, groups) = (scope.to_owned(), Arc::clone(groups));
    move |_: &App, i: usize| {
        Cow::Owned(groups.get(i).map_or_else(
            || i.to_string(),
            |group| format!("{scope} {}", id_key(&group.id)),
        ))
    }
}

/// The button at the end of a song's row, for its menu. `menu` is told where that is to open.
pub(crate) fn more_for(
    app: &App,
    key: &str,
    title: &str,
    menu: impl Fn(&mut App, At) + 'static,
) -> El {
    let t = &app.theme();
    let (row, more) = (key.to_owned(), format!("{key}/more"));
    IconButton::new(t, &*more, &MORE, tr!("More for {title}", title))
        .ink(t.on_surface_variant)
        .quiet()
        .build()
        .focus_group_item(false)
        .focusable(app.is_near(key))
        .has_popup(HasPopup::Menu)
        .on_press(move |app: &mut App| {
            app.come_near(&row);
            menu(app, At::Control(more.clone()));
        })
}

/// What a row is dragged by to another place. The keyboard has keys of the row for that.
pub(crate) fn grip(t: &Theme, key: &str, title: &str) -> El {
    IconButton::new(t, format!("{key}/grip"), &GRIP, tr!("Move {title}", title))
        .ink(t.on_surface_variant)
        .quiet()
        .build()
        .focusable(false)
        .a11y_hidden()
}

/// The size of a cover on a shelf.
pub(crate) fn shelf_size(app: &App) -> f32 {
    if app.layout.get().compact() {
        metrics::SHELF_COMPACT
    } else {
        metrics::SHELF
    }
}

/// How high a shelf is, with its heading.
pub(crate) fn shelf_height(app: &App) -> f32 {
    space::L + metrics::TARGET + shelf_size(app) + metrics::CAPTION + space::S
}

/// A heading, and covers in one row that runs off the pane's edge. `from` is the page it stands
/// on, for the page that shows all of it.
pub(crate) fn shelf(app: &App, scope: &str, shelf: &Shelf, from: &PageRequest) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let size = shelf_size(app);
    let page = Page::Shelf {
        from: from.clone(),
        title: Arc::clone(&shelf.title),
    };
    let title = words::shelf(&shelf.title);
    let head = row()
        .w_full()
        .h(metrics::TARGET)
        .pl(margin)
        .pr(margin - space::M)
        .center_y()
        .child(
            heading(title, type_scale::TITLE_LARGE, 2, t)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            IconButton::new(
                t,
                format!("{scope} all"),
                &CHEVRON,
                tr!("Show all of {title}", title),
            )
            .build()
            .on_press(move |app: &mut App, tx: &mut Tx| app.open(page.clone(), tx)),
        );
    let of = scope.to_owned();
    let (items, keys) = (Arc::clone(&shelf.items), keys_of(scope, &shelf.items));
    let version = mark(shelf.items.iter().map(|group| &group.id));
    let scope = scope.to_owned();
    let strip_key = format!("{scope} strip");
    app.shelves
        .stand(app.nav.number(), &scope, &shelf.items, Some(&strip_key));
    let of_strip = strip_key.clone();
    let strip = app
        .off_edge(row().key(strip_key.clone()))
        .scroll_x()
        .scroll_margin(margin)
        .child(
            row()
                    .px(margin)
                    .gap(space::L)
                    .role("list")
                    .label(title)
                    .focus_group()
                    .focus_group_memory(true)
                    // A shelf at its beginning stays there when it holds something else.
                    .scroll_anchor_off_top()
                    .virtual_cols(shelf.items.len(), size, keys, move |app: &App, i: usize| {
                        match items.get(i) {
                            Some(group) => card(app, &scope, group, size, Some(&strip_key)),
                            None => el(),
                        }
                    })
                    .virtual_rows_version(version),
        );
    let shelf = col()
        .w_full()
        .h(shelf_height(app))
        .pt(space::L)
        .gap(space::XS)
        .child(sinks(app, &format!("{of} head"), head))
        .child(strip)
        .child(captions_of(app, &of_strip, space::S));
    app.hangs(shelf)
}

/// A number for what the keys of a long list are made of, for `virtual_rows_version`. Without one
/// Rune asks for the key of every row each time anything in the window changes, and each is a piece
/// of memory. Other keys must make another number.
pub(crate) fn mark<T: Hash>(parts: impl IntoIterator<Item = T>) -> u64 {
    let mut hasher = DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish()
}

/// Covers in as many columns as fit, at least 168 wide.
pub(crate) fn grid(
    app: &App,
    scope: &str,
    label: &str,
    groups: &Arc<[Collection]>,
    width: f32,
) -> El {
    let margin = app.layout.get().class.margin();
    let room = width - 2.0 * margin;
    let gap = space::L;
    let least = if app.layout.get().compact() {
        metrics::SHELF_COMPACT
    } else {
        metrics::GRID
    };
    let columns = ((room + gap) / (least + gap)).floor().max(1.0);
    let size = ((room + gap) / columns - gap).floor();
    let (items, keys) = (Arc::clone(groups), keys_of(scope, groups));
    let labels = Arc::clone(groups);
    app.shelves.stand(app.nav.number(), scope, groups, None);
    let version = mark(groups.iter().map(|group| &group.id));
    let scope = scope.to_owned();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a handful of columns"
    )]
    let columns = columns as usize;
    col()
        .key(format!("{scope} grid"))
        .w_full()
        .px(margin)
        .pt(space::S)
        .gap(gap)
        .role("list")
        .label(label)
        .focus_group()
        .focus_group_memory(true)
        .scroll_anchor_off_top()
        .virtual_grid(
            groups.len(),
            (size, size + metrics::CAPTION),
            keys,
            move |app: &App, i: usize| match items.get(i) {
                Some(group) => card(app, &scope, group, size, None),
                None => el(),
            },
        )
        .virtual_grid_cols(columns)
        .virtual_rows_version(version)
        .virtual_row_labels(move |_: &App, i: usize| {
            Cow::Owned(
                labels
                    .get(i)
                    .map_or_else(String::new, |group| words::title(group).to_owned()),
            )
        })
}
