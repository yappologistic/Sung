//! What moves and what colours the window: things that are drawn beside the music.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How many bands the sound is split into for the visualiser, evenly in pitch from 40 Hz to
/// 16 kHz. A ring of 72 bars is these and their mirror image.
pub const BANDS: usize = 36;

/// How strong each band is, the lowest first, from 0 for silence to 1.
pub type Bands = [f32; BANDS];

/// One picture of a cover that moves.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    /// Counts up. The same number is the same picture, so there is nothing new to draw.
    pub number: u64,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// Red, green, blue and alpha, a byte each, row by row from the top. Opaque.
    pub pixels: Arc<[u8]>,
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            number,
            width,
            height,
            ..
        } = self;
        write!(f, "Frame {number} ({width} x {height})")
    }
}

/// Whether the cover of the current song moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moving {
    /// There is nothing that moves.
    #[default]
    None,
    /// It is being looked for or fetched. Online that only begins when somebody looks, so ask for
    /// frames while the cover is on screen.
    Looking,
    /// By a file beside the music.
    Beside,
    /// By what the shop of Apple Music shows for the album.
    Online,
    /// By a file the person chose.
    Chosen,
    /// It could, and the person wants this one to stand still.
    Declined,
    /// The file the person chose is gone or cannot be read.
    Broken,
}

impl Moving {
    /// Whether there are frames to ask for.
    pub const fn is_there(self) -> bool {
        matches!(self, Self::Beside | Self::Online | Self::Chosen)
    }
}

/// Whether the current song has a video, to be watched in place of its cover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Video {
    /// It has none, as far as is known.
    #[default]
    None,
    /// It may have one. That is only looked for when somebody wants to watch it.
    Maybe,
    /// It is being looked for.
    Looking,
    /// There is one.
    There,
}

/// What the video of the current song shows at a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Showing {
    /// The picture that is on.
    pub frame: Frame,
    /// The moment of the song it belongs to.
    pub at: Duration,
    /// Whether that is the moment that was asked for. It is not while the video is read from
    /// another place.
    pub is_right: bool,
    /// The moment of the next picture, if that is there already.
    pub next: Option<Duration>,
}

/// What moves the cover of one song. See [`Command::MoveCover`](crate::Command::MoveCover).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MovingChoice {
    /// Whatever is found: a file beside the music, or what is online.
    Found,
    /// A file: GIF, `WebP`, MP4 or `WebM`, at most 128 MB.
    File(PathBuf),
    /// Nothing.
    Still,
}

/// Where the colour of buttons and bars comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colour {
    /// None: white and dark.
    #[default]
    Plain,
    /// The cover of the current song.
    Cover,
    /// One the person chose, as `0xRRGGBB`.
    Own(u32),
    /// What the desktop uses, see [`Snapshot::desktop_colour`](crate::Snapshot::desktop_colour).
    /// Without one it is [`Colour::Plain`].
    Desktop,
    /// What the person wrote down for the whole window, see
    /// [`Snapshot::own_colours`](crate::Snapshot::own_colours). Without the file it is
    /// [`Colour::Plain`].
    File,
}

/// Written as `"plain"`, `"cover"`, `"desktop"`, `"file"` or `"#rrggbb"`.
impl Serialize for Colour {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Plain => serializer.serialize_str("plain"),
            Self::Cover => serializer.serialize_str("cover"),
            Self::Desktop => serializer.serialize_str("desktop"),
            Self::File => serializer.serialize_str("file"),
            Self::Own(rgb) => serializer.collect_str(&format_args!("#{:06x}", rgb & 0xff_ffff)),
        }
    }
}

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = std::borrow::Cow::<str>::deserialize(deserializer)?;
        Ok(match &*text {
            "cover" => Self::Cover,
            "desktop" => Self::Desktop,
            "file" => Self::File,
            // Anything else that is not a colour is plain, as everywhere at first.
            other => other
                .strip_prefix('#')
                .filter(|digits| {
                    digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
                .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                .map_or(Self::Plain, Self::Own),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_written_so_that_a_person_can_read_it() {
        for (colour, text) in [
            (Colour::Plain, "\"plain\""),
            (Colour::Cover, "\"cover\""),
            (Colour::Desktop, "\"desktop\""),
            (Colour::File, "\"file\""),
            (Colour::Own(0x00_12_ab), "\"#0012ab\""),
        ] {
            assert_eq!(serde_json::to_string(&colour).unwrap(), text);
            assert_eq!(serde_json::from_str::<Colour>(text).unwrap(), colour);
        }
        for text in ["\"#12\"", "\"#gggggg\"", "\"#+12345\"", "\"\"", "\"#ééé\""] {
            assert_eq!(serde_json::from_str::<Colour>(text).unwrap(), Colour::Plain);
        }
    }
}
