//! What Sung keeps on the disk, and how it is thrown away: the group "Storage" in Settings.

use sung_language::{mark, tr};
use sung_model::{Fact, Question, Setting, Storage};
use sung_ui::{Button, Look};

use crate::App;
use crate::app::Overlay;
use crate::asking::Asking;
use crate::settings::{Group, choice_over, entry};
use crate::words;

/// How much room songs may take, in megabytes. See [`sung_model::Settings::kept_songs`].
const ROOMS: [(u32, &str); 5] = [
    (0, mark!("Off")),
    (512, mark!("½ GB")),
    (1_024, mark!("1 GB")),
    (4_096, mark!("4 GB")),
    (16_384, mark!("16 GB")),
];

/// The group.
pub(crate) fn settings(app: &App) -> Group {
    let t = &app.theme();
    let kept: Option<Storage> = match app.fact(&Question::Storage) {
        Some(Fact::Storage(kept)) => Some(*kept),
        _ => None,
    };
    let row =
        |key: &str, title: &str, detail: Option<String>, some: bool, asking: fn() -> Asking| {
            let clear = Button::new(t, format!("clear {key}"), tr!("Clear"), Look::Tonal)
                .enabled(some)
                .build();
            let clear = if some {
                clear.on_press(move |app: &mut App| app.overlay = Some(Overlay::Asking(asking())))
            } else {
                clear
            };
            entry(t, title, detail.as_deref(), clear)
        };
    let now = app.now.settings.kept_songs;
    let chosen = ROOMS.iter().position(|(room, _)| *room == now);
    let history = app.now.library.history.len();
    let rows = vec![
        choice_over(
            app,
            mark!("Keep songs for playing offline"),
            &ROOMS.map(|(_, name)| tr(name)),
            chosen.unwrap_or(0),
            |i| Setting::KeptSongs(ROOMS.get(i).map_or(0, |(room, _)| *room)),
        ),
        row(
            "songs",
            mark!("Kept songs"),
            kept.map(|kept| {
                format!(
                    "{}, {}",
                    words::songs(kept.song_count),
                    words::size(kept.songs)
                )
            }),
            kept.is_some_and(|kept| kept.song_count > 0),
            Asking::songs,
        ),
        row(
            "pictures",
            mark!("Pictures"),
            kept.map(|kept| words::size(kept.pictures)),
            kept.is_some_and(|kept| kept.pictures > 0),
            Asking::pictures,
        ),
        row(
            "history",
            mark!("Played lately"),
            Some(words::songs(history)),
            history > 0,
            Asking::history,
        ),
    ];
    Group {
        title: mark!("Storage"),
        rows,
    }
}

/// Whether the group is on screen, so that what it says has to be asked for.
pub(crate) fn is_shown(app: &App) -> bool {
    *app.nav.page() == crate::nav::Page::Settings
}
