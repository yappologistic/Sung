//! The colours of the song's cover: the background of the now playing page, and the colour the
//! seek bar and play take from it when that is wanted.

use rune::{Image, Pixels};
use sung_theme::hct::Rgb;
use sung_theme::wash;

/// The colours of one cover, worked out once when it arrives.
#[derive(Default)]
pub(crate) struct Background {
    from: Option<(String, bool)>,
    pixels: Option<Pixels>,
    seed: Option<Rgb>,
    /// How bright the cover is where the transport stands on it.
    under: Option<f32>,
    /// Whether that counts as dark.
    dark: Option<bool>,
}

/// The part of the cover that previous, play and next stand on.
const TRANSPORT: [f32; 4] = [0.2, 0.68, 0.8, 0.95];
/// The luminance at which black and white can be told from a ground equally well: 4.6:1 both.
const MIDDLE: f32 = 0.179;
/// A ground has to pass the middle by this much before the glass on it turns over, so covers of
/// a middling brightness do not make it flicker from song to song.
const PAST: f32 = 0.05;

impl std::fmt::Debug for Background {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Background")
            .field("from", &self.from)
            .field("seed", &self.seed)
            .finish_non_exhaustive()
    }
}

impl Background {
    /// Follows the cover at `address`. Does nothing until the picture is there, and then its
    /// work, well under a millisecond on a cover this small, once per song and appearance. Until
    /// then the last song's colours stay.
    pub(crate) fn follow(&mut self, address: Option<&str>, image: Option<&Image>, dark: bool) {
        let Some((address, image)) = address.zip(image) else {
            *self = Self::default();
            return;
        };
        if self
            .from
            .as_ref()
            .is_some_and(|(from, was_dark)| from == address && *was_dark == dark)
        {
            return;
        }
        let Some((width, height, rgba)) = image.to_rgba() else {
            return;
        };
        let (Ok(columns), Ok(rows)) = (usize::try_from(width), usize::try_from(height)) else {
            return;
        };
        self.from = Some((address.to_owned(), dark));
        self.seed = wash::seed(&rgba);
        self.under = wash::brightness(&rgba, columns, rows, TRANSPORT);
        self.pixels = wash::wash(&rgba, columns, rows, dark).map(|wash| {
            #[expect(clippy::cast_possible_truncation, reason = "48")]
            let side = wash::SIDE as u32;
            let pixels = Pixels::new();
            pixels.set(side, side, wash);
            pixels
        });
    }

    /// The background, if there is a cover, and a name that changes with it.
    pub(crate) fn picture(&self) -> Option<(&str, &Pixels)> {
        let (from, _) = self.from.as_ref()?;
        Some((from, self.pixels.as_ref()?))
    }

    /// Decides what the glass on the cover is made of, unless something is `moving`: glass that
    /// turned over on its way would be a second movement.
    pub(crate) fn settle(&mut self, moving: bool) {
        let Some(under) = self.under else {
            return;
        };
        self.dark = Some(match self.dark {
            Some(was) if moving => was,
            Some(true) => under < MIDDLE + PAST,
            Some(false) => under < MIDDLE - PAST,
            None => under < MIDDLE,
        });
    }

    /// Whether the transport stands on something dark. `None` without a cover.
    pub(crate) fn under_transport(&self) -> Option<bool> {
        self.dark
    }

    /// The cover's colour, if it has one.
    pub(crate) fn seed(&self) -> Option<Rgb> {
        self.seed
    }
}
