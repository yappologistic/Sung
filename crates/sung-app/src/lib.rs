//! Sung's window.
//!
//! Everything drawn is a function of two things: the engine's last
//! [`Snapshot`](sung_model::Snapshot) and what this window remembers for itself, which is where
//! it is and what is open ([`App`]). What a person does becomes a
//! [`Command`](sung_model::Command). The engine is reached through one small trait, [`Engine`],
//! so the same screens run on invented data in tests.
//!
//! Nothing here blocks: pictures load on worker threads and everything else is the engine's.

mod actions;
mod animated;
mod app;
mod arranging;
mod asking;
mod background;
mod carrying;
mod choosing;
mod colour;
mod connect;
mod covering;
mod density;
mod desktop;
mod details;
mod dial;
mod engine;
mod facts;
mod files;
mod first;
pub mod fold;
mod folders;
mod grounds;
mod headed;
mod home;
mod jumping;
mod keys;
mod launch;
pub mod layout;
mod level;
mod lyrics;
mod menus;
mod mini;
mod moving;
pub mod nav;
mod needs;
mod notice;
mod overlays;
mod pages;
mod parts;
mod player;
mod playing;
mod pulling;
mod queue;
mod ready;
mod ring;
mod rules;
mod search;
mod sections;
mod sessions;
mod settings;
mod shaders;
mod shelving;
mod sinking;
mod sizing;
mod sliders;
mod songs;
mod sources;
mod statistics;
mod storage;
mod tending;
mod themes;
mod tops;
mod transport;
mod tuning;
mod verses;
mod view;
mod viewer;
mod volume;
mod welcome;
mod widening;
mod window;
mod wishes;
pub mod words;

pub use app::App;
pub use desktop::{OnDesktop, did_not_start, pass_on};
pub use engine::Engine;
pub use launch::Launch;
pub use ready::Scripts;
pub use shaders::shader_place;
pub use sung_desktop::Board;
pub use sung_state::Sight;
pub use window::{Bell, ID, TITLE, mini_window, run, spec, window};
