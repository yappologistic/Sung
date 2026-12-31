//! Looking after a playlist: taking out what is one too many, and going back to what it was.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::SystemTime;

use rune::El;
use sung_language::tr;
use sung_model::{
    CollectionId, Command, Edit, Fact, Fault, Loadable, Question, TrackId, Untidy, Version,
};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Look, Row, checkbox, dialog, loading, paragraph, scrolls};

use crate::App;
use crate::app::Overlay;
use crate::{tuning, words};

/// Rows of a playlist to look through, of which some are to go.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tidying {
    /// Which playlist.
    pub id: CollectionId,
    /// Those whose mark was turned round by hand. Without that a song goes that is there twice,
    /// and one stays whose file is missing: a disk that is not plugged in is no reason to forget
    /// what was on it.
    turned: BTreeSet<(usize, TrackId)>,
}

impl Tidying {
    pub(crate) fn new(id: CollectionId) -> Self {
        Self {
            id,
            turned: BTreeSet::new(),
        }
    }

    fn goes(&self, row: &Untidy) -> bool {
        let turned = self.turned.contains(&(row.index, row.track.id.clone()));
        (row.fault == Fault::Twice) != turned
    }

    fn turn(&mut self, row: (usize, TrackId)) {
        if !self.turned.remove(&row) {
            self.turned.insert(row);
        }
    }
}

/// The dialog that takes out what is one too many.
pub(crate) fn tidy(app: &App, tidying: &Tidying) -> El {
    let t = &app.theme();
    let question = Question::Untidy(tidying.id.clone());
    let found: Option<Arc<[Untidy]>> = match app.fact(&question) {
        Some(Fact::Untidy(rows)) => Some(Arc::clone(rows)),
        _ => None,
    };
    let going: Vec<(usize, TrackId)> = found
        .iter()
        .flat_map(|rows| rows.iter())
        .filter(|row| tidying.goes(row))
        .map(|row| (row.index, row.track.id.clone()))
        .collect();
    let rows = found.iter().flat_map(|rows| rows.iter());
    let rows = rows.map(|row| {
        let on = tidying.goes(row);
        let why = match row.fault {
            Fault::Twice => tr!("In the playlist already"),
            Fault::Gone => tr!("The file is missing"),
        };
        let mark = (row.index, row.track.id.clone());
        let key = format!("untidy {}", row.index);
        Row::new(t, key, &*row.track.title)
            // The reason first: it is what is to be judged, and the end is what may be cut.
            .detail(format!("{why}, {}", row.track.artist_line()))
            .margin(space::XL)
            .leading(checkbox(t, on))
            .build()
            .role("checkbox")
            .checked(on)
            .on_press(move |app: &mut App| {
                if let Some(Overlay::Tidy(tidying)) = &mut app.overlay {
                    tidying.turn(mark.clone());
                }
            })
    });
    let body = match &found {
        Some(all) if all.is_empty() => {
            said(app, tr!("No song is there twice, and no file is missing."))
        }
        Some(_) => listed(app, tr!("Songs to remove"), rows.collect()),
        None => unknown(app, &question),
    };
    let mut buttons = vec![close(app, "cancel", tr!("Cancel"))];
    if found.is_some_and(|all| all.is_empty()) {
        buttons = vec![close(app, "done", tr!("Done"))];
    } else {
        let label = match going.len() {
            0 => tr!("Remove").to_owned(),
            count => tr!("Remove {songs}", songs = words::songs(count)),
        };
        let ready = !going.is_empty();
        let go = Button::new(t, "tidy", label, Look::Filled)
            .enabled(ready)
            .build();
        let id = tidying.id.clone();
        buttons.push(if ready {
            go.on_press(move |app: &mut App| {
                app.overlay = None;
                let rows = going.clone();
                app.send(Command::Edit(Edit::RemoveRows {
                    id: id.clone(),
                    rows,
                }));
            })
        } else {
            go
        });
    }
    dialog(t, "dialog", tr!("Clean up"), body, buttons)
        .modal(true, |app: &mut App| app.overlay = None)
}

/// The dialog with what a playlist was before.
pub(crate) fn versions(app: &App, id: &CollectionId) -> El {
    let t = &app.theme();
    let question = Question::Versions(id.clone());
    let title = crate::overlays::group(app, id).title;
    let now = SystemTime::now();
    let row = |version: &Version| {
        // The name only where it was another one.
        let mut detail = words::songs(version.songs);
        if version.title != title {
            detail = tr!(
                "{songs}, called “{title}”",
                songs = detail,
                title = version.title
            );
        }
        let (id, version) = (id.clone(), version.clone());
        Row::new(
            t,
            format!("version {}", version.id),
            capital(&words::ago(version.at, now)),
        )
        .detail(detail)
        .margin(space::XL)
        .build()
        .on_press(move |app: &mut App| {
            app.overlay = None;
            app.send(Command::Edit(Edit::RestoreVersion {
                id: id.clone(),
                version: version.id,
            }));
        })
    };
    let body = match app.fact(&question) {
        Some(Fact::Versions(all)) if all.is_empty() => {
            said(app, tr!("One is kept each time this playlist changes."))
        }
        Some(Fact::Versions(all)) => {
            listed(app, tr!("Earlier versions"), all.iter().map(row).collect())
        }
        _ => unknown(app, &question),
    };
    let buttons = vec![close(app, "cancel", tr!("Close"))];
    dialog(t, "dialog", tr!("Earlier versions"), body, buttons)
        .modal(true, |app: &mut App| app.overlay = None)
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

/// A sentence in place of a list.
pub(crate) fn said(app: &App, words: &str) -> El {
    paragraph(
        words,
        type_scale::BODY_MEDIUM,
        app.theme().on_surface_variant,
    )
}

/// What stands there until there is an answer, or in place of one that does not come.
pub(crate) fn unknown(app: &App, question: &Question) -> El {
    match app.now.fact(question) {
        Some(Loadable::Failed(problem)) => said(app, &words::song_problem(problem)),
        _ => rune::col().w_full().center().child(loading(&app.theme())),
    }
}

/// Rows in a dialog, to its edges so that nothing is cut off beside them.
pub(crate) fn listed(app: &App, label: &str, rows: Vec<El>) -> El {
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let list = rune::col()
        .w(tuning::room(app) + 2.0 * space::XL)
        .mx(-space::XL)
        .max_h(most)
        .shrink()
        .child(
            rune::col()
                .w_full()
                .role("list")
                .label(label)
                .focus_group()
                .children(rows),
        );
    scrolls(list)
}

/// A button that closes the dialog. It has the keyboard first.
pub(crate) fn close(app: &App, key: &str, label: &str) -> El {
    Button::new(&app.theme(), key, label, Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sung_model::CollectionKind;

    #[test]
    fn a_song_that_is_there_twice_goes_and_one_without_a_file_stays_until_told_otherwise() {
        let row = |index, fault| Untidy {
            index,
            track: sung_testkit::track(index),
            fault,
        };
        let (twice, gone) = (row(3, Fault::Twice), row(5, Fault::Gone));
        let mut tidying = Tidying::new(CollectionId {
            kind: CollectionKind::Playlist,
            id: "p".into(),
        });
        assert!(tidying.goes(&twice) && !tidying.goes(&gone));
        for row in [&twice, &gone] {
            tidying.turn((row.index, row.track.id.clone()));
        }
        assert!(!tidying.goes(&twice) && tidying.goes(&gone));
        tidying.turn((gone.index, gone.track.id.clone()));
        assert!(!tidying.goes(&gone));
        // A mark belongs to the song and not to the place, where another may be by now.
        let other = Untidy {
            track: sung_testkit::track(9),
            ..twice
        };
        assert!(tidying.goes(&other));
    }

    #[test]
    fn a_sentence_begins_with_a_capital() {
        assert_eq!(capital("just now"), "Just now");
        assert_eq!(capital("2 days ago"), "2 days ago");
        assert_eq!(capital(""), "");
    }
}
