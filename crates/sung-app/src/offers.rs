//! What somebody who types a search may have in mind, to be taken with a press.

use std::sync::Arc;

use rune::{El, row};
use sung_language::tr;
use sung_theme::space;
use sung_ui::suggestion_chip;

use crate::App;
use crate::search::put;

/// The words, in one row over what was found. It runs off the edge where they do not fit, so that
/// longer words never push the results down (m3.material.io, chips: a set can scroll sideways).
pub(crate) fn offers(app: &App) -> Option<El> {
    let words = app.search.words(&app.now);
    if words.is_empty() {
        return None;
    }
    let t = &app.theme();
    let chips = words.iter().enumerate().map(|(at, words)| {
        let taken = Arc::clone(words);
        suggestion_chip(t, &format!("offer {at}"), words).on_press(move |app: &mut App| {
            put(&mut app.search.edit, &taken, false);
            app.search.ask();
        })
    });
    let margin = app.layout.get().class.margin();
    let row = app.off_edge(row().key("offers")).scroll_x().child(
        row()
            .px(margin)
            .gap(space::S)
            .role("group")
            .label(tr!("Suggestions"))
            .focus_group()
            .children(chips),
    );
    Some(row)
}
