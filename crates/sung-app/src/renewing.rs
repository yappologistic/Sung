//! What reads YouTube ages when YouTube changes. This has the newest fetched, from wherever
//! somebody notices.

use rune::El;
use sung_language::{mark, tr};
use sung_model::{Command, Problem};
use sung_ui::{Button, Look};

use crate::App;
use crate::settings::{Entry, entry};

/// Whether what is newer may help. Of Sung itself there is only a newer version elsewhere.
pub(crate) fn helps(problem: &Problem) -> bool {
    matches!(problem, Problem::Old(name) if &**name != "Sung")
}

/// The button that starts it, called `label` until then.
pub(crate) fn button(app: &App, key: &str, label: &str) -> El {
    let busy = app.now.renewing;
    let label = if busy { tr!("Updating") } else { label };
    Button::new(&app.theme(), key, label, Look::Tonal)
        .enabled(!busy)
        .build()
        .on_press(|app: &mut App| app.send(Command::Renew))
}

/// In Settings, for whoever has songs that stopped playing.
pub(crate) fn row_of(app: &App) -> Entry {
    entry(
        &app.theme(),
        mark!("Reading YouTube"),
        Some(tr!(
            "When songs from there stop playing, the newest yt-dlp often helps"
        )),
        button(app, "settings renew", tr!("Update")),
    )
}
