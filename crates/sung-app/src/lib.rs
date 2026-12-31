//! Sung's window.
//!
//! Everything drawn is a function of two things: the engine's last
//! [`Snapshot`](sung_model::Snapshot) and what this window remembers for itself, which is where
//! it is and what is open ([`App`]). What a person does becomes a
//! [`Command`](sung_model::Command). The engine is reached through one small trait, [`Engine`],
//! so the same screens run on invented data in tests.
//!
//! Nothing here blocks: pictures load on worker threads and everything else is the engine's.

mod about;
mod actions;
mod animated;
mod app;
mod arranging;
mod asking;
mod background;
#[cfg(target_os = "macos")]
mod bar;
mod carrying;
mod choosing;
mod colour;
mod columns;
mod connect;
mod covering;
mod density;
mod desktop;
mod details;
mod dial;
mod discover;
mod earlier;
mod engine;
mod facts;
mod files;
mod filing;
mod finds;
mod first;
mod flying;
pub mod fold;
mod folders;
mod following;
mod grounds;
mod handing;
mod headed;
mod home;
mod inside;
mod jumping;
mod keeping;
mod keys;
mod launch;
pub mod layout;
mod lettering;
mod level;
mod lifting;
mod lyrics;
mod marking;
mod menus;
mod mini;
mod moving;
pub mod nav;
mod needs;
mod notice;
mod offers;
mod others;
mod overlays;
mod pages;
mod parts;
mod picking;
mod placing;
mod player;
mod playing;
mod podcasts;
mod proxy;
mod pulling;
mod queue;
mod ready;
mod rebinding;
mod renewing;
mod resting;
mod ring;
mod rising;
mod rules;
mod search;
mod season;
mod sections;
mod sessions;
mod settings;
#[cfg(target_os = "linux")]
mod shaders;
mod sheet;
mod shelving;
mod shine;
mod sinking;
mod sizing;
mod sliders;
mod songs;
mod sounds;
mod sources;
mod speaking;
mod stage;
mod statistics;
mod storage;
mod sweep;
mod swell;
mod taste;
mod tending;
mod themes;
mod tone;
mod tops;
mod transport;
#[cfg(not(target_os = "linux"))]
mod tray;
mod tuning;
mod verses;
mod view;
mod viewer;
mod volume;
#[cfg(target_os = "linux")]
mod waking;
mod welcome;
mod widening;
mod window;
mod wishes;
pub mod words;
mod zone;

pub use app::App;
#[cfg(target_os = "macos")]
pub use desktop::show;
pub use desktop::{OnDesktop, did_not_start, follow, pass_on, quit, status};
pub use engine::Engine;
pub use launch::Launch;
pub use proxy::proxied;
pub use ready::Scripts;
#[cfg(target_os = "linux")]
pub use shaders::{Drawing, for_the_driver};
pub use sung_desktop::{Board, Chat, Discord};
pub use sung_state::{Place, Sight};
#[cfg(target_os = "linux")]
pub use waking::read_ahead;
pub use window::{Bell, ID, TITLE, mini_window, run, spec, window};
