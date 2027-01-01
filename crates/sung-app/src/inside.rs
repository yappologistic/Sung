//! A look inside: an album or a playlist opens where its cover stands, a song of it is heard, and
//! the page is still there.
//!
//! The cover grows into a panel around it and goes back into it (M
//! `/styles/motion/transitions/transition-patterns`, "Container transform"). The panel stands
//! where the cover does, as far as the page has room for it, and on a window without that room it
//! is a sheet from below. It holds the keyboard as a dialog does, but lays no shade over the page:
//! nothing has to be answered here.
//!
//! Space opens it on the cover the keyboard is on and closes it again. Left and Right go to the
//! covers beside that one, and the panel goes along. There is never more than one, it keeps no
//! songs of its own, and what it shows is a page like any other to the engine: open while it is
//! looked at, and closed with it.

use std::cell::RefCell;
use std::sync::Arc;

use rune::{Cx, Edge, El, Key, KeyEvent, Mods, ScrollFade, Transition, Tx, WakeKey, col, el, row};
use sung_assets::{CLOSE, EXPAND, LOOK, PLAY, PLUS, SHUFFLE};
use sung_language::{mark, tr};
use sung_model::{
    ArtistRef, Collection, CollectionKind, Command, Loadable, More, PageBody, PageRequest, Problem,
    Track,
};
use sung_theme::{metrics, motion, shape, space, type_scale};
use sung_ui::{
    Button, Cover, IconButton, Item, Look, line, loading, message, paragraph, ring_on, scroll,
    shade,
};

use crate::App;
use crate::app::Overlay;
use crate::overlays::Act;
use crate::pages::{By, facts, whose};
use crate::parts::{COVER_OF, cover_name, failed, flies, id_key, state_of};
use crate::songs::{List, Place, Style, songs_in};
use crate::words;

/// What it is called wherever it is offered.
const NAME: &str = mark!("Look inside");

/// The key of the cover in the panel, which has the keyboard first.
const COVER: &str = "inside cover";
/// That of what scrolls in it.
const SONGS: &str = "inside songs";

/// The panel at its largest: ten songs beside the cover and what is written under it.
const PANEL: (f32, f32) = (720.0, 440.0);
/// With less room than this for it, the names of the songs would be cut after a word or two, or the
/// cover would be smaller than the one on the page. Then it is a sheet.
const LEAST: (f32, f32) = (560.0, 320.0);
/// What stands under the cover: the title in two lines, the artist and the buttons.
const UNDER: f32 = 148.0;
/// How much of the window the sheet takes (M `/components/bottom-sheets`: it never covers all).
const SHEET_SHARE: f32 = 0.85;
/// How long a cover is looked at before its songs are asked for, in seconds, once the panel goes
/// from one to the next: who walks past ten of them has asked for none.
const LOOKED: f64 = 0.2;
/// Less than any frame lasts, in seconds.
const SOON: f64 = 0.001;

/// Left, top, width and height.
type Rect = [f32; 4];

/// Covers that stand one after the other on a page.
#[derive(Clone, Debug)]
struct Shelf {
    /// What their keys begin with.
    scope: String,
    groups: Arc<[Collection]>,
    /// So many of them are on the page.
    count: usize,
    /// The key of the row they are scrolled along in.
    strip: Option<String>,
}

impl Shelf {
    fn key(&self, at: usize) -> Option<String> {
        let group = self.groups.get(..self.count)?.get(at)?;
        Some(format!("{} {}", self.scope, id_key(&group.id)))
    }

    /// Which of them has this key.
    fn place(&self, key: &str) -> Option<usize> {
        let id = key.strip_prefix(&self.scope)?.strip_prefix(' ')?;
        let groups = self.groups.iter().take(self.count);
        groups
            .enumerate()
            .find_map(|(at, group)| (id_key(&group.id) == id).then_some(at))
    }
}

/// The covers on the page being shown, noted as they are drawn. Only what stands on one page is
/// kept, and the groups are those of the page itself.
#[derive(Debug, Default)]
pub(crate) struct Shelves(RefCell<(u64, Vec<Shelf>)>);

impl Shelves {
    /// Notes that visit `page` shows these groups in a row or a grid, each under the key that
    /// `scope` and its own name make.
    pub(crate) fn stand(
        &self,
        page: u64,
        scope: &str,
        groups: &Arc<[Collection]>,
        strip: Option<&str>,
    ) {
        self.stand_first(page, scope, groups, groups.len(), strip);
    }

    /// The same for the first `count` of them.
    pub(crate) fn stand_first(
        &self,
        page: u64,
        scope: &str,
        groups: &Arc<[Collection]>,
        count: usize,
        strip: Option<&str>,
    ) {
        let (on, shelves) = &mut *self.0.borrow_mut();
        if *on != page {
            *on = page;
            shelves.clear();
        }
        match shelves.iter_mut().find(|shelf| shelf.scope == scope) {
            Some(shelf) if Arc::ptr_eq(&shelf.groups, groups) => shelf.count = count,
            Some(shelf) => (shelf.groups, shelf.count) = (Arc::clone(groups), count),
            None => shelves.push(Shelf {
                scope: scope.to_owned(),
                groups: Arc::clone(groups),
                count,
                strip: strip.map(str::to_owned),
            }),
        }
    }

    /// The shelf on which something has this key, and its place there.
    fn find(&self, key: &str) -> Option<(Shelf, usize)> {
        let (_, shelves) = &*self.0.borrow();
        shelves
            .iter()
            .find_map(|shelf| Some((shelf.clone(), shelf.place(key)?)))
    }
}

/// What is looked into, or was until a moment ago.
#[derive(Debug)]
pub(crate) struct Inside {
    group: Collection,
    /// The key of the tile, card or row it stands on.
    key: Option<String>,
    /// What stands beside it, and its place there.
    among: Option<(Shelf, usize)>,
    /// The visit it was opened on. On another page it is not there.
    page: u64,
    /// Where its cover was when it was looked for last.
    from: Option<Rect>,
    open: bool,
    /// Whether it has set out. It is drawn once where the cover is and grows from there.
    out: bool,
    /// When it was first drawn.
    since: Option<f64>,
    /// When its songs are asked for, if that is still to come.
    due: Option<f64>,
    /// Until when it is on its way back.
    until: Option<f64>,
}

/// Whether there is something to look into: songs, and not a person.
fn has_songs(group: &Collection) -> bool {
    group.id.kind != CollectionKind::Artist
}

/// Lets Space open `group` on its tile, card or row `key`. Everywhere else it plays and pauses, and
/// on these it did what Enter still does: it went to the page.
pub(crate) fn opens(on: El, key: &str, group: &Collection) -> El {
    if !has_songs(group) {
        return on;
    }
    let (key, group) = (key.to_owned(), group.clone());
    on.on_key(move |app: &mut App, pressed: &KeyEvent, tx: &mut Tx| {
        let is_space = is_space(pressed);
        if is_space {
            app.look_inside(&group, Some(&key), tx);
        }
        is_space
    })
}

fn is_space(key: &KeyEvent) -> bool {
    key.mods == Mods::NONE && matches!(&key.key, Key::Text(text) if text == " ")
}

/// The line in the menu of a group on its tile, card or row `key`.
pub(crate) fn line_of(group: &Collection, key: &str) -> Option<(Item, Act)> {
    has_songs(group).then(|| {
        let act = Act::Inside(Box::new(group.clone()), Some(key.to_owned()));
        (Item::new("menu inside", &LOOK, tr(NAME)), act)
    })
}

/// The line among the quick actions: for the cover the keyboard was on, or the one under the
/// pointer, or else the album of the song that is on. It says which.
pub(crate) fn action(app: &App) -> Option<(Item, Act)> {
    let before = match &app.overlay {
        Some(Overlay::Actions(acting)) => acting.over_what(),
        _ => None,
    };
    let [hovered, _] = &app.hovered;
    let here = before
        .into_iter()
        .chain(hovered.as_deref())
        .find_map(|key| {
            let (shelf, at) = app.shelves.find(key)?;
            let group = shelf.groups.get(at).filter(|group| has_songs(group))?;
            Some((group.clone(), Some(key.to_owned())))
        });
    let (group, key) = here.or_else(|| Some((album_of(app)?, None)))?;
    let item = Item::new("act inside", &LOOK, tr(NAME)).now(words::title(&group));
    Some((item, Act::Inside(Box::new(group), key)))
}

/// The album of the song that is on.
fn album_of(app: &App) -> Option<Collection> {
    let track = app.now.player.track.as_ref()?;
    let album = track.album.as_ref()?;
    Some(Collection {
        id: sung_model::CollectionId {
            kind: CollectionKind::Album,
            id: Arc::clone(album.id.as_ref()?),
        },
        title: Arc::clone(&album.title),
        detail: track.artist_line().into(),
        art: track.art.clone(),
    })
}

impl App {
    /// Opens a group where it stands: on the tile, card or row `key`, or by itself.
    pub(crate) fn look_inside(&mut self, group: &Collection, key: Option<&str>, tx: &mut Tx) {
        self.inside = Some(Inside {
            group: group.clone(),
            key: key.map(str::to_owned),
            among: key.and_then(|key| self.shelves.find(key)),
            page: self.nav.number(),
            from: None,
            open: true,
            out: false,
            since: None,
            due: None,
            until: None,
        });
        self.see_cover(false, tx);
        tx.animated();
    }

    /// Whether something is looked into now.
    pub(crate) fn looks_inside(&self) -> bool {
        self.inside.as_ref().is_some_and(|inside| inside.open)
    }

    /// Whether that is the one on the tile or card `key`, whose cover is in the panel then.
    pub(crate) fn stands_open(&self, key: &str) -> bool {
        self.inside
            .as_ref()
            .is_some_and(|inside| inside.key.as_deref() == Some(key))
    }

    /// The page the panel shows, once its songs are wanted.
    pub(crate) fn inside_request(&self) -> Option<PageRequest> {
        let inside = self.inside.as_ref()?;
        let wanted = inside.open && inside.due.is_none();
        let is_page = inside.group.id.kind != CollectionKind::Liked;
        (wanted && is_page).then(|| PageRequest::Collection(inside.group.id.clone()))
    }

    /// Notes where the cover is that is looked into, and brings it into sight if it is not and
    /// that is `wanted`.
    fn see_cover(&self, wanted: bool, tx: &mut Tx) {
        let key = self.inside.as_ref().and_then(|inside| inside.key.clone());
        let Some(key) = key else { return };
        // The view knows the place a frame later, and by then the panel has set out.
        tx.read_layout(place_of(&key), move |app: &mut App, place, tx| {
            let layout = app.layout.get();
            let top = layout.gutter + crate::tops::reaches(app, app.nav.page(), &layout);
            let foot = layout.height - layout.floating().max(layout.gutter);
            let main = layout.main;
            let is_seen = place.is_some_and(|[x, y, wide, high]| {
                x >= main.x && x + wide <= main.end() && y >= top && y + high <= foot
            });
            if wanted && !is_seen {
                tx.scroll_into_view(key);
            }
            if let Some(inside) = &mut app.inside {
                inside.from = place;
            }
        });
    }

    /// Goes to the cover before the one that is open, or to the one `after` it. At either end it
    /// stays.
    fn step_inside(&mut self, after: bool, tx: &mut Tx) {
        let Some(inside) = &mut self.inside else {
            return;
        };
        let Some((shelf, at)) = &mut inside.among else {
            return;
        };
        let mut next = *at;
        // Artists stand among the covers of some pages, and there is nothing in them.
        let (group, key) = loop {
            let to = if after {
                next.checked_add(1)
            } else {
                next.checked_sub(1)
            };
            let Some((to, key)) = to.and_then(|to| Some((to, shelf.key(to)?))) else {
                return;
            };
            next = to;
            match shelf.groups.get(next) {
                Some(group) if has_songs(group) => break (group.clone(), key),
                _ => {}
            }
        };
        *at = next;
        (inside.group, inside.key) = (group, Some(key));
        inside.due = Some(tx.clock() + LOOKED);
        // The song that had the keyboard is gone.
        tx.focus(COVER, tx.focus_visible());
        self.see_cover(true, tx);
    }

    /// Closes it: the panel goes back into its cover, and so does the keyboard.
    pub(crate) fn close_inside(&mut self, tx: &mut Tx) {
        let Some(inside) = &mut self.inside else {
            return;
        };
        inside.open = false;
        if let Some(key) = &inside.key {
            tx.return_focus(key.clone(), tx.by_keys());
        }
        tx.animated();
    }

    /// Goes to the page of what is looked into.
    fn enter_inside(&mut self, tx: &mut Tx) {
        let Some(inside) = &self.inside else {
            return;
        };
        let (group, place) = (inside.group.clone(), inside.key.clone().zip(inside.from));
        let strip = inside
            .among
            .as_ref()
            .and_then(|(shelf, _)| shelf.strip.clone());
        match place {
            Some((key, [.., size])) => {
                self.open_cover(&group, &key, size, strip.as_deref(), tx);
            }
            None => self.open_group(&group, tx),
        }
    }

    /// Lets go of the panel for a page that is opened from it. The way back from there is to the
    /// cover, whose key this is, and not to a panel that is no longer there.
    pub(crate) fn leave_inside(&mut self) -> Option<String> {
        self.inside.take().and_then(|inside| inside.key)
    }

    /// A key while something is looked into, that nothing in the panel wanted first.
    pub(crate) fn inside_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if key.mods != Mods::NONE {
            return false;
        }
        match &key.key {
            // On a button or a song it presses that.
            _ if is_space(key) && tx.focused().is_none_or(|on| on == COVER) => {
                self.close_inside(tx);
            }
            Key::Left => self.step_inside(false, tx),
            Key::Right => self.step_inside(true, tx),
            Key::Down if !tx.focus_within(SONGS) => tx.focus_next_in(SONGS, true),
            _ => return false,
        }
        true
    }

    /// Sends the panel on its way, asks for its songs once they are wanted, and lets go of it when
    /// it is back or its page is gone.
    pub(crate) fn follow_inside(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let gone = self.full.is_some() || self.is_new() || self.mini.open;
        let page = self.nav.number();
        let still = self.still();
        let Some(inside) = &mut self.inside else {
            return false;
        };
        if gone || inside.page != page {
            self.inside = None;
            return true;
        }
        if !inside.open {
            let until = *inside.until.get_or_insert(clock + motion::THERE_SECONDS);
            // Without a cover to go back into it fades, and Rune sees to that.
            if clock < until && inside.from.is_some() && !still {
                tx.wake_at_key(key, until);
                return false;
            }
            self.inside = None;
            return true;
        }
        let since = *inside.since.get_or_insert(clock);
        let mut changed = false;
        if !inside.out {
            inside.out = clock > since;
            changed = inside.out;
            if inside.out {
                tx.animated();
            } else {
                tx.wake_at_key(key, since + SOON);
            }
        }
        match inside.due {
            Some(due) if clock >= due => inside.due = None,
            Some(due) => tx.wake_at_key(key, due),
            None => {}
        }
        changed
    }
}

/// Where the cover on a tile, card or row is.
fn place_of(key: &str) -> String {
    format!("{key}/{COVER_OF}")
}

/// How the panel stands.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seat {
    at: Rect,
    /// The side of the cover in it.
    cover: f32,
    sheet: bool,
}

/// Where the panel stands: its cover over the one it came from, as near as the main pane lets it.
fn seat(app: &App, from: Option<Rect>) -> Seat {
    let layout = app.layout.get();
    let (window, gap) = ([layout.width, layout.height], space::S);
    let (left, right) = (layout.main.x + gap, layout.main.end() - gap);
    let top = layout.gutter + gap;
    let foot = layout.height - layout.floating().max(layout.gutter) - gap;
    let (wide, high) = (PANEL.0.min(right - left), PANEL.1.min(foot - top));
    if wide < LEAST.0 || high < LEAST.1 {
        let high = (window[1] * SHEET_SHARE).round();
        let wide = (window[0] - 2.0 * gap).min(metrics::SETTINGS_MAX);
        return Seat {
            at: [
                ((window[0] - wide) * 0.5).round(),
                window[1] - gap - high,
                wide,
                high,
            ],
            cover: metrics::HEADER_COVER_COMPACT,
            sheet: true,
        };
    }
    let cover = high - 2.0 * space::XL - UNDER;
    let to_cover = space::XL + cover * 0.5;
    let [x, y] = match from {
        Some([x, y, wide, high]) => [x + wide * 0.5 - to_cover, y + high * 0.5 - to_cover],
        // In the middle, where it is told apart from everything else.
        None => [
            f32::midpoint(left, right) - wide * 0.5,
            f32::midpoint(top, foot) - high * 0.5,
        ],
    };
    Seat {
        at: [
            x.min(right - wide).max(left).round(),
            y.min(foot - high).max(top).round(),
            wide,
            high,
        ],
        cover: cover.floor(),
        sheet: false,
    }
}

/// What is known of a group.
struct Known {
    list: List,
    by: By,
    tracks: Arc<[Arc<Track>]>,
}

/// What there is to show of it.
enum Shown {
    Songs(Known),
    Waiting,
    Failed(Problem),
}

fn shown(app: &App, group: &Collection) -> Shown {
    if group.id.kind == CollectionKind::Liked {
        return Shown::Songs(Known {
            list: List::Liked,
            by: By::default(),
            tracks: Arc::clone(&app.now.library.liked),
        });
    }
    let request = PageRequest::Collection(group.id.clone());
    let known = |by: By, tracks: &Arc<[Arc<Track>]>| {
        Shown::Songs(Known {
            list: List::Page(request.clone()),
            by,
            tracks: Arc::clone(tracks),
        })
    };
    match app.now.page(&request) {
        Some(Loadable::Ready(PageBody::Album(album))) => {
            let by = By {
                artists: album.artists.clone(),
                year: album.year.clone(),
            };
            known(by, &album.tracks)
        }
        Some(Loadable::Ready(PageBody::Playlist(list))) => known(By::default(), &list.tracks),
        Some(Loadable::Failed(problem)) => Shown::Failed(problem.clone()),
        _ => Shown::Waiting,
    }
}

/// The panel, or the sheet, or nothing.
pub(crate) fn draw(app: &App, cx: &Cx<App>) -> Vec<El> {
    let Some(inside) = &app.inside else {
        return Vec::new();
    };
    let still = app.still();
    let from = inside.key.as_deref().and_then(|key| {
        let place = cx.window_layout(&place_of(key)).or(inside.from);
        place.filter(|[_, _, wide, _]| *wide > 0.0)
    });
    let small = from.map(|[_, _, wide, _]| wide);
    let seat = seat(app, from);
    let from = from.filter(|_| !seat.sheet && !still);
    if !inside.open && from.is_none() {
        // It fades by itself, or goes down where it came from.
        return Vec::new();
    }
    let t = &app.theme();
    let is_away = !(inside.open && inside.out);
    let away = from.filter(|_| is_away);
    let [left, top, wide, high] = away.unwrap_or(seat.at);
    let radius = if away.is_some() {
        shape::MEDIUM
    } else {
        shape::EXTRA_LARGE
    };
    let written = away.is_none().then(|| written(app, inside, &seat));
    let panel = el()
        .key("inside")
        // Where it is at any moment, and so wide, the cover and the panel are of one piece
        // (S `DialogTokens.ContainerColor`, `ElevationTokens.Level3`).
        .radius(radius)
        .clip_rounded(radius)
        .fill(t.surface_container_high)
        .shadow(8.0, 24.0, t.scrim.alpha(if away.is_some() { 0.0 } else { 0.3 }))
        .motion(motion::DEFAULT_SPATIAL)
        .frame_motion(motion::DEFAULT_SPATIAL)
        .size(wide, high)
        .child(picture(app, inside, &seat, away, small))
        .children(written);
    let panel = if inside.open {
        panel
            .role("dialog")
            .label(tr!("Inside {title}", title = words::title(&inside.group)))
            .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| app.inside_key(key, tx))
            .modal_tx(true, App::close_inside)
    } else {
        panel.inert()
    };
    if seat.sheet {
        // It comes over the edge of the window, so what holds it reaches down to that.
        let low = app.layout.get().height - top;
        let holder = el()
            .key("inside sheet")
            .absolute(left, top)
            .size(wide, low)
            .child(panel);
        return vec![
            shade(t).key("inside shade"),
            motion::slide(holder, Edge::Bottom, still),
        ];
    }
    let panel = panel.absolute(left, top);
    vec![if from.is_some() {
        // It goes the whole way itself. Only a page that is opened from it takes its place.
        let leaves = if inside.open {
            motion::fade()
        } else {
            Transition::none()
        };
        panel.transition(Transition::asymmetric(Transition::none(), leaves))
    } else if still {
        panel.transition(motion::fade())
    } else {
        motion::grow(panel)
    }]
}

/// The cover, which leads to the page. On its way it is as large as the panel is there. `small` is
/// the size it has on the page.
fn picture(app: &App, inside: &Inside, seat: &Seat, away: Option<Rect>, small: Option<f32>) -> El {
    let t = &app.theme();
    let edge = if seat.sheet { space::L } else { space::XL };
    let top = if seat.sheet {
        metrics::SHEET_GRIP.1 + 2.0 * space::M
    } else {
        edge
    };
    let [left, top, side] = match away {
        Some([_, _, wide, _]) => [0.0, 0.0, wide],
        None => [edge, top, seat.cover],
    };
    let group = &inside.group;
    let get = |size: f32| {
        let art = group.art.as_ref()?;
        Some(app.covers.get(&art.0, size, app.scale.get()))
    };
    // Until it is there in its new size it is the one from the page.
    let large = get(seat.cover);
    let small = || get(small?).filter(sung_ui::Picture::is_here);
    let image = match large {
        Some(large) if !large.is_here() => small().or(Some(large)),
        large => large,
    };
    let radius = shape::MEDIUM;
    let face = if group.id.kind == CollectionKind::Liked {
        crate::pages::heart(app, seat.cover)
    } else {
        Cover::new(t, image, seat.cover)
            .radius(radius)
            .clipped()
            .build()
    };
    let face = face.w_full().h_full();
    let face = match &inside.key {
        // The page that is opened from here takes the picture with it.
        Some(key) => flies(app, face, &cover_name(app, key)),
        None => face,
    };
    el().key(COVER)
        // It takes the place of the cover on the page at once. If it faded in, there would be a
        // hole for as long.
        .mount_whole()
        .absolute(left, top)
        .size(side, side)
        .radius(radius)
        .frame_motion(motion::DEFAULT_SPATIAL)
        .role("button")
        .label(words::group(group))
        .focusable(true)
        .no_focus_ring()
        .autofocus()
        .child(face)
        .child(ring_on(t, COVER, radius))
        .on_press(App::enter_inside)
}

/// Everything in it but the cover. It is laid out once, where it will stand, and the panel uncovers
/// it as it grows.
fn written(app: &App, inside: &Inside, seat: &Seat) -> El {
    let t = &app.theme();
    let group = &inside.group;
    let [_, _, wide, high] = seat.at;
    let shown = shown(app, group);
    let waiting = By {
        // An album says whose it is before its page is there.
        artists: (group.id.kind == CollectionKind::Album && !group.detail.is_empty())
            .then(|| ArtistRef {
                name: Arc::clone(&group.detail),
                id: None,
            })
            .into_iter()
            .collect(),
        year: None,
    };
    let (by, said) = match &shown {
        Shown::Songs(known) => (&known.by, facts(&known.by, &known.tracks)),
        Shown::Waiting | Shown::Failed(_) => (&waiting, String::new()),
    };
    let title = paragraph(words::title(group), type_scale::TITLE_LARGE, t.on_surface)
        .max_lines(2)
        .role("heading")
        .level(2);
    let whose = whose(app, by, 1);
    let said = line(said, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let buttons = buttons(app, group, &shown);
    let page = IconButton::new(t, "inside page", &EXPAND, tr!("Open the page"))
        .build()
        .on_press(App::enter_inside);
    let close = IconButton::new(t, "inside close", &CLOSE, tr!("Close"))
        .build()
        .on_press(App::close_inside);
    let songs = |wide: f32, high: f32| songs(app, group, &shown, (wide, high));
    let content = if seat.sheet {
        let (grip, thick) = metrics::SHEET_GRIP;
        let grip = el()
            .size(grip, thick)
            .my(space::M)
            .self_center()
            .radius(shape::full(thick))
            .fill(t.on_surface_variant)
            .a11y_hidden();
        let over = thick + 2.0 * space::M + seat.cover + metrics::HEADER;
        let names = col()
            .w_full()
            .h(seat.cover)
            .pl(seat.cover + space::L)
            .gap(space::XXS)
            .justify_end()
            .child(title)
            .children(whose)
            .child(said);
        let below = row()
            .w_full()
            .h(metrics::HEADER)
            .center_y()
            .child(buttons.grow(1.0))
            .child(page)
            .child(close.mr(-space::M));
        col()
            .size(wide, high)
            .child(grip)
            .child(col().w_full().px(space::L).child(names).child(below))
            .child(songs(wide, high - over))
    } else {
        let beside = space::XL + seat.cover;
        let under = col()
            .absolute(space::XL, beside)
            .size(seat.cover, high - beside - space::XL)
            .pt(space::M)
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .clip_y()
                    .child(title)
                    .children(whose),
            )
            .child(buttons);
        let from = beside + space::S;
        let head = row()
            .w_full()
            .h(metrics::HEADER)
            .pl(space::L)
            .pr(space::S)
            .center_y()
            .child(said.grow(1.0).min_w(0.0))
            .child(page)
            .child(close);
        let list = col()
            .absolute(from, 0.0)
            .size(wide - from, high)
            .child(head)
            .child(songs(wide - from, high - metrics::HEADER));
        el().size(wide, high).child(under).child(list)
    };
    // One album takes the place of another as one text does of another.
    let key = format!("inside {}", id_key(&group.id));
    app.lively(el().key(key).absolute(0.0, 0.0).size(wide, high))
        .transition(motion::through())
        .child(
            app.steady(el().size(wide, high).mount_whole())
                .child(content),
        )
}

/// Play, shuffle and add. Before the songs are there two of them can be used already.
fn buttons(app: &App, group: &Collection, shown: &Shown) -> El {
    let t = &app.theme();
    let tracks = match shown {
        Shown::Songs(known) => Some(&known.tracks),
        Shown::Waiting | Shown::Failed(_) => None,
    };
    let playable = match shown {
        Shown::Failed(_) => false,
        Shown::Waiting => true,
        Shown::Songs(known) => !known.tracks.is_empty(),
    };
    let act = |shuffle: bool| {
        let id = group.id.clone();
        move |app: &mut App, tx: &mut Tx| app.play_group(&id, shuffle, tx)
    };
    let button = |key: &str, glyph, words: &str, bare: bool, enabled: bool| {
        let button = Button::new(t, key, words, Look::Tonal)
            .glyph(glyph)
            .enabled(enabled);
        if bare { button.bare() } else { button }.build()
    };
    let play = button("inside play", &PLAY, tr!("Play"), false, playable);
    let shuffle = button("inside shuffle", &SHUFFLE, tr!("Shuffle"), true, playable);
    let songs = tracks.filter(|tracks| !tracks.is_empty()).cloned();
    let add = button(
        "inside add",
        &PLUS,
        tr!("Add to playlist"),
        true,
        songs.is_some(),
    );
    let add = match songs {
        Some(songs) => {
            let request = match shown {
                Shown::Songs(known) => match &known.list {
                    List::Page(request) => Some(request.clone()),
                    _ => None,
                },
                _ => None,
            };
            let (incomplete, request_more) = request.as_ref().map_or((false, false), |request| {
                match app.now.page(request) {
                    Some(Loadable::Ready(PageBody::Playlist(list))) => {
                        (
                            matches!(&list.more, More::There | More::Coming),
                            matches!(&list.more, More::There),
                        )
                    }
                    _ => (false, false),
                }
            });
            add.on_press(move |app: &mut App| {
                if incomplete {
                    if let Some(request) = request.clone() {
                        if request_more {
                            app.send(Command::More(request));
                        }
                    }
                    return;
                }
                app.overlay = Some(Overlay::Pick(songs.to_vec()));
            })
        }
        None => add,
    };
    let [play, shuffle] = if playable {
        [play.on_press(act(false)), shuffle.on_press(act(true))]
    } else {
        [play, shuffle]
    };
    row().gap(space::S).child(play).child(shuffle).child(add)
}

/// The songs, or what stands in their place, in a list this wide and high.
fn songs(app: &App, group: &Collection, shown: &Shown, (wide, high): (f32, f32)) -> El {
    let t = &app.theme();
    let centred = |of: El| col().w_full().grow(1.0).center().child(of);
    let (state, body) = match shown {
        Shown::Waiting => ("waiting", centred(loading(t))),
        Shown::Failed(problem) => {
            let request = PageRequest::Collection(group.id.clone());
            ("failed", centred(failed(app, problem, &request)))
        }
        Shown::Songs(known) if known.tracks.is_empty() => (
            "empty",
            centred(message(t, tr!("No songs yet"), None, None)),
        ),
        Shown::Songs(known) => {
            let style = Style {
                width: wide,
                margin: space::L,
                numbered: group.id.kind == CollectionKind::Album,
                grip: false,
                size: app.tall_row(),
            }
            .sized(app);
            let rows = songs_in(app, &known.list, words::title(group), style, Place::Panel);
            let list = scroll(SONGS, space::M, rows).scroll_fade(
                ScrollFade::strength(space::M).with_end(ScrollFade::strength(space::XL)),
            );
            ("songs", list)
        }
    };
    let body = col().w_full().h(high).child(body);
    state_of(app, &format!("inside {state}"), body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sung_model::CollectionId;

    fn group(kind: CollectionKind, id: &str) -> Collection {
        Collection {
            id: CollectionId {
                kind,
                id: id.into(),
            },
            title: id.into(),
            detail: "".into(),
            art: None,
        }
    }

    #[test]
    fn a_cover_is_found_on_its_shelf_and_on_no_other() {
        let shelves = Shelves::default();
        let albums = |ids: &[&str]| -> Arc<[Collection]> {
            let one = |id: &&str| group(CollectionKind::Album, id);
            ids.iter().map(one).collect()
        };
        let (home, more) = (albums(&["a", "b"]), albums(&["b", "c", "d"]));
        shelves.stand(1, "home", &home, Some("home strip"));
        shelves.stand_first(1, "home more", &more, 2, None);
        let place = |key: &str| shelves.find(key).map(|(shelf, at)| (shelf.scope, at));
        assert_eq!(place("home Album b"), Some(("home".to_owned(), 1)));
        assert_eq!(
            place("home more Album b"),
            Some(("home more".to_owned(), 0))
        );
        assert_eq!(place("home more Album d"), None, "it is not on the page");
        assert_eq!(place("home Playlist b"), None);
        // Every key leads back to where it came from.
        for (shelf, _) in ["home Album a", "home more Album c"]
            .iter()
            .filter_map(|k| shelves.find(k))
        {
            for at in 0..shelf.count {
                assert_eq!(shelf.place(&shelf.key(at).unwrap_or_default()), Some(at));
            }
            assert_eq!(shelf.key(shelf.count), None);
        }
        // What another page shows is all there is then.
        shelves.stand(2, "grid", &home, None);
        assert_eq!(place("home Album b"), None);
        assert_eq!(shelves.0.borrow().1.len(), 1);
    }
}
