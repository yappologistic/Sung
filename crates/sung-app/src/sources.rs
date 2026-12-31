//! What there is on this computer, on the person's server and on Apple Music: one page for all of
//! them, because they hold the same kinds of thing.

use std::sync::Arc;
use std::time::SystemTime;

use rune::{El, HasPopup, IntersectionEntry, IntersectionSpec, Tx, col, el, row};
use sung_assets::{
    CHART, CHECK, DISC, FOLDER, Glyph, HEART, LIBRARY, LIBRARY_OUTLINE, PLUS, QUEUE, REFRESH,
    SETTINGS, SHUFFLE, TRASH,
};
use sung_language::{mark, tr};
use sung_model::{
    Collection, CollectionId, Command, Edit, Fact, Link, Loadable, More, PageBody, PageRequest,
    Question, Scan, SearchResults, Source, Track, View,
};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Item, Look, Row, Rows, assist_chip, blank, chip, line, message, rows};

use crate::App;
use crate::app::{At, Naming, Overlay};
use crate::arranging;
use crate::asking::Asking;
use crate::connect::Kind;
use crate::files::{self, Purpose};
use crate::folders;
use crate::nav::{Destination, Page};
use crate::overlays::Act;
use crate::pages::rows_of;
use crate::parts::{
    COVER_OF, cover, failed, id_key, mark, menu_of, page as frame, page_key, state_of, waiting,
};
use crate::settings::{Entry, Group, entry};
use crate::songs::{List, Style};
use crate::words;

/// The kinds of thing a source holds, side by side at the top of its page.
pub(crate) fn views(source: Source) -> &'static [(View, &'static str)] {
    match source {
        Source::Local => &[
            (View::Songs, mark!("Songs")),
            (View::Albums, mark!("Albums")),
            (View::Artists, mark!("Artists")),
            (View::Genres, mark!("Genres")),
            (View::Folders, mark!("Folders")),
        ],
        Source::AppleMusic => &[
            (View::Playlists, mark!("Playlists")),
            (View::Albums, mark!("Albums")),
            (View::Artists, mark!("Artists")),
        ],
        Source::Subsonic | Source::Jellyfin | Source::YouTube => &[
            (View::Playlists, mark!("Playlists")),
            (View::Albums, mark!("Albums")),
            (View::Artists, mark!("Artists")),
            (View::Genres, mark!("Genres")),
        ],
    }
}

/// The lists of songs that stand before the playlists of a source, as the liked songs do in the
/// library.
fn leads(source: Source) -> &'static [(View, &'static str)] {
    match source {
        Source::AppleMusic => &[(View::Discover, mark!("Chart"))],
        Source::Subsonic | Source::Jellyfin => &[
            (View::Liked, mark!("Liked songs")),
            (View::Discover, mark!("A hundred by chance")),
        ],
        Source::Local | Source::YouTube => &[],
    }
}

/// The name of a list of songs with a page of its own, if `view` is one. In English, like all names in
/// these tables: keys are made of some of them.
fn lead(source: Source, view: View) -> Option<&'static str> {
    let of = |(lead, name): &(View, &'static str)| (*lead == view).then_some(*name);
    leads(source).iter().find_map(of)
}

/// What a page of a source is called.
pub(crate) fn title(app: &App, source: Source, view: View) -> String {
    lead(source, view).map_or_else(|| app.source_name(source), |name| tr(name).to_owned())
}

/// Whether the kinds of thing stand at the top of the page.
pub(crate) fn has_choice(source: Source, view: View) -> bool {
    views(source).iter().any(|(kind, _)| *kind == view)
}

/// What a server calls itself without the number of its version.
fn plain_name(name: &str) -> String {
    let is_word = |word: &&str| !word.starts_with(|c: char| c.is_ascii_digit());
    let words: Vec<&str> = name.split_whitespace().take_while(is_word).collect();
    words.join(" ")
}

impl App {
    /// What a source is called, in the language of the person.
    pub(crate) fn source_name(&self, source: Source) -> String {
        match source {
            Source::Local | Source::YouTube => tr(&self.source_title(source)).to_owned(),
            // The others bring names of their own.
            _ => self.source_title(source),
        }
    }

    /// The same in English, for the keys that are made of it.
    pub(crate) fn source_title(&self, source: Source) -> String {
        let server = &self.now.sources.server;
        let known = || Some(plain_name(&server.name)).filter(|name| !name.is_empty());
        match source {
            Source::Local => mark!("This computer").to_owned(),
            Source::AppleMusic => "Apple Music".to_owned(),
            Source::YouTube => mark!("Online").to_owned(),
            Source::Subsonic | Source::Jellyfin if server.source != source => {
                kind_name(source).to_owned()
            }
            _ => known().unwrap_or_else(|| kind_name(source).to_owned()),
        }
    }

    /// How a source is doing. The person's own files are always there.
    pub(crate) fn link(&self, source: Source) -> Link {
        let sources = &self.now.sources;
        match source {
            Source::Local | Source::YouTube => Link::Ready,
            Source::AppleMusic => sources.cider.link.clone(),
            _ if sources.server.source == source => sources.server.link.clone(),
            _ => Link::Off,
        }
    }

    /// The sources that were set up, in the order they are offered.
    pub(crate) fn sources(&self) -> Vec<Source> {
        let sources = &self.now.sources;
        let files = &sources.files;
        let some = !files.folders.is_empty() || files.songs > 0;
        let mut all = Vec::new();
        all.extend(some.then_some(Source::Local));
        all.extend((sources.server.link != Link::Off).then_some(sources.server.source));
        all.extend((sources.cider.link != Link::Off).then_some(Source::AppleMusic));
        all
    }

    /// Why a song cannot be played now, if it cannot. While its source is still being reached, as
    /// after every start, nobody knows yet, and a press on it is answered.
    pub(crate) fn unplayable(&self, track: &Track) -> Option<String> {
        if self.now.is_gone(&track.id) {
            return Some(tr!("The file is missing").to_owned());
        }
        (!matches!(self.link(track.source), Link::Ready | Link::Connecting)).then(|| {
            tr!(
                "{name} is not connected",
                name = self.source_name(track.source)
            )
        })
    }

    /// Opens the page of a source at its first kind.
    pub(crate) fn open_source(&mut self, source: Source, tx: &mut Tx) {
        if let Some((view, _)) = views(source).first() {
            let view = *view;
            self.open(Page::Source { source, view }, tx);
        }
    }

    /// Goes to the search, to search in a source.
    pub(crate) fn search_in(&mut self, source: Source, tx: &mut Tx) {
        self.search.look_in(source);
        self.go(Destination::Search, tx);
        tx.focus_when_shown("search", false);
    }

    /// Shows another kind on the page of a source.
    pub(crate) fn choose_view(&mut self, view: View) {
        if let Page::Source { source, .. } = *self.nav.page() {
            self.nav.turn(Page::Source { source, view });
        }
    }
}

/// What the kinds of server are called.
fn kind_name(source: Source) -> &'static str {
    match source {
        Source::Jellyfin => "Jellyfin",
        _ => "Navidrome",
    }
}

/// The page.
pub(crate) fn page(app: &App, source: Source, view: View) -> El {
    let request = PageRequest::Browse { source, view };
    let files = &app.now.sources.files;
    let empty = source == Source::Local && files.folders.is_empty() && files.songs == 0;
    let (state, body) = match app.link(source) {
        _ if empty => ("empty", no_folders(app)),
        Link::Ready => match app.now.page(&request) {
            Some(Loadable::Ready(PageBody::Search(found))) => {
                ("ready", content(app, source, view, &request, found))
            }
            Some(Loadable::Failed(problem)) => ("failed", failed(app, problem, &request)),
            _ => ("waiting", waiting(app)),
        },
        Link::Connecting => ("waiting", waiting(app)),
        link => ("away", away(app, source, &link)),
    };
    let body = col().w_full().children(scan(app, source)).child(body);
    frame(app, state_of(app, &format!("{view:?} {state}"), body))
}

/// The page before there is a folder.
fn no_folders(app: &App) -> El {
    let t = &app.theme();
    let add = Button::new(t, "first folder", tr!("Add a folder"), Look::Tonal)
        .glyph(&FOLDER)
        .build()
        .on_press(|_: &mut App, tx: &mut Tx| files::choose(Purpose::Folder, tx));
    blank(
        t,
        &FOLDER,
        tr!("No music folders"),
        Some(tr!(
            "Songs in a folder you add are found and kept up to date"
        )),
        Some(add),
    )
}

/// What stands there when the source does not answer.
fn away(app: &App, source: Source, link: &Link) -> El {
    let t = &app.theme();
    let name = app.source_name(source);
    let kind = Kind::of(source);
    let (title, detail) = crate::connect::trouble(app, kind, link)
        .unwrap_or_else(|| (tr!("{name} is not connected", name), None));
    // A wrong password does not get better by asking again.
    let button = if matches!(link, Link::Off | Link::Refused) {
        Button::new(t, "connect", tr!("Connect"), Look::Tonal)
            .build()
            .has_popup(HasPopup::Dialog)
            .on_press(move |app: &mut App| app.ask_connection(kind))
    } else {
        Button::new(t, "try again", tr!("Try again"), Look::Tonal)
            .build()
            .on_press(move |app: &mut App| app.connect_again(kind))
    };
    message(t, &title, detail.as_deref(), Some(button)).py(space::HUGE)
}

/// How a look through the folders is doing, for as long as there is one.
fn scan(app: &App, source: Source) -> Option<El> {
    let files = &app.now.sources.files;
    let words = words::scan(files.scan).filter(|_| source == Source::Local)?;
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let stop = Button::new(t, "stop scan", tr!("Stop"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.send(Command::StopScan));
    let line = row()
        .key("scan")
        .w_full()
        .h(metrics::TARGET)
        .pl(margin)
        // The button's words end on the margin.
        .pr(margin - space::M)
        .gap(space::S)
        .center_y()
        .role("status")
        .child(
            line(words, type_scale::BODY_MEDIUM, t.on_surface_variant)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(stop);
    Some(line)
}

fn content(
    app: &App,
    source: Source,
    view: View,
    request: &PageRequest,
    found: &SearchResults,
) -> El {
    let width = app.layout.get().main.width;
    let margin = app.layout.get().class.margin();
    let nothing = |words: &str| blank(&app.theme(), &LIBRARY_OUTLINE, words, None, None);
    let tiles = |scope: &str, (name, none): (&str, &str), groups: &Arc<[Collection]>| {
        if groups.is_empty() {
            nothing(none)
        } else {
            let scope = format!("{source:?} {scope}");
            crate::density::groups(app, &layout_name(source, view), &scope, name, groups, width)
        }
    };
    let (body, count) = match view {
        View::Songs | View::Liked | View::Discover => {
            let list = List::Page(request.clone());
            let look = Style {
                width,
                margin,
                numbered: false,
                grip: false,
                size: app.tall_row(),
            }
            .sized(app);
            let name = lead(source, view).unwrap_or(mark!("Songs"));
            let body = if found.tracks.is_empty() {
                nothing(if view == View::Liked {
                    tr!("No liked songs there")
                } else {
                    tr!("No songs here")
                })
            } else {
                let buttons = arranging::buttons(app, &list).map(|buttons| {
                    row()
                        .w_full()
                        .h(metrics::ROW_DENSE)
                        // The glyph of the last button stands on the margin.
                        .pr(margin - space::M)
                        .center_y()
                        .justify_end()
                        .child(buttons)
                });
                col()
                    .w_full()
                    .children(buttons)
                    .child(rows_of(app, &list, tr(name), look))
            };
            (body, found.tracks.len())
        }
        View::Albums => {
            let words = (tr!("Albums"), tr!("No albums here"));
            (tiles("albums", words, &found.albums), found.albums.len())
        }
        View::Artists => {
            let words = (tr!("Artists"), tr!("No artists here"));
            (tiles("artists", words, &found.artists), found.artists.len())
        }
        View::Genres => {
            let words = (tr!("Genres"), tr!("No genres here"));
            let count = found.playlists.len();
            (tiles("genres", words, &found.playlists), count)
        }
        View::Playlists | View::Folders => {
            let body = if view == View::Folders && found.playlists.is_empty() {
                nothing(tr!("No folders here"))
            } else {
                lists(app, source, view, &found.playlists, margin)
            };
            (body, found.playlists.len())
        }
    };
    col()
        .w_full()
        .child(body)
        .children(rest(app, request, found.more, count))
}

/// The genres of the person's own files, which the library shows too.
pub(crate) const GENRES: PageRequest = PageRequest::Browse {
    source: Source::Local,
    view: View::Genres,
};
/// What [`layout_name`] says for them.
pub(crate) const GENRES_LAYOUT: &str = "Local Genres";

/// What the layout of a part of a source is remembered under.
pub(crate) fn layout_name(source: Source, view: View) -> String {
    format!("{source:?} {view:?}")
}

/// The playlists or the folders in rows, after what stands before them.
fn lists(app: &App, source: Source, view: View, groups: &Arc<[Collection]>, margin: f32) -> El {
    let before = if view == View::Playlists {
        leads(source)
    } else {
        &[]
    };
    let scope = format!("{source:?}");
    let (keys, names, items) = (Arc::clone(groups), Arc::clone(groups), Arc::clone(groups));
    let key_scope = scope.clone();
    let ids = mark(groups.iter().map(|group| &group.id));
    let version = mark([(&scope, before.len(), ids)]);
    let place = move |i: usize| match before.get(i) {
        Some(lead) => Ok(*lead),
        None => Err(i - before.len()),
    };
    rows(
        "lists",
        if view == View::Folders {
            tr!("Folders")
        } else {
            tr!("Playlists")
        },
        Rows {
            count: before.len() + groups.len(),
            height: app.tall_row().high,
            version,
            key: move |_: &App, i: usize| match place(i) {
                Ok((_, name)) => format!("{key_scope} {name}"),
                Err(i) => keys.get(i).map_or_else(
                    || i.to_string(),
                    |group| format!("{key_scope} list {}", id_key(&group.id)),
                ),
            },
            build: move |app: &App, i: usize| {
                let (t, size) = (&app.theme(), app.tall_row());
                match place(i) {
                    Ok((view, name)) => {
                        let glyph = match (view, source) {
                            (View::Liked, _) => &HEART,
                            (_, Source::AppleMusic) => &CHART,
                            _ => &SHUFFLE,
                        };
                        let picture = col()
                            .size(size.cover, size.cover)
                            .center()
                            .radius(sung_theme::shape::SMALL)
                            .fill(t.surface_container_high)
                            .a11y_hidden()
                            .child(
                                rune::icon(glyph.at(metrics::GLYPH), metrics::GLYPH)
                                    .color(t.on_surface),
                            );
                        Row::new(t, format!("{scope} {name}"), tr(name))
                            .leading(picture)
                            .margin(margin)
                            .height(size.high)
                            .build()
                            .on_press(move |app: &mut App, tx: &mut Tx| {
                                app.open(Page::Source { source, view }, tx);
                            })
                    }
                    Err(i) => match items.get(i) {
                        Some(group) => group_row(app, &scope, group, margin),
                        None => el(),
                    },
                }
            },
            label: move |_: &App, i: usize| match place(i) {
                Ok((_, name)) => tr(name).to_owned(),
                Err(i) => names
                    .get(i)
                    .map_or_else(String::new, |group| words::title(group).to_owned()),
            },
        },
    )
    .pt(space::S)
}

fn group_row(app: &App, scope: &str, group: &Collection, margin: f32) -> El {
    let t = &app.theme();
    let key = format!("{scope} list {}", id_key(&group.id));
    let asks = matches!(&app.overlay, Some(Overlay::Group { id, at: At::Point(_), .. }) if *id == group.id);
    let open = group.clone();
    let row = Row::new(t, &*key, words::title(group))
        .detail(words::detail(group))
        .leading(cover(app, group.art.as_ref(), app.tall_row().cover).key(COVER_OF))
        .height(app.tall_row().high)
        .margin(margin)
        .asking(asks)
        .build();
    crate::inside::opens(row, &key, group)
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_group(&open, tx))
        .on_secondary_press(menu_of(group, &key))
}

/// The end of a list that goes on. It asks for more before it is in sight, so that scrolling
/// does not run into it, and says that something is coming once it is.
pub(crate) fn rest(app: &App, request: &PageRequest, more: More, count: usize) -> Option<El> {
    /// Asks this many heights of the window ahead.
    const AHEAD: f32 = 1.5;
    if more == More::End {
        return None;
    }
    let ahead = (app.layout.get().height * AHEAD).round();
    let mut spec = IntersectionSpec::default();
    // Measured from the scrolling part: whatever that cuts off would not count otherwise.
    spec.root = Some(page_key(app.nav.number()));
    spec.root_margin = [0.0, 0.0, ahead, 0.0];
    let request = request.clone();
    let end = col()
        // A longer list has another end, which is noticed by itself.
        .key(format!("more {count}"))
        .w_full()
        .h(metrics::ROW * 2.0)
        .center()
        .on_intersection(
            spec,
            move |app: &mut App, entry: IntersectionEntry, tx: &mut Tx| {
                if entry.is_intersecting {
                    app.send(Command::More(request.clone()));
                }
                tx.live_only();
            },
        );
    // Something that moves out of sight would only cost.
    Some(if more == More::Coming {
        end.child(sung_ui::loading(&app.theme()))
    } else {
        end
    })
}

// ---- On other pages ------------------------------------------------------------------------

/// The way to every source that was set up, over the playlists of the library.
pub(crate) fn ways(app: &App, margin: f32) -> Option<El> {
    let t = &app.theme();
    let all = app.sources();
    if all.is_empty() {
        return None;
    }
    let chips = all.into_iter().map(|source| {
        let key = format!("source {source:?}");
        assist_chip(t, &key, glyph(source), &app.source_name(source))
            .on_press(move |app: &mut App, tx: &mut Tx| app.open_source(source, tx))
    });
    let row = row()
        .key("sources")
        .w_full()
        .flex_wrap()
        .px(margin)
        .gap(space::S)
        .role("group")
        .label(tr!("Sources"))
        .children(chips);
    Some(row)
}

/// Where a search looks, as soon as there is another place than the online catalogue.
pub(crate) fn where_to_search(app: &App) -> Option<El> {
    let t = &app.theme();
    let ready = |source: &Source| app.link(*source) == Link::Ready;
    let others: Vec<Source> = app.sources().into_iter().filter(ready).collect();
    let now = app.search.source;
    if others.is_empty() && now == Source::YouTube {
        return None;
    }
    let all = std::iter::once(Source::YouTube).chain(others);
    let chips = all.map(|source| {
        let key = format!("search in {source:?}");
        chip(t, &key, &app.source_name(source), source == now).on_press(move |app: &mut App| {
            app.search.look_in(source);
        })
    });
    let row = row()
        .key("search places")
        .w_full()
        .flex_wrap()
        .px(app.layout.get().class.margin())
        .gap(space::S)
        .role("radiogroup")
        .label(tr!("Search in"))
        .focus_group()
        .children(chips);
    Some(row)
}

// ---- In Settings ---------------------------------------------------------------------------

/// The group in Settings: everything music can come from, and where listens go.
pub(crate) fn settings(app: &App) -> Group {
    let kinds = [Kind::Server, Kind::Cider, Kind::Listens];
    let mut rows = places(app, &kinds);
    rows.push(cookies(app));
    Group {
        title: mark!("Sources"),
        rows,
    }
}

/// The cookies of a browser. They are only needed for a few songs, so this stands last.
fn cookies(app: &App) -> Entry {
    let t = &app.theme();
    let since = app.now.sources.cookies;
    let detail = match since {
        Some(at) => tr!("Added {ago}", ago = words::ago(at, SystemTime::now())),
        None => tr!("For songs that need an account").to_owned(),
    };
    let button = |word: &str, label: &str| {
        Button::new(t, "settings cookies", word, Look::Tonal)
            .build()
            .label(label.to_owned())
    };
    let button = if since.is_some() {
        button(tr!("Remove"), tr!("Remove YouTube cookies"))
            .on_press(|app: &mut App| app.send(Command::ForgetCookies))
    } else {
        button(tr!("Add"), tr!("Add YouTube cookies"))
            .on_press(|_: &mut App, tx: &mut Tx| files::choose(Purpose::Cookies, tx))
    };
    entry(t, mark!("YouTube cookies"), Some(&detail), button)
}

/// The folders and each of these connections, with the button that changes it.
pub(crate) fn places(app: &App, kinds: &[Kind]) -> Vec<Entry> {
    let t = &app.theme();
    let row = |title: &str, detail: &str, button: El| entry(t, title, Some(detail), button);
    let files = &app.now.sources.files;
    let (word, label) = if files.folders.is_empty() {
        (tr!("Add"), tr!("Add music folders"))
    } else {
        (tr!("Change"), tr!("Change music folders"))
    };
    let change = Button::new(t, "settings folders", word, Look::Tonal)
        .build()
        .label(label)
        .has_popup(HasPopup::Dialog)
        .on_press(|app: &mut App| app.overlay = Some(Overlay::Folders));
    let state = folders::state_of(files);
    let mut all = vec![row(mark!("Music folders"), &state, change)];
    all.extend(kinds.iter().map(|&kind| {
        let name = tr(kind.title());
        let (word, label) = if *app.link_of(kind) == Link::Off {
            (tr!("Connect"), tr!("Connect {name}", name))
        } else {
            (tr!("Change"), tr!("Change {name}", name))
        };
        let button = Button::new(t, format!("settings {kind:?}"), word, Look::Tonal)
            .build()
            .label(label)
            .has_popup(HasPopup::Dialog)
            .on_press(move |app: &mut App| app.ask_connection(kind));
        row(kind.title(), &crate::connect::state(app, kind), button)
    }));
    all
}

// ---- The menu of a source ------------------------------------------------------------------

/// What can be done with a source as a whole, and with the page of it that is open.
pub(crate) fn menu(app: &App, source: Source) -> Vec<(Item, Act)> {
    let mut lines = lines(app, source);
    if let Page::Source { view, .. } = app.nav.page()
        && matches!(view, View::Albums | View::Artists | View::Genres)
    {
        let (line, act) = app.layout_line(&layout_name(source, *view));
        lines.push((line.apart(), act));
    }
    lines
}

/// What can be done with a source as a whole.
pub(crate) fn lines(app: &App, source: Source) -> Vec<(Item, Act)> {
    let sources = &app.now.sources;
    let connection = (
        Item::new("menu connection", &SETTINGS, tr!("Connection")),
        Act::Connect(Kind::of(source)),
    );
    match source {
        Source::Local => {
            let files = &sources.files;
            let looks = files.scan != Scan::Idle;
            let look = if looks {
                (
                    Item::new("menu stop scan", &sung_assets::CLOSE, tr!("Stop looking")),
                    Act::Send(Command::StopScan),
                )
            } else {
                (
                    Item::new("menu rescan", &REFRESH, tr!("Look for changes"))
                        .enabled(!files.folders.is_empty()),
                    Act::Send(Command::Rescan),
                )
            };
            let mut lines = vec![
                (
                    Item::new("menu add folder", &PLUS, tr!("Add folder")),
                    Act::File(Purpose::Folder),
                ),
                (
                    Item::new("menu add files", &sung_assets::FILE, tr!("Add files")),
                    Act::File(Purpose::Songs),
                ),
                (
                    Item::new("menu folders", &FOLDER, tr!("Music folders")).apart(),
                    Act::Folders,
                ),
                look,
            ];
            if !files.gone.is_empty() {
                let forget = Asking::forget_gone(files.gone.keys().cloned().collect());
                lines.push((
                    Item::new("menu forget", &TRASH, tr!("Remove missing"))
                        .now(files.gone.len().to_string())
                        .apart(),
                    Act::Ask(forget),
                ));
            }
            lines
        }
        Source::Subsonic | Source::Jellyfin => {
            let server = &sources.server;
            let mut lines = Vec::new();
            if server.folders.len() > 1 {
                let all = std::iter::once((None, tr!("Everything")));
                let some = server
                    .folders
                    .iter()
                    .map(|part| (Some(Arc::clone(&part.id)), &*part.name));
                for (part, name) in all.chain(some) {
                    let on = part == server.folder;
                    let key = format!("part {}", part.as_deref().unwrap_or("all"));
                    let mut item = if on {
                        Item::new(key, &CHECK, name)
                    } else {
                        Item::bare(key, name)
                    };
                    item.checked = on;
                    lines.push((item, Act::Send(Command::ChooseServerFolder(part))));
                }
            }
            if server.rates {
                let queue = !app.now.queue.items.is_empty();
                lines.push((
                    Item::new("menu send queue", &QUEUE, tr!("Keep the queue there"))
                        .enabled(queue)
                        .apart(),
                    Act::Send(Command::SendQueue),
                ));
                lines.push((
                    Item::new(
                        "menu take queue",
                        &sung_assets::PLAY,
                        tr!("Go on with its queue"),
                    ),
                    Act::Send(Command::TakeQueue),
                ));
            }
            if server.link == Link::Ready {
                lines.push((
                    Item::new("menu new there", &PLUS, tr!("New playlist")).apart(),
                    Act::Name(Naming::NewThere(Vec::new())),
                ));
            }
            let (item, act) = connection;
            lines.push((item.apart(), act));
            lines
        }
        Source::AppleMusic | Source::YouTube => vec![connection],
    }
}

/// The picture for a source in a menu.
pub(crate) fn glyph(source: Source) -> &'static Glyph {
    match source {
        Source::Local => &FOLDER,
        Source::AppleMusic => &DISC,
        _ => &LIBRARY,
    }
}

// ---- Songs and playlists of a source -------------------------------------------------------

/// The lines about a song whose file went away.
pub(crate) fn song_lines(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let mut lines = Vec::new();
    if app.now.is_gone(&track.id) {
        lines.push((
            Item::new("menu locate", &FOLDER, tr!("Find the file")).apart(),
            Act::File(Purpose::Locate(track.id.clone())),
        ));
        lines.push((
            Item::new("menu forget", &TRASH, tr!("Remove this song")),
            Act::Send(Command::ForgetFiles(vec![track.id.clone()])),
        ));
    }
    lines
}

/// The stars a song can be given, with those it has marked once they are known.
pub(crate) fn stars(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let kept = app.now.library.stars.get(&track.id).copied();
    let has = kept.or_else(|| match app.fact(&Question::Details(track.id.clone())) {
        Some(Fact::Details(known)) => Some(known.rating.unwrap_or(0)),
        // What only the library keeps needs no answer from anywhere.
        _ => (track.source != app.now.sources.server.source).then_some(0),
    });
    let line = |stars: u8| {
        let words = match stars {
            0 => tr!("No rating").to_owned(),
            stars => words::stars(stars),
        };
        let on = has == Some(stars);
        let key = format!("stars {stars}");
        let mut item = if on {
            Item::new(key, &CHECK, words)
        } else {
            Item::bare(key, words)
        };
        item.checked = on;
        let rate = Edit::Rate(Arc::clone(track), stars);
        (item, Act::Send(Command::Edit(rate)))
    };
    (0..=5).rev().map(line).collect()
}

/// Whether a group is a playlist on the server that the person may change.
pub(crate) fn is_theirs(app: &App, id: &CollectionId) -> bool {
    let mut lists = app.now.sources.server.playlists.iter();
    lists.any(|list| list.id == *id)
}

/// Whether these songs can go into a playlist on the server: it takes its own only.
pub(crate) fn takes(app: &App, tracks: &[Arc<Track>]) -> bool {
    let server = &app.now.sources.server;
    let all = !tracks.is_empty() && tracks.iter().all(|track| track.source == server.source);
    all && server.link == Link::Ready
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_called_by_its_name_alone() {
        for (said, name) in [
            ("Navidrome 0.58", "Navidrome"),
            ("Jellyfin Server 10.9.1", "Jellyfin Server"),
            ("Gonic", "Gonic"),
            ("0.58", ""),
            ("", ""),
        ] {
            assert_eq!(plain_name(said), name);
        }
    }

    /// A page can be left by its own choice only if that offers every page of it.
    #[test]
    fn what_a_source_offers_is_there_once() {
        for source in [
            Source::Local,
            Source::Subsonic,
            Source::Jellyfin,
            Source::AppleMusic,
        ] {
            let all = || views(source).iter().chain(leads(source));
            for (view, _) in all() {
                assert_eq!(all().filter(|(other, _)| other == view).count(), 1);
            }
            for (view, _) in leads(source) {
                assert!(!has_choice(source, *view));
            }
        }
    }
}
