//! Liquid glass and Material 3 for the [Rune](https://github.com/anomalyco/rune) user interface
//! framework.
//!
//! Material says what an app looks like: colour, type, shape, motion. Glass is what the few parts
//! that float over it are made of: bars, menus, buttons. It bends, blurs and tints what is behind
//! it, pieces of it join and part like drops, and what stands on it can always be read.
//!
//! # From an app to one with glass
//!
//! 1. The state of the window holds a [`Stage`]. It remembers every piece of glass and moves it.
//! 2. The view hands it the wishes of the person and the system, with [`Stage::set_env`].
//! 3. The view makes a [`Scheme`](material3::Scheme) from one colour, puts [`components`] or pieces
//!    of its own in a [`Group`], and lays the group over the page.
//! 4. The app gets a [`GlassCompositor`], which draws it all.
//!
//! ```no_run
//! use rune::{App, AppSpec, Color, Cx, El, el, row};
//! use rusty_glass::components::Button;
//! use rusty_glass::material3::{Role, Seed};
//! use rusty_glass::{Env, GlassCompositor, Stage};
//!
//! #[derive(Default)]
//! struct Notes {
//!     glass: Stage, // 1
//!     saved: bool,
//! }
//!
//! fn view(notes: &Notes, cx: &mut Cx<Notes>) -> El {
//!     let seed = Seed::new(Color::srgb(0x0067_50a4)).system_contrast(cx);
//!     let scheme = seed.scheme(cx.system_dark());
//!     notes.glass.set_env(Env::of(cx, scheme.on_surface)); // 2
//!     let mut group = notes.glass.group("actions"); // 3
//!     let save = Button::new(&scheme, "save", if notes.saved { "Saved" } else { "Save" })
//!         .color(Role::Primary)
//!         .on_press(|notes: &mut Notes| notes.saved = true)
//!         .el(&mut group);
//!     let actions = group.el(row().child(save));
//!     // What stands before the glass in the view is what shows through it.
//!     el().w_full()
//!         .h_full()
//!         .fill(scheme.surface)
//!         .child(actions.absolute(24.0, 24.0))
//! }
//!
//! App::new(AppSpec::new("Notes", (480.0, 320.0), Notes::default, view))
//!     .compositor(GlassCompositor::new(|notes: &Notes| &notes.glass)) // 4
//!     .run();
//! ```
//!
//! `examples/notes` in the repository is a whole app, and [`designing`] says what in it is glass
//! and what is not.
//!
//! # When it does not look right
//!
//! Nothing here can stop a build or a frame, so a mistake shows only in the picture:
//!
//! | You see | Look for |
//! |---|---|
//! | words and symbols, but no glass | `App::compositor` with a [`GlassCompositor`] that finds this [`Stage`] |
//! | no glass in one place only | two groups with one key, or a parent that is faded, blurred or rotated |
//! | a control that never comes | its element is not in what [`Group::el`] gets |
//! | glass or a shadow that is cut off | a parent that clips, such as a scrolled one: lay the group over it |
//! | a piece with nothing behind it | the page has to stand before the group in the view |
//! | one that forms in place, not out of its button | the key in `behind` has to be that of a piece in the same group |
//! | one that vanishes at once | keep it in the view, and send it away with `shown(false)` |
//! | a gap, or neighbours out of the middle | a piece that is away and a menu that is closed keep their room: `pin` or `absolute` |
//! | pieces that do not join | they belong to one [`Group`], and near each other |
//! | glass that stays solid | [`Env::strength`], or the person asked for less transparency or more contrast |
//! | motion that stutters in a debug build | `opt-level = 2` for `[profile.dev.package."*"]` in `Cargo.toml` |
//!
//! Start the app with `-- --snap picture.png` to have it draw one frame into a file. Rune's
//! `--size 412x860`, `--theme dark`, `--text-scale 1.6` and
//! `--prefer increase-contrast,reduce-transparency,reduce-motion` show it as others have it.
//!
//! # Where to look
//!
//! | For | See |
//! |---|---|
//! | buttons, bars, menus, sliders, ready to use | [`components`] |
//! | the kinds of glass, and which one carries what | [`Glass`], and [`material`] for the reasons |
//! | glass of your own, and making it move | [`Stage`], [`Group`], [`Piece`] |
//! | tabs, pages, any choice of one | [`Selection`] |
//! | how much glass, and what the system asks for | [`Env`] |
//! | content that scrolls under a bar | [`scroll_edge`], [`hard_scroll_edge`] |
//! | colours from one seed, type, shapes, springs | [`material3`] |
//! | glass in those colours | [`Scheme::glass`](material3::Scheme::glass) |
//! | the outline of joined pieces as numbers | [`mod@shape`] |
//! | an app that has a compositor of its own | [`GlassPass`] |
//! | a quicker first frame | [`warm`] |
//! | when to use glass, and when not | [`designing`] |
//!
//! # Units
//!
//! Lengths are points, times seconds, and colours `rune::Color`, which holds linear light.
//! Contrast is the ratio of WCAG 2.2, from 1 to 21.
//!
//! # Safety
//!
//! There is no `unsafe` code, and nothing in the library unwraps or panics on purpose. A length
//! that is no number counts as 0. What a stage remembers of a group goes when its element has left
//! the view.

mod adapt;
mod ahead;
mod colour;
pub mod components;
mod compositor;
mod cpu;
mod edge;
mod env;
mod grip;
mod group;
pub mod material;
pub mod material3;
mod motion;
mod piece;
mod progress;
mod render;
mod selection;
pub mod shape;
mod stage;
mod wave;

pub use compositor::{GlassCompositor, GlassPass, Warming, warm};
pub use edge::{Edge, hard_scroll_edge, scroll_edge};
pub use env::Env;
pub use group::{Group, Piece};
pub use material::{BODY_CONTRAST, Glass, SYMBOL_CONTRAST, Variant};
pub use render::MAX_PIECES;
pub use selection::Selection;
pub use stage::Stage;

#[cfg(doc)]
#[doc = include_str!("../DESIGN.md")]
pub mod designing {}

/// The examples of the README, so that they are compiled with the documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

/// A piece whose element is thrown away would be a control that never shows, and nothing would say
/// so.
///
/// ```compile_fail
/// #![deny(unused_must_use)]
/// use rune::Color;
/// use rusty_glass::{Glass, Stage};
///
/// let stage = Stage::new();
/// let mut group = stage.group("tools");
/// group.piece("play", Glass::regular(Color::WHITE, Color::BLACK)).el();
/// ```
#[cfg(doctest)]
struct ForgottenElement;
