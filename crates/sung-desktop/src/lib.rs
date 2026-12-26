//! Sung's place in the desktop. [`Mpris`] lets media keys, the shell's player controls and
//! tools like `playerctl` see what plays and steer it. What they see comes from a [`Board`] the
//! engine writes on, so it is right whether or not a window is being drawn. The same connection
//! says in a notification which song has begun, if the person wants that. [`pass_on`] is the other
//! side: it steers a player that is there already. [`tell`] is for a program that cannot start.

mod board;
mod mpris;
mod notices;
mod service;
mod view;

pub use board::Board;
pub use mpris::{Identity, Mpris, pass_on};
pub use notices::tell;
pub use zbus::Error;
