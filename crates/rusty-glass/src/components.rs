//! Material 3's components, on glass.
//!
//! A control that floats over content which moves has a *container* of glass: its press, its light,
//! and the way it joins and leaves are the glass's. What stands on it is Material's: the size of a
//! target, icons, type, the colour of what is chosen, names and keys. Two rules keep the two apart:
//!
//! - **One answer to one event.** A button *of* glass grows and lights up under a press and has no
//!   state layer. A button *on* glass, in a [`Toolbar`], answers with a fill and its corners, and
//!   the bar keeps still.
//! - **Glass is the outermost layer.** What lies on it is solid or a film. There is never glass on
//!   glass, and never a layer under words that takes their contrast: [`Ground::film`] does not.
//!
//! | on its own, of glass | on glass, solid |
//! |---|---|
//! | [`IconButton`], [`Button`], [`Fab`] | [`IconButton`], [`Button`] in a [`Toolbar`] |
//! | [`ButtonGroup`], [`SplitButton`], [`SearchBar`] | [`Slider`], [`Switch`] |
//! | [`Toolbar`], [`NavigationBar`], [`NavigationRail`], [`Segments`] | [`RadioGroup`], [`Checkbox`], [`Progress`] |
//! | [`Menu`], [`FabMenu`], [`Snackbar`] | [`tooltip()`], [`Badge`] |
//!
//! [`Dialog`] is neither: an opaque page over a scrim, for what has to be read and answered.
//!
//! # Using them
//!
//! All take their colours from one [`Scheme`], and their glass from [`Scheme::glass`] and
//! [`Scheme::fill`]. Those of glass end with `el(&mut group)`, and where one of several is chosen
//! with `on_choose(&mut group, ..)`: the group is the app's, so that a message can come out of a bar
//! and an action part from it. Those on glass end with `on(&ground)`, and a [`Ground`] is what they
//! have to know of the glass below. On a page of settings, which is
//! solid, the ground is a [`Ground::solid`], and a [`Dialog`] has one for what is on it.
//!
//! ```
//! use rune::{Color, El, Icon, row};
//! use rusty_glass::Stage;
//! use rusty_glass::components::{Fab, IconButton, Toolbar};
//! use rusty_glass::material3::Seed;
//!
//! static BOLD: Icon = Icon { name: "bold", view: 24.0, body: "<path d='M6 4h8v16H6z'/>" };
//! static ADD: Icon = Icon { name: "add", view: 24.0, body: "<path d='M11 4h2v16h-2z'/>" };
//!
//! struct Editor { glass: Stage, bold: bool, selecting: bool }
//!
//! fn tools(editor: &Editor) -> El {
//!     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
//!     let mut group = editor.glass.group("tools");
//!     let bold = IconButton::new(&scheme, "bold", &BOLD, "Bold")
//!         .checked(editor.bold)
//!         .on_press(|editor: &mut Editor| editor.bold = !editor.bold);
//!     let add = Fab::new(&scheme, "add", &ADD, "Add").on_press(|_: &mut Editor| {});
//!     let bar = Toolbar::new(&scheme, "bar", "Format")
//!         .item(bold)
//!         // Parts from the bar when nothing is selected, and goes back into it.
//!         .action(add, !editor.selecting)
//!         .el(&mut group);
//!     group.el(row().child(bar))
//! }
//! # let _ = tools(&Editor { glass: Stage::new(), bold: true, selecting: false });
//! ```
//!
//! # For everyone
//!
//! Every component has a name and a role, answers Tab, Enter, Space and the arrow keys where it has
//! several choices, shows a focus ring for the keyboard, and can be hit over
//! [`TARGET`] points. Reduced motion, reduced transparency and increased contrast come from the
//! stage's [`Env`](crate::Env). They lay themselves out from right to left under
//! [`El::dir`](rune::El::dir).
//!
//! Heights are Material's and do not grow with the words in them. An app that follows the text size
//! of the system hands it to [`Cx::zoom`](rune::Cx::zoom), which enlarges glass, icons and targets
//! along with the type: `cx.zoom(cx.system_text_scale())`.
//!
//! # Numbers
//!
//! Sizes, spaces, corners and colour roles are the tokens of `androidx.compose.material3`
//! (<https://github.com/androidx/androidx/tree/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens>),
//! and each type names its file. Where glass asks for something else the type says so and why.

mod badge;
mod button;
mod button_group;
mod choices;
mod dialog;
mod fab;
mod ground;
mod menu;
mod navigation;
mod progress;
mod search;
mod segments;
mod slider;
mod snackbar;
mod split;
mod switch;
mod symbol;
mod toolbar;
mod tooltip;

use rune::El;

use crate::Piece;

pub use badge::Badge;
pub use button::{Button, IconButton, Size, Width};
pub use button_group::ButtonGroup;
pub use choices::{Checkbox, RadioGroup};
pub use dialog::Dialog;
pub use fab::{Fab, FabMenu, FabSize};
pub use ground::Ground;
pub use menu::{Menu, MenuItem, Opener};
pub use navigation::{NavigationBar, NavigationRail};
pub use progress::Progress;
pub use search::SearchBar;
pub use segments::Segments;
pub use slider::Slider;
pub use snackbar::Snackbar;
pub use split::SplitButton;
pub use switch::Switch;
pub use symbol::symbol;
pub use toolbar::Toolbar;
pub use tooltip::tooltip;

#[cfg(doc)]
use crate::material3::Scheme;

/// The least size of what can be pressed, in points, on both axes
/// (<https://m3.material.io/foundations/designing/structure#dab862b1-e042-4c40-b680-b484b9f077f6>).
/// A smaller control has it as empty room around itself, and answers there too.
pub const TARGET: f32 = 48.0;

/// Points between two pieces that belong together: near enough to push each other, and too far to
/// run into each other at rest.
const GAP: f32 = 8.0;

/// The width and offset of the focus ring on what lies on glass: just inside of its edge, where it
/// cannot leave the bar.
const RING: [f32; 2] = [2.0, -2.0];

/// The element of a button of glass that is `[width, height]` large, with its target: room around
/// it in the layout, and an answer in that room. A width of 0 stands for one the layout finds.
/// `finish` has the last word on the button itself.
fn reach(piece: Piece<'_>, [width, height]: [f32; 2], finish: impl FnOnce(El) -> El) -> El {
    let short = |side: f32| {
        if side > 0.0 {
            (TARGET - side).max(0.0)
        } else {
            0.0
        }
    };
    let (wide, high) = (short(width), short(height));
    if wide <= 0.0 && high <= 0.0 {
        return finish(piece.el());
    }
    let room = piece.beside([wide, high]);
    let whole = rune::row();
    let whole = if width > 0.0 { whole } else { whole.shrink() };
    whole
        .px(wide * 0.5)
        .py(high * 0.5)
        .child(room)
        .child(finish(piece.el()))
}
