//! The video of the song in place of its cover.
//!
//! The engine finds it, reads it and says which picture belongs to a moment; the sound is the
//! song's as ever. Here is said where the song is, and what comes back is drawn. Being asked is what
//! makes the video go on, so it is asked only while the page shows it: not behind another face, not
//! with the window away, not on a battery that is to be spared. A pause leaves the picture of where
//! the song is.
//!
//! Until the first picture is there the page stands as it does with the cover and its controls, and
//! so it does for a song without a video. Nothing is said about that.

use std::sync::Arc;
use std::time::Duration;

use rune::{El, Pixels, SurfaceFit, Tx, WakeKey, el};
use sung_language::tr;
use sung_model::{Scene, Showing, Status, Track, TrackId, Video};
use sung_theme::{metrics, motion, shape, space};

use crate::App;
use crate::layout::Layout;

/// How often it is asked while the picture of the moment is not there, and how long the wait for the
/// next one is at most, in seconds.
const STEP: f64 = 0.05;
/// How often while the video is still looked for.
const LOOK: f64 = 0.25;
/// As much of a video may be cut off so that it goes from edge to edge: with one of 16 to 9 this is
/// any screen from 4 to 3 to 2.2 to 1. Of others all is shown.
const CUT: f32 = 0.25;

/// The video on the page.
#[derive(Default)]
pub(crate) struct Screening {
    pixels: Pixels,
    /// Whose it is, the number of the picture that is on, and how large that is.
    on: Option<(TrackId, u64, [u32; 2])>,
    /// Where the song stood when its picture was there: while it does not go on, none is asked for.
    rests: Option<Duration>,
}

impl std::fmt::Debug for Screening {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screening")
            .field("on", &self.on)
            .field("rests", &self.rests)
            .finish_non_exhaustive()
    }
}

impl Screening {
    /// Takes a picture if it is another one and whole. Returns whether it is the first of a song,
    /// or of another shape than the last.
    fn take(&mut self, of: &TrackId, showing: &Showing) -> bool {
        let frame = &showing.frame;
        let last = self.on.as_ref();
        // The first is the one of this moment. Later the last one stays until that is there.
        let known = last.is_some_and(|(whose, number, _)| whose == of && *number == frame.number);
        if known || (last.is_none() && !showing.is_right) {
            return false;
        }
        let points = u64::from(frame.width) * u64::from(frame.height);
        if points == 0 || u64::try_from(frame.pixels.len()).ok() != points.checked_mul(4) {
            return false;
        }
        let size = [frame.width, frame.height];
        let alike = last.is_some_and(|(_, _, was)| *was == size);
        self.pixels
            .set_shared(frame.width, frame.height, Arc::clone(&frame.pixels));
        self.on = Some((of.clone(), frame.number, size));
        !alike
    }

    /// How much wider than high it is, if there is one.
    fn shape(&self) -> Option<f32> {
        let (_, _, [wide, high]) = self.on.as_ref()?;
        #[expect(clippy::cast_precision_loss, reason = "a few thousand")]
        Some(*wide as f32 / (*high).max(1) as f32)
    }
}

/// How large the video is in `room` with all of it to be seen.
fn within(shape: f32, room: [f32; 2]) -> [f32; 2] {
    let wide = room[0].min(room[1] * shape).max(1.0);
    [wide, wide / shape]
}

impl App {
    /// Whether there is a picture of the video to show.
    pub(super) fn has_screening(&self) -> bool {
        self.screening.on.is_some()
    }

    /// Whether the video is all there is to see behind the controls.
    pub(crate) fn is_video_wide(&self) -> bool {
        let layout = self.layout.get();
        self.seen() == Some(Scene::Film)
            && super::beside(&layout, self.full) <= 0.0
            && self.screening.shape().is_some_and(|shape| {
                let window = layout.width / layout.height.max(1.0);
                1.0 - (window / shape).min(shape / window) <= CUT
            })
    }

    /// Goes on with the video, with the song at `at`. Returns whether it appears or goes.
    pub(crate) fn screen(&mut self, at: Duration, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let player = &self.now.player;
        let wanted = self.full.is_some()
            && self.chosen_scene() == Scene::Film
            && player.video != Video::None
            && !self.now.saves_power();
        let of = player.track.as_ref().map(|track| track.id.clone());
        let of = of.filter(|_| wanted);
        let whose = self.screening.on.as_ref().map(|(whose, ..)| whose);
        let other = whose.is_some() && whose != of.as_ref();
        if other || !wanted {
            // The last song's, or one that is not wanted any more. Its picture is let go of too.
            self.screening = Screening::default();
        }
        let wide = self.layout.get().class.panes() > 1;
        let faces = wide || self.full == Some(crate::app::Face::Cover);
        // A hand that moves the song along would have the video begin anew at every place.
        let seen = faces && tx.window_visible() && !self.transport.is_held();
        let Some(of) = of.filter(|_| seen) else {
            return other;
        };
        let rate = match player.status {
            Status::Playing => player.clock.rate.max(0.0),
            _ => 0.0,
        };
        if rate <= 0.0 && self.screening.rests == Some(at) {
            return other;
        }
        let there = player.video == Video::There;
        let showing = self.engine.watch(at, rate);
        let is_right = showing.as_ref().is_some_and(|showing| showing.is_right);
        self.screening.rests = (rate <= 0.0 && is_right).then_some(at);
        if self.screening.rests.is_none() {
            let next = showing.as_ref().filter(|_| is_right);
            let next = next.and_then(|showing| showing.next);
            let wait = match next {
                Some(next) => next.saturating_sub(at).as_secs_f64() / f64::from(rate),
                None if there => STEP,
                None => LOOK,
            };
            tx.wake_at_key(key, clock + wait.min(LOOK));
        }
        let showing = showing.filter(|_| there);
        showing.is_some_and(|showing| self.screening.take(&of, &showing)) | other
    }
}

/// The video: from edge to edge where little of it is lost by that, and otherwise all of it in the
/// room above the bar and `beside` the words.
pub(super) fn view(app: &App, track: &Track, beside: f32) -> El {
    let layout = app.layout.get();
    let picture = el()
        .key("video")
        .role("img")
        .label(tr!("Video of {title}", title = track.title))
        .pixels_fit(&app.screening.pixels, SurfaceFit::Fill);
    if app.is_video_wide() {
        return picture.absolute(0.0, 0.0).w_full().h_full();
    }
    let [x, y, wide, high] = stands(&layout, app.screening.shape().unwrap_or(1.0), beside);
    picture
        .absolute(x, y)
        .size(wide, high)
        .radius(shape::LARGE)
        .motion(motion::DEFAULT_SPATIAL)
}

/// Where that is: its left and top side, and its size.
fn stands(layout: &Layout, shape: f32, beside: f32) -> [f32; 4] {
    let compact = layout.compact();
    let edge = if compact {
        layout.class.margin()
    } else {
        space::HUGE
    };
    let taken = if beside > 0.0 {
        beside + space::HUGE
    } else {
        0.0
    };
    let room = [
        layout.width - taken - 2.0 * edge,
        layout.height - metrics::HEADER - layout.floating() - space::L,
    ];
    let [wide, high] = within(shape, room);
    [
        (edge + (room[0] - wide) * 0.5).round(),
        (metrics::HEADER + (room[1] - high) * 0.5).round(),
        wide.round(),
        high.round(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_it_is_in_the_room() {
        for (shape, room) in [
            (1.78, [800.0, 600.0]),
            (0.56, [800.0, 600.0]),
            (1.0, [90.0, 40.0]),
        ] {
            let [wide, high] = within(shape, room);
            assert!(wide <= room[0] + 0.1 && high <= room[1] + 0.1);
            assert!((wide / high - shape).abs() < 0.01);
            let full = (wide - room[0]).abs() < 0.1 || (high - room[1]).abs() < 0.1;
            assert!(full, "as large as it can be");
        }
    }
}
