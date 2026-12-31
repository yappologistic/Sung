//! What stands over the top of a page: a way back, its name once that has scrolled away, its
//! buttons, and on two pages a choice.
//!
//! There is no bar. Every control stands on glass of its own and the page runs on beneath (M
//! `/components/app-bars/guidelines`, "Scrolling": a container that is transparent on scroll
//! "allows the buttons to float above the content"). The name is written in the page and leaves
//! with it, and a pill beside Back says it again when it has gone.
//!
//! All of it is one group of glass over the panes and not a part of them, for two reasons: glass
//! cannot be faded by what holds it, and controls stay where they are while pages change beneath
//! them. The pieces are always written, shown or not, because one that is dropped has no way to
//! leave.

use rune::{Anim, El, HasPopup, TextStyle, Tx, el, icon, row, text};
use rusty_glass::{Edge, Glass, Selection, scroll_edge};
use sung_assets::{BACK, CLOSE, MORE, PLUS, SEARCH, SETTINGS, SHUFFLE, TRASH};
use sung_language::{mark, tr, trn};
use sung_model::{
    CollectionId, CollectionKind, Loadable, PageBody, PageRequest, SearchFilter, Source, View,
};
use sung_theme::{Theme, metrics, motion, space, state, type_scale};
use sung_ui::{Field, IconButton, heading, weighed};

use crate::App;
use crate::app::{At, Naming, Overlay, Tab, liked};
use crate::asking::Asking;
use crate::layout::{Layout, Span};
use crate::nav::{Destination, Page};
use crate::player;
use crate::search::put;
use crate::sources;
use crate::words;

/// The height of the controls, the least a target may have.
const HIGH: f32 = metrics::TARGET;
/// How far a page is scrolled before something is beneath the controls.
const BENEATH: f32 = space::S;
/// How far a page is scrolled before the name that stands in it has gone.
const NAME_AWAY: f32 = 40.0;
/// How much sooner the name in the pill goes than it came, so that it does not flicker on the
/// line.
const EARLIER: f32 = space::S;

/// A button at the end of the top of a page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Opens the settings, on a window whose navigation has no room for them.
    Settings,
    /// Finds a setting.
    Seek,
    /// Plays the liked songs in any order.
    ShuffleLiked,
    /// Asks for the name of a new playlist.
    NewPlaylist,
    /// Opens the menu of the library.
    Library,
    /// Keeps the queue under a name.
    SaveQueue,
    /// Asks whether to forget what was listened to.
    ClearStatistics,
    /// Searches in a source.
    Find(Source),
    /// Opens the menu of a source.
    Source(Source),
    /// Opens the menu of the group being shown.
    More(CollectionId),
}

/// What a page has at its top.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Head {
    /// The page's name. Empty if it has none to show.
    pub name: String,
    /// Whether the page shows its name larger, under a cover or on a photo. Otherwise it is
    /// written on the line of the controls.
    pub large: bool,
    /// Whether there is a way back.
    pub back: bool,
    /// The buttons at the end.
    pub actions: Vec<Action>,
    /// Whether an artist's photo is up there.
    pub photo: bool,
}

/// What was shown last, for pieces that are on their way out.
#[derive(Debug, Default)]
pub(crate) struct Last {
    name: String,
    actions: Vec<Action>,
    /// Whose kinds of thing stood at the top.
    source: Source,
}

/// The kinds of thing in the library.
const TABS: [(Tab, &str); 5] = [
    (Tab::Playlists, mark!("Playlists")),
    (Tab::Songs, mark!("Songs")),
    (Tab::Albums, mark!("Albums")),
    (Tab::Artists, mark!("Artists")),
    (Tab::Genres, mark!("Genres")),
];

/// Those that are offered: genres only where there are files that say theirs.
fn tabs(app: &App) -> Vec<(Tab, &'static str)> {
    let has = |tab: Tab| tab != Tab::Genres || app.now.sources.files.genres;
    TABS.into_iter().filter(|(tab, _)| has(*tab)).collect()
}

/// Whether the choice of the library stands on one line with its buttons in a pane this wide.
fn is_in_line(app: &App, width: f32) -> bool {
    let more = if app.now.sources.files.genres {
        metrics::CHOICE
    } else {
        0.0
    };
    width >= metrics::CHOICE_IN_LINE + more
}

/// What the page being shown has at its top.
pub(crate) fn head(app: &App) -> Head {
    let named = |name: &str| Head {
        name: name.to_owned(),
        back: app.nav.can_go_back(),
        ..Head::default()
    };
    match app.nav.page() {
        Page::Root(Destination::Home) => Head {
            actions: if app.layout.get().compact() {
                vec![Action::Settings]
            } else {
                Vec::new()
            },
            ..named(if app.now.library.recent.is_empty() {
                tr!("Home")
            } else {
                tr!("Jump back in")
            })
        },
        Page::Root(Destination::Search) => named(""),
        Page::Root(Destination::Library) => match app.beside() {
            Some(id) => group(app, &id, false),
            None => Head {
                actions: library_actions(),
                // In one row with the choice there is no room for it, and the navigation says it.
                ..named(if choice_in_line(app) {
                    ""
                } else {
                    tr!("Library")
                })
            },
        },
        Page::Root(Destination::Discover) => named(tr!("Discover")),
        Page::Shelf { title, .. } | Page::Explore { title, .. } => named(words::shelf(title)),
        Page::Collection(id) => group(app, id, true),
        Page::Following => named(tr(crate::following::NAME)),
        Page::Statistics => Head {
            actions: vec![Action::ClearStatistics],
            ..named(tr!("Statistics"))
        },
        Page::Sessions => Head {
            actions: vec![Action::SaveQueue],
            ..named(tr!("Saved queues"))
        },
        Page::Sound => named(tr!("Sound")),
        Page::Settings => Head {
            actions: vec![Action::Seek],
            ..named(tr!("Settings"))
        },
        Page::Source { source, view } => Head {
            actions: vec![Action::Find(*source), Action::Source(*source)],
            ..named(&sources::title(app, *source, *view))
        },
    }
}

/// What the page of a group has at its top.
fn group(app: &App, id: &CollectionId, back: bool) -> Head {
    let known = || {
        let known = app.nav.visit()?.known.as_ref()?;
        (known.id == *id).then(|| words::title(known).to_owned())
    };
    let name = if id.kind == CollectionKind::Liked {
        tr!("Liked songs").to_owned()
    } else {
        match app.now.page(&PageRequest::Collection(id.clone())) {
            Some(Loadable::Ready(PageBody::Album(album))) => album.summary.title.to_string(),
            Some(Loadable::Ready(PageBody::Playlist(list))) => list.summary.title.to_string(),
            Some(Loadable::Ready(PageBody::Artist(person))) => person.summary.title.to_string(),
            Some(Loadable::Failed(_)) => String::new(),
            _ => known().unwrap_or_default(),
        }
    };
    let photo = crate::pages::has_photo(app, id);
    Head {
        large: !name.is_empty() && (photo || id.kind != CollectionKind::Artist),
        name,
        back,
        actions: vec![Action::More(id.clone())],
        photo,
    }
}

/// The library's own buttons, the same for each of its kinds so that nothing moves between them.
fn library_actions() -> Vec<Action> {
    vec![Action::ShuffleLiked, Action::NewPlaylist, Action::Library]
}

/// Whether the library's page stands in the main pane, and not a playlist beside it.
fn is_library(app: &App) -> bool {
    *app.nav.page() == Page::Root(Destination::Library) && app.beside().is_none()
}

/// The source whose page is shown, if its kinds of thing stand at the top.
fn source_shown(page: &Page) -> Option<(Source, View)> {
    match page {
        Page::Source { source, view } if sources::has_choice(*source, *view) => {
            Some((*source, *view))
        }
        _ => None,
    }
}

fn is_search(app: &App) -> bool {
    *app.nav.page() == Page::Root(Destination::Search)
}

/// Whether the choice of the library stands beside its buttons: four full cells, the buttons and
/// the space between.
fn choice_in_line(app: &App) -> bool {
    is_in_line(app, app.layout.get().main.width)
}

/// How far the page being shown is scrolled when its name has gone under the controls. The name
/// beside a cover stands at its foot, and that on a photo at the photo's.
fn name_away(app: &App) -> f32 {
    let head = head(app);
    if head.photo {
        crate::pages::photo_height(app) - metrics::HEADER
    } else if head.large {
        crate::pages::title_away(app)
    } else {
        NAME_AWAY
    }
}

/// How high the controls are, with the space over and under them: what a page leaves free above
/// its first thing. The page of an artist leaves nothing, as its photo begins at the edge.
pub(crate) fn high(app: &App) -> f32 {
    if is_search(app) {
        metrics::SEARCH_TOP
    } else if (is_library(app) && !choice_in_line(app)) || source_shown(app.nav.page()).is_some() {
        metrics::CHOICE_TOP
    } else {
        metrics::HEADER
    }
}

/// How far down the controls reach on `page`, one that was left, from the top of its pane.
pub(crate) fn reaches(app: &App, page: &Page, layout: &Layout) -> f32 {
    match page {
        Page::Root(Destination::Search) => metrics::SEARCH_TOP,
        Page::Root(Destination::Library)
            if layout.list.is_some() || !is_in_line(app, layout.main.width) =>
        {
            metrics::CHOICE_TOP
        }
        page if source_shown(page).is_some() => metrics::CHOICE_TOP,
        Page::Root(Destination::Home) if !layout.compact() => 0.0,
        _ => metrics::HEADER,
    }
}

impl App {
    /// Follows how far the list pane is scrolled.
    pub(crate) fn list_scrolled(&mut self, at: rune::ScrollPos, tx: &mut Tx) {
        let [_, offset] = at.offset;
        let scrolled = offset > BENEATH;
        if scrolled == self.list_scrolled {
            tx.live_only();
        } else {
            tx.animated();
        }
        self.list_scrolled = scrolled;
    }

    /// Follows how far the page being shown is scrolled. Returns whether its top changes.
    pub(crate) fn top_at(&mut self, offset: f32) -> bool {
        let away = name_away(self) - if self.titled { EARLIER } else { 0.0 };
        // On the page of a group the first thing beneath them is its cover.
        let first = match self.nav.page() {
            Page::Collection(id) => crate::pages::cover_size(self, id.kind),
            _ => BENEATH,
        };
        let new = [offset > BENEATH, offset > away, offset > first];
        let old = [self.scrolled, self.titled, self.words_beneath];
        [self.scrolled, self.titled, self.words_beneath] = new;
        new != old
    }
}

// ---- In the page ---------------------------------------------------------------------------

/// The room at the beginning of a page, with its name if that is written there.
pub(crate) fn lead(app: &App) -> El {
    let head = head(app);
    let margin = app.layout.get().class.margin();
    let room = el().key("page top").w_full().h(high(app));
    if head.large || head.name.is_empty() {
        return room;
    }
    let beside = if head.back { HIGH + space::S } else { 0.0 };
    let buttons = across(head.actions.len()) + space::S;
    room.child(name(
        &app.theme(),
        &head.name,
        margin + beside,
        margin + buttons,
    ))
}

/// The same of the pane with the library's playlists.
pub(crate) fn list_lead(app: &App) -> El {
    let buttons = across(library_actions().len()) + space::S;
    let name = name(&app.theme(), tr!("Library"), space::L, space::L + buttons);
    el().w_full().h(metrics::CHOICE_TOP).child(name)
}

/// A page's name on the line of the controls, between them.
fn name(t: &Theme, words: &str, left: f32, right: f32) -> El {
    row()
        .pin(Some(left), Some(0.0), Some(right), None)
        .h(metrics::HEADER)
        .center_y()
        .child(
            heading(words, type_scale::TITLE_LARGE, 1, t)
                .key("page title")
                .min_w(0.0),
        )
}

/// How the page goes away beneath the controls: calmed there, and gone at the edge, where words
/// would be cut in half. A photo goes on to the edge.
pub(crate) fn edge(app: &App) -> El {
    // So do the colours of a cover, until the name under it has gone.
    let head = head(app);
    let photo = !app.titled && (head.photo || head.large);
    // Where nothing stands at the top there is nothing to calm the page for, only its end.
    let bare = reaches(app, app.nav.page(), &app.layout.get()) == 0.0;
    let high = if bare { metrics::TARGET } else { high(app) };
    soft(app, high, app.scrolled && !photo).key("top edge")
}

/// How the words of a list go away beneath the controls, as they do beneath the player.
pub(crate) fn words_edge(app: &App) -> Option<El> {
    let begin = crate::pages::words_begin(app)?;
    let shown = app.words_beneath;
    Some(
        words(&app.theme(), begin, high(app), shown)
            .key(format!("words top {}", app.nav.at().name())),
    )
}

fn words(t: &Theme, begin: f32, high: f32, shown: bool) -> El {
    crate::view::words_edge(t, rune::Edge::Top, begin, high - space::S)
        .opacity(if shown { 1.0 } else { 0.0 })
        .motion(motion::DEFAULT_EFFECTS)
}

/// The same of the pane with the library's playlists.
pub(crate) fn list_edge(app: &App) -> El {
    let (high, shown) = (metrics::CHOICE_TOP, app.list_scrolled);
    let begin = space::L + app.tall_row().cover + space::M;
    el().key("list edge")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(high + metrics::EDGE_WORDS)
        .inert()
        .child(words(&app.theme(), begin, high, shown))
        .child(soft(app, high, shown).key("list shade"))
}

fn soft(app: &App, high: f32, shown: bool) -> El {
    let surface = app.theme().surface;
    scroll_edge(Edge::Top, surface, high + metrics::EDGE_LEAD, space::S)
        .opacity(if shown { 1.0 } else { 0.0 })
        .motion(motion::DEFAULT_EFFECTS)
}

// ---- Over the panes ------------------------------------------------------------------------

/// The width of the piece with `buttons` buttons.
#[expect(clippy::cast_precision_loss, reason = "at most three")]
fn across(buttons: usize) -> f32 {
    buttons as f32 * HIGH
}

/// The controls at the top of the panes.
pub(crate) fn over(app: &App) -> El {
    let layout = app.layout.get();
    let head = head(app);
    let (glass, _) = player::glass(app);
    // Over a photo they are as clear as glass gets, and turn into the other when it has gone.
    let glass = if head.photo && !app.titled {
        Glass::clear()
    } else {
        glass
    };
    let on_glass = player::on_glass(app, &glass);
    let margin = layout.class.margin();
    let Span { x, width } = layout.main;
    let top = layout.gutter + space::S;
    let mut group = app.glass.group("tops");
    // They hang on the edges of the panes.
    let put = |el: El, x: f32, y: f32| el.absolute(x, y).frame_motion(app.pane_motion());

    let back = group
        .piece("back", glass)
        .size(HIGH, HIGH)
        .pill()
        .shown(head.back)
        .quick()
        .label(tr!("Back"))
        .on_press(|app: &mut App, tx: &mut Tx| app.back(tx))
        .inked(icon(BACK.at(metrics::GLYPH), metrics::GLYPH))
        .el();

    let mut last = app.tops.borrow_mut();
    let home = matches!(app.nav.page(), Page::Root(Destination::Home));
    let named = app.titled && !home && !is_library(app) && !head.name.is_empty();
    if named {
        last.name.clone_from(&head.name);
    }
    let beside = if head.back { HIGH + space::S } else { 0.0 };
    let buttons = across(head.actions.len());
    let most = width - 2.0 * margin - beside - buttons - space::XL;
    let mut title = group
        .piece("top title", glass)
        .pill()
        .shown(named)
        .quick()
        .text(&last.name, type_scale::TITLE_MEDIUM);
    if head.back {
        title = title.behind("back");
    }
    let title = title
        .el()
        .h(HIGH)
        .px(space::L)
        .max_w(most.max(HIGH))
        // The page says it.
        .a11y_hidden();

    let some = !head.actions.is_empty();
    if some {
        last.actions.clone_from(&head.actions);
    }
    let actions = group
        .piece("page actions", glass)
        .size(across(last.actions.len()), HIGH)
        .pill()
        .shown(some)
        .quick()
        .child(buttons_of(app, &on_glass, "page", &last.actions))
        .el();
    let actions_at = x + width - margin - across(last.actions.len());
    if let Some((source, _)) = source_shown(app.nav.page()) {
        last.source = source;
    }
    let source = last.source;
    drop(last);

    let list = layout.list.unwrap_or(Span {
        x: layout.rail,
        width: metrics::LIST_PANE,
    });
    let (regular, on_regular) = player::glass(app);
    let kinds = library_actions();
    let list_actions = group
        .piece("list actions", regular)
        .size(across(kinds.len()), HIGH)
        .pill()
        .shown(layout.list.is_some())
        .quick()
        .child(
            buttons_of(app, &on_regular, "list", &kinds)
                // When the list gives its room to another pane, what is chosen in the library
                // stands here from that frame on. Signs that fade would be read through its words.
                .opacity(if layout.list.is_some() { 1.0 } else { 0.0 })
                .opacity_motion(Anim::INSTANT),
        )
        .el();
    let list_actions_at = list.x + list.width - space::L - across(kinds.len());

    let (tabs, tabs_at) = library_choice(app, &mut group, &layout, regular);
    let kinds = source_choice(app, &mut group, source, width, regular);
    let (field, results) = search(app, &mut group, width, regular);

    let all = el()
        .key("tops")
        .absolute(0.0, 0.0)
        .size(layout.width, layout.gutter + metrics::SEARCH_TOP)
        // Over the pages, which come after it for the keyboard.
        .paint_order(1)
        .role("toolbar")
        .label(tr!("Page"))
        .child(put(back, x + margin, top))
        .child(put(title, x + margin + beside, top))
        .child(put(tabs, tabs_at[0], tabs_at[1]))
        .child(put(kinds, x + margin, layout.gutter + metrics::HEADER))
        .child(put(list_actions, list_actions_at, top))
        .child(put(field, x + margin, top))
        .child(put(results, x + margin, top + metrics::FIELD + space::S))
        .child(put(actions, actions_at, top));
    group.el(all)
}

/// The buttons of one piece. Others in their place fade through.
fn buttons_of(app: &App, t: &Theme, of: &str, actions: &[Action]) -> El {
    let names: Vec<&str> = actions.iter().map(Action::name).collect();
    let set = row()
        .key(format!("{of} set {}", names.join(" ")))
        .absolute(0.0, 0.0)
        .children(actions.iter().map(|action| button(app, t, of, action)));
    app.lively(set)
        .transition(motion::through())
        .focus_group_item(false)
}

impl Action {
    fn name(&self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Seek => "seek",
            Self::ShuffleLiked => "shuffle",
            Self::NewPlaylist => "new",
            Self::Library => "library",
            Self::SaveQueue => "save",
            Self::ClearStatistics => "clear",
            Self::Find(_) => "find",
            Self::Source(_) => "source",
            Self::More(_) => "more",
        }
    }
}

fn button(app: &App, t: &Theme, of: &str, action: &Action) -> El {
    let key = match (action, of) {
        (Action::Settings, _) => "open settings".to_owned(),
        (Action::Seek, _) => crate::settings::FIND.to_owned(),
        (Action::ShuffleLiked, _) => format!("{of} shuffle liked"),
        (Action::NewPlaylist, _) => format!("{of} new playlist"),
        (Action::SaveQueue, _) => "save queue".to_owned(),
        (Action::ClearStatistics, _) => "clear statistics".to_owned(),
        (Action::Find(_), _) => "find here".to_owned(),
        (Action::Source(_), _) => "source more".to_owned(),
        (Action::Library, "page") => "library more".to_owned(),
        (Action::Library | Action::More(_), _) => format!("{of} more"),
    };
    match action {
        Action::Settings => IconButton::new(t, key, &SETTINGS, tr!("Settings"))
            .build()
            .on_press(|app: &mut App, tx: &mut Tx| app.open(Page::Settings, tx)),
        Action::Seek => IconButton::new(t, key, &SEARCH, tr!("Find a setting"))
            .on(app.seeking.is_some())
            .build()
            .on_press(App::toggle_seeking),
        Action::ShuffleLiked => {
            let some = !app.now.library.liked.is_empty();
            let shuffle = IconButton::new(t, key, &SHUFFLE, tr!("Shuffle liked songs"))
                .enabled(some)
                .build();
            if !some {
                return shuffle;
            }
            shuffle.on_press(|app: &mut App, tx: &mut Tx| app.play_group(&liked(), true, tx))
        }
        Action::NewPlaylist => IconButton::new(t, key, &PLUS, tr!("New playlist"))
            .build()
            .on_press(|app: &mut App| app.ask_name(Naming::New(Vec::new()))),
        Action::Library => {
            let open =
                matches!(&app.overlay, Some(Overlay::Library(At::Control(at))) if *at == key);
            more(t, key, open, Overlay::Library)
        }
        Action::SaveQueue => {
            let can = crate::sessions::can_save(app);
            let save = IconButton::new(t, key, &PLUS, tr!("Save this queue"))
                .enabled(can)
                .build();
            if can {
                save.on_press(|app: &mut App| app.ask_name(Naming::Session))
            } else {
                save
            }
        }
        Action::ClearStatistics => {
            let some = crate::statistics::any(app);
            let clear = IconButton::new(t, key, &TRASH, tr!("Clear statistics"))
                .enabled(some)
                .build()
                .has_popup(HasPopup::Dialog);
            if some {
                clear.on_press(|app: &mut App| app.ask_first(Asking::statistics()))
            } else {
                clear
            }
        }
        Action::Find(source) => {
            let source = *source;
            let name = tr!("Search {source}", source = app.source_name(source));
            IconButton::new(t, key, &SEARCH, name)
                .build()
                .on_press(move |app: &mut App, tx: &mut Tx| app.search_in(source, tx))
        }
        Action::Source(source) => {
            let source = *source;
            let open = matches!(&app.overlay, Some(Overlay::Source { at: At::Control(at), .. }) if *at == key);
            more(t, key, open, move |at| Overlay::Source { source, at })
        }
        Action::More(id) => {
            let id = id.clone();
            let open = matches!(&app.overlay, Some(Overlay::Group { at: At::Control(at), .. }) if *at == key);
            more(t, key, open, move |at| Overlay::Group {
                id: id.clone(),
                at,
                key: None,
            })
        }
    }
}

/// The button of a menu, which opens under it.
fn more(t: &Theme, key: String, open: bool, menu: impl Fn(At) -> Overlay + 'static) -> El {
    IconButton::new(t, key.clone(), &MORE, tr!("More"))
        .build()
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .on_press(move |app: &mut App| app.overlay = Some(menu(At::Control(key.clone()))))
}

/// The choice of a kind in the library, and where it stands. It is one piece in both panes that
/// may show the library, and goes from the one to the other.
fn library_choice(
    app: &App,
    group: &mut rusty_glass::Group,
    layout: &Layout,
    glass: Glass,
) -> (El, [f32; 2]) {
    let (span, margin) = match layout.list {
        Some(list) => (list, space::L),
        None => (layout.main, layout.class.margin()),
    };
    let in_line = layout.list.is_none() && choice_in_line(app);
    let tabs = tabs(app);
    let room = span.width - 2.0 * margin;
    let each = if in_line {
        metrics::CHOICE
    } else {
        cell(room, tabs.len())
    };
    let names: Vec<_> = tabs.iter().map(|(_, name)| tr(name)).collect();
    let choices = cells(room, each, &names);
    let chosen = tabs.iter().position(|(tab, _)| *tab == app.tab);
    let marks = marks(
        app,
        &glass,
        "library tabs",
        tr!("Library"),
        &choices,
        chosen,
    );
    let marks = marks.on_choose(move |app: &mut App, i, tx: &mut Tx| {
        if let Some((tab, _)) = tabs.get(i) {
            app.tab = *tab;
            app.unfold();
            // Beside a playlist that is open, only the first page shows another kind.
            if *app.nav.page() != Page::Root(Destination::Library) {
                app.go(Destination::Library, tx);
            }
        }
    });
    let piece = group
        .piece("library choice", glass)
        .size(marks_width(&choices), HIGH)
        .pill()
        .shown(layout.list.is_some() || is_library(app))
        .quick()
        .child(marks)
        .el();
    let top = layout.gutter + if in_line { space::S } else { metrics::HEADER };
    (piece, [span.x + margin, top])
}

/// The choice of a kind of thing in a source.
fn source_choice(
    app: &App,
    group: &mut rusty_glass::Group,
    source: Source,
    width: f32,
    glass: Glass,
) -> El {
    let views = sources::views(source);
    let shown = source_shown(app.nav.page());
    let room = width - 2.0 * app.layout.get().class.margin();
    let names: Vec<_> = views.iter().map(|(_, name)| tr(name)).collect();
    let choices = cells(room, cell(room, views.len()), &names);
    let chosen = shown.and_then(|(_, view)| views.iter().position(|(kind, _)| *kind == view));
    let key = format!("source kinds {}", views.len());
    let marks = marks(
        app,
        &glass,
        &key,
        tr!("Show"; "kinds of things"),
        &choices,
        chosen,
    );
    let marks = marks.on_choose(move |app: &mut App, i, _: &mut Tx| {
        if let Some((view, _)) = views.get(i) {
            app.choose_view(*view);
        }
    });
    group
        .piece("source choice", glass)
        .size(marks_width(&choices), HIGH)
        .pill()
        .shown(shown.is_some())
        .quick()
        .child(marks)
        .el()
}

/// The field to search in, and under it the choice of a kind of result.
fn search(app: &App, group: &mut rusty_glass::Group, width: f32, glass: Glass) -> (El, El) {
    let shown = is_search(app);
    let t = player::on_glass(app, &glass);
    let room = width - 2.0 * app.layout.get().class.margin();
    let clear = (!app.search.edit.text.is_empty()).then(|| {
        IconButton::new(&t, "clear search", &CLOSE, tr!("Clear"))
            .build()
            .on_press(|app: &mut App, tx: &mut Tx| {
                put(&mut app.search.edit, "", false);
                app.search.ask();
                tx.focus("search", false);
            })
    });
    let mut field = Field::new(
        &t,
        "search",
        &app.search.edit,
        tr!("Songs, albums, artists"),
    )
    .bare()
    .glyph(&SEARCH)
    .trailing(clear);
    if let Some(count) = app.search.count(&app.now) {
        let some = trn!(count, "1 result", "{count} results");
        field = field.found(count, tr!("No results"), some);
    }
    let field = field.build(|input| {
        input
            .landmark_entry()
            .on_edit(|app: &mut App| &mut app.search.edit)
            .on_submit(|app: &mut App, tx: &mut Tx| {
                app.search.ask();
                app.open_link(tx);
            })
    });
    let field = group
        .piece("search field", glass)
        .size(room.min(metrics::FIELD_MAX), metrics::FIELD)
        .pill()
        .shown(shown)
        .quick()
        .child(field)
        .el();
    let mut filters = app.search.filters_in(room - 2.0 * space::XS);
    let mut choices = filter_cells(room, &filters);
    // The words of another language may be longer than there is room for.
    if marks_width(&choices) > room {
        app.search.leave_one_out(&mut filters);
        choices = filter_cells(room, &filters);
    }
    let chosen = filters
        .iter()
        .position(|(filter, _)| *filter == app.search.filter);
    let marks = marks(
        app,
        &glass,
        "search kinds",
        tr!("Show"; "kinds of things"),
        &choices,
        chosen,
    );
    let marks = marks.on_choose(move |app: &mut App, i, _: &mut Tx| {
        if let Some((filter, _)) = filters.get(i) {
            app.search.filter = *filter;
            app.search.ask();
        }
    });
    let kinds = group
        .piece("search choice", glass)
        .size(marks_width(&choices), HIGH)
        .pill()
        .shown(shown)
        .quick()
        .child(marks)
        .el();
    (el().role("search").child(field), kinds)
}

// ---- A choice on glass ---------------------------------------------------------------------

/// The cells for the kinds to search for.
fn filter_cells(room: f32, filters: &[(SearchFilter, &'static str)]) -> Vec<(&'static str, f32)> {
    let each = cell(room, filters.len());
    let names: Vec<_> = filters.iter().map(|(_, name)| tr(name)).collect();
    if names.iter().all(|name| each >= roomy(name)) {
        return names.into_iter().map(|name| (name, each)).collect();
    }
    // The longest but one has a short name that says as much beside the others.
    let short = |name| {
        if name == "Playlists" {
            tr!("Lists")
        } else {
            tr(name)
        }
    };
    let names: Vec<_> = filters.iter().map(|(_, name)| short(*name)).collect();
    shared(room, &names)
}

/// Under this the longest word in English, "Podcasts", does not fit in the larger style: it is 63.1
/// wide, and 66.2 as bold text.
const NARROW: f32 = 68.0;

/// How long a word is, in letters of the usual width.
fn letters(name: &str) -> f32 {
    let wide = |c| match c {
        'i' | 'l' | 't' => 0.5,
        'm' => 1.5,
        _ => 1.0,
    };
    name.chars().map(wide).sum()
}

/// What a word needs in the larger style.
fn roomy(name: &str) -> f32 {
    /// The width of a usual letter in it, as bold text.
    const LETTER: f32 = 9.0;
    NARROW.max(letters(name) * LETTER)
}

/// Equal cells for these names, or some that go by the words where the longest would not fit even in
/// the smallest style. In English they all do.
fn cells(room: f32, each: f32, names: &[&'static str]) -> Vec<(&'static str, f32)> {
    /// The width of a usual letter in it.
    const LETTER: f32 = 6.8;
    if names.iter().all(|name| letters(name) * LETTER <= each) {
        names.iter().map(|name| (*name, each)).collect()
    } else {
        shared(room, names)
    }
}

/// How wide one of `count` cells is where `room` is left for them and their padding.
#[expect(clippy::cast_precision_loss, reason = "a handful")]
pub(crate) fn cell(room: f32, count: usize) -> f32 {
    ((room - 2.0 * space::XS) / count as f32)
        .floor()
        .min(metrics::CHOICE)
}

/// Cells for these names where equal ones would be too small for the longest: as wide as the word
/// with as much beside each as there is room for, and never too small to hit.
fn shared(room: f32, names: &[&'static str]) -> Vec<(&'static str, f32)> {
    /// The width of a usual letter in the smaller style, and of one with nothing to spare.
    const LETTER: [f32; 2] = [8.0, 7.3];
    let with = |letter: f32, beside: u8| {
        names.iter().map(move |name| {
            let wide = letters(name) * letter + f32::from(beside);
            (*name, wide.max(metrics::TARGET))
        })
    };
    let fits = |letter: f32, beside: u8| {
        let whole: f32 = with(letter, beside).map(|(_, wide)| wide).sum();
        whole <= room - 2.0 * space::XS
    };
    let [usual, least] = LETTER;
    match (0..=32).rev().find(|beside| fits(usual, *beside)) {
        Some(beside) => with(usual, beside).collect(),
        None => with(least, 0).collect(),
    }
}

/// The width of the piece that holds these cells.
pub(crate) fn marks_width(cells: &[(&'static str, f32)]) -> f32 {
    cells.iter().map(|(_, wide)| wide).sum::<f32>() + 2.0 * space::XS
}

/// One of several, marked by a pill that slides over them: Material's connected button group on
/// glass (S `ButtonGroup.kt`). Every label keeps its weight, so nothing changes its width.
pub(crate) fn marks(
    app: &App,
    glass: &Glass,
    key: &str,
    label: &str,
    cells: &[(&'static str, f32)],
    chosen: Option<usize>,
) -> Selection {
    /// Under this it does not fit in the smaller one either, unless its letters stand closer:
    /// "Playlists" is 50.8 wide, and six kinds beside the open rail have 49 each.
    const TIGHT: f32 = 52.0;
    let t = app.theme();
    let (fill, ink) = if t.is_tinted() {
        // On glass in the colour of a cover, what is chosen has the colour of play.
        (t.accent, t.on_accent)
    } else {
        app.glass.env().chosen(glass, state::SELECTED)
    };
    let quiet = rune::Live::new(player::quiet_ink(&app.glass.env(), glass));
    let mut marks = Selection::new(&app.glass, key, chosen, &quiet)
        .label(label)
        .thickness(HIGH - 2.0 * space::XS)
        .target(HIGH)
        .marker(fill, ink);
    let least = cells.iter().map(|(_, wide)| *wide).fold(NARROW, f32::min);
    let style: TextStyle = if least < TIGHT {
        let style = type_scale::LABEL_MEDIUM.tracking(0.0);
        // Where no cell is wider than another there is no room for bold text: "Playlists" would
        // be 51.6 wide.
        if cells.iter().all(|(_, wide)| *wide < TIGHT) {
            style
        } else {
            weighed(style)
        }
    } else if cells.iter().any(|(name, wide)| *wide < roomy(name)) {
        weighed(type_scale::LABEL_MEDIUM)
    } else {
        weighed(type_scale::LABEL_LARGE)
    };
    for (name, wide) in cells {
        let name = *name;
        marks = marks.cell(*wide, name, move |ink| {
            text(name).font(style).live_text_color(ink)
        });
    }
    marks
}
