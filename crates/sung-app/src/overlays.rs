//! What stands over the window: menus, dialogs, and the message at the bottom.

use std::sync::Arc;

use rune::{Cx, El, TextEdit, Tx, col};
use sung_assets::{
    CHECK, DISC, EDIT, EXPAND, FOLDER, Glyph, HEART, HEART_OUTLINE, HISTORY, PIN, PIN_OUTLINE,
    PLAY, PLAY_NEXT, PLUS, QUEUE, RADIO, REMOVE, SETTINGS, SHUFFLE, SPEAKER, TRASH, TUNE, VOLUME,
};
use sung_language::{mark, tr};
use sung_model::{
    Art, Collection, CollectionId, CollectionKind, Command, Edit, FolderEdit, Loadable, PageBody,
    PageRequest, Setting, Shape, Source, Track,
};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Field, Item, Look, Row, dialog, line, scrolls};

use crate::App;
use crate::actions;
use crate::animated;
use crate::app::{At, Face, Naming, Overlay, Side, Tab};
use crate::arranging::{self, By};
use crate::asking::{self, Asking};
use crate::connect::{self, Kind};
use crate::covering;
use crate::details::details;
use crate::files::{self, Purpose};
use crate::filing;
use crate::finds::Asks;
use crate::folders;
use crate::menus::{self, Lines, Title};
use crate::nav::{Destination, Page};
use crate::parts::{cover, id_key};
use crate::picking;
use crate::player::glyph;
use crate::rules;
use crate::search::put;
use crate::sessions;
use crate::shelving;
use crate::sizing;
use crate::songs::List;
use crate::sounds;
use crate::sources;
use crate::tending::{self, Tidying};
use crate::tuning::{self, Tune};
use crate::verses;
use crate::viewer;
use crate::words;

/// The parts of the menu of the song that is on that open by themselves. With all their lines in
/// it the menu would be longer than most windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// How it sounds.
    Sound,
    /// What is seen of it.
    View,
}

/// What a line of a menu does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    Send(Command),
    Open(Page),
    Go(Destination),
    /// Opens a group where it stands. The key is that of its tile, card or row, if it has one.
    Inside(Box<Collection>, Option<String>),
    Pick(Vec<Arc<Track>>),
    /// Asks which folder a playlist goes to.
    Filing(CollectionId),
    Rename(CollectionId),
    Copy(String),
    /// Marks the words up to a line, or none.
    Mark(Option<usize>),
    Others(Arc<Track>),
    Rules(Option<CollectionId>),
    Tidy(CollectionId),
    Versions(CollectionId),
    Picture(CollectionId),
    Tune(Tune),
    Sleep,
    /// Asks when the music is to stop.
    Rest,
    Part(Part, Arc<Track>),
    Show(Side),
    Full(Face),
    Keys,
    /// Shows the setting with this name.
    Setting(&'static str),
    Sort(List, By),
    /// Show a column or take it away. None gives the list those it has by itself.
    Column(List, Option<sung_model::Column>),
    /// Draws everything a step larger, or smaller.
    Resize(bool),
    Mini,
    Ring,
    /// Opens the choice of how the now playing page is set up.
    Stages,
    /// Has the page fill the screen, or gives the screen back.
    Fill,
    /// Chooses how it is set up.
    Stage(sung_model::Scene),
    /// What lies behind it.
    Backdrop(sung_model::Backdrop),
    /// What falls in the window.
    Weather(sung_model::Season),
    /// The shape of the mini player.
    Shape(sung_model::MiniShape),
    Film(Arc<Track>),
    Verses(Arc<Track>),
    FindLine,
    Rate(Arc<Track>),
    Connect(Kind),
    Source(Source),
    Folders,
    Name(Naming),
    Session(u64),
    Ask(Asking),
    Details(Arc<Track>),
    Cover(Art, String),
    File(Purpose),
}

/// What is open over the window, or on its way back.
pub(crate) fn overlay(app: &App, cx: &Cx<App>) -> Vec<El> {
    let unfold = At::Control("unfold".to_owned());
    let dialog = match app.overlay.as_ref() {
        None => None,
        Some(Overlay::Song {
            track,
            from,
            row,
            at,
        }) => {
            let from = from.as_ref().map(|(list, i)| (list, *i));
            let lines = Lines {
                title: Title::about(track.art.as_ref(), &track.title, track.artist_line()),
                lines: song_lines(app, track, from, *row),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Group { id, at, key }) => {
            let found = group(app, id);
            let lines = Lines {
                title: Title::about(
                    found.art.as_ref(),
                    words::title(&found),
                    words::detail(&found).into_owned(),
                ),
                lines: group_lines(app, &found, key.as_deref()),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Folder { id, at }) => {
            let folder = app.now.library.folders.iter().find(|one| one.id == *id);
            let lines = Lines {
                title: Title::named(folder.map_or("", |folder| &folder.name)),
                lines: filing::folder_lines(*id),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Size(at)) => {
            let lines = Lines {
                title: Title::named(tr!("Interface size")),
                lines: sizing::lines(app),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Outputs(at)) => {
            let mut lines = output_lines(app);
            lines.push(sounds::way(tr!("Tone for this output")));
            let lines = Lines {
                title: Title::named(tr!("Output")),
                lines,
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Sleep(at)) => {
            let lines = tuning::sleep_lines(app).into_iter();
            let lines = Lines {
                title: Title::named(tr!("Sleep timer")),
                lines: lines
                    .map(|(item, command)| (item, Act::Send(command)))
                    .chain([tuning::other_time()])
                    .collect(),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Part { part, track, at }) => {
            let (title, lines) = match part {
                Part::Sound => (tr!("Sound"), sound_lines(app, track)),
                Part::View => (tr!("View"), view_lines(app, track)),
            };
            let lines = Lines {
                title: Title::named(title),
                lines,
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Film { track, at }) => {
            let lines = Lines {
                title: Title::named(tr!("Moving cover")),
                lines: animated::lines(app, track),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Verses { track, at }) => {
            let lines = Lines {
                title: Title::named(tr!("Lyrics")),
                lines: verses::lines(app, track),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Places) => {
            let lines = Destination::ALL.map(|to| {
                let here = to == app.nav.at();
                let key = format!("place {}", to.name());
                let mut item = Item::new(key, glyph(to, here), tr(to.name()));
                item.checked = here;
                (item, Act::Go(to))
            });
            let lines = Lines {
                title: Title::None,
                lines: lines.to_vec(),
            };
            return menus::draw(app, cx, Some((&unfold, lines))).unwrap_or_default();
        }
        Some(Overlay::Finds(asks)) => return crate::finds::asks(app, cx, asks),
        Some(Overlay::Queue(at)) => {
            let lines = Lines {
                title: Title::named(tr!("Queue")),
                lines: queue_menu(app),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Sort(list, at)) => {
            let lines = Lines {
                title: Title::named(tr!("Sort")),
                lines: arranging::lines(app, list),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Columns(list, at)) => {
            let lines = Lines {
                title: Title::named(tr!("Columns")),
                lines: crate::columns::choice(app, list),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Library(at)) => {
            let lines = Lines {
                title: Title::named(tr!("Library")),
                lines: library_lines(app),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Session { id, at }) => {
            let name = app.session(*id).map_or("", |session| &*session.name);
            let lines = Lines {
                title: Title::named(name),
                lines: sessions::lines(app, *id),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Source { source, at }) => {
            let lines = Lines {
                title: Title::named(&app.source_name(*source)),
                lines: sources::menu(app, *source),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Rate { track, at }) => {
            let lines = Lines {
                title: Title::named(tr!("Rating")),
                lines: sources::stars(app, track),
            };
            return menus::draw(app, cx, Some((at, lines))).unwrap_or_default();
        }
        Some(Overlay::Connect(form)) => Some(connect::dialog_of(app, form)),
        Some(Overlay::Colour(picking)) => Some(picking::dialog_of(app, picking)),
        Some(Overlay::Folders) => Some(folders::dialog_of(app)),
        Some(Overlay::Details(track)) => Some(details(app, track)),
        Some(Overlay::Cover { art, title }) => Some(viewer::view(app, cx, art, title)),
        Some(Overlay::Asking(asking)) => Some(asking::ask(app, asking)),
        Some(Overlay::Resting(edit)) => Some(crate::resting::draw(app, edit)),
        Some(Overlay::Earlier) => Some(crate::earlier::draw(app)),
        Some(Overlay::Proxy(edit)) => Some(crate::proxy::draw(app, edit)),
        Some(Overlay::Fonts(edit)) => Some(crate::lettering::dialog_of(app, edit)),
        Some(Overlay::Unwanted) => Some(crate::taste::dialog_of(app)),
        Some(Overlay::Closing) => Some(crate::keeping::ask(app)),
        Some(Overlay::Told(title, words)) => Some(asking::told(app, title, words)),
        Some(Overlay::Tune(tune)) => Some(tuning::dial(app, tune)),
        Some(Overlay::Pick(tracks)) => Some(pick(app, tracks)),
        Some(Overlay::File(id)) => Some(filing::pick(app, id)),
        Some(Overlay::Name { what, edit }) => Some(name(app, what, edit)),
        Some(Overlay::Actions(acting)) => Some(actions::draw(app, acting)),
        Some(Overlay::FindLine(edit)) => Some(verses::find(app, edit)),
        Some(Overlay::Shelving(shelving)) => Some(shelving::dialog_of(app, shelving)),
        Some(Overlay::Tidy(tidying)) => Some(tending::tidy(app, tidying)),
        Some(Overlay::Versions(id)) => Some(tending::versions(app, id)),
        Some(Overlay::Crop(cropping)) => Some(covering::dialog_of(app, cropping)),
        Some(Overlay::Rules(form)) => Some(rules::dialog_of(app, form)),
        Some(Overlay::Keys(page)) => Some(crate::rebinding::draw(app, page)),
    };
    let leaving = menus::draw(app, cx, None).unwrap_or_default();
    let leaving = leaving.into_iter().chain(viewer::going_back(app, cx));
    leaving.chain(dialog).collect()
}

/// What a sheet is about: a cover and two lines. And its height.
fn item(key: &str, glyph: &'static Glyph, label: &str, act: Act) -> (Item, Act) {
    (Item::new(format!("menu {key}"), glyph, label), act)
}

fn page_of(kind: CollectionKind, id: &Arc<str>) -> Act {
    Act::Open(Page::Collection(CollectionId {
        kind,
        id: Arc::clone(id),
    }))
}

fn song_lines(
    app: &App,
    track: &Arc<Track>,
    from: Option<(&List, usize)>,
    queue_row: Option<u64>,
) -> Vec<(Item, Act)> {
    let playable = app.unplayable(track).is_none();
    let playing = app.now.player.track.as_ref();
    let on = playing.is_some_and(|playing| playing.id == track.id);
    let one = || vec![Arc::clone(track)];
    let mut lines = vec![
        item(
            "play next",
            &PLAY_NEXT,
            tr!("Play next"),
            Act::Send(Command::PlayNext(one())),
        ),
        item(
            "queue",
            &QUEUE,
            tr!("Add to queue"),
            Act::Send(Command::Enqueue(one())),
        ),
        item(
            "radio",
            &RADIO,
            tr!("Play similar"),
            Act::Send(Command::PlayRadio(Arc::clone(track))),
        ),
    ];
    // A press on the row puts its list in place of the queue, and this does not. In the queue
    // itself a press is the same. The song that is on is playing now.
    if queue_row.is_none() && !on && !app.now.queue.items.is_empty() {
        let act = Act::Send(Command::PlayNow(Arc::clone(track)));
        lines.insert(0, item("play now", &PLAY, tr!("Play now"), act));
    }
    for (item, _) in &mut lines {
        item.enabled = playable;
    }
    let liked = app.now.likes(&track.id);
    let like = Act::Send(Command::Edit(Edit::Like(Arc::clone(track), !liked)));
    let (heart, label) = if liked {
        (&HEART, tr!("Remove from liked"))
    } else {
        (&HEART_OUTLINE, tr!("Like"))
    };
    let (first, act) = item("like", heart, label, like);
    lines.push((first.apart(), act));
    lines.push(item("add", &PLUS, tr!("Add to playlist"), Act::Pick(one())));
    if let Some(key) = queue_row {
        let act = Act::Send(Command::RemoveItem(key));
        lines.push(item("remove", &REMOVE, tr!("Remove from queue"), act));
    }
    if let Some((list, index)) = from
        && let Some(id) = app.editable(list)
    {
        let act = Act::Send(Command::Edit(Edit::RemoveFromPlaylist {
            id,
            index,
            track: track.id.clone(),
        }));
        lines.push(item("remove", &REMOVE, tr!("Remove from playlist"), act));
    }
    let album = track.album.as_ref().and_then(|album| album.id.as_ref());
    let artist = track.artists.first().and_then(|artist| artist.id.as_ref());
    let places = [
        album.map(|id| {
            item(
                "album",
                &DISC,
                tr!("Go to album"),
                page_of(CollectionKind::Album, id),
            )
        }),
        artist.map(|id| {
            (
                Item::new("menu artist", &sung_assets::PERSON, tr!("Go to artist")),
                page_of(CollectionKind::Artist, id),
            )
        }),
    ];
    for (i, (line, act)) in places.into_iter().flatten().enumerate() {
        lines.push((if i == 0 { line.apart() } else { line }, act));
    }
    lines.extend(track.link().map(copy_line));
    lines.push((
        Item::new("menu details", &sung_assets::INFO, tr!("Details")),
        Act::Details(Arc::clone(track)),
    ));
    if !on {
        lines.extend(cover_line(track.art.as_ref(), &track.title));
    }
    lines.extend(crate::taste::song_lines(app, track, on));
    lines.extend(sources::song_lines(app, track));
    if on {
        let part = |key: &str, glyph, label: &str, part| {
            let (line, act) = item(key, glyph, label, Act::Part(part, Arc::clone(track)));
            (line.leads(), act)
        };
        let tuning::Lines { speed, sleep, .. } = tuning::lines(app, track);
        let (mut sound, act) = part("sound", &VOLUME, tr!("Sound"), Part::Sound);
        sound.enabled = speed.enabled;
        // What makes everything sound odd is told without another press.
        sound.now = speed.now.filter(|_| app.now.settings.speed != 100);
        lines.push((sound.apart(), act));
        lines.push(verses::line(track));
        lines.push(part("view", &EXPAND, tr!("View"), Part::View));
        lines.push((sleep.leads(), Act::Sleep));
    }
    lines
}

/// How the song that is on sounds.
fn sound_lines(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let tuning::Lines { speed, trim, .. } = tuning::lines(app, track);
    vec![
        (speed, Act::Tune(Tune::Speed)),
        (trim, Act::Tune(Tune::Trim(Arc::clone(track)))),
        sounds::way(tr!("Tone and more")),
    ]
}

/// What there is to see of the song that is on.
fn view_lines(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let mut lines = Vec::new();
    if app.full.is_some() {
        let ring = Item::new("menu visualiser", &sung_assets::BARS, tr!("Visualiser"));
        let ring = ring.now(if app.is_ringed() {
            tr!("On")
        } else {
            tr!("Off")
        });
        lines.push((ring, Act::Ring));
        lines.extend(crate::stage::line(app));
    }
    lines.extend(animated::line(app, track));
    lines.extend(cover_line(track.art.as_ref(), &track.title));
    lines.push((
        Item::new("menu mini", &sung_assets::MINI, tr!("Mini player")),
        Act::Mini,
    ));
    lines
}

/// Looks at a cover by itself, if there is one.
fn cover_line(art: Option<&Art>, title: &str) -> Option<(Item, Act)> {
    let act = Act::Cover(art?.clone(), title.to_owned());
    Some((
        Item::new("menu cover", &sung_assets::PICTURE, tr!("Show cover")),
        act,
    ))
}

/// A group from wherever it is known: its page, the library or a shelf that shows it.
pub(crate) fn group(app: &App, id: &CollectionId) -> Collection {
    let library = &app.now.library;
    let listed = [
        &library.playlists,
        &library.albums,
        &library.artists,
        &library.recent,
        &library.pins,
        &library.mixes,
    ];
    let listed = listed.into_iter().flat_map(|groups| groups.iter());
    if let Some(found) = listed.into_iter().find(|group| group.id == *id) {
        return found.clone();
    }
    let from_page = app.now.pages.values().find_map(|page| {
        let Loadable::Ready(body) = &**page else {
            return None;
        };
        let on = |shelves: &[sung_model::Shelf]| {
            let mut groups = shelves.iter().flat_map(|shelf| shelf.items.iter());
            groups.find(|group| group.id == *id).cloned()
        };
        match body {
            PageBody::Home(shelves) => on(shelves),
            PageBody::Search(found) => found
                .top
                .iter()
                .chain(found.albums.iter())
                .chain(found.artists.iter())
                .chain(found.playlists.iter())
                .find(|group| group.id == *id)
                .cloned(),
            PageBody::Album(album) => {
                let mut all = std::iter::once(&album.summary).chain(&*album.extra.versions);
                all.find(|group| group.id == *id).cloned()
            }
            PageBody::Playlist(list) => (list.summary.id == *id).then(|| list.summary.clone()),
            PageBody::Artist(artist) if artist.summary.id == *id => Some(artist.summary.clone()),
            PageBody::Artist(artist) => on(&artist.shelves),
            PageBody::Explored(page) => {
                let mut groups = page.groups().flatten();
                groups.find(|group| group.id == *id).cloned()
            }
        }
    });
    from_page.unwrap_or_else(|| Collection {
        id: id.clone(),
        title: if id.kind == CollectionKind::Liked {
            mark!("Liked songs").into()
        } else {
            words::kind_name(id.kind).into()
        },
        detail: "".into(),
        art: None,
    })
}

/// Puts an address for somebody else on the clipboard.
fn copy_line(link: String) -> (Item, Act) {
    (
        Item::new("menu link", &sung_assets::LINK, tr!("Copy link")),
        Act::Copy(link),
    )
}

fn group_lines(app: &App, found: &Collection, key: Option<&str>) -> Vec<(Item, Act)> {
    let (id, title) = (&found.id, &found.title);
    let play = |shuffle| {
        Act::Send(Command::PlayCollection {
            id: id.clone(),
            shuffle,
        })
    };
    let mut lines = vec![
        item("play", &PLAY, tr!("Play"), play(false)),
        item("shuffle", &SHUFFLE, tr!("Shuffle"), play(true)),
    ];
    lines.extend(key.and_then(|key| crate::inside::line_of(found, key)));
    lines.extend(crate::following::line(app, found));
    // Its songs are only known once its page has been open.
    let tracks = List::Page(PageRequest::Collection(id.clone())).tracks(app);
    let tracks = if id.kind == CollectionKind::Liked {
        List::Liked.tracks(app)
    } else {
        tracks
    };
    let complete = if id.kind == CollectionKind::OnlinePlaylist {
        let request = PageRequest::Collection(id.clone());
        matches!(
            app.now.page(&request),
            Some(Loadable::Ready(PageBody::Playlist(playlist)))
                if playlist.more == sung_model::More::End
        )
    } else {
        true
    };
    if complete && !tracks.is_empty() && id.kind != CollectionKind::Artist {
        let all = tracks.to_vec();
        let queue = Act::Send(Command::Enqueue(all.clone()));
        lines.push(item("queue", &QUEUE, tr!("Add to queue"), queue));
        lines.push(item("add", &PLUS, tr!("Add to playlist"), Act::Pick(all)));
    }
    let pinned = app.now.library.pinned(id);
    if id.kind != CollectionKind::Liked {
        let act = Act::Send(Command::Edit(Edit::Pin(found.clone(), !pinned)));
        let (line, act) = if pinned {
            item("pin", &PIN, tr!("Unpin from Home"), act)
        } else {
            item("pin", &PIN_OUTLINE, tr!("Pin to Home"), act)
        };
        lines.push((line.apart(), act));
        lines.extend(filing::lines(app, found));
        lines.extend(crate::taste::artist_line(app, found));
    }
    if let Some((line, act)) = cover_line(found.art.as_ref(), title) {
        lines.push((line.apart(), act));
    }
    lines.extend(crate::about::line(app, id));
    lines.extend(id.link().map(copy_line));
    if sources::is_theirs(app, id) {
        let (rename, act) = item("rename", &SETTINGS, tr!("Rename"), Act::Rename(id.clone()));
        lines.push((rename.apart(), act));
        let delete = Act::Ask(Asking::delete_there(found));
        lines.push(item(
            "delete",
            &TRASH,
            &tr!("Delete {title}", title),
            delete,
        ));
    }
    if id.kind == CollectionKind::Playlist && !id.is_mix() {
        let (rename, act) = item("rename", &EDIT, tr!("Rename"), Act::Rename(id.clone()));
        lines.push((rename.apart(), act));
        if id.is_smart() {
            lines.push(item(
                "rules",
                &TUNE,
                tr!("Edit rules"),
                Act::Rules(Some(id.clone())),
            ));
        } else {
            lines.extend(own_lines(found, &tracks));
        }
        let file = Purpose::ExportPlaylist(id.clone(), title.to_string());
        lines.push(item("export", &FOLDER, tr!("Export"), Act::File(file)));
        let delete = Act::Send(Command::Edit(Edit::DeletePlaylist(id.clone())));
        lines.push(item(
            "delete",
            &TRASH,
            &tr!("Delete {title}", title),
            delete,
        ));
    }
    lines
}

/// What only a playlist has that is put together by hand.
fn own_lines(found: &Collection, tracks: &[Arc<Track>]) -> Vec<(Item, Act)> {
    /// The songs whose covers make the picture a playlist has by itself.
    const FIRST: usize = 64;
    let id = &found.id;
    let mut lines = vec![item(
        "picture",
        &sung_assets::PICTURE,
        tr!("Change cover"),
        Act::Picture(id.clone()),
    )];
    let covers = tracks.iter().take(FIRST);
    let by_itself = Art::of_list(covers.filter_map(|track| track.art.as_ref()));
    // Whose its picture is can only be told once its songs are known.
    if !tracks.is_empty() && found.art.is_some() && found.art != by_itself {
        let act = Act::Send(Command::Edit(Edit::RemoveCover(id.clone())));
        lines.push(item(
            "no picture",
            &sung_assets::NO_PICTURE,
            tr!("Remove cover"),
            act,
        ));
    }
    lines.push(item(
        "tidy",
        &sung_assets::BRUSH,
        tr!("Clean up"),
        Act::Tidy(id.clone()),
    ));
    lines.push(item(
        "versions",
        &HISTORY,
        tr!("Earlier versions"),
        Act::Versions(id.clone()),
    ));
    lines
}

/// What can be done with the queue.
fn queue_menu(app: &App) -> Vec<(Item, Act)> {
    let queue = &app.now.queue;
    let more = queue.items.len() > queue.current.map_or(0, |at| at + 1);
    let (clear, act) = item(
        "clear",
        &TRASH,
        tr!("Clear what is next"),
        Act::Send(Command::ClearUpcoming),
    );
    let songs = queue.items.iter().map(|item| Arc::clone(&item.track));
    let (list, name) = item(
        "queue playlist",
        &PLUS,
        tr!("Save as playlist"),
        Act::Name(Naming::New(songs.collect())),
    );
    let upcoming = queue.items.len() - queue.current.map_or(0, |at| at + 1).min(queue.items.len());
    let (spread, apart) = item(
        "spread",
        &SHUFFLE,
        tr!("Spread artists"),
        Act::Send(Command::Spread),
    );
    let mut lines = sessions::queue_lines(app);
    lines.push((list.enabled(!queue.items.is_empty()), name));
    lines.push((spread.apart().enabled(upcoming > 2), apart));
    lines.push((clear.enabled(more), act));
    lines
}

/// What there is in the library beside its lists.
pub(crate) fn library_lines(app: &App) -> Vec<(Item, Act)> {
    let mut lines = vec![
        item(
            "new",
            &PLUS,
            tr!("New playlist"),
            Act::Name(Naming::New(Vec::new())),
        ),
        item("smart", &TUNE, tr!("New smart playlist"), Act::Rules(None)),
        filing::new_line(),
        item(
            "statistics",
            &sung_assets::CHART,
            tr!("Statistics"),
            Act::Open(Page::Statistics),
        ),
        sessions::saved_line(),
        item(
            "import playlist",
            &FOLDER,
            tr!("Import playlist"),
            Act::File(Purpose::ImportPlaylist),
        ),
    ];
    let places = app.sources().into_iter().enumerate().map(|(i, source)| {
        let line = Item::new(
            format!("menu {source:?}"),
            sources::glyph(source),
            app.source_name(source),
        );
        let line = if i == 0 { line.apart() } else { line };
        (line, Act::Source(source))
    });
    lines.extend(places);
    lines.push(crate::following::lead());
    let page = match app.tab {
        Tab::Albums => "albums",
        Tab::Artists => "artists",
        Tab::Genres => sources::GENRES_LAYOUT,
        Tab::Playlists | Tab::Songs => return lines,
    };
    let (line, act) = app.layout_line(page);
    lines.push((line.apart(), act));
    lines
}

pub(crate) fn output_lines(app: &App) -> Vec<(Item, Act)> {
    let chosen = &app.now.settings.output;
    let line = |key: String, name: &str, to: Option<Arc<str>>| {
        let on = to == *chosen;
        let mut item = Item::new(key, if on { &CHECK } else { &SPEAKER }, name);
        item.checked = on;
        (item, Act::Send(Command::Set(Setting::Output(to))))
    };
    std::iter::once(line(
        "output system".to_owned(),
        tr!("System default"),
        None,
    ))
    .chain(app.now.player.devices.iter().map(|device| {
        let id = Some(Arc::clone(&device.id));
        line(format!("output {}", device.id), &device.name, id)
    }))
    .collect()
}

/// Which playlist to add to: a new one, or one of the library's.
fn pick(app: &App, tracks: &[Arc<Track>]) -> El {
    let t = &app.theme();
    let new = |key: &str, title: &str, what: Naming| {
        Row::new(t, key, title)
            .dense()
            .leading(
                col()
                    .size(metrics::ROW_DENSE_COVER, metrics::ROW_DENSE_COVER)
                    .center()
                    .child(rune::icon(PLUS.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface)),
            )
            .build()
            .on_press(move |app: &mut App| app.ask_name(what.clone()))
    };
    let first = new(
        "pick new",
        tr!("New playlist"),
        Naming::New(tracks.to_vec()),
    )
    .autofocus();
    // Both lines that make one are at the top. Under a long list nobody would find the second.
    let server = &app.now.sources.server;
    let there = sources::takes(app, tracks).then(|| app.source_name(server.source));
    let first_there = there.as_deref().map(|name| {
        let what = Naming::NewThere(tracks.to_vec());
        new("pick new there", &tr!("New on {name}", name), what)
    });
    let one = |playlist: &Collection, on: Option<&str>| {
        let id = playlist.id.clone();
        let tracks = tracks.to_vec();
        let row = Row::new(
            t,
            format!("pick {}", id_key(&playlist.id)),
            &*playlist.title,
        )
        .dense()
        .leading(cover(app, playlist.art.as_ref(), metrics::ROW_DENSE_COVER));
        let row = match on {
            Some(name) => {
                let words = line(name, type_scale::BODY_SMALL, t.on_surface_variant);
                let row = row.ending(words).build();
                row.label(tr!("{title}, on {name}", title = playlist.title, name))
            }
            None => row.build(),
        };
        row.on_press(move |app: &mut App| {
            app.overlay = None;
            app.send(Command::Edit(Edit::AddToPlaylist {
                id: id.clone(),
                tracks: tracks.clone(),
            }));
        })
    };
    let here = app.now.library.playlists.iter().map(|list| one(list, None));
    let theirs = there.as_deref().map(|name| {
        let lists = server.playlists.iter();
        lists.map(move |list| one(list, Some(name)))
    });
    let most = (app.layout.get().height * 0.5).round();
    let list = col()
        .w_full()
        .mx(-space::XL)
        .self_stretch()
        .max_h(most)
        .child(
            col()
                .w_full()
                .role("list")
                .label(tr!("Playlists"))
                .focus_group()
                .child(first)
                .children(first_there)
                .children(here)
                .children(theirs.into_iter().flatten()),
        );
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(
        t,
        "dialog",
        tr!("Add to playlist"),
        scrolls(list),
        vec![cancel],
    )
    .modal(true, |app: &mut App| app.overlay = None)
}

/// A field for a playlist's name.
fn name(app: &App, what: &Naming, edit: &TextEdit) -> El {
    let t = &app.theme();
    let (title, done) = match what {
        Naming::New(_) | Naming::NewThere(_) => (tr!("New playlist"), tr!("Create")),
        Naming::Rename(_) => (tr!("Rename playlist"), tr!("Rename")),
        Naming::Session => (tr!("Save queue"), tr!("Save")),
        Naming::RenameSession(_) => (tr!("Rename saved queue"), tr!("Rename")),
        Naming::Tone(_) => (tr!("Save curve"), tr!("Save")),
        Naming::RenameTone(_) => (tr!("Rename curve"), tr!("Rename")),
        Naming::Folder(_) => (tr!("New folder"), tr!("Create")),
        Naming::RenameFolder(_) => (tr!("Rename folder"), tr!("Rename")),
    };
    let field = Field::new(t, "name", edit, tr!("Name")).build(|input| {
        input
            .autofocus()
            .max_len(rules::TITLE)
            .on_edit_opt(|app: &mut App| match &mut app.overlay {
                Some(Overlay::Name { edit, .. }) => Some(&mut **edit),
                _ => None,
            })
            .on_submit(|app: &mut App, _: &mut Tx| app.name_given())
    });
    let ready = !edit.text.trim().is_empty() && sounds::may_be_named(app, what, &edit.text);
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    let save = Button::new(t, "save", done, Look::Filled)
        .enabled(ready)
        .build();
    let save = if ready {
        save.on_press(App::name_given)
    } else {
        save
    };
    dialog(t, "dialog", title, field, vec![cancel, save])
        .modal(true, |app: &mut App| app.overlay = None)
}

impl App {
    /// Does what a line of a menu says, and closes it.
    pub(crate) fn act(&mut self, act: Act, tx: &mut Tx) {
        let from = self.overlay.take();
        let outer = from.as_ref().and_then(Overlay::again);
        let line = tx.focused().map(str::to_owned);
        match act {
            Act::Send(command) => self.send(command),
            Act::Open(page) => {
                let at = self.nav.number();
                self.open(page, tx);
                if let Some(before) = from.and_then(Overlay::before)
                    && self.nav.number() != at
                {
                    self.nav.came_from(before);
                }
            }
            Act::Go(to) => self.go(to, tx),
            Act::Inside(group, key) => self.look_inside(&group, key.as_deref(), tx),
            Act::Filing(id) => self.overlay = Some(Overlay::File(id)),
            Act::Pick(tracks) => self.overlay = Some(Overlay::Pick(tracks)),
            Act::Sort(list, by) => self.sort(&list, by, tx),
            Act::Column(list, column) => {
                match column {
                    Some(column) => self.turn_column(&list, column),
                    None => self.usual_columns(&list),
                }
                self.overlay = from;
            }
            Act::Copy(text) => tx.copy(text),
            Act::Mark(line) => self.mark(line),
            Act::Others(track) => {
                self.overlay = Some(Overlay::Finds(Asks::Others { track, shown: 0 }));
            }
            Act::Rename(id) => self.ask_name(Naming::Rename(id)),
            Act::Rules(id) => self.ask_rules(id.as_ref()),
            Act::Tidy(id) => self.overlay = Some(Overlay::Tidy(Tidying::new(id))),
            Act::Versions(id) => self.overlay = Some(Overlay::Versions(id)),
            Act::Picture(id) => covering::choose(id, tx),
            Act::Tune(tune) => self.overlay = Some(Overlay::Tune(tune)),
            Act::Sleep => self.sleep_menu(from),
            Act::Rest => self.overlay = Some(Overlay::Resting(Box::default())),
            Act::Part(part, track) => {
                let at = menus::instead_of(from);
                self.overlay = Some(Overlay::Part { part, track, at });
            }
            Act::Show(side) if self.side_shown() != Some(side) => self.toggle_side(side, tx),
            Act::Show(_) => {}
            Act::Full(face) => {
                let opens = self.full.is_none();
                self.show_full(face, tx);
                if opens {
                    self.beneath = from.and_then(Overlay::before);
                }
            }
            Act::Keys => {
                self.overlay = Some(Overlay::Keys(crate::rebinding::Rebinding::default()));
            }
            Act::Setting(title) => self.seek_setting(tr(title), tx),
            Act::Resize(up) => self.resize(up),
            Act::Mini => self.turn_mini(tx),
            Act::Ring => self.toggle_ring(),
            Act::Stages => self.toggle_stages(tx),
            Act::Fill => self.turn_filling(tx),
            Act::Stage(scene) => {
                self.set_scene(scene);
                self.show_full(Face::Cover, tx);
            }
            Act::Backdrop(backdrop) => self.pick_backdrop(backdrop, tx),
            Act::Shape(shape) => self.set_mini_shape(shape),
            Act::Weather(season) => self.set_season(season),
            Act::Film(track) => self.film_menu(track, from),
            Act::Verses(track) => self.verses_menu(track, from),
            Act::FindLine => self.overlay = Some(Overlay::FindLine(Box::default())),
            Act::Rate(track) => {
                let at = menus::instead_of(from);
                self.overlay = Some(Overlay::Rate { track, at });
            }
            Act::Connect(kind) => self.ask_connection(kind),
            Act::Source(source) => self.open_source(source, tx),
            Act::Folders => self.overlay = Some(Overlay::Folders),
            Act::Name(what) => self.ask_name(what),
            Act::Session(id) => self.open_session(id),
            Act::Ask(asking) => self.ask_first(asking),
            Act::Cover(art, title) => self.view_cover(art, title, tx),
            Act::Details(track) => self.overlay = Some(Overlay::Details(track)),
            Act::File(purpose) => files::choose(purpose, tx),
        }
        self.go_inside(outer, line);
    }

    /// Asks for a playlist's name.
    pub(crate) fn ask_name(&mut self, what: Naming) {
        let mut edit = Box::new(TextEdit::default());
        match &what {
            Naming::Rename(id) => put(&mut edit, &group(self, id).title, true),
            Naming::RenameSession(id) => {
                let name = self.session(*id).map(|session| Arc::clone(&session.name));
                put(&mut edit, name.as_deref().unwrap_or_default(), true);
            }
            Naming::RenameTone(name) => put(&mut edit, name, true),
            Naming::RenameFolder(id) => {
                let folders = &self.now.library.folders;
                let folder = folders.iter().find(|folder| folder.id == *id);
                put(&mut edit, folder.map_or("", |folder| &folder.name), true);
            }
            Naming::New(_)
            | Naming::NewThere(_)
            | Naming::Session
            | Naming::Tone(_)
            | Naming::Folder(_) => {}
        }
        self.overlay = Some(Overlay::Name { what, edit });
    }

    /// Uses the name that was typed. An empty one leaves the dialog open.
    fn name_given(&mut self) {
        let Some(Overlay::Name { what, edit }) = &self.overlay else {
            return;
        };
        let title: Arc<str> = edit.text.trim().into();
        if title.is_empty() || !sounds::may_be_named(self, what, &title) {
            return;
        }
        let command = match what.clone() {
            Naming::New(tracks) => Command::Edit(Edit::CreatePlaylist { title, tracks }),
            Naming::NewThere(tracks) => Command::Edit(Edit::CreateServerPlaylist { title, tracks }),
            Naming::Rename(id) => Command::Edit(Edit::RenamePlaylist { id, title }),
            Naming::Session => Command::SaveSession(sessions::name(&title)),
            Naming::RenameSession(id) => Command::RenameSession(id, sessions::name(&title)),
            Naming::Tone(tone) => sounds::set(Shape::Keep(title, tone)),
            Naming::RenameTone(name) => sounds::set(Shape::Rename(name, title)),
            Naming::Folder(list) => Command::Edit(Edit::Folder(FolderEdit::New(title, list))),
            Naming::RenameFolder(id) => Command::Edit(Edit::Folder(FolderEdit::Rename(id, title))),
        };
        self.overlay = None;
        self.send(command);
    }
}
