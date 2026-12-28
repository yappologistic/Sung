//! Where the window is, and that the next one opens there.
//!
//! Under Wayland the desktop places windows, and tells nobody where. Elsewhere this does it.

use std::time::{Duration, Instant};

use rune::{Tx, WakeKey, WindowPlacement};
use sung_state::Place;
use sung_theme::metrics;

use crate::App;

/// The size of the window the first time, in points.
const SIZE: (f32, f32) = (1200.0, 800.0);

/// The wake of this module.
const PLACE: WakeKey = WakeKey::new(31);

/// How long the window has to stay before its place is kept: not each one it has while it is moved.
const AFTER: Duration = Duration::from_secs(1);

/// A place that is still to be kept, and since when the window is there.
pub(crate) type Owed = Option<(Place, Instant)>;

/// Opens the window where the last one was, or in the middle of the screen, and no larger than fits
/// there.
pub(crate) fn placed(window: rune::App<App>, last: Option<Place>) -> rune::App<App> {
    let window = window
        .on_placement(moved)
        .on_quit(|app, _| app.keep_place());
    let Some(last) = last else {
        // Under X11 the window manager knows better.
        return if cfg!(target_os = "linux") {
            window
        } else {
            window.centered()
        };
    };
    window.window_placement(WindowPlacement {
        position: last.at,
        content_size: fitted(last),
        scale: last.scale,
        maximized: last.is_maximized,
        ..WindowPlacement::default()
    })
}

/// The size to open with if there was no window before.
pub(crate) fn size() -> (f32, f32) {
    fit(SIZE, room((0, 0), 1.0))
}

/// Its size in pixels, now that the screen may be another one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a window has some thousand pixels"
)]
fn fitted(last: Place) -> (u32, u32) {
    let points = |pixels: u32| (f64::from(pixels) / last.scale) as f32;
    let pixels = |points: f32| (f64::from(points) * last.scale).round() as u32;
    let size = (points(last.size.0), points(last.size.1));
    let (width, height) = fit(size, room(last.at, last.scale));
    (pixels(width), pixels(height))
}

/// As much of `size` as there is room for, but never less than a window needs.
fn fit(size: (f32, f32), room: Option<(f32, f32)>) -> (f32, f32) {
    let (width, height) = room.unwrap_or(size);
    let least = metrics::WINDOW_MIN;
    (
        size.0.min(width).max(least.0),
        size.1.min(height).max(least.1),
    )
}

#[cfg(not(target_os = "linux"))]
fn room(at: (i32, i32), scale: f64) -> Option<(f32, f32)> {
    sung_native::screen::room(at, scale)
}

/// The desktop sees to it that a window fits.
#[cfg(target_os = "linux")]
fn room(_: (i32, i32), _: f64) -> Option<(f32, f32)> {
    None
}

/// Where the next window is to be, if this one is like that. One that is minimized or fills the
/// whole screen is somewhere only for a while.
fn place(now: &WindowPlacement) -> Option<Place> {
    let (at, size) = now.restore.unwrap_or((now.position, now.content_size));
    let place = Place {
        at,
        size,
        scale: now.scale,
        is_maximized: now.maximized,
    };
    (!now.minimized && !now.full_screen && place.is_sound()).then_some(place)
}

/// The window was moved, or is of another size. Nothing in it changes by that.
fn moved(app: &mut App, now: WindowPlacement, tx: &mut Tx) -> bool {
    if let Some(place) = place(&now) {
        app.place = Some((place, Instant::now()));
        tx.wake_after_key(PLACE, AFTER);
    }
    false
}

impl App {
    /// Keeps where the window is, once it has been there for a while.
    pub(crate) fn settle(&mut self, tx: &mut Tx) {
        let Some((_, since)) = self.place else {
            return;
        };
        let left = AFTER.saturating_sub(since.elapsed());
        if left.is_zero() {
            self.keep_place();
        } else {
            tx.wake_after_key(PLACE, left);
        }
    }

    fn keep_place(&mut self) {
        if let Some((place, _)) = self.place.take() {
            self.engine.keep_place(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(position: (i32, i32), content_size: (u32, u32)) -> WindowPlacement {
        WindowPlacement {
            position,
            content_size,
            scale: 1.5,
            ..WindowPlacement::default()
        }
    }

    #[test]
    fn a_window_is_kept_as_it_goes_back_to() {
        let free = place(&at((-40, 30), (1800, 1200))).unwrap();
        assert_eq!(
            (free.at, free.size, free.is_maximized),
            ((-40, 30), (1800, 1200), false)
        );
        let filling = WindowPlacement {
            maximized: true,
            restore: Some(((10, 20), (900, 800))),
            ..at((-12, -12), (2560, 1400))
        };
        let filling = place(&filling).unwrap();
        assert_eq!(
            (filling.at, filling.size, filling.is_maximized),
            ((10, 20), (900, 800), true)
        );
    }

    #[test]
    fn where_it_is_only_for_a_while_is_not_kept() {
        let minimized = WindowPlacement {
            minimized: true,
            ..at((-32000, -32000), (160, 28))
        };
        let full_screen = WindowPlacement {
            full_screen: true,
            ..at((0, 0), (2560, 1440))
        };
        assert_eq!(place(&minimized), None);
        assert_eq!(place(&full_screen), None);
        assert_eq!(place(&at((0, 0), (0, 0))), None);
    }

    #[test]
    fn a_window_is_no_larger_than_there_is_room_and_no_smaller_than_it_needs() {
        assert_eq!(fit(SIZE, None), SIZE);
        assert_eq!(fit(SIZE, Some((1920.0, 1000.0))), SIZE);
        assert_eq!(fit(SIZE, Some((1264.0, 633.0))), (1200.0, 633.0));
        assert_eq!(fit(SIZE, Some((200.0, -5.0))), metrics::WINDOW_MIN);
    }
}
