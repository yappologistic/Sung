//! A question before something that cannot be taken back, or that replaces what plays.

use std::sync::Arc;

use rune::El;
use sung_model::{Clearing, Collection, Command, Edit, MusicFolder, Session, TrackId};
use sung_theme::type_scale;
use sung_ui::{Button, Look, dialog, paragraph};

use crate::App;
use crate::app::Overlay;
use crate::words;

/// The question.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asking {
    title: String,
    words: &'static str,
    /// What the button says that does it.
    yes: &'static str,
    then: Command,
}

impl Asking {
    /// Before a queue that was put away takes the place of the one there is.
    pub(crate) fn open(session: &Session) -> Self {
        Self {
            title: format!("Play “{}”?", session.name),
            words: "It takes the place of the queue. You can undo that.",
            yes: "Play",
            then: Command::OpenSession(session.id),
        }
    }

    /// Before it is forgotten.
    pub(crate) fn delete(session: &Session) -> Self {
        Self {
            title: format!("Delete “{}”?", session.name),
            words: "The songs in it stay where they are.",
            yes: "Delete",
            then: Command::DeleteSession(session.id),
        }
    }

    /// Before the queue is written over one that was put away.
    pub(crate) fn update(session: &Session) -> Self {
        Self {
            title: format!("Replace “{}”?", session.name),
            words: "The queue as it is now takes its place.",
            yes: "Replace",
            then: Command::UpdateSession(session.id),
        }
    }

    /// Before songs whose files are gone leave the list.
    pub(crate) fn forget_gone(ids: Vec<TrackId>) -> Self {
        Self {
            title: match ids.len() {
                1 => "Remove one missing song?".to_owned(),
                count => format!("Remove {count} missing songs?"),
            },
            words: "They stay in your playlists and likes. A file that comes back is found again.",
            yes: "Remove",
            then: Command::ForgetFiles(ids),
        }
    }

    /// Before a music folder and the songs in it leave the library, which nothing brings back but
    /// looking through it again.
    pub(crate) fn folder(folder: &MusicFolder, name: &str) -> Self {
        Self {
            title: match folder.songs {
                0 => format!("Remove “{name}”?"),
                songs => format!("Remove “{name}” with {}?", words::songs(songs)),
            },
            words: "The files stay on the disk, and your likes and playlists stay as they are.",
            yes: "Remove",
            then: Command::RemoveFolder(folder.path.to_path_buf()),
        }
    }

    /// What it was asked from, which is there again afterwards.
    fn back(&self) -> Option<Overlay> {
        matches!(self.then, Command::RemoveFolder(_)).then_some(Overlay::Folders)
    }

    /// Before a playlist on a server is gone for good.
    pub(crate) fn delete_there(list: &Collection) -> Self {
        Self {
            title: format!("Delete “{}”?", list.title),
            words: "It is deleted on the server. This cannot be undone.",
            yes: "Delete",
            then: Command::Edit(Edit::DeletePlaylist(list.id.clone())),
        }
    }

    /// Before the songs on the disk are deleted.
    pub(crate) fn songs() -> Self {
        Self {
            title: "Clear the kept songs?".to_owned(),
            words: "They are fetched again when they are played. Your own files are not touched.",
            yes: "Clear",
            then: Command::Clear(Clearing::Songs),
        }
    }

    /// Before the pictures on the disk are deleted.
    pub(crate) fn pictures() -> Self {
        Self {
            title: "Clear the pictures?".to_owned(),
            words: "They are fetched again when they are shown.",
            yes: "Clear",
            then: Command::Clear(Clearing::Pictures),
        }
    }

    /// Before the songs played lately are forgotten.
    pub(crate) fn history() -> Self {
        Self {
            title: "Forget what was played?".to_owned(),
            words: "The list of songs played lately is emptied. This cannot be undone.",
            yes: "Forget",
            then: Command::Clear(Clearing::History),
        }
    }

    /// Before every option goes back to the usual.
    pub(crate) fn usual_settings() -> Self {
        Self {
            title: "Set everything back?".to_owned(),
            words: "Every option and every key goes back to the usual. Your library, playlists, \
                    likes, history, own curves, kept songs, folders, accounts, tokens and proxy \
                    stay as they are.",
            yes: "Set back",
            then: Command::UsualSettings,
        }
    }

    /// Before everything that was counted is forgotten.
    pub(crate) fn statistics() -> Self {
        Self {
            title: "Clear the statistics?".to_owned(),
            words: "What you listened to is counted from the beginning again. This cannot be undone.",
            yes: "Clear",
            then: Command::Clear(Clearing::Statistics),
        }
    }
}

/// The dialog with it. The button that changes nothing has the keyboard first.
pub(crate) fn ask(app: &App, asking: &Asking) -> El {
    let t = &app.theme();
    let words = paragraph(asking.words, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let cancel = Button::new(t, "cancel", "Cancel", Look::Text)
        .build()
        .autofocus()
        .on_press(App::leave_question);
    let then = asking.then.clone();
    let yes = Button::new(t, "yes", asking.yes, Look::Filled)
        .build()
        .on_press(move |app: &mut App| {
            app.leave_question();
            app.send(then.clone());
        });
    dialog(t, "dialog", &asking.title, words, vec![cancel, yes]).modal(true, App::leave_question)
}

/// A dialog that says something and is closed.
pub(crate) fn told(app: &App, title: &str, words: &str) -> El {
    let t = &app.theme();
    let words = paragraph(words, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let close = Button::new(t, "close told", "Close", Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", title, words, vec![close]).modal(true, |app: &mut App| app.overlay = None)
}

impl App {
    /// The session with this number.
    pub(crate) fn session(&self, id: u64) -> Option<&Session> {
        let all: &Arc<[Session]> = &self.now.library.sessions;
        all.iter().find(|session| session.id == id)
    }

    fn leave_question(&mut self) {
        self.overlay = match self.overlay.take() {
            Some(Overlay::Asking(asking)) => asking.back(),
            _ => None,
        };
    }

    /// Asks before doing it.
    pub(crate) fn ask_first(&mut self, asking: Asking) {
        self.overlay = Some(Overlay::Asking(asking));
    }
}
