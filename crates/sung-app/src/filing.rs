//! The folders of the playlists, in the library and in the open rail: what stands in which, how a
//! playlist gets into one, and what else is kept in the rail.
//!
//! In the rail and in the library a folder is a line like that of a playlist, with an arrow that
//! says whether it is open, and what is in it stands further in (M `/components/lists/guidelines`:
//! an expanding list item has an arrow at its end).

use std::sync::Arc;

use rune::{El, PointerPress, Tx, col, icon, row, text};
use sung_assets::{CHEVRON_DOWN, EDIT, FOLDER, FOLDER_OPEN, FOLDER_PLUS, TRASH};
use sung_language::{tr, trn};
use sung_model::{
    Collection, CollectionId, CollectionKind, Command, Edit, Folder, FolderEdit, Library, fold,
};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{Button, Item, Look, Row, dialog, line, ring, scrolls, weighed};

use crate::App;
use crate::app::{At, Naming, Overlay, Tab};
use crate::handing::{Handed, Over, receives, taking};
use crate::nav::{Destination, Page};
use crate::overlays::Act;
use crate::parts::{cover, id_key};
use crate::words;

/// How much further in a playlist stands that is in a folder.
const WITHIN: f32 = space::XL;

/// Playlists and folders in the rail. The rest are a press on Library away.
const RAIL: usize = 12;

/// The word for a playlist that is being dragged.
#[derive(Clone, Debug)]
struct Carried(Arc<str>);

/// A line of the list of playlists.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    /// A folder, and how many playlists are in it.
    Folder(Folder, usize),
    /// A playlist, and the folder it stands in.
    List(Collection, Option<u64>),
}

impl Entry {
    /// What tells it from the others.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Folder(folder, _) => format!("folder {}", folder.id),
            Self::List(group, _) => format!("list {}", id_key(&group.id)),
        }
    }

    /// Its name.
    pub(crate) fn name(&self) -> &Arc<str> {
        match self {
            Self::Folder(folder, _) => &folder.name,
            Self::List(group, _) => &group.title,
        }
    }
}

/// The folders by name, each with what is in it if it is open, and then the playlists in none.
/// Those in `without` are left out.
pub(crate) fn entries(library: &Library, without: &[Collection]) -> Vec<Entry> {
    let left = |list: &&Collection| !without.iter().any(|one| one.id == list.id);
    if library.folders.is_empty() {
        let lists = library.playlists.iter().filter(left);
        return lists.map(|list| Entry::List(list.clone(), None)).collect();
    }
    // Which folder each is in, in the order of the playlists.
    let mut within: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (at, folder) in library.folders.iter().enumerate() {
        within.extend(folder.lists.iter().map(|list| (&**list, at)));
    }
    let mut lists = vec![Vec::new(); library.folders.len()];
    let mut others = Vec::new();
    for list in library.playlists.iter().filter(left) {
        let folder = within.get(&*list.id.id);
        match folder.and_then(|at| lists.get_mut(*at)) {
            Some(folder) => folder.push(list.clone()),
            None => others.push(Entry::List(list.clone(), None)),
        }
    }
    let mut folders: Vec<_> = library.folders.iter().zip(lists).collect();
    folders.sort_by_cached_key(|(folder, _)| (fold(&folder.name), folder.id));
    let mut all = Vec::new();
    for (folder, lists) in folders {
        all.push(Entry::Folder(folder.clone(), lists.len()));
        if folder.open {
            let lists = lists.into_iter();
            all.extend(lists.map(|list| Entry::List(list, Some(folder.id))));
        }
    }
    all.extend(others);
    all
}

/// What stands in the rail under what is kept there.
fn in_rail(library: &Library) -> Vec<Entry> {
    let mut all = entries(library, &library.rail);
    all.truncate(RAIL);
    all
}

/// The covers in an open rail.
pub(crate) fn rail_covers(library: &Library) -> Vec<Collection> {
    let entries = in_rail(library)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::List(list, _) => Some(list),
            Entry::Folder(..) => None,
        });
    library.rail.iter().cloned().chain(entries).collect()
}

/// The folder a playlist is in.
fn folder_of(library: &Library, list: &str) -> Option<u64> {
    let holds = |folder: &&Folder| folder.lists.iter().any(|one| **one == *list);
    library.folders.iter().find(holds).map(|folder| folder.id)
}

fn put(list: &Arc<str>, to: Option<u64>) -> Command {
    Command::Edit(Edit::Folder(FolderEdit::Put(Arc::clone(list), to)))
}

/// Lets a playlist be dragged.
fn carried(row: El, group: &Collection) -> El {
    row.drag_payload(Carried(Arc::clone(&group.id.id)))
        .drag_preview_label(&*group.title)
}

/// Takes a playlist that is dropped here into this folder, or out of the one it is in, and songs
/// into the playlist that this is.
fn takes(row: El, to: Option<u64>, list: Option<CollectionId>) -> El {
    let folder = to.map(Over::Folder);
    let place = list.clone().map(Over::List);
    let target = place.clone();
    row.accepts_payload(move |app: &App, load| {
        if let Some(carried) = load.downcast_ref::<Carried>() {
            return folder_of(&app.now.library, &carried.0) != to;
        }
        let songs = load.downcast_ref::<Handed>();
        songs.is_some_and(|songs| target.as_ref().is_some_and(|to| songs.may_go_to(to)))
    })
    .on_payload_hover(move |app: &mut App, hover, tx: &mut Tx| {
        let is_song = hover.payload().is::<Handed>();
        let over = if is_song { &place } else { &folder };
        let over = over.clone().filter(|_| !hover.left());
        app.hold_over(over, tx);
    })
    .on_payload_drop_as(move |app: &mut App, list: &Carried, _, _: &mut Tx| {
        app.send(put(&list.0, to));
    })
    .on_payload_drop_as(move |app: &mut App, songs: &Handed, _, _: &mut Tx| {
        if let Some(list) = &list {
            app.give(songs, Over::List(list.clone()));
        }
    })
}

/// Takes songs into a playlist, or among the liked ones.
pub(crate) fn takes_songs(row: El, list: &CollectionId) -> El {
    let list = list.clone();
    receives(row, move |_| Over::List(list.clone()))
}

fn glyph(t: &Theme, open: bool, size: f32) -> El {
    let glyph = if open { &FOLDER_OPEN } else { &FOLDER };
    col()
        .size(size, size)
        .center()
        .radius(shape::SMALL)
        .fill(t.surface_container_high)
        .a11y_hidden()
        .child(icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface))
}

fn arrow(t: &Theme, open: bool) -> El {
    icon(CHEVRON_DOWN.at(metrics::GLYPH), metrics::GLYPH)
        .color(t.on_surface_variant)
        .motion(motion::FAST_SPATIAL)
        .rotate(if open { std::f32::consts::PI } else { 0.0 })
}

fn count(lists: usize) -> String {
    if lists == 0 {
        tr!("Empty").to_owned()
    } else {
        trn!(lists, "1 playlist", "{count} playlists")
    }
}

/// What a line of a folder does: open, close, its menu, and taking playlists in.
fn wired(row: El, folder: &Folder) -> El {
    let (id, open) = (folder.id, folder.open);
    let row = row
        .expanded(open)
        .on_press(move |app: &mut App| {
            app.send(Command::Edit(Edit::Folder(FolderEdit::Open(id, !open))));
        })
        .on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            let at = At::Point([at.x, at.y]);
            app.overlay = Some(Overlay::Folder { id, at });
        });
    takes(row, Some(id), None)
}

/// A folder in the library.
pub(crate) fn folder_row(app: &App, folder: &Folder, lists: usize, margin: f32) -> El {
    let t = &app.theme();
    let size = app.tall_row();
    let asks = matches!(&app.overlay, Some(Overlay::Folder { id, .. }) if *id == folder.id);
    let row = Row::new(t, format!("folder {}", folder.id), &*folder.name)
        .detail(count(lists))
        .leading(glyph(t, folder.open, size.cover))
        .ending(arrow(t, folder.open))
        .height(size.high)
        .margin(margin)
        .taking(app.drop_at == Some(Over::Folder(folder.id)))
        .asking(asks);
    wired(row.build(), folder)
}

/// Where a playlist stands: further in if it is in a folder.
pub(crate) fn margin_in(margin: f32, folder: Option<u64>) -> f32 {
    margin + if folder.is_some() { WITHIN } else { 0.0 }
}

/// Makes the row of a playlist one that can be dragged, and that takes others to its folder and
/// songs into the playlist.
pub(crate) fn filed(row: El, group: &Collection, folder: Option<u64>) -> El {
    takes(carried(row, group), folder, Some(group.id.clone()))
}

/// What an open rail lists: what is kept there, and the playlists.
pub(crate) fn rail(app: &App) -> El {
    let t = &app.theme();
    let library = &app.now.library;
    let kept = library.rail.iter().map(|group| {
        let row = rail_group(app, group, None);
        let is_own = library.playlists.iter().any(|list| list.id == group.id);
        if is_own {
            takes_songs(row, &group.id)
        } else {
            row
        }
    });
    let lists = in_rail(library);
    let title = (!lists.is_empty()).then(|| {
        text(tr!("Playlists"))
            .font(weighed(type_scale::LABEL_LARGE))
            .color(t.on_surface_variant)
            .px(space::S)
            .pt(space::L)
            .pb(space::S)
    });
    let lists = lists.iter().map(|entry| match entry {
        Entry::List(group, folder) => filed(rail_group(app, group, *folder), group, *folder),
        Entry::Folder(folder, lists) => {
            let over = app.drop_at == Some(Over::Folder(folder.id));
            let face = rail_row(
                t,
                format!("pinned folder {}", folder.id),
                &folder.name,
                glyph(t, folder.open, metrics::PINNED_COVER),
                false,
            )
            .role("button")
            .label(format!("{}, {}", folder.name, count(*lists)))
            .child(arrow(t, folder.open));
            ring(t, wired(taking(t, face, over), folder))
        }
    });
    let kept = (!library.rail.is_empty()).then(|| {
        col()
            .w_full()
            .pt(space::L)
            .role("group")
            .label(tr!("Kept in the rail"))
            .children(kept)
    });
    col()
        .key("rail lists")
        .transition(motion::through())
        .frame_motion(rune::Anim::INSTANT)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(space::M)
        .scroll(rune::ScrollSpec::default())
        .child(
            col()
                .w_full()
                .focus_group()
                .children(kept)
                .children(title)
                .children(lists),
        )
}

fn rail_group(app: &App, group: &Collection, folder: Option<u64>) -> El {
    let t = &app.theme();
    let (open, menu) = (group.clone(), group.id.clone());
    let here = *app.nav.page() == Page::Collection(group.id.clone());
    let takes = app.drop_at == Some(Over::List(group.id.clone()));
    let key = format!("pinned {}", group.id.id);
    let picture = cover(app, group.art.as_ref(), metrics::PINNED_COVER);
    let title = words::title(group);
    let face = rail_row(t, key, title, picture, here)
        .role("link")
        .label(title)
        .pl(margin_in(space::S, folder))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            if app.nav.at() != Destination::Library {
                app.go(Destination::Library, tx);
            }
            if open.id.kind == CollectionKind::Playlist {
                app.tab = Tab::Playlists;
            }
            app.open_group(&open, tx);
        })
        .on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            let at = At::Point([at.x, at.y]);
            app.overlay = Some(Overlay::Group {
                id: menu.clone(),
                at,
                key: None,
            });
        });
    ring(t, taking(t, face, takes))
}

fn rail_row(t: &Theme, key: String, name: &str, picture: El, filled: bool) -> El {
    let (rest, ink) = if filled {
        (t.secondary_container, t.on_secondary_container)
    } else {
        (rune::Color::TRANSPARENT, t.on_surface)
    };
    row()
        .key(key)
        .w_full()
        .h(metrics::PINNED)
        .px(space::S)
        .gap(space::M)
        .center_y()
        .radius(shape::MEDIUM)
        .focusable(true)
        .motion(motion::FAST_EFFECTS)
        .fill(rest)
        .hover_fill(state::hover(ink))
        .press_fill(state::press(ink))
        .child(picture)
        .child(
            line(name, type_scale::BODY_MEDIUM, ink)
                .grow(1.0)
                .min_w(0.0),
        )
}

/// The lines about folders and the rail in the menu of a group.
pub(crate) fn lines(app: &App, group: &Collection) -> Vec<(Item, Act)> {
    let library = &app.now.library;
    let kept = library.rail.iter().any(|one| one.id == group.id);
    let words = if kept {
        tr!("Take out of the rail")
    } else {
        tr!("Keep in the rail")
    };
    let glyph = if kept {
        &sung_assets::PIN
    } else {
        &sung_assets::PIN_OUTLINE
    };
    let rail = Item::new("menu rail", glyph, words);
    let keep = Command::Edit(Edit::Rail(group.clone(), !kept));
    let mut lines = vec![(rail, Act::Send(keep))];
    if library.playlists.iter().any(|list| list.id == group.id) {
        let to = Item::new("menu folder", &FOLDER, tr!("Move to folder"));
        lines.push((to, Act::Filing(group.id.clone())));
    }
    lines
}

/// The line that makes a folder.
pub(crate) fn new_line() -> (Item, Act) {
    let line = Item::new("menu new folder", &FOLDER_PLUS, tr!("New folder"));
    (line, Act::Name(Naming::Folder(None)))
}

/// What can be done with a folder.
pub(crate) fn folder_lines(id: u64) -> Vec<(Item, Act)> {
    let rename = Item::new("menu rename folder", &EDIT, tr!("Rename"));
    let delete = Item::new("menu delete folder", &TRASH, tr!("Delete folder"));
    let gone = Command::Edit(Edit::Folder(FolderEdit::Delete(id)));
    vec![
        (rename, Act::Name(Naming::RenameFolder(id))),
        (delete.apart(), Act::Send(gone)),
    ]
}

/// Which folder a playlist goes to: a new one, one there is, or none.
pub(crate) fn pick(app: &App, id: &CollectionId) -> El {
    let t = &app.theme();
    let library = &app.now.library;
    let now = folder_of(library, &id.id);
    let list = Arc::clone(&id.id);
    let new = Row::new(t, "file new", tr!("New folder"))
        .dense()
        .leading(
            col()
                .size(metrics::ROW_DENSE_COVER, metrics::ROW_DENSE_COVER)
                .center()
                .child(icon(FOLDER_PLUS.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface)),
        )
        .build()
        .autofocus()
        .on_press(move |app: &mut App| app.ask_name(Naming::Folder(Some(Arc::clone(&list)))));
    let one = |key: String, name: &str, to: Option<u64>| {
        let list = Arc::clone(&id.id);
        Row::new(t, key, name)
            .dense()
            .leading(glyph(t, to.is_none(), metrics::ROW_DENSE_COVER))
            .chosen(to.is_some() && to == now)
            .build()
            .on_press(move |app: &mut App| {
                app.overlay = None;
                app.send(put(&list, to));
            })
    };
    let mut folders: Vec<&Folder> = library.folders.iter().collect();
    folders.sort_by_cached_key(|folder| (fold(&folder.name), folder.id));
    let folders = folders.into_iter().map(|folder| {
        let key = format!("file {}", folder.id);
        one(key, &folder.name, Some(folder.id))
    });
    let none = now.map(|_| one("file none".to_owned(), tr!("No folder"), None));
    let most = (app.layout.get().height * 0.5).round();
    let list = col().mx(-space::XL).self_stretch().max_h(most).child(
        col()
            .w_full()
            .role("list")
            .label(tr!("Folders"))
            .focus_group()
            .child(new)
            .children(none)
            .children(folders),
    );
    let close = |app: &mut App| app.overlay = None;
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(close);
    dialog(
        t,
        "dialog",
        tr!("Move to folder"),
        scrolls(list),
        vec![cancel],
    )
    .modal(true, close)
}
