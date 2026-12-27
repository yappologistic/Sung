//! Pictures of albums, playlists and people.

use std::hash::{DefaultHasher, Hash, Hasher};

use rune::{El, Image, SurfaceFit, col, el, icon, row};
use sung_assets::DISC;
use sung_theme::{Theme, metrics, motion, shape, space};

use crate::Picture;

/// A square picture, or the place where one will be.
///
/// An empty place is `surface_container_high`. A picture that arrives later is there at once: a
/// list that is scrolled shows many a second, and a fade on each would keep every frame dear.
#[derive(Debug)]
pub struct Cover {
    t: Theme,
    image: Option<Picture>,
    size: f32,
    radius: f32,
    failed: bool,
    clipped: bool,
}

impl Cover {
    /// A cover `size` square. Corners are 12 from 112 up and 8 below, unless changed.
    pub fn new(t: &Theme, image: Option<Picture>, size: f32) -> Self {
        let failed = image.as_ref().is_none_or(|image| image.error().is_some());
        Self {
            t: *t,
            image,
            size,
            radius: if size >= metrics::HEADER_COVER_COMPACT {
                shape::MEDIUM
            } else {
                shape::SMALL
            },
            failed,
            clipped: false,
        }
    }

    /// Rounds the corners by `radius` instead.
    #[must_use]
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Makes it a circle, for a person and for the player bar.
    #[must_use]
    pub fn round(self) -> Self {
        let radius = shape::full(self.size);
        self.radius(radius)
    }

    /// Lets the frame cut the picture's corners instead of giving the picture its own. For a
    /// cover that flies from one place to another: its frame changes shape on the way, and the
    /// picture is only scaled.
    #[must_use]
    pub fn clipped(mut self) -> Self {
        self.clipped = true;
        self
    }

    /// The element. It carries no name: the row or tile around it says what it is.
    pub fn build(self) -> El {
        let mut place = col()
            .size(self.size, self.size)
            .radius(self.radius)
            .center()
            .fill(self.t.surface_container_high)
            // A picture that is there when the place appears does not come in after it.
            .mount_whole()
            .a11y_hidden();
        if self.failed {
            let glyph = if self.size >= metrics::HEADER_COVER_COMPACT {
                metrics::GLYPH_LARGE
            } else {
                metrics::GLYPH_SMALL
            };
            place = place.child(icon(DISC.at(glyph), glyph).color(self.t.on_surface_variant));
        } else if let Some(image) = &self.image {
            // Keyed by the picture, so another one comes in over it and does not replace it.
            let picture = el()
                .key(picture_key(image))
                .transition(motion::over(motion::DEFAULT_EFFECTS))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(if self.clipped { 0.0 } else { self.radius })
                .pixels_fit(image.pixels(), SurfaceFit::Fill)
                // Only that: where it is and how large, it goes with its frame.
                .opacity_motion(motion::DEFAULT_EFFECTS);
            place = place.child(match image.seen() {
                Some(seen) => picture.live_opacity(seen),
                None => picture,
            });
        }
        if self.clipped {
            place = place.clip_rounded(self.radius);
        }
        place
    }
}

/// A short name for a picture.
fn picture_key(image: &Image) -> String {
    let mut hasher = DefaultHasher::new();
    image.id().hash(&mut hasher);
    format!("picture {:x}", hasher.finish())
}

/// Three bars over a cover, for the row that is playing. They stand still: a bar that moved for
/// as long as a song plays would keep the whole window drawing.
pub fn playing_bars(size: f32, radius: f32) -> El {
    let bar = |share: f32| {
        el().w(BAR)
            .h(size * share)
            .radius(BAR * 0.5)
            .fill(rune::Color::WHITE)
    };
    row()
        .absolute(0.0, 0.0)
        .size(size, size)
        .radius(radius)
        .gap(space::XXS)
        .center()
        .fill(rune::Color::BLACK.alpha(0.5))
        .a11y_hidden()
        .child(bar(0.25))
        .child(bar(0.42))
        .child(bar(0.32))
}

/// The width of one of those bars.
const BAR: f32 = space::XS;
