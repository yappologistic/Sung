//! Discover: what is new, what most people listen to, and music by mood and kind, out of the
//! catalogue and for everybody the same.
//!
//! Home is made of what the person has. This page has nothing of theirs, so it is made to be
//! looked round in: covers of two sizes beside each other, a field of colours, and the charts.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use rune::{
    El, HasPopup, Path, PointerPress, Shape, SurfaceFit, Tx, canvas, col, el, icon, row, text,
};
use sung_assets::{CHEVRON, FALLING, RISING};
use sung_language::{mark, tr};
use sung_model::{
    Art, COUNTRIES, Charts, Collection, Command, Explore, Explored, Find, Front, Loadable, Mood,
    PageBody, PageRequest, Ranked, Setting, Track, Trend, country,
};
use sung_theme::{ACCENTS, FORMS, Tint, metrics, motion, shape, space, state, type_scale};
use sung_ui::{
    IconButton, Item, assist_chip, blank, heading, line, playing_bars, ring_on, weighed,
};

use crate::App;
use crate::app::{At, Overlay};
use crate::columns::Cells;
use crate::finds::Asks;
use crate::menus::{Lines, Title};
use crate::nav::{Destination, Page};
use crate::overlays::Act;
use crate::pages::shelf_list;
use crate::parts::{
    captions, captions_of, card, card_in, failed, grid, mark, page, state_of, tile, waiting,
};
use crate::sinking::{fades, sinks, watched};
use crate::songs::{List, Style, song};

/// The first page.
pub(crate) const FRONT: PageRequest = PageRequest::Explore(Explore::Front);

/// The button that says which country the charts are of.
pub(crate) const COUNTRY: &str = "charts country";
/// The size of a small cover among the new albums, and on a small window.
const SMALL: f32 = 112.0;
const SMALL_COMPACT: f32 = 96.0;
/// The tile of a mood.
const MOOD: [f32; 2] = [176.0, 72.0];
/// The square the shape on it stands in.
const FIGURE: f32 = 88.0;
/// The square of the shape behind an artist, which is a cover on a shelf.
const FRAME: f32 = metrics::SHELF;
/// The height of the mark with an artist's rank.
const RANK: f32 = 28.0;
/// The room for the rank of a song.
const PLACE: f32 = 56.0;
/// The width of a video, and on a small window.
const CLIP: f32 = 256.0;
const CLIP_COMPACT: f32 = 208.0;

/// The songs of a chart on the page. The others are in its playlist.
const SONGS: usize = 10;

/// What this page remembers from one frame to the next.
#[derive(Debug, Default)]
pub(crate) struct Discover {
    /// The colours of the moods, which take a while to work out.
    tints: RefCell<HashMap<(u32, bool, bool), Tint>>,
}

impl Discover {
    /// The colours of a thing with this one. There are as many as there are moods, twice that
    /// after a change of theme, and no more are kept.
    fn tint(&self, colour: u32, dark: bool, high_contrast: bool) -> Tint {
        const MOST: usize = 256;
        let mut tints = self.tints.borrow_mut();
        if tints.len() >= MOST {
            tints.clear();
        }
        let of = (colour, dark, high_contrast);
        *tints
            .entry(of)
            .or_insert_with(|| Tint::new(colour, dark, high_contrast))
    }
}

/// The countries there are charts of.
pub(crate) fn countries(app: &App) -> Lines {
    let chosen = &app.now.settings.finds.country;
    let lines = COUNTRIES.iter().map(|(code, name)| {
        let mut item = Item::bare(format!("country {code}"), tr(name));
        item.checked = **chosen == **code;
        let choice = Setting::Finds(Find::Country((*code).into()));
        (item, Act::Send(Command::Set(choice)))
    });
    Lines {
        title: Title::named(tr!("Charts of")),
        lines: lines.collect(),
    }
}

/// Whether a page on one of the ways back is to be loaded. The first page here is, once it is come
/// to: nobody is asked about it at the start, and nothing is kept of it while the person is
/// elsewhere.
pub(crate) fn is_wanted(app: &App, page: &Page) -> bool {
    app.nav.at() == Destination::Discover || *page != Page::Root(Destination::Discover)
}

/// What the page being shown needs beside its own request.
pub(crate) fn beside(app: &App) -> Option<PageRequest> {
    (*app.nav.page() == Page::Root(Destination::Discover)).then(|| charts_request(app))
}

/// The charts of the country that was chosen.
pub(crate) fn charts_request(app: &App) -> PageRequest {
    let country = Arc::clone(&app.now.settings.finds.country);
    PageRequest::Explore(Explore::Charts(country))
}

/// The first page.
pub(crate) fn discover(app: &App, width: f32) -> El {
    let (state, body) = match app.now.page(&FRONT) {
        Some(Loadable::Ready(PageBody::Explored(Explored::Front(found)))) => {
            ("discover all", front(app, found, width))
        }
        Some(Loadable::Failed(problem)) => ("discover failed", failed(app, problem, &FRONT)),
        _ => ("discover waiting", waiting(app)),
    };
    page(app, state_of(app, state, body))
}

/// A page behind the first.
pub(crate) fn whole(app: &App, what: &Explore, title: &str, width: f32) -> El {
    let request = PageRequest::Explore(what.clone());
    let body = match app.now.page(&request) {
        Some(Loadable::Ready(PageBody::Explored(found))) => match found {
            Explored::Shelves(shelves) => match &**shelves {
                [one] => grid(app, "explored", title, &one.items, width),
                _ => shelf_list(app, "explored", shelves, &request),
            },
            Explored::Songs(videos) => clips(app, &request, title, videos, width),
            Explored::Front(_) | Explored::Charts(_) => el(),
        },
        Some(Loadable::Failed(problem)) => failed(app, problem, &request),
        _ => waiting(app),
    };
    page(app, body)
}

fn front(app: &App, found: &Arc<Front>, width: f32) -> El {
    let albums = (!found.albums.is_empty()).then(|| {
        col()
            .w_full()
            .child(over(
                app,
                mark!("New albums and singles"),
                Some((Explore::Albums, tr!("Show all new albums and singles"))),
            ))
            .child(mosaic(app, &found.albums))
    });
    let moods = (!found.moods.is_empty()).then(|| {
        col()
            .w_full()
            .child(over(app, mark!("Moods and genres"), None))
            .child(field(app, &found.moods))
    });
    let videos = (!found.videos.is_empty()).then(|| {
        col()
            .w_full()
            .child(over(
                app,
                mark!("New videos"),
                Some((Explore::Videos, tr!("Show all new videos"))),
            ))
            .child(reel(
                app,
                mark!("New videos"),
                &found.videos,
                &List::Page(FRONT),
            ))
    });
    col()
        .w_full()
        .gap(space::L)
        .children(albums)
        .children(moods)
        .child(charts(app, width))
        .children(videos)
}

/// The heading over a part of the page, and the way to all of it.
/// It is given the English title, which its key is made of, like [`reel`].
pub(crate) fn over(app: &App, title: &'static str, all: Option<(Explore, &'static str)>) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let button = all.map(|(what, label)| {
        IconButton::new(t, format!("{title} all"), &CHEVRON, label)
            .build()
            .on_press(move |app: &mut App, tx: &mut Tx| {
                let page = Page::Explore {
                    what: what.clone(),
                    title: title.into(),
                };
                app.open(page, tx);
            })
    });
    let head = row()
        .w_full()
        .h(metrics::TARGET)
        .pl(margin)
        .pr(margin - space::M)
        .center_y()
        .child(
            heading(tr(title), type_scale::TITLE_LARGE, 2, t)
                .grow(1.0)
                .min_w(0.0),
        )
        .children(button);
    sinks(app, &format!("{title} head"), head)
}

// ---- New albums ----------------------------------------------------------------------------

/// How many covers stand together: a large one, and four small ones beside it.
const TOGETHER: usize = 5;

/// How large the small covers are, and the large one, which is as high as two small ones with
/// their captions.
fn sizes(app: &App) -> [f32; 2] {
    let layout = app.layout.get();
    let small = if layout.compact() || layout.height < metrics::NAV_FOLD_HEIGHT {
        SMALL_COMPACT
    } else {
        SMALL
    };
    [small, 2.0 * small + metrics::CAPTION + space::L]
}

/// Covers of two sizes in a row that runs off the pane's edge.
fn mosaic(app: &App, albums: &Arc<[Collection]>) -> El {
    const STRIP: &str = "new albums strip";
    const UPPER: &str = "new albums upper";
    let margin = app.layout.get().class.margin();
    let [small, large] = sizes(app);
    let gap = space::L;
    let wide = large + 2.0 * (gap + small);
    let high = large + metrics::CAPTION;
    let items = Arc::clone(albums);
    let version = mark(albums.iter().map(|album| &album.id));
    let blocks = albums.len().div_ceil(TOGETHER);
    app.shelves
        .stand(app.nav.number(), "new album", albums, Some(STRIP));
    let strip = app
        .off_edge(row().key(STRIP))
        .scroll_x()
        .scroll_margin(margin)
        .child(
            row()
                .px(margin)
                .gap(gap)
                .h(high)
                .role("list")
                .label(tr!("New albums and singles"))
                .focus_group()
                .focus_group_memory(true)
                .scroll_anchor_off_top()
                .virtual_cols(
                    blocks,
                    wide,
                    |_: &App, block: usize| Cow::Owned(format!("new albums {block}")),
                    move |app: &App, block: usize| {
                        let of = |place: usize| items.get(block * TOGETHER + place);
                        let one = |place: usize, size: f32, line: &str| {
                            of(place).map(|album| {
                                card_in(app, "new album", album, size, Some(STRIP), Some(line))
                            })
                        };
                        let pair = |top: usize| {
                            col()
                                .w(small)
                                .gap(gap)
                                .children(one(top, small, UPPER))
                                .children(one(top + 1, small, STRIP))
                        };
                        row()
                            .gap(gap)
                            .children(one(0, large, STRIP))
                            .child(pair(1))
                            .child(pair(3))
                    },
                )
                .virtual_rows_version(version),
        );
    // Of the two lines of captions, the upper one goes beneath the glass before the other.
    let upper = small + metrics::CAPTION + gap;
    el().w_full()
        .h(high)
        .child(strip)
        .child(captions_of(app, UPPER, upper))
        .child(captions_of(app, STRIP, 0.0))
}

// ---- Moods and kinds -----------------------------------------------------------------------

/// The outlines on the tiles, in a square of [`FIGURE`]. Material keeps such shapes
/// for moments like this one, and lets several stand beside each other
/// (M `/styles/shape/overview-principles`).
static FIGURES: LazyLock<Vec<Path>> = LazyLock::new(|| outlines(FIGURE));

/// The same behind the artists, in a square of [`FRAME`].
static FRAMES: LazyLock<Vec<Path>> = LazyLock::new(|| outlines(FRAME));

fn outlines(size: f32) -> Vec<Path> {
    FORMS.iter().map(|form| outline_of(form, size)).collect()
}

/// A form as a path in a square of `size`.
fn outline_of(form: &sung_theme::Form, size: f32) -> Path {
    /// Two degrees a step: a corner of the smallest radius still has five of them.
    const STEPS: u16 = 180;
    let half = size * 0.5;
    let point = |step: u16| {
        let turn = f32::from(step) / f32::from(STEPS) * std::f32::consts::TAU;
        let far = form.at(turn) * half;
        let (sin, cos) = turn.sin_cos();
        [half + far * sin, half - far * cos]
    };
    let path = Path::new().move_to(point(0));
    (1..STEPS)
        .fold(path, |path, step| path.line_to(point(step)))
        .close()
}

/// How many tiles stand one over the other.
const DEEP: usize = 4;

/// The moods and kinds as a field of tiles, which runs off the pane's edge.
fn field(app: &App, moods: &Arc<[Mood]>) -> El {
    const STRIP: &str = "moods strip";
    let margin = app.layout.get().class.margin();
    let items = Arc::clone(moods);
    let version = mark(moods.iter().map(|mood| &mood.id));
    let strip = app
        .off_edge(row().key(STRIP))
        .scroll_x()
        .scroll_margin(margin)
        .child(
            row()
                .px(margin)
                .gap(space::S)
                .role("list")
                .label(tr!("Moods and genres"))
                .focus_group()
                .focus_group_memory(true)
                .scroll_anchor_off_top()
                .virtual_cols(
                    moods.len().div_ceil(DEEP),
                    MOOD[0],
                    |_: &App, column: usize| Cow::Owned(format!("moods {column}")),
                    move |app: &App, column: usize| {
                        let first = column * DEEP;
                        let tiles = (first..first + DEEP)
                            .filter_map(|at| Some(mood(app, at, items.get(at)?)));
                        col().gap(space::S).children(tiles)
                    },
                )
                .virtual_rows_version(version),
        );
    // The end of the pane cuts tiles too, so the names of a row are told together.
    let rows = (0..DEEP).map(|row| {
        #[expect(clippy::cast_precision_loss, reason = "four at most")]
        let top = row as f32 * (MOOD[1] + space::S);
        el().pin(Some(0.0), Some(top), Some(0.0), None)
            .inert()
            .child(watched(app, &names_of(row), el().w_full().h(MOOD[1])))
    });
    el().w_full().child(strip).children(rows)
}

/// What the names on a row of tiles sink by, all together.
fn names_of(row: usize) -> String {
    format!("moods row {row}")
}

/// One of them: its name on its own colour, and a shape that comes a little nearer under the
/// pointer.
fn mood(app: &App, at: usize, mood: &Mood) -> El {
    let t = &app.theme();
    let key = format!("mood {}", mood.id);
    // One without a colour gets one of the person's choices, the next one another.
    let colour = match mood.colour {
        0 => ACCENTS
            .get(at % ACCENTS.len())
            .map_or(0, |(_, colour)| *colour),
        colour => colour,
    };
    let tint = app.discover.tint(colour, t.dark, t.high_contrast);
    let [wide, high] = MOOD;
    let size = FIGURE;
    let figure = FIGURES.get(at % FIGURES.len()).map(|path| {
        canvas(Shape::new().fill_path(path, tint.figure))
            .size(size, size)
            .absolute(wide - size * 0.8, high - size * 0.72)
            .group_scale(1.12)
            .motion(motion::FAST_SPATIAL)
            .a11y_hidden()
    });
    let page = Page::Explore {
        what: Explore::Mood(Arc::clone(&mood.id)),
        title: Arc::clone(&mood.name),
    };
    let face = el()
        .size(wide, high)
        .radius(shape::LARGE)
        .clip_rounded(shape::LARGE)
        .fill(tint.ground)
        .children(figure)
        .child(
            el().size(wide, high)
                .absolute(0.0, 0.0)
                .radius(shape::LARGE)
                .motion(motion::FAST_EFFECTS)
                .group_fill(state::hover(tint.ink))
                .group_press()
                .press_fill(state::press(tint.ink)),
        )
        .child(fades(
            app,
            &names_of(at % DEEP),
            el().padding(space::M).child(
                text(&*mood.name)
                    .font(weighed(type_scale::TITLE_SMALL))
                    .color(tint.ink)
                    .max_lines(2)
                    .w(wide - 2.0 * space::M),
            ),
        ));
    el().key(key.clone())
        .size(wide, high)
        .role("listitem")
        .label(&*mood.name)
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(face)
        .child(ring_on(t, &key, shape::LARGE))
        .on_press(move |app: &mut App, tx: &mut Tx| app.open(page.clone(), tx))
}

// ---- Charts --------------------------------------------------------------------------------

fn charts(app: &App, width: f32) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let request = charts_request(app);
    let chosen = &app.now.settings.finds.country;
    let name = tr(country(chosen).unwrap_or_default());
    let choose = assist_chip(t, COUNTRY, &sung_assets::CHEVRON_DOWN, name)
        .label(tr!("Charts of {name}, choose another country", name))
        .has_popup(HasPopup::Menu)
        .on_press(|app: &mut App| {
            let at = At::Control(COUNTRY.to_owned());
            app.overlay = Some(Overlay::Finds(Asks::Country(at)));
        });
    let head = row()
        .w_full()
        .h(metrics::TARGET)
        .px(margin)
        .gap(space::M)
        .center_y()
        .child(heading(tr!("Charts"), type_scale::TITLE_LARGE, 2, t))
        .child(choose);
    // Another country is another part of the page, which takes the place of this one.
    let (state, body) = match app.now.page(&request) {
        Some(Loadable::Ready(PageBody::Explored(Explored::Charts(found)))) => {
            ("found", chart(app, &request, found, width))
        }
        Some(Loadable::Failed(problem)) => ("failed", failed(app, problem, &request)),
        _ => ("waiting", waiting(app)),
    };
    col()
        .w_full()
        .child(sinks(app, "charts head", head))
        .child(state_of(app, &format!("charts {chosen} {state}"), body))
}

fn chart(app: &App, request: &PageRequest, found: &Arc<Charts>, width: f32) -> El {
    if found.artists.is_empty() && found.songs.is_empty() && found.lists.is_empty() {
        let t = &app.theme();
        return blank(
            t,
            &sung_assets::CHART,
            tr!("No charts for this country today"),
            None,
            None,
        );
    }
    let margin = app.layout.get().class.margin();
    let artists = (!found.artists.is_empty()).then(|| podium(app, &found.artists));
    let songs = (!found.songs.is_empty()).then(|| ranks(app, request, found, width));
    let columns: u8 = if width >= metrics::COLUMNS { 4 } else { 2 };
    let across = f32::from(columns);
    let least = ((width - 2.0 * margin - (across - 1.0) * space::S) / across).floor();
    let empty = found.lists.len().next_multiple_of(usize::from(columns)) - found.lists.len();
    let lists = (!found.lists.is_empty()).then(|| {
        row()
            .flex_wrap()
            .w_full()
            .px(margin)
            .gap(space::S)
            .role("list")
            .label(tr!("Charts as playlists"))
            .focus_group()
            .children(found.lists.iter().map(|list| tile(app, list).min_w(least)))
            .children((0..empty).map(|_| el().min_w(least).grow(1.0)))
    });
    col()
        .w_full()
        .gap(space::M)
        .children(artists)
        .children(songs)
        .children(lists)
}

/// The artists heard most, each in front of a shape and with the rank on it.
fn podium(app: &App, artists: &Arc<[Ranked]>) -> El {
    const STRIP: &str = "chart artists strip";
    let margin = app.layout.get().class.margin();
    let size = FRAME;
    let items = Arc::clone(artists);
    let version = mark(artists.iter().map(|one| &one.artist.id));
    let strip = app
        .off_edge(row().key(STRIP))
        .scroll_x()
        .scroll_margin(margin)
        .child(
            row()
                .px(margin)
                .gap(space::L)
                .role("list")
                .label(tr!("Artists"))
                .focus_group()
                .focus_group_memory(true)
                .scroll_anchor_off_top()
                .virtual_cols(
                    artists.len(),
                    size,
                    |_: &App, at: usize| Cow::Owned(format!("chart artist {at}")),
                    move |app: &App, at: usize| match items.get(at) {
                        Some(one) => laurel(app, at, one, STRIP),
                        None => el(),
                    },
                )
                .virtual_rows_version(version),
        );
    el().w_full()
        .h(size + metrics::CAPTION)
        .child(strip)
        .child(captions_of(app, STRIP, 0.0))
}

/// How large the photo is before its shape.
const PHOTO: f32 = 0.88;

/// An artist of the chart. The first three stand before the accent, the others before a grey.
fn laurel(app: &App, at: usize, one: &Ranked, strip: &str) -> El {
    let t = &app.theme();
    let size = FRAME;
    let photo = (size * PHOTO).floor();
    let inset = (size - photo) * 0.5;
    let first = at < 3;
    let (ground, badge, ink) = if first {
        (t.primary_container, t.primary, t.on_primary)
    } else {
        (
            t.surface_container_high,
            t.secondary_container,
            t.on_secondary_container,
        )
    };
    let frame = FRAMES.get(at % FRAMES.len()).map(|path| {
        canvas(Shape::new().fill_path(path, ground))
            .size(FRAME, FRAME)
            .absolute(0.0, 0.0)
            .a11y_hidden()
    });
    let glyph = match one.trend {
        Trend::Up => Some(&RISING),
        Trend::Down => Some(&FALLING),
        Trend::Same => None,
    };
    let rank = row()
        .h(RANK)
        .min_w(RANK)
        .justify_center()
        .px(space::S)
        .gap(space::XS)
        .center_y()
        .radius(shape::full(RANK))
        .fill(badge)
        .absolute(-inset, inset + photo - RANK)
        .inert()
        .label(standing(at, one.trend))
        .child(
            text((at + 1).to_string())
                .font(weighed(type_scale::tabular(type_scale::LABEL_LARGE)))
                .color(ink),
        )
        .children(
            glyph
                .map(|glyph| icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(ink)),
        );
    // The rank belongs to the artist it lies on, and is pressed with them.
    let artist = card(app, "chart artist", &one.artist, photo, Some(strip)).child(fades(
        app,
        &captions(strip),
        rank,
    ));
    el().w(size)
        .children(frame)
        .child(col().pt(inset).px(inset).child(artist))
}

/// "Number 3, rising".
fn standing(at: usize, trend: Trend) -> String {
    let rank = at + 1;
    match trend {
        Trend::Up => tr!("Number {rank}, rising", rank),
        Trend::Down => tr!("Number {rank}, falling", rank),
        Trend::Same => tr!("Number {rank}", rank),
    }
}

/// The songs heard most, in two columns where there is room.
fn ranks(app: &App, request: &PageRequest, found: &Charts, width: f32) -> El {
    let margin = app.layout.get().class.margin();
    let columns = if width >= metrics::COLUMNS { 2 } else { 1 };
    let shown = found.songs.len().min(SONGS).min(5 * columns);
    let each = shown.div_ceil(columns);
    #[expect(clippy::cast_precision_loss, reason = "one or two columns")]
    let wide = (width - 2.0 * margin) / columns as f32;
    let list = List::Page(request.clone());
    let style = Style {
        width: wide - PLACE,
        margin: space::S,
        numbered: false,
        grip: false,
        size: app.tall_row(),
    }
    .sized(app);
    let ranked = |at: usize| {
        let track = found.songs.get(at)?;
        let trend = found.trends.get(at).copied().unwrap_or_default();
        let key = format!("chart song {}", track.id.0);
        let line = song(app, &list, track, at, &key, style, &Cells::default());
        Some(
            row()
                .w_full()
                .center_y()
                .child(place(app, at, trend))
                .child(el().grow(1.0).min_w(0.0).child(line)),
        )
        .map(|row| sinks(app, &key, row))
    };
    let column = |from: usize| {
        col()
            .w(wide)
            .children((from..(from + each).min(shown)).filter_map(ranked))
    };
    row()
        .w_full()
        .px(margin)
        .items_start()
        .role("list")
        .label(tr!("Songs"))
        .focus_group()
        .children((0..columns).map(|at| column(at * each)))
}

/// The rank of a song and where it goes.
fn place(app: &App, at: usize, trend: Trend) -> El {
    let t = &app.theme();
    let sign = match trend {
        Trend::Up => Some((&RISING, t.primary)),
        Trend::Down => Some((&FALLING, t.on_surface_variant)),
        Trend::Same => None,
    };
    col()
        .w(PLACE)
        .items_center()
        .label(standing(at, trend))
        .child(
            text((at + 1).to_string())
                .font(weighed(type_scale::tabular(type_scale::HEADLINE_MEDIUM)))
                .color(t.on_surface),
        )
        .children(sign.map(|(glyph, ink)| {
            icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(ink)
        }))
}

// ---- Videos --------------------------------------------------------------------------------

/// The height of a picture this wide.
fn screen(width: f32) -> f32 {
    (width * 9.0 / 16.0).round()
}

/// Videos in one row that runs off the pane's edge.
pub(crate) fn reel(app: &App, title: &str, videos: &Arc<[Arc<Track>]>, list: &List) -> El {
    let key = format!("{title} strip");
    let margin = app.layout.get().class.margin();
    let wide = if app.layout.get().compact() {
        CLIP_COMPACT
    } else {
        CLIP
    };
    let list = list.clone();
    let (items, keys) = (Arc::clone(videos), Arc::clone(videos));
    let version = mark(videos.iter().map(|video| &video.id));
    let within = key.clone();
    let strip = app
        .off_edge(row().key(key.clone()))
        .scroll_x()
        .scroll_margin(margin)
        .child(
            row()
                .px(margin)
                .gap(space::L)
                .role("list")
                .label(tr(title).to_owned())
                .focus_group()
                .focus_group_memory(true)
                .scroll_anchor_off_top()
                .virtual_cols(
                    videos.len(),
                    wide,
                    move |_: &App, at: usize| clip_key("new video", &keys, at),
                    move |app: &App, at: usize| match items.get(at) {
                        Some(video) => {
                            clip(app, "new video", &list, video, at, wide, Some(&within))
                        }
                        None => el(),
                    },
                )
                .virtual_rows_version(version),
        );
    el().w_full()
        .h(screen(wide) + metrics::CAPTION)
        .child(strip)
        .child(captions_of(app, &key, 0.0))
}

fn clip_key<'a>(scope: &str, videos: &[Arc<Track>], at: usize) -> Cow<'a, str> {
    let id = videos.get(at).map_or("", |video| &*video.id.0);
    Cow::Owned(format!("{scope} {id}"))
}

/// All of them.
fn clips(app: &App, from: &PageRequest, title: &str, videos: &Arc<[Arc<Track>]>, width: f32) -> El {
    let margin = app.layout.get().class.margin();
    let (room, gap) = (width - 2.0 * margin, space::L);
    let least = if app.layout.get().compact() {
        CLIP_COMPACT
    } else {
        CLIP
    };
    let columns = ((room + gap) / (least + gap)).floor().max(1.0);
    let wide = ((room + gap) / columns - gap).floor();
    let list = List::Page(from.clone());
    let (items, keys) = (Arc::clone(videos), Arc::clone(videos));
    let version = mark(videos.iter().map(|video| &video.id));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a handful of columns"
    )]
    let columns = columns as usize;
    col()
        .key("videos grid")
        .w_full()
        .px(margin)
        .pt(space::S)
        .gap(gap)
        .role("list")
        .label(title.to_owned())
        .focus_group()
        .focus_group_memory(true)
        .scroll_anchor_off_top()
        .virtual_grid(
            videos.len(),
            (wide, screen(wide) + metrics::CAPTION),
            move |_: &App, at: usize| clip_key("video", &keys, at),
            move |app: &App, at: usize| match items.get(at) {
                Some(video) => clip(app, "video", &list, video, at, wide, None),
                None => el(),
            },
        )
        .virtual_grid_cols(columns)
        .virtual_rows_version(version)
}

/// The picture of a video, as wide as it was filmed.
fn still(app: &App, art: Option<&Art>, wide: f32, key: &str) -> El {
    let t = &app.theme();
    let place = el()
        .size(wide, screen(wide))
        .radius(shape::MEDIUM)
        .fill(t.surface_container_high)
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(shape::MEDIUM)
                .group_press()
                .press_fill(state::press(t.on_surface)),
        )
        .a11y_hidden();
    let place = match art {
        Some(art) => {
            let image = app.covers.quiet(&art.0, wide, app.scale.get());
            place.pixels_fit(image.pixels(), SurfaceFit::Fill)
        }
        None => place,
    };
    place.child(ring_on(t, key, shape::MEDIUM))
}

/// A video with its name under it. A press plays it and those after it.
fn clip(
    app: &App,
    scope: &str,
    list: &List,
    video: &Arc<Track>,
    at: usize,
    wide: f32,
    strip: Option<&str>,
) -> El {
    let t = &app.theme();
    let key = format!("{scope} {}", video.id.0);
    let current = app
        .now
        .player
        .track
        .as_ref()
        .is_some_and(|now| now.id == video.id);
    let artist = video.artist_line();
    let caption = col()
        .w_full()
        .pt(space::S)
        .child(line(&*video.title, type_scale::TITLE_SMALL, t.on_surface).w_full())
        .child(line(&*artist, type_scale::BODY_SMALL, t.on_surface_variant).w_full());
    let caption = match strip {
        Some(strip) => fades(app, &captions(strip), caption),
        None => sinks(app, &key, caption),
    };
    let picture = still(app, video.art.as_ref(), wide, &key).children(current.then(|| {
        let high = screen(wide);
        // In the middle, as over a cover.
        playing_bars(metrics::ROW_COVER, shape::SMALL).absolute(
            (wide - metrics::ROW_COVER) * 0.5,
            (high - metrics::ROW_COVER) * 0.5,
        )
    }));
    let (menu_list, menu_track) = (list.clone(), Arc::clone(video));
    let (list, id) = (list.clone(), video.id.clone());
    col()
        .key(key)
        .w(wide)
        .role("listitem")
        .label(format!("{}, {artist}", video.title))
        .focusable(true)
        .no_focus_ring()
        .press_group()
        .child(picture)
        .child(caption)
        .on_press(move |app: &mut App, tx: &mut Tx| app.play_from(&list, &id, at, tx))
        .on_secondary_press(move |app: &mut App, press: PointerPress, _: &mut Tx| {
            app.overlay = Some(Overlay::Song {
                track: Arc::clone(&menu_track),
                from: Some((menu_list.clone(), at)),
                row: None,
                at: At::Point([press.x, press.y]),
            });
        })
}
