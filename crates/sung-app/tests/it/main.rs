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
mod behind;
mod bounds;
mod choosing;
mod colour;
mod columns;
mod covers;
mod cut;
mod density;
#[cfg(target_os = "linux")]
mod desktop;
mod discover;
mod discs;
mod dressed;
#[cfg(target_os = "linux")]
mod ending;
mod fake;
mod filing;
mod filling;
mod finds;
mod first;
mod flying;
mod fold;
mod fonts;
mod handing;
mod heads;
mod home;
mod inside;
mod jumping;
mod keeping;
mod keyboard;
mod languages;
mod layout;
mod listening;
mod lyrics;
mod marker;
mod menus;
mod mini;
mod motion;
mod nav;
mod notice;
#[cfg(not(target_os = "linux"))]
mod outside;
mod packaging;
mod panes;
mod playlists;
mod pointer;
mod pulling;
mod queue;
mod ready;
mod rebinding;
mod renewing;
mod rig;
mod ring;
mod scenes;
mod screens;
mod scrolling;
mod search;
mod seasons;
mod settings;
mod sinking;
mod sizing;
mod soak;
mod sound;
mod sources;
mod staged;
mod still;
mod strips;
mod sweep;
mod taste;
mod telling;
mod tops;
mod tuning;
mod verses;
mod verses_move;
mod video;
mod viewer;
#[cfg(target_os = "linux")]
mod waking;
mod welcome;
mod widening;
