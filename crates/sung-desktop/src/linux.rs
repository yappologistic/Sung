//! Linux: everything goes over D-Bus.

mod metadata;
mod mpris;
mod notices;
mod power;
mod remote;
mod service;
mod tray;

pub use mpris::Presence;
pub use notices::tell;
pub use remote::{follow, pass_on, status};
pub use zbus::Error;
