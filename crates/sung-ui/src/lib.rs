//! The pieces the screens are made of.
//!
//! Each is a function or a small builder that takes a [`Theme`](sung_theme::Theme) and gives
//! back an element. They know Material's measurements and nothing about music: a row has a
//! leading element and two lines, not a song. The caller chains its own handlers, so nothing
//! here names an application's state.
//!
//! Every control has a key, a name for a screen reader, a target of 48, and shows hover, press
//! and keyboard focus without the view being built again.
//!
//! Everything here belongs to the interface thread. The one part that keeps something between
//! frames is [`Covers`], and its bound is stated there.

mod button;
mod chip;
mod cover;
mod covers;
mod cut;
mod dialog;
mod early;
mod field;
mod focus;
mod handle;
mod list;
mod loading;
mod menu;
mod nav;
mod play;
mod row;
mod scroll;
mod settings;
mod slider;
mod swatch;
mod weight;
mod wheel;
mod words;

pub use button::{Button, IconButton, Look};
pub use chip::{assist_chip, chip, chip_with, suggestion_chip};
pub use cover::{Cover, playing_bars};
pub use covers::{Covers, Fetch, Picture};
pub use cut::{cut, cut_shader};
pub use dialog::{dialog, scrolls, shade};
pub use field::{Field, TextField};
pub use focus::{ring, ring_on};
pub use handle::{column_handle, pane_handle};
pub use list::{Rows, rows};
pub use loading::{loading, loading_in};
pub use menu::{Inks, Item, menu, menu_height, menu_height_in};
pub use nav::{bar_item, bar_marker, bar_sign, rail_item, rail_marker, side_marker};
pub use play::{Play, outline};
pub use row::{Aside, Head, Line, Row};
pub use scroll::scroll;
pub use settings::{
    checkbox, group, segmented, segments, setting, setting_over, switch, switch_decided,
};
pub use slider::{Place, REST, Slider, Swell, value_at};
pub use swatch::swatch;
pub use weight::{set_bolder, weighed};
pub use wheel::Wheel;
pub use words::{blank, heading, line, message, paragraph, runs_left};
