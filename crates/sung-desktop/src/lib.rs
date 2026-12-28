//! Sung's place in the desktop. [`Presence`] lets media keys, the shell's player controls and
//! tools like `playerctl` see what plays and steer it. What they see comes from a [`Board`] the
//! engine writes on, so it is right whether or not a window is being drawn. The same connection
//! says in a notification which song has begun, if the person wants that, and has a second interface
//! for bars and scripts, which knows what MPRIS has no words for. [`pass_on`], [`status`] and
//! [`follow`] are the other side: they steer a player that is there already and tell what it plays.
//! A sign in the tray stands for a player whose window may be closed. [`tell`] is for a program that
//! cannot start. The same thread keeps the computer awake while music plays and hears when it runs
//! on its battery, where a person wants that.

#![cfg_attr(
    not(target_os = "linux"),
    expect(
        dead_code,
        reason = "the controls, the tray and the notices of these systems follow"
    )
)]

mod board;
mod identity;
#[cfg(target_os = "linux")]
mod linux;
mod order;
#[cfg(not(target_os = "linux"))]
mod others;
mod saying;
mod sign;
mod telling;
mod view;

pub use board::Board;
pub use identity::Identity;
#[cfg(target_os = "linux")]
pub use linux::{Error, Presence, follow, pass_on, status, tell};
pub use order::{Order, Step, Switch, Wish};
#[cfg(not(target_os = "linux"))]
pub use others::{Error, Presence, follow, pass_on, status, tell};
pub use sign::{Entry, Hands, LINES, Said};
