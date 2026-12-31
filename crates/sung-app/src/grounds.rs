//! The colours of a cover behind the head of its page.
//!
//! The windows are plain and covers bring the colour. On the page of an album or a playlist its
//! cover does so for the whole head, as it does for the now playing page, and is gone where the
//! songs begin.

use std::cell::RefCell;
use std::collections::VecDeque;

use rune::{Color, El, SurfaceFit, el};
use sung_model::Art;
use sung_theme::{metrics, motion};

use crate::App;
use crate::background::Background;

/// Covers whose colours are kept: the page, the one it came from, and one more on its way out.
const KEPT: usize = 3;
/// The colours are taken from a cover this large, as those of the now playing page are.
const SAMPLE: f32 = metrics::PLAYER_COVER;
/// Pieces of the fade, too short to be told from a curve.
const STOPS: u8 = 8;

/// The colours of the covers whose pages were shown last.
pub(crate) type Grounds = RefCell<VecDeque<(String, Background)>>;

/// The colours of `art` for the first `high` points of a page. Nothing without a cover, or until it
/// is there, and nothing where contrast comes before colour.
pub(crate) fn ground(app: &App, art: Option<&Art>, high: f32) -> Option<El> {
    let t = app.theme();
    // Nor on the backdrop of the whole window, which has the colours of what plays, or where the
    // desktop shows through: it would end in a solid surface.
    if app.glass.env().increased_contrast || app.shines_through() {
        return None;
    }
    let address = &*art?.0;
    let image = Some(app.covers.song(address, SAMPLE, app.scale.get()));
    let mut grounds = app.grounds.borrow_mut();
    let kept = latest(&mut grounds, address)?;
    kept.follow(Some(address), image.as_deref(), t.dark);
    let (name, pixels) = kept.picture()?;
    let fade: Vec<(f32, Color)> = (0..=STOPS)
        .map(|step| {
            let down = f32::from(step) / f32::from(STOPS);
            (down, t.surface.alpha(down * down * (3.0 - 2.0 * down)))
        })
        .collect();
    Some(
        el().key(format!("ground {name} {}", t.dark))
            .absolute(0.0, 0.0)
            .w_full()
            .h(high)
            .inert()
            .a11y_hidden()
            .pixels_fit(pixels, SurfaceFit::Stretch)
            .child(
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .linear_gradient(std::f32::consts::PI, fade),
            )
            .transition(motion::over(motion::SLOW_EFFECTS)),
    )
}

/// What is kept for `address`, which is the latest from now on. The oldest goes for a new one.
fn latest<'a>(
    grounds: &'a mut VecDeque<(String, Background)>,
    address: &str,
) -> Option<&'a mut Background> {
    let at = grounds.iter().position(|(of, _)| of == address);
    let kept = at.and_then(|at| grounds.remove(at));
    grounds.push_front(kept.unwrap_or_else(|| (address.to_owned(), Background::default())));
    grounds.truncate(KEPT);
    grounds.front_mut().map(|(_, kept)| kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_covers_shown_last_are_kept_and_no_more() {
        let mut grounds = VecDeque::new();
        for i in 0..50 {
            latest(&mut grounds, &format!("cover {}", i % 7)).unwrap();
            // The page that is there stays while others come and go before it.
            latest(&mut grounds, "here").unwrap();
            assert!(grounds.len() <= KEPT, "{}", grounds.len());
            assert_eq!(grounds.front().unwrap().0, "here");
        }
        assert_eq!(grounds.iter().filter(|(of, _)| of == "here").count(), 1);
    }
}
