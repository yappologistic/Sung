//! Queues that were put away, to go on with later.

use std::sync::Arc;
use std::time::SystemTime;

use rune::{El, HasPopup, PointerPress, Tx, col};
use sung_assets::{MORE, PLAY, PLUS, QUEUE, REFRESH, SETTINGS, TRASH};
use sung_language::tr;
use sung_model::{Command, Session};
use sung_theme::{metrics, space};
use sung_ui::{Button, IconButton, Item, Look, Row, blank};

use crate::App;
use crate::app::{At, Naming, Overlay};
use crate::asking::Asking;
use crate::jumping;
use crate::nav::Page;
use crate::overlays::Act;
use crate::parts::{cover, page};
use crate::words;

/// The page with all of them.
pub(crate) fn sessions(app: &App) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let all = &app.now.library.sessions;
    let can = can_save(app);
    if all.is_empty() {
        let first = can.then(|| {
            Button::new(t, "first session", tr!("Save this queue"), Look::Tonal)
                .glyph(&PLUS)
                .build()
                .on_press(|app: &mut App| app.ask_name(Naming::Session))
        });
        let none = blank(
            t,
            &QUEUE,
            tr!("No saved queues"),
            Some(tr!("Save the queue to go on with it another day")),
            first,
        );
        return page(app, none);
    }
    let now = SystemTime::now();
    let rows = all.iter().map(|session| line_of(app, session, margin, now));
    let list = col()
        .w_full()
        .pt(space::S)
        .role("list")
        .label(tr!("Saved queues"))
        .focus_group()
        .children(rows);
    page(app, list)
}

/// One of them: its name, how much it holds, and the song it goes on with.
fn line_of(app: &App, session: &Session, margin: f32, now: SystemTime) -> El {
    let t = &app.theme();
    let id = session.id;
    let key = format!("session {id}");
    let more = format!("{key}/more");
    let art = session.track.as_ref().and_then(|track| track.art.as_ref());
    let mut detail = words::songs(session.songs);
    if let Some(track) = &session.track {
        detail = tr!(
            "{songs}, {title} at {time}",
            songs = detail,
            title = track.title,
            time = words::time(session.at)
        );
    }
    let asks = matches!(&app.overlay, Some(Overlay::Session { id: open, .. }) if *open == id);
    let button = IconButton::new(
        t,
        &*more,
        &MORE,
        tr!("More for {title}", title = session.name),
    )
    .ink(t.on_surface_variant)
    .quiet()
    .build()
    .focus_group_item(false)
    .focusable(app.is_near(&key))
    .has_popup(HasPopup::Menu)
    .on_press({
        let key = key.clone();
        move |app: &mut App| {
            app.come_near(&key);
            let at = At::Control(more.clone());
            app.overlay = Some(Overlay::Session { id, at });
        }
    });
    let ago = sung_ui::line(
        words::ago(session.saved, now),
        sung_theme::type_scale::LABEL_MEDIUM,
        t.on_surface_variant,
    );
    let wide = app.layout.get().main.width >= metrics::COLUMNS;
    let mut row = Row::new(t, &*key, &*session.name)
        .detail(detail)
        .leading(cover(app, art, metrics::ROW_COVER))
        .margin(margin)
        .asking(asks);
    if wide {
        row = row.trailing(ago);
    }
    jumping::near(&key, row.trailing(button).build())
        .on_press(move |app: &mut App| app.open_session(id))
        .on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            let at = At::Point([at.x, at.y]);
            app.overlay = Some(Overlay::Session { id, at });
        })
}

/// Whether there is a queue, and room for one more.
pub(crate) fn can_save(app: &App) -> bool {
    !app.now.queue.items.is_empty() && app.now.library.sessions.len() < Session::MOST
}

/// What can be done with one of them.
pub(crate) fn lines(app: &App, id: u64) -> Vec<(Item, Act)> {
    let Some(session) = app.session(id) else {
        return Vec::new();
    };
    let line =
        |key: &str, glyph, label: &str, act| (Item::new(format!("menu {key}"), glyph, label), act);
    let queue = !app.now.queue.items.is_empty();
    let (replace, act) = line(
        "replace",
        &REFRESH,
        tr!("Replace with the queue"),
        Act::Ask(Asking::update(session)),
    );
    let (delete, gone) = line(
        "delete",
        &TRASH,
        tr!("Delete"),
        Act::Ask(Asking::delete(session)),
    );
    vec![
        line("play", &PLAY, tr!("Play"), Act::Session(id)),
        line(
            "rename",
            &SETTINGS,
            tr!("Rename"),
            Act::Name(Naming::RenameSession(id)),
        ),
        (replace.enabled(queue), act),
        (delete.apart(), gone),
    ]
}

/// The lines about them in the menu of the queue.
pub(crate) fn queue_lines(app: &App) -> Vec<(Item, Act)> {
    let save = Item::new("menu save queue", &PLUS, tr!("Save queue")).enabled(can_save(app));
    vec![(save, Act::Name(Naming::Session)), saved_line()]
}

/// The line that leads to all of them.
pub(crate) fn saved_line() -> (Item, Act) {
    let line = Item::new("menu saved queues", &QUEUE, tr!("Saved queues"));
    (line, Act::Open(Page::Sessions))
}

impl App {
    /// Plays one of them on. Asks first when that takes something away.
    pub(crate) fn open_session(&mut self, id: u64) {
        let Some(session) = self.session(id) else {
            return;
        };
        if self.now.queue.items.is_empty() {
            self.send(Command::OpenSession(id));
        } else {
            let asking = Asking::open(session);
            self.ask_first(asking);
        }
    }
}

/// What a name for a session is cut to.
pub(crate) fn name(typed: &str) -> Arc<str> {
    typed
        .trim()
        .chars()
        .take(Session::NAME)
        .collect::<String>()
        .into()
}
