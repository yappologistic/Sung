//! Material 3: colour, type, shape, motion, elevation, states and window classes, and the way from
//! them to glass.
//!
//! Material says what an app looks like. Glass is what the few parts that float over it are made of:
//! the bars, the buttons over content, a menu. Both take their colours from one [`Scheme`], which
//! comes from a single seed colour.
//!
//! ```
//! use rune::{Color, el, text};
//! use rusty_glass::material3::{Role, Seed, Style, shape, type_scale};
//!
//! let scheme = Seed::new(Color::srgb(0x0067_50a4))
//!     .style(Style::Vibrant)
//!     .scheme(true);
//!
//! // Material: the page, and a card on it.
//! let card = el()
//!     .fill(scheme.surface_container_low)
//!     .radius(shape::MEDIUM)
//!     .child(text("Title").font(type_scale::TITLE_MEDIUM).color(scheme.on_surface));
//! // Glass: a bar over the page, its button for the one action that matters, and a tinted chip.
//! let bar = scheme.glass();
//! let button = scheme.glass_icon_prominent();
//! let chip = scheme.fill(Role::SecondaryContainer).glass();
//! # let _ = (card, bar, button, chip);
//! ```
//!
//! # Which Material
//!
//! Colours follow the 2025 specification, the one of Material 3 Expressive, for phones, as
//! [material-color-utilities](https://github.com/material-foundation/material-color-utilities)
//! computes it with `specVersion: '2025'`. There [`Style::Monochrome`] and [`Style::Content`] still
//! go by the rules of 2021, and so they do here. Every role is the same colour in eight bits a
//! channel. Type, shape, motion, elevation and states are the tokens of `androidx.compose.material3`,
//! and each module names its file.
//!
//! Material's components are in [`components`](crate::components), and their colours are roles of
//! the scheme: a token such as "the container of a filled button" is one of them, and [`Role`] has
//! the pairs that something stands on.

mod elevation;
mod glass;
mod hct;
mod motion;
mod scheme;
pub mod shape;
mod spec;
pub mod state;
pub mod type_scale;
mod window;

pub use elevation::Elevation;
pub use glass::{Fill, Role};
pub use hct::{Hct, TonalPalette};
pub use motion::MotionScheme;
pub use scheme::{Scheme, Seed, Style};
pub use window::WindowClass;
