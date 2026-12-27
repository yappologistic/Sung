//! How bold the text is, for who wants all of it bolder.
//!
//! Every text of the interface is set in a style of the type scale, in some eighty places. That it
//! is to be bolder holds for all of them at once and for nothing less, so it is said once a frame
//! and read where a text is set, as a system's own setting for it would be. The interface is drawn
//! by one thread, and to each its own.

use std::cell::Cell;

use rune::TextStyle;
use sung_theme::type_scale;

thread_local! {
    static BOLDER: Cell<bool> = const { Cell::new(false) };
}

/// Says whether the texts that are set from now on are to be a step bolder.
pub fn set_bolder(on: bool) {
    BOLDER.set(on);
}

/// `style` as it is to be set now. Every text goes through this.
pub fn weighed(style: TextStyle) -> TextStyle {
    if BOLDER.get() {
        type_scale::bolder(style)
    } else {
        style
    }
}
