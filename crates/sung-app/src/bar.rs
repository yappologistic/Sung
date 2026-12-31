//! The menu bar of a Mac, and the menu of the icon in its Dock.
//!
//! Both are the shortcuts by other names, with the keys the person has for them. Rune adds what
//! every program has there: About, Quit, Edit and Window.

use rune::{MenuItem, Tx};
use sung_language::{mark, tr};
use sung_model::{Keys, Shortcut};

use crate::{App, keys};

type Item = MenuItem<App>;
/// A name and what it does, or a line between two groups.
type Line = Option<(&'static str, Shortcut)>;

/// What stands in the menus, from the left and from the top.
const MENUS: [(&str, &[Line]); 3] = [
    (
        mark!("Controls"),
        &[
            Some((mark!("Play or Pause"), Shortcut::PlayPause)),
            Some((mark!("Next Song"), Shortcut::Next)),
            Some((mark!("Previous Song"), Shortcut::Previous)),
            None,
            Some((mark!("Increase Volume"), Shortcut::Louder)),
            Some((mark!("Decrease Volume"), Shortcut::Quieter)),
            Some((mark!("Mute"), Shortcut::Mute)),
            None,
            Some((mark!("Shuffle"), Shortcut::Shuffle)),
            Some((mark!("Repeat"), Shortcut::Repeat)),
            Some((mark!("Like Song"), Shortcut::Like)),
        ],
    ),
    (
        mark!("View"),
        &[
            Some((mark!("Home"), Shortcut::Home)),
            Some((mark!("Search"), Shortcut::Search)),
            Some((mark!("Library"), Shortcut::Library)),
            Some((mark!("Discover"), Shortcut::Discover)),
            Some((mark!("Back"), Shortcut::Back)),
            None,
            Some((mark!("Now Playing"), Shortcut::NowPlaying)),
            Some((mark!("Queue"), Shortcut::Queue)),
            Some((mark!("Lyrics"), Shortcut::Lyrics)),
            Some((mark!("Mini Player"), Shortcut::MiniPlayer)),
            None,
            Some((mark!("Quick Actions…"), Shortcut::QuickActions)),
        ],
    ),
    (
        mark!("Help"),
        &[Some((mark!("Keyboard Shortcuts"), Shortcut::Keys))],
    ),
];

/// Everything in both menus.
pub(crate) fn items(keys: &Keys) -> Vec<Item> {
    let settings = item(mark!("Settings…"), Shortcut::Settings, keys);
    let bar = MENUS.iter().flat_map(|(menu, items)| {
        items.iter().map(move |line| {
            let made = line.map_or_else(MenuItem::separator, |(name, does)| item(name, does, keys));
            made.menu(*menu)
        })
    });
    // Without their keys, which nobody can press while the Dock has them.
    let dock = MENUS[0].1.iter().take_while(|line| line.is_some());
    let dock = dock.flatten().map(|(name, does)| {
        let does = *does;
        let made = MenuItem::with_action(tr(name), move |app: &mut App, tx: &mut Tx| {
            keys::perform(app, does, tx);
        });
        made.id(format!("dock {name}")).dock()
    });
    std::iter::once(settings).chain(bar).chain(dock).collect()
}

fn item(name: &str, does: Shortcut, keys: &Keys) -> Item {
    // By its English name it stays the same item in every language.
    let made = MenuItem::with_action(tr(name), move |app: &mut App, tx: &mut Tx| {
        chosen(app, does, tx);
    })
    .id(name);
    // A key by itself is for the window alone: the bar has it before whoever writes.
    let mut chords = keys.of(does).iter().filter(|chord| chord.ctrl);
    let chord = chords.next().and_then(|it| it.to_string().parse().ok());
    match chord {
        // A field that is written in needs its keys more than the menu does.
        Some(chord) => made.key_equivalent(chord).keys_first(),
        None => made,
    }
}

/// Does what was chosen in the bar. That is there without a window too, and most of it shows
/// something in one. While a question waits there, or the first steps do, only the music listens.
fn chosen(app: &mut App, does: Shortcut, tx: &mut Tx) {
    let only_heard = MENUS[0].1.iter().flatten().any(|(_, heard)| *heard == does);
    if !only_heard {
        if app.is_new() || app.overlay.is_some() {
            return;
        }
        if does != Shortcut::MiniPlayer {
            app.come_back(None);
        }
    }
    keys::perform(app, does, tx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_usual_key_with_cmd_is_told_in_the_menu() {
        let keys = Keys::default();
        let of = |does: Shortcut| keys.of(does).iter().any(|chord| chord.ctrl);
        let named = MENUS.iter().flat_map(|(_, items)| items.iter().flatten());
        for (name, does) in named {
            let told = item(name, *does, &keys).key_equivalent_shortcut().is_some();
            assert_eq!(told, of(*does), "{name}");
        }
    }
}
