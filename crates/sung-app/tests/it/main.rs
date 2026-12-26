//! The interface, driven without a window: what is on screen, what a click or a key asks of the
//! engine, and that nothing is left running or kept.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod actions;
mod animated;
mod arranging;
mod audit;
mod bounds;
mod choosing;
mod colour;
mod covers;
mod cut;
mod density;
mod desktop;
mod discs;
mod ending;
mod fake;
mod first;
mod fold;
mod heads;
mod home;
mod jumping;
mod keyboard;
mod layout;
mod listening;
mod lyrics;
mod marker;
mod menus;
mod mini;
mod motion;
mod nav;
mod notice;
mod packaging;
mod panes;
mod playlists;
mod pointer;
mod pulling;
mod queue;
mod ready;
mod rig;
mod ring;
mod scenes;
mod screens;
mod scrolling;
mod search;
mod settings;
mod sinking;
mod sizing;
mod soak;
mod sources;
mod still;
mod telling;
mod tops;
mod tuning;
mod viewer;
mod welcome;
mod widening;
