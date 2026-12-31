//! The pages of the main pane, and the list pane beside a playlist.

use std::sync::Arc;

use rune::{Anim, El, Transition, Tx, col, el, row};
use sung_assets::{
    CLOSE, DISC, Glyph, HEART_OUTLINE, HISTORY, LIBRARY_OUTLINE, PERSON, PLAY, PLUS, QUEUE, SEARCH,
    SHUFFLE,
};
use sung_language::{mark, tr};
use sung_model::{
    Art, Artist, ArtistRef, Collection, CollectionId, CollectionKind, Command, Library, Loadable,
    PageBody, PageRequest, SearchFilter, SearchResults, Shelf, Target, Track, View,
};
use sung_theme::{Theme, WindowClass, metrics, motion, shape, space, state, type_scale};
use sung_ui::{
    Button, Cover, IconButton, Look, Picture, Row, Rows, blank, chip, heading, line, message,
    paragraph, rows,
};

use crate::App;
use crate::app::{Naming, Overlay, Tab, liked};
use crate::filing::{self, Entry};
use crate::grounds::ground;
use crate::handing::Over;
use crate::moving::Panes;
use crate::nav::{Destination, Page};
use crate::parts::{
    COVER_OF, beside_cover, cover, failed, flies, grid, mark, menu_of, page, page_on, page_scroll,
    photo_shade, shade_of, shelf, shelf_height, state_of, tile, tile_cover, waiting,
};
use crate::search::put;
use crate::sinking::{fades, sinks};
use crate::songs::{List, Style, song, songs};
use crate::{about, arranging, columns, density, following, inside, podcasts, tops, words};

/// What the main pane shows.
pub(crate) fn main(app: &App) -> El {
    let width = app.layout.get().main.width;
    match app.nav.page() {
        Page::Root(Destination::Home) => crate::home::home(app, width),
        Page::Root(Destination::Search) => search(app, width),
        Page::Root(Destination::Library) => match app.beside() {
            Some(id) => collection(app, &id, width),
            None => library(app, width),
        },
        Page::Root(Destination::Discover) => crate::discover::discover(app, width),
        Page::Explore { what, title } => {
            crate::discover::whole(app, what, words::shelf(title), width)
        }
        Page::Shelf { from, title } => whole_shelf(app, from, words::shelf(title), width),
        Page::Collection(id) => collection(app, id, width),
        Page::Following => following::following(app, width),
        Page::Statistics => crate::statistics::statistics(app),
        Page::Sessions => crate::sessions::sessions(app),
        Page::Sound => crate::sounds::page(app),
        Page::Settings => crate::settings::page(app),
        Page::Source { source, view } => crate::sources::page(app, *source, *view),
    }
}

fn style(app: &App, width: f32, numbered: bool) -> Style {
    Style {
        width,
        margin: app.layout.get().class.margin(),
        numbered,
        grip: false,
        size: app.tall_row(),
    }
    .sized(app)
}

// ---- Home, below what crate::home draws ---------------------------------------------------

/// Shelves one under another, of which only those in sight exist.
pub(crate) fn shelf_list(app: &App, scope: &str, shelves: &Arc<[Shelf]>, from: &PageRequest) -> El {
    let (shelves, from, scope) = (Arc::clone(shelves), from.clone(), scope.to_owned());
    let (keys, key_scope) = (Arc::clone(&shelves), scope.clone());
    let height = shelf_height(app);
    col()
        .key(format!("{scope} shelves"))
        .w_full()
        .growth(rune::GrowthSpec::default())
        // The site has them in another order each time. At the beginning it stays at the beginning.
        .scroll_anchor_off_top()
        .virtual_rows(
            shelves.len(),
            height,
            move |_: &App, i: usize| {
                let title = keys.get(i).map_or("", |shelf| &*shelf.title);
                std::borrow::Cow::Owned(format!("{key_scope} {title}"))
            },
            move |app: &App, i: usize| match shelves.get(i) {
                Some(one) => shelf(app, &format!("{scope} {}", one.title), one, &from),
                None => el(),
            },
        )
}

/// The first thing on Home when nothing was ever played.
pub(crate) fn first_steps(app: &App) -> El {
    nothing_yet(
        app,
        &DISC,
        tr!("Find something to play"),
        tr!("What you play stands here the next time"),
    )
    .key("first steps")
}

/// How a song gets among the liked ones.
const LIKING: &str = mark!("The heart of a song puts it here");
/// How a song gets into a playlist.
const ADDING: &str = mark!("The menu of a song adds it to a playlist");

/// What stands where songs of the person's own will be, and the way to some.
fn nothing_yet(app: &App, glyph: &'static Glyph, words: &str, how: &str) -> El {
    let t = &app.theme();
    let find = Button::new(t, "find music", tr!("Search"), Look::Tonal)
        .glyph(&SEARCH)
        .build()
        .on_press(|app: &mut App, tx: &mut Tx| app.go(Destination::Search, tx));
    blank(t, glyph, words, Some(how), Some(find))
}

/// Offers to copy the old library, once: until it is copied or put off.
pub(crate) fn import_offer(app: &App) -> Option<El> {
    let path = app
        .now
        .library
        .importable
        .clone()
        .filter(|_| !app.import_later)?;
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let copy = Button::new(t, "import", tr!("Copy"), Look::Filled)
        .build()
        .on_press(move |app: &mut App| app.send(Command::ImportOld(path.to_path_buf())));
    let later = Button::new(t, "import later", tr!("Not now"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.import_later = true);
    let offer = row()
        .w_full()
        .role("region")
        .label(tr!("Import"))
        .flex_wrap()
        .px(space::L)
        .py(space::M)
        .gap(space::S)
        .center_y()
        .radius(shape::LARGE)
        .fill(t.surface_container)
        .child(
            paragraph(
                tr!("Copy your likes, playlists and history from the old Sung?"),
                type_scale::BODY_LARGE,
                t.on_surface,
            )
            .grow(1.0)
            .min_w(metrics::LIST_PANE * 0.5),
        )
        .child(row().gap(space::XS).child(later).child(copy));
    Some(
        el().key("import offer")
            .w_full()
            .px(margin)
            .py(space::S)
            .child(offer),
    )
}

// ---- Search --------------------------------------------------------------------------------

fn search(app: &App, width: f32) -> El {
    let request = app.search.shown();
    let (state, body) = match request.map(|request| (request, app.now.page(request))) {
        None if app.search.link().is_some() => ("link", linked(app)),
        None => ("recent", recent_searches(app)),
        Some((request, page)) => match page {
            Some(Loadable::Ready(PageBody::Search(found))) if !found.is_awaited() => {
                ("found", results(app, request, found, width))
            }
            Some(Loadable::Failed(problem)) => ("failed", failed(app, problem, request)),
            _ => ("waiting", waiting(app)),
        },
    };
    // One is not a changed version of another, so each is an element of its own.
    let body = col()
        .key(format!(
            "{state} {:?} {:?}",
            app.search.source, app.search.filter
        ))
        .w_full()
        .child(body);
    let content = col()
        .w_full()
        .children(crate::sources::where_to_search(app))
        .children(crate::offers::offers(app))
        .children(own_matches(app, width))
        .child(body);
    page(app, content)
}

impl App {
    /// Plays or opens what the address in the search field stands for, if it is one.
    pub(crate) fn open_link(&mut self, tx: &mut Tx) {
        if let Some(target) = self.search.link().cloned() {
            self.follow_link(target, tx);
        }
    }

    /// The same for an address that another program hands over, or that Sung was started with.
    /// Pages are in the large window, so the mini player makes way for them.
    pub fn visit(&mut self, link: &str, tx: &mut Tx) {
        if self.begun_with.take().is_some_and(|with| *with == *link) {
            return;
        }
        // Nobody pressed anything in this window, and still it is no change behind one's back.
        tx.animated();
        if let Some(target) = Target::read(link) {
            if matches!(target, Target::Page(_)) {
                self.leave_mini();
            }
            self.follow_link(target, tx);
        } else {
            self.leave_mini();
            self.overlay = Some(Overlay::Told(
                tr!("This link cannot be opened"),
                tr!(
                    "Sung opens songs, albums, artists and playlists of YouTube and YouTube Music."
                ),
            ));
        }
    }

    /// Says what the engine was asked to do as the program began. The toolkit opens every link among
    /// the arguments, also one that such an order has taken care of: a song that is to be queued
    /// would play at once.
    pub fn begun(&mut self, order: Option<&Command>) {
        if let Some(Command::PlayFound { words, .. }) = order {
            self.begun_with = Some(Arc::clone(words));
        }
    }

    fn follow_link(&mut self, target: Target, tx: &mut Tx) {
        match target {
            Target::Song(id) => self.send(Command::PlayLink(id)),
            Target::Page(id) => self.open(Page::Collection(id), tx),
        }
    }
}

/// What an address in the search field leads to. Its name is not known before it is there.
fn linked(app: &App) -> El {
    let t = &app.theme();
    let (label, glyph) = match app.search.link() {
        Some(Target::Page(id)) => match id.kind {
            CollectionKind::Album => (tr!("Open the album of this link"), &DISC),
            CollectionKind::Artist => (tr!("Open the artist of this link"), &PERSON),
            _ => (tr!("Open the playlist of this link"), &QUEUE),
        },
        _ => (tr!("Play the song of this link"), &PLAY),
    };
    let row = Row::new(t, "open link", label)
        .dense()
        .margin(app.layout.get().class.margin())
        .leading(rune::icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface_variant))
        .build()
        .on_press(|app: &mut App, tx: &mut Tx| app.open_link(tx));
    col()
        .w_full()
        .role("list")
        .label(tr!("From a link"))
        .child(row)
}

/// What of the person's own fits the words. It is there at once, so it stands over what has to
/// be fetched.
fn own_matches(app: &App, width: f32) -> Option<El> {
    /// Rows, and columns of what is no song.
    const FEW: usize = 4;
    let request = app.search.own()?;
    let Some(Loadable::Ready(PageBody::Search(found))) = app.now.page(&request) else {
        return None;
    };
    let look = style(app, width, false);
    let wide = width >= metrics::COLUMNS;
    let groups = [&found.playlists, &found.albums, &found.artists];
    let count = if wide { FEW } else { 2 };
    // One of each kind first.
    let mut groups: Vec<_> = groups.iter().flat_map(|of| of.iter().enumerate()).collect();
    groups.sort_by_key(|(place, _)| *place);
    groups.truncate(count);
    if groups.is_empty() && found.tracks.is_empty() {
        return None;
    }
    #[expect(clippy::cast_precision_loss, reason = "two or four columns")]
    let across = count as f32;
    let least = ((width - 2.0 * look.margin - (across - 1.0) * space::S) / across).floor();
    let empty = count - groups.len();
    let tiles = (!groups.is_empty()).then(|| {
        row()
            .w_full()
            .px(look.margin)
            .pb(space::S)
            .gap(space::S)
            .role("list")
            .label(tr!("Playlists, albums and artists of yours"))
            .focus_group()
            .children(
                groups
                    .iter()
                    .map(|(_, group)| tile(app, group).min_w(least)),
            )
            .children((0..empty).map(|_| el().min_w(least).grow(1.0)))
    });
    let list = List::Page(request);
    let cells = columns::cells(app, &list, look);
    let songs = found.tracks.iter().take(FEW).enumerate().map(|(i, track)| {
        let key = format!("own {}", track.id.0);
        sinks(app, &key, song(app, &list, track, i, &key, look, &cells))
    });
    let songs = (!found.tracks.is_empty()).then(|| {
        col()
            .w_full()
            .role("list")
            .label(tr!("Songs of yours"))
            .focus_group()
            .children(songs)
    });
    let of = |name: &str| {
        let title = heading(tr(name), type_scale::TITLE_LARGE, 2, &app.theme());
        let title = row()
            .w_full()
            .h(metrics::TARGET)
            .px(look.margin)
            .center_y()
            .child(title);
        sinks(app, &format!("{name} head"), title)
    };
    Some(
        col()
            .key("own matches")
            .w_full()
            .pb(space::M)
            .child(of(mark!("In your library")))
            .children(tiles)
            .children(songs)
            .child(of(mark!("Online"))),
    )
}

/// What was searched for before, while the field is empty.
fn recent_searches(app: &App) -> El {
    let t = &app.theme();
    let searches = &app.now.library.searches;
    let margin = app.layout.get().class.margin();
    if searches.is_empty() {
        let words = tr!("Search for a song, an album or an artist");
        let how = tr!("The address of a song or a playlist works too");
        return col()
            .w_full()
            .items_center()
            .child(blank(t, &SEARCH, words, Some(how), None))
            .child(crate::home::moods(app, margin).justify_center());
    }
    let lines = searches.iter().enumerate().map(|(i, words)| {
        let (again, gone) = (Arc::clone(words), Arc::clone(words));
        let forget = IconButton::new(
            t,
            format!("forget {i}"),
            &CLOSE,
            tr!("Forget {words}", words),
        )
        .build()
        .on_press(move |app: &mut App| {
            app.send(Command::ForgetSearch(Arc::clone(&gone)));
        });
        Row::new(t, format!("recent {i}"), &**words)
            .dense()
            .margin(margin)
            .leading(
                rune::icon(HISTORY.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface_variant),
            )
            .ending(forget)
            .build()
            .on_press(move |app: &mut App| {
                put(&mut app.search.edit, &again, false);
                app.search.ask();
            })
    });
    let clear = Button::new(t, "clear searches", tr!("Clear"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.send(Command::ClearSearches));
    // No wider than the field over it, so that what forgets a search stands near its words.
    col()
        .w_full()
        .max_w(metrics::FIELD_MAX + 2.0 * margin)
        .child(
            row()
                .w_full()
                .h(metrics::TARGET)
                .pl(margin)
                .pr(margin - space::M)
                .center_y()
                .child(heading(tr!("Recent"), type_scale::TITLE_MEDIUM, 2, t).grow(1.0))
                .child(clear),
        )
        .child(
            col()
                .w_full()
                .role("list")
                .label(tr!("Recent searches"))
                .focus_group()
                .children(lines),
        )
        .child(crate::home::moods(app, margin).pt(space::L))
}

fn results(app: &App, request: &PageRequest, found: &SearchResults, width: f32) -> El {
    let t = &app.theme();
    let (PageRequest::Search { query, filter } | PageRequest::Find { query, filter, .. }) = request
    else {
        return el();
    };
    let list = List::Page(request.clone());
    let look = style(app, width, false);
    let nothing = || {
        blank(
            t,
            &SEARCH,
            &tr!("Nothing found for “{query}”", query),
            Some(tr!("Try fewer words, or look somewhere else")),
            None,
        )
    };
    let groups = |scope: &str, name: &str, groups: &Arc<[Collection]>| {
        if groups.is_empty() {
            nothing()
        } else {
            grid(app, scope, name, groups, width)
        }
    };
    // The list goes on where it ends, but not a shelf of a search for everything.
    let goes_on = |count: usize, of: El| {
        col()
            .w_full()
            .child(of)
            .children(crate::sources::rest(app, request, found.more, count))
    };
    let groups = |scope: &str, name: &str, of: &Arc<[Collection]>| {
        goes_on(of.len(), groups(scope, name, of))
    };
    match filter {
        SearchFilter::Songs | SearchFilter::Videos if found.tracks.is_empty() => nothing(),
        SearchFilter::Songs | SearchFilter::Videos => col()
            .w_full()
            .children(columns::head(app, &list, look))
            .child(goes_on(
                found.tracks.len(),
                songs(app, &list, tr!("Songs"), look),
            )),
        SearchFilter::Podcasts if found.tracks.is_empty() && found.playlists.is_empty() => {
            nothing()
        }
        SearchFilter::Podcasts => podcasts::found(app, request, found, look),
        SearchFilter::Albums => groups("albums", tr!("Albums"), &found.albums),
        SearchFilter::Artists => groups("artists", tr!("Artists"), &found.artists),
        SearchFilter::Playlists => groups("playlists", tr!("Playlists"), &found.playlists),
        SearchFilter::All => {
            let shelves = [
                (mark!("Albums"), SearchFilter::Albums, &found.albums),
                (mark!("Artists"), SearchFilter::Artists, &found.artists),
                (
                    mark!("Playlists"),
                    SearchFilter::Playlists,
                    &found.playlists,
                ),
            ];
            let is_empty = found.top.is_none() && found.tracks.is_empty();
            if is_empty && shelves.iter().all(|(_, _, found)| found.is_empty()) {
                return nothing();
            }
            let shelves = shelves
                .into_iter()
                .filter(|(_, _, found)| !found.is_empty())
                .map(|(title, filter, items)| {
                    let shelf = Shelf {
                        title: title.into(),
                        items: Arc::clone(items),
                    };
                    let whole = app.search.request(Arc::clone(query), filter);
                    crate::parts::shelf(app, title, &shelf, &whole).key(format!("{title} found"))
                });
            col()
                .w_full()
                .child(best(app, &list, found, look))
                .children(shelves)
        }
    }
}

/// The best match beside the first songs, or over them where there is no room.
fn best(app: &App, list: &List, found: &SearchResults, look: Style) -> El {
    const SONGS: usize = 4;
    let width = look.width;
    let wide = width >= metrics::COLUMNS;
    // Beside the best match the songs have less than the pane, so they take two lines.
    let look = Style { width: 0.0, ..look }.sized(app);
    let cells = columns::cells(app, list, look);
    let first = found
        .tracks
        .iter()
        .take(SONGS)
        .enumerate()
        .map(|(i, track)| {
            let key = format!("result {}", track.id.0);
            sinks(app, &key, song(app, list, track, i, &key, look, &cells))
        });
    let songs = col()
        .grow(1.0)
        .min_w(0.0)
        .role("list")
        .label(tr!("Songs"))
        .focus_group()
        .children(first);
    let Some(top) = &found.top else {
        return col().w_full().child(songs);
    };
    let top = top_result(app, top, width);
    if wide {
        row()
            .w_full()
            .pl(look.margin)
            .gap(space::S)
            .items_start()
            .child(top)
            .child(songs)
    } else {
        col()
            .w_full()
            .gap(space::S)
            .child(el().w_full().px(look.margin).child(top))
            .child(songs)
    }
}

/// The best match, in a pane this wide.
fn top_result(app: &App, group: &Collection, width: f32) -> El {
    let wide = width >= metrics::COLUMNS;
    let t = &app.theme();
    let key = "top result";
    let (tall_w, tall_h) = metrics::TOP_RESULT;
    let size = if wide {
        metrics::HEADER_COVER_COMPACT
    } else {
        metrics::TOP_RESULT_FLAT - 2.0 * space::L
    };
    let radius = if group.id.kind == CollectionKind::Artist {
        shape::full(size)
    } else if wide {
        shape::MEDIUM
    } else {
        shape::SMALL
    };
    let picture = tile_cover(app, group, size, radius, key);
    let detail = words::about(group);
    let style = if wide {
        type_scale::HEADLINE_SMALL
    } else {
        type_scale::TITLE_LARGE
    };
    // The button goes with the words beside it.
    let words = "top result words";
    let names = col()
        .w_full()
        .child(paragraph(words::title(group), style, t.on_surface).max_lines(2))
        .child(line(detail, type_scale::BODY_MEDIUM, t.on_surface_variant));
    let names = el().grow(1.0).min_w(0.0).child(sinks(app, words, names));
    let play = group.id.clone();
    let button = Button::new(t, "play top result", tr!("Play"), Look::Tonal).glyph(&PLAY);
    // Beside the word and the picture six letters of the name were left on a narrow window.
    let button = if width < metrics::GRIP_BESIDE_TIME {
        button.bare()
    } else {
        button
    };
    let button = button.build().on_press(move |app: &mut App, tx: &mut Tx| {
        app.play_group(&play, false, tx);
    });
    let button = fades(app, words, button);
    let open = group.clone();
    let face = if wide {
        col()
            .size(tall_w, tall_h)
            .items_start()
            .gap(space::M)
            .child(picture)
            .child(
                row()
                    .w_full()
                    .grow(1.0)
                    .items_end()
                    .child(names)
                    .child(button),
            )
    } else {
        row()
            .w_full()
            .h(metrics::TOP_RESULT_FLAT)
            .gap(space::L)
            .center_y()
            .child(picture)
            .child(names)
            .child(button)
    };
    sung_ui::ring(
        t,
        face.key(key)
            .padding(space::L)
            .radius(shape::LARGE)
            .motion(motion::FAST_EFFECTS)
            .fill(t.surface_container)
            .hover_fill(state::hovered(t.surface_container, t.on_surface))
            .role("button")
            .label(tr!("Best match: {group}", group = words::group(group)))
            .focusable(true)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.open_cover(&open, key, size, None, tx);
            }),
    )
}

// ---- Library -------------------------------------------------------------------------------

fn library(app: &App, width: f32) -> El {
    let library = &app.now.library;
    let list = if library.ready {
        match app.tab {
            Tab::Playlists => playlists(app, app.layout.get().class.margin()),
            Tab::Songs => library_songs(app, library, width),
            Tab::Albums => {
                let words = (tr!("albums"), tr!("No albums yet"));
                library_grid(app, "albums", words, &DISC, &library.albums, width)
            }
            Tab::Artists => {
                let words = (tr!("artists"), tr!("No artists yet"));
                library_grid(app, "artists", words, &PERSON, &library.artists, width)
            }
            Tab::Genres => genres(app, width),
        }
    } else {
        waiting(app)
    };
    let tab = col()
        .key(format!("tab {:?} {}", app.tab, library.ready))
        .w_full();
    // The new list comes up; the old one goes at once, because two lists of names through each
    // other are worse than none. But one that was in a pane of its own until now is not new.
    let content = app.lively(tab);
    let content = if app.tab == Tab::Playlists && app.panes.get() == Panes::Placed {
        content.mount_whole().transition(Transition::identity())
    } else {
        content.transition(motion::fade())
    };
    page(
        app,
        content
            .transition_motion(motion::DEFAULT_EFFECTS, Anim::INSTANT)
            .child(list),
    )
}

/// The list pane beside a playlist: the library's first tab.
pub(crate) fn list_pane(app: &App) -> El {
    let list = if app.now.library.ready {
        playlists(app, space::L)
    } else {
        waiting(app)
    };
    let content = col().w_full().child(tops::list_lead(app)).child(list);
    let list = sung_ui::scroll("list pane", space::S, content)
        .scroll_margin(metrics::CHOICE_TOP + space::S)
        .on_scroll_offset_state(|app: &mut App, at: rune::ScrollPos, tx: &mut Tx| {
            app.list_scrolled(at, tx);
        });
    el().w_full()
        .h_full()
        .child(list)
        .child(tops::list_edge(app))
}

fn playlists(app: &App, margin: f32) -> El {
    let t = &app.theme();
    let library = &app.now.library;
    let open = match app.nav.page() {
        Page::Collection(id) => Some(id.clone()),
        _ => app.beside(),
    };
    let beside = app.layout.get().list.is_some();
    let list: Arc<[Entry]> = filing::entries(library, &[]).into();
    let (keys, labels) = (Arc::clone(&list), Arc::clone(&list));
    let rows = rows(
        "playlists",
        tr!("Playlists"),
        Rows {
            count: list.len() + 1,
            height: app.tall_row().high,
            version: mark(list.iter().map(Entry::key)),
            key: move |_: &App, i: usize| match i.checked_sub(1).and_then(|i| keys.get(i)) {
                Some(entry) => entry.key(),
                None => "list liked".to_owned(),
            },
            build: move |app: &App, i: usize| {
                let t = &app.theme();
                let selected = |id: &CollectionId| beside && open.as_ref() == Some(id);
                let takes = |id: &CollectionId| app.drop_at == Some(Over::List(id.clone()));
                let size = app.tall_row();
                match i.checked_sub(1).and_then(|i| list.get(i)) {
                    Some(Entry::Folder(folder, lists)) => {
                        filing::folder_row(app, folder, *lists, margin)
                    }
                    Some(entry @ Entry::List(group, folder)) => {
                        let picture = cover(app, group.art.as_ref(), size.cover).key(COVER_OF);
                        let key = entry.key();
                        let row = group_row(
                            Row::new(t, &*key, words::title(group))
                                .detail(words::detail(group))
                                .leading(picture)
                                .height(size.high)
                                .margin(filing::margin_in(margin, *folder))
                                .selected(selected(&group.id))
                                .taking(takes(&group.id)),
                            &key,
                            group,
                        );
                        filing::filed(row, group, *folder)
                    }
                    None => {
                        let group = liked_songs();
                        let songs = words::songs(app.now.library.liked.len());
                        let row = group_row(
                            Row::new(t, "list liked", tr!("Liked songs"))
                                .detail(songs)
                                .leading(heart(app, size.cover).key(COVER_OF))
                                .height(size.high)
                                .margin(margin)
                                .selected(selected(&group.id))
                                .taking(takes(&group.id)),
                            "list liked",
                            &group,
                        );
                        filing::takes_songs(row, &group.id)
                    }
                }
            },
            label: move |_: &App, i: usize| match i.checked_sub(1).and_then(|i| labels.get(i)) {
                Some(entry) => entry.name().to_string(),
                None => tr!("Liked songs").to_owned(),
            },
        },
    );
    let none = library.playlists.is_empty().then(|| {
        let new = Button::new(t, "first playlist", tr!("New playlist"), Look::Tonal)
            .glyph(&PLUS)
            .build()
            .on_press(|app: &mut App| app.ask_name(Naming::New(Vec::new())));
        message(t, tr!("No playlists yet"), None, Some(new)).py(space::XL)
    });
    col()
        .w_full()
        .pt(space::S)
        .children(crate::sources::ways(app, margin))
        .child(rows)
        .children(none)
}

/// The picture of the liked songs: a heart, because they have no cover.
pub(crate) fn heart(app: &App, size: f32) -> El {
    let t = &app.theme();
    let glyph = if size >= metrics::HEADER_COVER_COMPACT {
        metrics::GLYPH_LARGE
    } else {
        metrics::GLYPH
    };
    let radius = if size >= metrics::HEADER_COVER_COMPACT {
        shape::MEDIUM
    } else {
        shape::SMALL
    };
    col()
        .size(size, size)
        .center()
        .radius(radius)
        .fill(t.surface_container_high)
        .a11y_hidden()
        .child(rune::icon(sung_assets::HEART.at(glyph), glyph).color(t.on_surface))
}

/// A row that opens a group and has its menu. `key` is that of the row, whose picture has [`COVER_OF`]
/// for its own.
pub(crate) fn group_row(row: Row<'_>, key: &str, group: &Collection) -> El {
    let open = group.clone();
    inside::opens(row.build(), key, group)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.open_group(&open, tx);
        })
        .on_secondary_press(menu_of(group, key))
}

fn library_songs(app: &App, library: &Library, width: f32) -> El {
    let t = &app.theme();
    let look = style(app, width, false);
    let chips = [
        (false, "Liked", tr!("Liked")),
        (true, "Played", tr!("Played"; "of songs")),
    ]
    .map(|(played, name, words)| {
        chip(t, &format!("songs {name}"), words, app.played == played)
            .on_press(move |app: &mut App| app.played = played)
    });
    let chips = row()
        .w_full()
        .h(metrics::ROW_DENSE)
        .px(look.margin)
        .gap(space::S)
        .center_y()
        .role("radiogroup")
        .label(tr!("Show"))
        .focus_group()
        .children(chips);
    let (list, tracks) = if app.played {
        (List::Played, &library.history)
    } else {
        (List::Liked, &library.liked)
    };
    let body = if tracks.is_empty() {
        let (glyph, none, how) = if app.played {
            (
                &HISTORY,
                tr!("Nothing played yet"),
                tr!("What you play is kept here"),
            )
        } else {
            (&HEART_OUTLINE, tr!("No liked songs yet"), tr(LIKING))
        };
        nothing_yet(app, glyph, none, how)
    } else {
        rows_of(app, &list, tr!("Songs"), look)
    };
    let chips = row()
        .w_full()
        .center_y()
        // The glyph of the last button stands on the margin.
        .pr(look.margin - space::M)
        .child(chips.grow(1.0).min_w(0.0))
        .children(arranging::buttons(app, &list));
    let body = col()
        .key(if app.played { "played" } else { "liked" })
        .w_full()
        .child(body);
    col().w_full().child(chips).child(body)
}

/// The kinds of music of the person's own files.
fn genres(app: &App, width: f32) -> El {
    use crate::sources::{GENRES, GENRES_LAYOUT};
    match app.now.page(&GENRES) {
        Some(Loadable::Ready(PageBody::Search(found))) => {
            let groups = &found.playlists;
            density::groups(app, GENRES_LAYOUT, "genres", tr!("genres"), groups, width).pt(space::L)
        }
        Some(Loadable::Failed(problem)) => failed(app, problem, &GENRES),
        _ => waiting(app),
    }
}

/// `label` is what the kind of group is called, and `none` says that there is none.
fn library_grid(
    app: &App,
    scope: &str,
    (label, none): (&str, &str),
    glyph: &'static Glyph,
    groups: &Arc<[Collection]>,
    width: f32,
) -> El {
    if groups.is_empty() {
        let how = tr!("They come from your liked songs, playlists and folders");
        return nothing_yet(app, glyph, none, how);
    }
    density::groups(app, scope, scope, label, groups, width).pt(space::L)
}

// ---- A shelf, whole ------------------------------------------------------------------------

fn whole_shelf(app: &App, from: &PageRequest, title: &str, width: f32) -> El {
    let label = words::shelf(title);
    let shelf_of = |shelves: &[Shelf]| {
        let found = shelves.iter().find(|shelf| *shelf.title == *title);
        found.map(|shelf| Arc::clone(&shelf.items))
    };
    // Some shelves of Home are the person's own, and there without any answer. One that stands is
    // shown as it does.
    let own = (*from == PageRequest::Home)
        .then(|| shelf_of(&app.home_shelves()).or_else(|| shelf_of(&app.all_shelves())))
        .flatten();
    let body = match app.now.page(from) {
        _ if own.is_some() => grid(app, "shelf", label, &own.unwrap_or_default(), width),
        Some(Loadable::Ready(body)) => {
            let items = match body {
                PageBody::Artist(artist) => shelf_of(&artist.shelves),
                PageBody::Album(album) => {
                    (*title == *about::VERSIONS).then(|| Arc::clone(&album.extra.versions))
                }
                PageBody::Search(found) => match from {
                    PageRequest::Search {
                        filter: SearchFilter::Artists,
                        ..
                    }
                    | PageRequest::Find {
                        filter: SearchFilter::Artists,
                        ..
                    } => Some(Arc::clone(&found.artists)),
                    PageRequest::Search {
                        filter: SearchFilter::Playlists | SearchFilter::Podcasts,
                        ..
                    }
                    | PageRequest::Find {
                        filter: SearchFilter::Playlists,
                        ..
                    } => Some(Arc::clone(&found.playlists)),
                    _ => Some(Arc::clone(&found.albums)),
                },
                PageBody::Home(_) | PageBody::Playlist(_) | PageBody::Explored(_) => None,
            };
            grid(app, "shelf", label, &items.unwrap_or_default(), width)
        }
        Some(Loadable::Failed(problem)) => failed(app, problem, from),
        _ => waiting(app),
    };
    page(app, body)
}

// ---- Albums, playlists and artists -----------------------------------------------------------

fn collection(app: &App, id: &CollectionId, width: f32) -> El {
    let request = PageRequest::Collection(id.clone());
    // The liked songs are in the library already.
    if id.kind == CollectionKind::Liked {
        let library = &app.now.library;
        let group = liked_songs();
        let body = with_songs(
            app,
            &group,
            &By::default(),
            &library.liked,
            &List::Liked,
            width,
        );
        return page(app, body);
    }
    let body = match app.now.page(&request) {
        Some(Loadable::Ready(PageBody::Album(album))) => {
            let by = By {
                artists: album.artists.clone(),
                year: album.year.clone(),
            };
            let list = List::Page(request.clone());
            let body = with_songs(app, &album.summary, &by, &album.tracks, &list, width)
                .children(about::under_album(app, album, &request));
            return page_on(app, head_ground(app, &album.summary), body);
        }
        Some(Loadable::Ready(PageBody::Playlist(playlist))) if playlist.show.is_some() => {
            let group = &playlist.summary;
            let by = By {
                artists: vec![podcasts::author(group, playlist)],
                year: None,
            };
            let list = List::Page(request.clone());
            let facts = podcasts::count(playlist);
            let playable = !playlist.tracks.is_empty();
            let episodes = playlist.show.as_ref();
            let episodes = episodes.map(|said| podcasts::show(app, playlist, said, &request));
            let episodes = col().w_full().pt(space::L).children(episodes);
            let body = col()
                .key("group")
                .w_full()
                .child(top(app, group, Some(&list), &by, &facts, playable))
                .child(state_of(app, "songs", episodes));
            return page_on(app, head_ground(app, group), body);
        }
        Some(Loadable::Ready(PageBody::Playlist(playlist))) => {
            let list = List::Page(request.clone());
            let (group, tracks) = (&playlist.summary, &playlist.tracks);
            let body = with_songs(app, group, &By::default(), tracks, &list, width);
            return page_on(app, head_ground(app, group), body);
        }
        Some(Loadable::Ready(PageBody::Artist(person))) => {
            return artist(app, person, &request, width, None);
        }
        Some(Loadable::Failed(problem)) => failed(app, problem, &request),
        _ => return on_its_way(app, id, &request, width),
    };
    page(app, body)
}

/// A page that is not loaded. What was pressed is known: its cover, its name and that it can be
/// played stand there from the first frame, and the songs come in under them.
fn on_its_way(app: &App, id: &CollectionId, request: &PageRequest, width: f32) -> El {
    let known = app.nav.visit().and_then(|visit| visit.known.as_ref());
    let Some(group) = known.filter(|group| group.id == *id) else {
        return page(app, waiting(app));
    };
    if id.kind == CollectionKind::Artist {
        let person = Artist {
            summary: group.clone(),
            popular: Arc::default(),
            shelves: Arc::default(),
            extra: Arc::default(),
        };
        return artist(app, &person, request, width, Some(waiting(app)));
    }
    let body = col()
        .key("group")
        .w_full()
        .child(match id.kind {
            // It says whose it is, and the line under that is still to come.
            CollectionKind::Album => {
                let by = By {
                    artists: vec![ArtistRef {
                        name: Arc::clone(&group.detail),
                        id: None,
                    }],
                    year: None,
                };
                top(app, group, None, &by, "\u{a0}", true)
            }
            _ => top(
                app,
                group,
                None,
                &By::default(),
                &words::detail(group),
                true,
            ),
        })
        .child(state_of(app, "songs waiting", waiting(app)));
    page_on(app, head_ground(app, group), body)
}

/// The liked songs as a group like the others.
pub(crate) fn liked_songs() -> Collection {
    Collection {
        id: liked(),
        title: mark!("Liked songs").into(),
        detail: "".into(),
        art: None,
    }
}

/// How far a page is scrolled when the title beside its cover has gone under the controls: the
/// title stands at the foot of the cover, over the facts and, beside a large one, the buttons.
pub(crate) fn title_away(app: &App) -> f32 {
    const UNDER_LARGE: f32 = metrics::BUTTON_LARGE + space::M;
    let size = cover_size(app, CollectionKind::Album);
    if size >= metrics::HEADER_COVER {
        size - UNDER_LARGE
    } else {
        size
    }
}

/// The rows of a list with the names of their columns, and over them the field that narrows it.
pub(crate) fn rows_of(app: &App, list: &List, label: &str, look: Style) -> El {
    let field = arranging::field(app, list, look.margin);
    let none = arranging::nothing(app, list);
    let look = Style {
        grip: app.can_carry(list),
        ..look
    };
    let body = none.unwrap_or_else(|| {
        let rows = songs(app, list, label, look);
        // The rest of a page changes at once; rows that can be put elsewhere are seen to go.
        let rows = if look.grip { app.lively(rows) } else { rows };
        col()
            .w_full()
            .children(columns::head(app, list, look))
            .child(rows)
    });
    col().w_full().children(field).child(body.key("rows"))
}

/// A cover, a title and the songs. Albums number theirs.
fn with_songs(
    app: &App,
    group: &Collection,
    by: &By,
    tracks: &Arc<[Arc<Track>]>,
    list: &List,
    width: f32,
) -> El {
    let t = &app.theme();
    let look = style(app, width, group.id.kind == CollectionKind::Album);
    let body = if tracks.is_empty() {
        if group.id.kind == CollectionKind::Liked {
            nothing_yet(app, &HEART_OUTLINE, tr!("No liked songs yet"), tr(LIKING))
        } else if app.editable(list).is_some() {
            nothing_yet(app, &LIBRARY_OUTLINE, tr!("No songs yet"), tr(ADDING))
        } else {
            blank(t, &LIBRARY_OUTLINE, tr!("No songs yet"), None, None)
        }
    } else {
        rows_of(app, list, words::title(group), look)
    };
    col()
        .key("group")
        .w_full()
        .child(top(
            app,
            group,
            Some(list),
            by,
            &facts(by, tracks),
            !tracks.is_empty(),
        ))
        .child(state_of(
            app,
            "songs",
            col().w_full().pt(space::L).child(body),
        ))
}

/// Whose an album is, and from when.
#[derive(Default)]
pub(crate) struct By {
    pub artists: Vec<ArtistRef>,
    pub year: Option<Arc<str>>,
}

/// From when it is, how many songs there are and how long they last, as far as that is known.
pub(crate) fn facts(by: &By, tracks: &[Arc<Track>]) -> String {
    let mut facts: Vec<String> = by.year.iter().map(ToString::to_string).collect();
    facts.push(words::songs(tracks.len()));
    facts.extend(words::total(tracks.iter().map(|track| &**track)).filter(|_| !tracks.is_empty()));
    facts.join(", ")
}

/// So many artists are named on the page of an album. More would push the songs from it.
const WHOSE: usize = 4;

/// The names of the first few artists. One that has a page leads there.
pub(crate) fn whose(app: &App, by: &By, few: usize) -> Option<El> {
    let t = &app.theme();
    let known = by.artists.iter().filter(|artist| !artist.name.is_empty());
    let count = known.clone().count();
    let rest = count.saturating_sub(few);
    let more = (rest > 0).then(|| {
        let words = tr!("and {rest} more", rest);
        line(words, type_scale::TITLE_MEDIUM, t.on_surface_variant)
    });
    let names = known.take(few).enumerate().map(|(i, artist)| {
        let name = if i + 1 < count {
            format!("{},", artist.name)
        } else {
            artist.name.to_string()
        };
        let name = line(name, type_scale::TITLE_MEDIUM, t.on_surface);
        let Some(id) = &artist.id else {
            return name;
        };
        let to = CollectionId {
            kind: CollectionKind::Artist,
            id: Arc::clone(id),
        };
        let link = name
            .key(format!("by {i}"))
            .role("link")
            .label(&*artist.name)
            .focusable(true)
            .radius(shape::EXTRA_SMALL)
            .hover_fill(state::hover(t.on_surface))
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.open(Page::Collection(to.clone()), tx);
            });
        sung_ui::ring(t, link)
    });
    (count > 0).then(|| {
        row()
            .flex_wrap()
            .gap(space::XS)
            .children(names)
            .children(more)
    })
}

/// The colours of its cover behind the head of a page, down to where the songs begin.
fn head_ground(app: &App, group: &Collection) -> Option<El> {
    let high = tops::high(app) + cover_size(app, group.id.kind) + metrics::GROUND_AFTER;
    ground(app, group.art.as_ref(), high)
}

/// The cover, the title and the buttons over a list of songs.
fn top(
    app: &App,
    group: &Collection,
    list: Option<&List>,
    by: &By,
    facts: &str,
    playable: bool,
) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let size = cover_size(app, group.id.kind);
    let large = size >= metrics::HEADER_COVER;
    let art = if group.id.kind == CollectionKind::Liked {
        heart(app, size)
    } else {
        header_cover(app, group.art.as_ref(), size)
    };
    let style = if large {
        type_scale::DISPLAY_SMALL
    } else {
        type_scale::HEADLINE_SMALL
    };
    let title = paragraph(words::title(group), style, t.on_surface)
        .max_lines(2)
        .role("heading")
        .level(1);
    let facts = paragraph(facts, type_scale::BODY_MEDIUM, t.on_surface_variant).max_lines(2);
    let buttons = playable.then(|| {
        play_buttons(app, &group.id, large)
            .center_y()
            .children(following::button(app, group, large))
            .children(list.and_then(|list| arranging::buttons(app, list)))
    });
    let names = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::XS)
        .child(title)
        .children(whose(app, by, WHOSE))
        .child(facts);
    let names = beside_cover(app, "names", names);
    let buttons = buttons.map(|buttons| beside_cover(app, "page buttons", buttons));
    // On its way the cover lies over the rest of the page. At rest it does not, or it would lie
    // over the page's bar once it is scrolled.
    let over = i16::from(app.flight.is_some());
    let art = art.paint_order(over);
    if large {
        row()
            .paint_order(over)
            .w_full()
            .px(margin)
            .gap(space::XL)
            .items_end()
            .child(art)
            .child(names.children(buttons.map(|buttons| buttons.mt(space::M))))
    } else {
        col()
            .paint_order(over)
            .w_full()
            .px(margin)
            .gap(space::M)
            .child(
                row()
                    .paint_order(over)
                    .w_full()
                    .gap(space::L)
                    .items_end()
                    .child(art)
                    .child(names),
            )
            .children(buttons)
    }
}

/// How large the picture at the top of the page of a group is, at its longer side.
pub(crate) fn cover_size(app: &App, kind: CollectionKind) -> f32 {
    let width = app.layout.get().main.width;
    if kind == CollectionKind::Artist {
        width.max(photo_height(app))
    } else if width >= metrics::BESIDE_COVER {
        // Beside a large cover a title needs at least as much room again.
        metrics::HEADER_COVER
    } else {
        metrics::HEADER_COVER_COMPACT
    }
}

pub(crate) fn photo_height(app: &App) -> f32 {
    let (tall, low) = metrics::PHOTO;
    if app.layout.get().class == WindowClass::Compact {
        low
    } else {
        tall
    }
}

/// The cover at the top of a page. If one was pressed to come here it flies, and until the picture
/// is there in its new size it is the one from the tile, which is there already.
fn header_cover(app: &App, art: Option<&Art>, size: f32) -> El {
    let Some(from) = app.nav.visit().and_then(|visit| visit.cover.as_ref()) else {
        return cover(app, art, size);
    };
    let image = art.map(|art| known_picture(app, art, size));
    let picture = Cover::new(&app.theme(), image, size).clipped().build();
    // It stays in the page on its way, so it comes out from under the glass if the tile was there.
    flies(app, picture, &from.name)
        .matched_in_place()
        .key("page picture")
}

/// The picture of the page being shown, `size` large, or, until that is there, the one of the
/// cover that was pressed.
fn known_picture(app: &App, art: &Art, size: f32) -> Picture {
    let get = |art: &Art, size: f32| app.covers.get(&art.0, size, app.scale.get());
    let large = get(art, size);
    if large.is_here() {
        return large;
    }
    let pressed = app.nav.visit().and_then(|visit| {
        let art = visit.known.as_ref()?.art.as_ref()?;
        Some(get(art, visit.cover.as_ref()?.size))
    });
    pressed.filter(Picture::is_here).unwrap_or(large)
}

/// Play and shuffle for a page, tonal: the one black shape in the window starts and stops sound.
fn play_buttons(app: &App, id: &CollectionId, large: bool) -> El {
    let t = &app.theme();
    let act = |shuffle: bool| {
        let id = id.clone();
        move |app: &mut App, tx: &mut Tx| app.play_group(&id, shuffle, tx)
    };
    row()
        .gap(space::S)
        .child(
            Button::new(t, "play page", tr!("Play"), Look::Tonal)
                .glyph(&PLAY)
                .large(large)
                .build()
                .on_press(act(false)),
        )
        .child(
            Button::new(t, "shuffle page", tr!("Shuffle"), Look::Tonal)
                .glyph(&SHUFFLE)
                .bare()
                .large(large)
                .build()
                .on_press(act(true)),
        )
}

/// An artist: the photo across the pane, what people play most, and the records.
/// While they are on their way, `waiting` stands in for all but the photo.
fn artist(
    app: &App,
    person: &Artist,
    request: &PageRequest,
    width: f32,
    waiting: Option<El>,
) -> El {
    let t = &app.theme();
    let layout = app.layout.get();
    let margin = layout.class.margin();
    let high = photo_height(app);
    let name = &person.summary.title;
    let look = style(app, width, false);
    let list = List::Page(request.clone());
    let popular = (!person.popular.is_empty()).then(|| {
        const MOST: usize = 5;
        let first = person.popular.iter().take(MOST).enumerate();
        let cells = columns::cells(app, &list, look);
        col()
            .key("popular")
            .w_full()
            .child(sinks(
                app,
                "popular head",
                heading(tr!("Popular"), type_scale::TITLE_LARGE, 2, t)
                    .px(margin)
                    .py(space::S),
            ))
            .child(
                col()
                    .w_full()
                    .role("list")
                    .label(tr!("Popular"))
                    .focus_group()
                    .children(first.map(|(i, track)| {
                        let key = format!("song {}", track.id.0);
                        sinks(app, &key, song(app, &list, track, i, &key, look, &cells))
                    })),
            )
    });
    let buttons = (!person.popular.is_empty()).then(|| {
        let large = layout.class > WindowClass::Compact;
        play_buttons(app, &person.summary.id, large)
            .children(following::button(app, &person.summary, large))
            .key("person play")
            .px(margin)
            .py(space::L)
    });
    let body = match waiting {
        Some(waiting) => state_of(app, "person waiting", waiting),
        None => state_of(
            app,
            "person",
            col()
                .w_full()
                .children(buttons)
                .children(popular)
                .children(about::videos(app, person, request))
                .child(shelf_list(app, "artist", &person.shelves, request))
                .children(about::about(app, &person.summary, &person.extra)),
        ),
    };
    let photo = person.summary.art.as_ref();
    let photo = photo.map(|art| artist_photo(app, art));
    // Without a photo, or with one that did not load, it is a page like any other.
    let Some(photo) = photo.filter(|photo| photo.error().is_none()) else {
        return page(app, body);
    };
    // The photo says nothing the name in it does not, so it is not read out as a picture. White
    // stands on it, in a light window too, before it is there.
    let picture = el()
        .key("photo picture")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(Theme::neutral(true, false).surface_container_high)
        .pixels_fit(photo.pixels(), rune::SurfaceFit::Fill)
        .a11y_hidden();
    let shade = photo_shade().key("photo shade");
    let [picture, shade] = match app.nav.visit().and_then(|visit| visit.cover.as_ref()) {
        // Under the name, unlike a cover that has the page to itself.
        Some(from) => [
            flies(app, picture, &from.name).matched_in_place(),
            flies(app, shade, &shade_of(&from.name)).matched_in_place(),
        ],
        None => [picture, shade],
    };
    let hero = el()
        .key("photo")
        .w_full()
        .h(high)
        .child(picture)
        .child(shade)
        .child(beside_cover(
            app,
            "name",
            paragraph(
                &**name,
                if layout.class > WindowClass::Compact {
                    type_scale::DISPLAY_MEDIUM
                } else {
                    type_scale::DISPLAY_SMALL
                },
                rune::Color::WHITE,
            )
            .max_lines(2)
            .role("heading")
            .level(1)
            .pin(Some(margin), None, Some(margin), Some(space::L)),
        ));
    page_scroll(app, col().w_full().child(hero).child(body))
}

/// Whether the page of a group, which is being shown, has a photo at its top.
pub(crate) fn has_photo(app: &App, id: &CollectionId) -> bool {
    if id.kind != CollectionKind::Artist {
        return false;
    }
    let art = match app.now.page(&PageRequest::Collection(id.clone())) {
        Some(Loadable::Ready(PageBody::Artist(person))) => person.summary.art.as_ref(),
        Some(Loadable::Failed(_)) => None,
        _ => {
            let known = app.nav.visit().and_then(|visit| visit.known.as_ref());
            known.and_then(|known| known.art.as_ref())
        }
    };
    art.is_some_and(|art| artist_photo(app, art).error().is_none())
}

/// The photo of an artist, as large as the page shows it.
fn artist_photo(app: &App, art: &Art) -> Picture {
    known_picture(app, art, cover_size(app, CollectionKind::Artist))
}

/// Where the words begin on a page that is one long list, from the left of its pane, right of the
/// covers there. None on a page of covers.
pub(crate) fn words_begin(app: &App) -> Option<f32> {
    let layout = app.layout.get();
    let after = |cover: f32| layout.class.margin() + cover + space::M;
    let songs = || {
        let columns = layout.main.width >= metrics::COLUMNS;
        let size = if columns {
            app.flat_row()
        } else {
            app.tall_row()
        };
        after(size.cover)
    };
    let groups = |name: &str| (!app.has_covers(name)).then(|| after(app.tall_row().cover));
    match app.nav.page() {
        Page::Root(Destination::Library) => match app.tab {
            Tab::Playlists | Tab::Songs => Some(songs()),
            Tab::Albums => groups("albums"),
            Tab::Artists => groups("artists"),
            Tab::Genres => groups(crate::sources::GENRES_LAYOUT),
        },
        Page::Root(Destination::Search) if app.search.filter == SearchFilter::Songs => {
            Some(songs())
        }
        Page::Collection(id) => match id.kind {
            // Numbers stand where covers do elsewhere.
            CollectionKind::Album => Some(0.0),
            CollectionKind::Artist => None,
            _ => Some(songs()),
        },
        Page::Sessions => Some(songs()),
        Page::Settings | Page::Sound => Some(0.0),
        Page::Source { source, view } => match view {
            View::Albums | View::Artists | View::Genres => {
                groups(&crate::sources::layout_name(*source, *view))
            }
            View::Playlists | View::Folders => Some(after(app.tall_row().cover)),
            View::Songs | View::Liked | View::Discover => Some(songs()),
        },
        Page::Root(_)
        | Page::Shelf { .. }
        | Page::Explore { .. }
        | Page::Following
        | Page::Statistics => None,
    }
}
