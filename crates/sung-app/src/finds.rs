//! What opens over the window for Discover, podcasts and the words of a song.

use std::sync::Arc;

use rune::{Cx, El};
use sung_model::{Collection, Extra, Track};

use crate::App;
use crate::app::At;
use crate::{about, discover, marking, menus, others, podcasts};

/// A menu or a dialog of these.
#[derive(Clone, Debug)]
pub(crate) enum Asks {
    /// Whose charts to show.
    Country(At),
    /// Shows all that is said about an episode or a podcast.
    Words {
        /// Of what.
        title: Arc<str>,
        /// The words.
        text: Arc<str>,
    },
    /// Shows who an artist is, or what an album is.
    About { who: Collection, extra: Arc<Extra> },
    /// What can be done with a line of the words.
    Line { at: At, line: usize },
    /// The other words there are for a song, the one with this number looked at.
    Others { track: Arc<Track>, shown: usize },
}

impl Asks {
    /// Whether it is a menu, and no dialog.
    pub(crate) fn is_menu(&self) -> bool {
        matches!(self, Self::Country(_) | Self::Line { .. })
    }

    /// Whether it is about the words of the song that is on.
    pub(crate) fn is_of_song(&self) -> bool {
        matches!(self, Self::Line { .. } | Self::Others { .. })
    }
}

/// What is open here, with the menu that may be on its way out.
pub(crate) fn asks(app: &App, cx: &Cx<App>, asks: &Asks) -> Vec<El> {
    let (at, lines) = match asks {
        Asks::Country(at) => (at, discover::countries(app)),
        Asks::Line { at, line } => (at, marking::menu(app, *line)),
        Asks::Words { title, text } => return over(app, cx, podcasts::told(app, title, text)),
        Asks::About { who, extra } => return over(app, cx, about::dialog_of(app, who, extra)),
        Asks::Others { track, shown } => {
            return over(app, cx, others::dialog_of(app, track, *shown));
        }
    };
    menus::draw(app, cx, Some((at, lines))).unwrap_or_default()
}

fn over(app: &App, cx: &Cx<App>, dialog: El) -> Vec<El> {
    let leaving = menus::draw(app, cx, None).unwrap_or_default();
    leaving.into_iter().chain([dialog]).collect()
}
