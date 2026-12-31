//! The sign of Sung in the tray of Windows and in the menu bar of macOS.
//!
//! It is there while the window is closed, so the thread of the desktop tells it what plays.

use std::sync::Arc;

use parking_lot::Mutex;
use rune::{Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec};
use sung_desktop::{Entry, Hands, LINES, Said, Sign};

use crate::{ID, TITLE};

/// The sign, which appears as soon as it has something to say.
pub(crate) struct Place(Arc<Mutex<Held>>);

struct Held {
    hands: Arc<Hands>,
    tray: Option<Tray>,
}

impl Place {
    /// One that does with `hands` what its menu says.
    pub(crate) fn new(hands: Hands) -> Self {
        let hands = Arc::new(hands);
        Self(Arc::new(Mutex::new(Held { hands, tray: None })))
    }

    /// Does something to it where the system wants that.
    fn with(&self, work: impl FnOnce(&mut Held) + Send + 'static) {
        let held = Arc::clone(&self.0);
        let work = move || work(&mut held.lock());
        // The menu bar belongs to the main thread.
        #[cfg(target_os = "macos")]
        sung_native::queue::main(work);
        #[cfg(windows)]
        work();
    }
}

impl Sign for Place {
    fn say(&mut self, said: &Said) {
        let said = said.clone();
        self.with(move |held| match &held.tray {
            Some(tray) => {
                tray.set_tooltip(tip(&said));
                tray.set_menu(menu(&said));
            }
            // Without a tray the window still comes back when Sung is started again. The next song
            // tries once more.
            None => held.tray = put(Arc::clone(&held.hands), &said).ok(),
        });
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.with(|held| held.tray = None);
    }
}

/// How the sign is drawn. Windows picks the size it wants and paints it as its taskbar needs it, a
/// Mac does the same for its menu bar.
fn icon() -> Result<TrayIcon, TrayError> {
    let mut sizes = sung_assets::SIGN.into_iter().map(TrayIcon::from_png);
    let first = sizes.next().ok_or(TrayError::Unsupported)??;
    let all = sizes.try_fold(first, |icon, more| {
        more.map(|more| icon.with_representation(more))
    });
    // A Mac draws the 16 points it is made for, on a fine screen with 32.
    all.map(|icon| icon.point_size(16.0, 16.0).template(true))
}

/// The menu, with the place of each line in [`LINES`] for its name.
fn menu(said: &Said) -> Vec<TrayItem> {
    let line = |(place, entry): (usize, &Entry)| match said.line(*entry, TITLE) {
        Some((label, enabled)) => TrayItem::Action {
            id: place.to_string(),
            label,
            enabled,
        },
        None => TrayItem::Separator,
    };
    LINES.iter().enumerate().map(line).collect()
}

/// What it says when the pointer rests on it.
fn tip(said: &Said) -> String {
    let song = said.song.as_ref();
    song.map_or_else(|| TITLE.to_owned(), |song| format!("{TITLE}\n{song}"))
}

fn put(hands: Arc<Hands>, said: &Said) -> Result<Tray, TrayError> {
    let spec = TraySpec::new(ID, TITLE, icon()?)
        .tooltip(tip(said))
        .menu(menu(said));
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => hands.open(None),
        TrayEvent::Menu(id) => {
            let place = id.parse::<usize>().ok();
            if let Some(entry) = place.and_then(|place| LINES.get(place)) {
                hands.press(*entry);
            }
        }
        _ => {}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_drawn_in_every_size_and_its_menu_has_every_line() {
        icon().unwrap();
        let mut said = Said {
            song: None,
            plays: false,
            playable: true,
            language: sung_language::now(),
        };
        assert_eq!(tip(&said), "Sung");
        said.song = Some("One · Two".into());
        assert_eq!(tip(&said), "Sung\nOne · Two");
        let lines = menu(&said);
        assert_eq!(lines.len(), LINES.len());
        let TrayItem::Action { id, label, enabled } = &lines[2] else {
            panic!("{lines:?}");
        };
        assert_eq!((id.as_str(), label.as_str(), *enabled), ("2", "Play", true));
    }
}
