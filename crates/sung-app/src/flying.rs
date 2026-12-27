//! A song that is put somewhere goes there: a small copy of its cover parts from the row and glides
//! to where the song will be found, the queue or the library.
//!
//! It answers "where did it go?" and nothing else, so it starts only where the row is in sight and
//! ends only at a button that is. The way is one spring of the theme, as that of the volume when it
//! parts from the bar, a little bowed, and the button takes it with a small push. Nothing waits for
//! it: the song is in the queue already, and what is under it can be pressed.

use std::cell::RefCell;

use rune::{Cx, El, Live, Tx, WakeKey, el};
use sung_model::{Art, Command, Edit, TrackId};
use sung_theme::{motion, shape};

use crate::App;
use crate::nav::Destination;
use crate::parts::cover;
use crate::ring::Pose;

/// So many are on their way at once. Another one takes the place of the oldest.
const MOST: usize = 4;
/// How large it is where it arrives, in points: a glyph's worth.
const SMALL: f32 = 18.0;
/// The way bows by this share of its length, and by no more than this many points.
const BOW: (f32, f32) = (0.14, 72.0);
/// From here on it goes into the button.
const NEAR: f32 = 0.86;
/// How far the button gives way.
const PUSH: f32 = 0.16;
/// How fast that push begins, in shares of it a second: the button is out within three pictures.
const SPEED: f32 = 14.0;
/// A longer wait than this was no pause between two pictures, and nothing is made up for it.
const LONGEST: f64 = 0.05;

/// Where a song goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    /// Among the liked ones.
    Library,
    /// Into the queue.
    Queue,
}

impl Goal {
    /// The buttons that lead there. The first that is in sight is meant.
    fn buttons(self) -> &'static [&'static str] {
        match self {
            Self::Library => &["rail Library", "nav Library"],
            Self::Queue => &["bar queue", "bar cover"],
        }
    }
}

/// One on its way.
#[derive(Debug)]
struct Flight {
    number: u64,
    art: Option<Art>,
    goal: Goal,
    /// The middle of the cover in its row, and how large it is there.
    from: [f32; 3],
    to: [f32; 2],
    way: Pose,
    offset: Live<[f32; 2]>,
    scale: Live<f32>,
    opacity: Live<f32>,
}

/// How far a button has given way.
#[derive(Debug)]
struct Push {
    pose: Pose,
    scale: Live<f32>,
}

impl Default for Push {
    fn default() -> Self {
        Self {
            pose: Pose::default(),
            scale: Live::new(1.0),
        }
    }
}

/// All that are on their way.
#[derive(Debug, Default)]
pub(crate) struct Flying {
    /// What was sent since the window was drawn last: which song, and where to.
    sent: RefCell<Vec<(TrackId, Option<Art>, Goal)>>,
    flights: RefCell<Vec<Flight>>,
    count: std::cell::Cell<u64>,
    /// The button of the library and that of the queue.
    pushed: [Push; 2],
    last: Option<f64>,
}

/// Where it is at this share of its way, and how large.
fn place([x, y, size]: [f32; 3], [to_x, to_y]: [f32; 2], way: f32) -> ([f32; 2], f32) {
    let (wide, high) = (to_x - x, to_y - y);
    let bow =
        (wide.hypot(high) * BOW.0).min(BOW.1) * (way.clamp(0.0, 1.0) * std::f32::consts::PI).sin();
    let at = [x + wide * way, y + high * way - bow];
    (at, size + (SMALL - size) * way.clamp(0.0, 1.0))
}

impl App {
    /// Notices that a song is sent somewhere. Only one that the person sees leaving is shown, and
    /// a list of them would be a swarm.
    pub(crate) fn see_off(&self, command: &Command) {
        // The mini player has no rows, and the songs would set out once the window is back.
        if !self.now.settings.stage.flights || self.still() || self.mini.open {
            return;
        }
        let (track, goal) = match command {
            Command::Edit(Edit::Like(track, true)) => (track, Goal::Library),
            Command::Enqueue(tracks) | Command::PlayNext(tracks) => match tracks.as_slice() {
                [track] => (track, Goal::Queue),
                _ => return,
            },
            _ => return,
        };
        let mut sent = self.flying.sent.borrow_mut();
        sent.push((track.id.clone(), track.art.clone(), goal));
    }

    /// Moves them on. Returns whether the window has to be drawn again.
    pub(crate) fn fly(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let flying = &mut self.flying;
        let sent = !flying.sent.get_mut().is_empty();
        let flights = flying.flights.get_mut();
        let pushed = |push: &Push| push.pose.at.abs() + push.pose.speed.abs() > 0.0;
        if !sent && flights.is_empty() && !flying.pushed.iter().any(pushed) {
            flying.last = None;
            return false;
        }
        let passed = flying.last.map_or(0.0, |last| clock - last);
        #[expect(clippy::cast_possible_truncation, reason = "a twentieth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let before = flights.len();
        flights.retain_mut(|flight| {
            let was = flight.way.at;
            let goes = flight.way.go(motion::DEFAULT_SPATIAL, 1.0, passed);
            let way = flight.way.at;
            let (at, size) = place(flight.from, flight.to, way);
            let half = flight.from[2] * 0.5;
            flight.offset.set([at[0] - half, at[1] - half]);
            flight.scale.set(size / flight.from[2]);
            flight
                .opacity
                .set(((1.0 - way) / (1.0 - NEAR)).clamp(0.0, 1.0));
            if was < NEAR
                && way >= NEAR
                && let Some(push) = flying.pushed.get_mut(flight.goal as usize)
            {
                push.pose.speed = SPEED;
            }
            // Past its end the spring only swings, and it is not to be seen any more.
            goes && way < 1.0
        });
        for Push { pose, scale } in &mut flying.pushed {
            pose.go(motion::FAST_SPATIAL, 0.0, passed);
            scale.set(1.0 + PUSH * pose.at);
        }
        flying.last = Some(clock);
        tx.wake_at_key(key, clock);
        sent || flying.flights.get_mut().len() != before
    }

    /// `button`, which gives way when a song arrives there.
    pub(crate) fn takes(&self, goal: Goal, button: El) -> El {
        if self.now.settings.stage.flights {
            match self.flying.pushed.get(goal as usize) {
                Some(push) => button.live_scale(&push.scale),
                None => button,
            }
        } else {
            button
        }
    }
}

/// The button of a destination, which takes the songs that go there.
pub(crate) fn arrives(app: &App, to: Destination, button: El) -> El {
    if to == Destination::Library {
        app.takes(Goal::Library, button)
    } else {
        button
    }
}

/// Those on their way, over everything. The ones that were sent since the last picture set out.
pub(crate) fn layer(app: &App, cx: &mut Cx<App>) -> Option<El> {
    let sent = std::mem::take(&mut *app.flying.sent.borrow_mut());
    let mut flights = app.flying.flights.borrow_mut();
    for (id, art, goal) in sent {
        let row = cx.window_layout(&format!("song {}", id.0));
        let mut buttons = goal.buttons().iter();
        let button = buttons.find_map(|key| cx.window_layout(key));
        let (Some([x, y, _, high]), Some([to_x, to_y, wide, deep])) = (row, button) else {
            continue;
        };
        let size = app.tall_row().cover;
        let margin = app.layout.get().class.margin();
        let from = [x + margin + size * 0.5, y + high * 0.5, size];
        // A row that is scrolled away is not one the person sees.
        if y + high < 0.0 || y > app.layout.get().height {
            continue;
        }
        let number = app.flying.count.get();
        app.flying.count.set(number + 1);
        if flights.len() == MOST {
            flights.remove(0);
        }
        flights.push(Flight {
            number,
            art,
            goal,
            from,
            to: [to_x + wide * 0.5, to_y + deep * 0.5],
            way: Pose::default(),
            offset: Live::new([from[0] - size * 0.5, from[1] - size * 0.5]),
            scale: Live::new(1.0),
            opacity: Live::new(1.0),
        });
    }
    if flights.is_empty() {
        return None;
    }
    let covers = flights.iter().map(|flight| {
        el().key(format!("flight {}", flight.number))
            .absolute(0.0, 0.0)
            .live_offset(&flight.offset)
            .live_scale(&flight.scale)
            .live_opacity(&flight.opacity)
            .shadow(4.0, 16.0, rune::Color::BLACK.alpha(0.24))
            .radius(shape::SMALL)
            .child(cover(app, flight.art.as_ref(), flight.from[2]))
    });
    Some(
        el().key("flying")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .inert()
            .a11y_hidden()
            .children(covers),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_as_its_cover_and_ends_in_the_button() {
        let (from, to) = ([300.0, 500.0, 48.0], [40.0, 160.0]);
        assert_eq!(place(from, to, 0.0), ([300.0, 500.0], 48.0));
        let (at, size) = place(from, to, 1.0);
        assert!((at[0] - 40.0).abs() < 0.01 && (at[1] - 160.0).abs() < 0.01);
        assert!((size - SMALL).abs() < 0.01);
        // On its way it is over the straight line, and no further than it may be.
        let (at, _) = place(from, to, 0.5);
        assert!(at[1] < 330.0 && at[1] >= 330.0 - BOW.1, "{at:?}");
    }
}
