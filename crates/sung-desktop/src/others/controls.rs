//! The player controls of the system, given what a [`View`] says.

use std::sync::Arc;
use std::time::Instant;

use sung_model::Command;
use sung_native::media::{Asked, Controls, Now, Repeat, Song, State};

use super::presence::Give;
use crate::order;
use crate::view::View;

/// Sung in them, if the system lets it.
#[derive(Debug)]
pub(super) struct Player(Option<Controls>);

impl Player {
    pub(super) fn join(send: &Give) -> Self {
        let send = Arc::clone(send);
        Self(Controls::start(move |asked| send(command(asked))).ok())
    }

    /// Shows what is another than `before`. While a song merely plays nothing is.
    pub(super) fn look(&mut self, now: &View, before: &View) {
        let is_new =
            !now.same_metadata(before) || now.jumped_from(before) || told(now) != told(before);
        if let Some(controls) = &mut self.0
            && is_new
        {
            controls.show(&shown(now));
        }
    }
}

/// What there is besides the song and the place in it. A song that was being fetched begins to move
/// only when it is there, and until it is told the system has counted on.
fn told(now: &View) -> impl PartialEq + use<> {
    let shown = &now.snapshot;
    let order = (shown.player.shuffle, now.repeat());
    let moves = shown.player.clock.rate > 0.0;
    (now.status(), moves, shown.speed, shown.playable, order)
}

fn shown(now: &View) -> Now {
    let shown = &now.snapshot;
    let song = shown.player.track.as_ref().map(|track| {
        let album = track.album.as_ref().map(|album| album.title.to_string());
        Song {
            title: track.title.to_string(),
            artist: track.artist_line(),
            album: album.unwrap_or_default(),
            cover: now.art.clone(),
        }
    });
    Now {
        song,
        state: match now.status() {
            "Playing" => State::Playing,
            "Paused" => State::Paused,
            _ => State::Stopped,
        },
        at: now.position(Instant::now()),
        length: now.length(),
        rate: f64::from(shown.speed) / 100.0,
        can_play: shown.playable,
        shuffle: shown.player.shuffle,
        repeat: match shown.player.repeat {
            sung_model::Repeat::Off => Repeat::Off,
            sung_model::Repeat::All => Repeat::All,
            sung_model::Repeat::One => Repeat::One,
        },
    }
}

fn command(asked: Asked) -> Command {
    match asked {
        Asked::Play => Command::Resume,
        Asked::Pause => Command::Pause,
        Asked::Toggle => Command::Toggle,
        Asked::Next => Command::Next,
        Asked::Previous => Command::Previous,
        Asked::Seek(to) => Command::Seek(to),
        Asked::Shuffle(on) => Command::Shuffle(on),
        Asked::Repeat(repeat) => Command::Repeat(match repeat {
            Repeat::Off => sung_model::Repeat::Off,
            Repeat::All => sung_model::Repeat::All,
            Repeat::One => sung_model::Repeat::One,
        }),
        Asked::Rate(rate) => order::at_rate(rate),
    }
}
