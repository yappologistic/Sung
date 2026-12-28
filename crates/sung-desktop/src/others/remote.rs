//! Steering and following the player from bars and scripts. Whoever calls sends one line of JSON,
//! and gets one about what plays when it is done, or one at every change.

use std::io::{self, Write};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use sung_model::Command;
use sung_native::line::{Door, Line, Opening};

use crate::identity::Identity;
use crate::order::{self, CLOSED, Order};
use crate::view::View;

/// How long either side waits for the other.
const ANSWER: Duration = Duration::from_secs(2);
/// The most bytes of a line. The longest that can be asked for is one with words, and those come
/// from a command line.
const LONGEST: usize = 1 << 18;
/// The most who follow at a time.
const FOLLOWERS: usize = 64;
/// How long a player that does not run is waited for before it is called again. Its beginning is
/// heard, so this is only for when that was missed.
const AGAIN: Duration = Duration::from_secs(30);

/// What a caller wants.
#[derive(Debug, Deserialize, Serialize)]
enum Ask {
    /// To know what plays.
    Status,
    /// To know it now and at every change.
    Follow,
    /// To have something done.
    Do(Order),
}

/// The side of the player.
pub(super) struct Remote {
    view: Arc<RwLock<View>>,
    send: Arc<dyn Fn(Command) + Send + Sync>,
    followers: Mutex<Vec<Line>>,
}

impl Remote {
    pub(super) fn new(view: Arc<RwLock<View>>, send: Arc<dyn Fn(Command) + Send + Sync>) -> Self {
        Self {
            view,
            send,
            followers: Mutex::default(),
        }
    }

    /// Answers one after the other until the door is closed.
    pub(super) fn serve(&self, door: &mut Door) {
        while let Some(caller) = door.wait() {
            // One that makes no sense or does not wait gets no answer.
            let _ = self.answer(caller);
        }
    }

    fn answer(&self, mut caller: Line) -> io::Result<()> {
        let Some(asked) = caller.receive(LONGEST, Some(ANSWER))? else {
            return Ok(());
        };
        match serde_json::from_str(&asked)? {
            Ask::Status => {}
            Ask::Do(order) => order.give(&self.view, &*self.send),
            Ask::Follow => {
                // Whoever comes while something changes gets it here, from [`Remote::look`], or
                // twice, but never not at all.
                let mut followers = self.followers.lock();
                followers.retain(Line::is_open);
                if followers.len() < FOLLOWERS {
                    caller.send(&order::line(&self.view.read()), ANSWER)?;
                    followers.push(caller);
                }
                return Ok(());
            }
        }
        caller.send(&order::line(&self.view.read()), ANSWER)
    }

    /// Tells those who follow what is new. One who has not read for so long that no more fits is
    /// let go. If it is still there, it calls again and gets what plays by then.
    pub(super) fn look(&self, now: &View, before: &View) {
        let mut followers = self.followers.lock();
        if !followers.is_empty() && order::differ(now, before) {
            let line = order::line(now);
            followers.retain_mut(|follower| follower.send(&line, Duration::ZERO).is_ok());
        }
    }
}

/// Calls the player and says what is wanted.
fn call(name: &str, ask: &Ask) -> io::Result<Line> {
    let mut line = Line::call(name, ANSWER)?;
    line.send(&serde_json::to_string(ask)?, ANSWER)?;
    Ok(line)
}

/// What it answers. `None` if there is none that does.
fn ask(name: &str, ask: &Ask) -> Option<String> {
    let answer = call(name, ask).and_then(|mut line| line.receive(LONGEST, Some(ANSWER)));
    answer.ok().flatten()
}

/// Has the player that runs, or the one with the name at `address`, do something. Returns whether
/// there was one that answered.
pub fn pass_on(identity: Identity, address: Option<&str>, order: &Order) -> bool {
    ask(super::name(identity, address), &Ask::Do(order.clone())).is_some()
}

/// One line of JSON about what plays there.
pub fn status(identity: Identity, address: Option<&str>) -> String {
    ask(super::name(identity, address), &Ask::Status).unwrap_or_else(|| CLOSED.to_owned())
}

/// Writes such a line to `out` now and at every change, and goes on when the player ends and
/// begins again. Returns when nobody reads `out` any more.
pub fn follow(identity: Identity, address: Option<&str>, out: &mut impl Write) -> io::Result<()> {
    let name = super::name(identity, address);
    let mut say = order::each_once(out);
    let mut opening = Opening::watch(name)?;
    loop {
        opening.forget();
        // One that ends or lets go is called again at once, and only if nobody is there any more
        // it is closed.
        while hear(name, &mut say)? {}
        say(CLOSED)?;
        opening.wait(AGAIN);
    }
}

/// Passes on what the player says until it ends. Returns whether it said anything, and fails only
/// if `say` does.
fn hear(name: &str, say: &mut impl FnMut(&str) -> io::Result<()>) -> io::Result<bool> {
    let Ok(mut line) = call(name, &Ask::Follow) else {
        return Ok(false);
    };
    let mut has_said = false;
    // The first comes soon or never, the others when something changes.
    let mut within = Some(ANSWER);
    while let Ok(Some(now)) = line.receive(LONGEST, within) {
        say(&now)?;
        has_said = true;
        within = None;
    }
    Ok(has_said)
}
