//! A menu of glass: a round button, and items that come out from behind it one after the other,
//! as circles that unroll into rows. Closing runs the same way back.
//!
//! Everything here is the public API: `behind` says where an item comes from, `unrolls` how it
//! opens, `stagger` when it starts. The items stay in the view while the menu is closed, or they
//! could not go back.

use rune::{El, Icon, TextStyle, Tx};
use rusty_glass::{Glass, Stage};

use crate::icons::{self, icon};

pub(crate) struct Item {
    pub(crate) icon: &'static Icon,
    pub(crate) name: &'static str,
}

const WIDTH: f32 = 196.0;
const BUTTON: f32 = 52.0;
const ROW: f32 = 48.0;
const GAP: f32 = 8.0;

/// The button at the top right of the element, the items under it. All of one glass:
/// the items come out of the button, and a second glass would show a seam while they do.
pub(crate) fn menu<S: 'static>(
    stage: &Stage,
    glass: Glass,
    open: bool,
    items: &[Item],
    toggle: fn(&mut S),
    choose: fn(&mut S, usize),
) -> El {
    let mut group = stage.group("menu");
    let mut column = rune::col().items_end().gap(GAP);
    let sign = if open { &icons::CLOSE } else { &icons::MORE };
    column = column.child(
        group
            .piece("menu-button", glass)
            .size(BUTTON, BUTTON)
            .pill()
            .label(if open { "Close menu" } else { "More" })
            .on_press(move |state: &mut S| toggle(state))
            .inked(icon(sign, 22.0))
            .el(),
    );
    for (index, item) in items.iter().enumerate() {
        let row = group
            .piece(item.name, glass)
            .size(WIDTH, ROW)
            .pill()
            .behind("menu-button")
            .unrolls()
            .stagger(index, items.len())
            .shown(open)
            .label(item.name)
            .on_press(move |state: &mut S, _: &mut Tx| choose(state, index));
        let ink = row.ink();
        let label = rune::text(item.name)
            .font(TextStyle::new(14.0, 500.0))
            .live_text_color(&ink);
        let line = rune::row()
            .w_full()
            .px(16.0)
            .gap(12.0)
            .items_center()
            .child(icon(item.icon, 20.0).live_text_color(&ink))
            .child(label);
        column = column.child(row.child(line).el());
    }
    group.el(column)
}
