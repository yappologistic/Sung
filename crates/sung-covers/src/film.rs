//! Files that move.

use std::ffi::OsString;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sung_language::tr;
use sung_process::{Program, Stop};

/// The largest file that is read.
const LARGEST: u64 = 128 << 20;
/// The longest side it may have, in pixels.
const LONGEST: u32 = 4096;
/// The longest side of what is shown. A cover is drawn this large at most, or a little stretched.
const SIDE: u32 = 512;
/// The most pictures a second. More costs power and nobody sees it on a cover.
const FASTEST: f64 = 30.0;
/// The most that `ffprobe` has to say about one stream.
const WORDS: usize = 64 << 10;

/// Why a file cannot move a cover. Written for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unusable {
    /// It is not there, or may not be read.
    #[error("{}", tr!("the file is not there"))]
    Gone,
    /// It has another format, or is damaged.
    #[error("{}", tr!("only GIF, WebP, MP4 and WebM files can move a cover"))]
    Kind,
    /// It is a picture that stands still.
    #[error("{}", tr!("the file is a picture that does not move"))]
    Still,
    /// The `FFmpeg` that is installed is older than the reader for this format.
    #[error("{}", tr!("moving WebP files need FFmpeg 9.0 or newer"))]
    Reader,
    /// It is above a limit.
    #[error("{}", tr!("a cover may have 128 MB and 4096 pixels a side at most"))]
    Large,
}

/// A file that moves, and how it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Film {
    pub(crate) path: PathBuf,
    /// What `ffmpeg` calls the format.
    pub(crate) kind: &'static str,
    /// The size it is shown in.
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The time from one picture to the next.
    pub(crate) step: Duration,
    /// How long it is, if it says so.
    pub(crate) length: Option<Duration>,
}

impl Film {
    /// Looks at a file. Blocks for a few hundredths of a second, so call it from a worker thread;
    /// `stop` ends it from another.
    pub fn read(path: &Path, stop: &Stop) -> Result<Self, Unusable> {
        let about = fs::metadata(path).map_err(|_| Unusable::Gone)?;
        if !about.is_file() {
            return Err(Unusable::Gone);
        }
        if about.len() > LARGEST {
            return Err(Unusable::Large);
        }
        let mut start = Vec::new();
        let file = fs::File::open(path).map_err(|_| Unusable::Gone)?;
        file.take(32)
            .read_to_end(&mut start)
            .map_err(|_| Unusable::Gone)?;
        let kind = kind(&start)?;
        // Two pictures are read, to see that there are two.
        let done = Program::new("ffprobe")
            .args(["-v", "error", "-protocol_whitelist", "file,pipe"])
            .args(["-select_streams", "v:0", "-count_packets"])
            .args(["-read_intervals", "%+#2", "-show_entries"])
            .arg("stream=width,height,avg_frame_rate,nb_read_packets:format=duration")
            .args(["-of", "json", "-f", kind, "-i"])
            .arg(name(path))
            .finish(WORDS, stop)
            .map_err(|_| Unusable::Kind)?;
        if !done.well && kind == ANIMATED && !reads(kind, stop) {
            return Err(Unusable::Reader);
        }
        let said = done.well.then(|| serde_json::from_slice(&done.output).ok());
        let said: Value = said.flatten().ok_or(Unusable::Kind)?;
        Self::from_json(path, kind, &said)
    }

    fn from_json(path: &Path, kind: &'static str, said: &Value) -> Result<Self, Unusable> {
        let stream = said.pointer("/streams/0").ok_or(Unusable::Kind)?;
        let side = |name: &str| {
            let side = stream.get(name).and_then(Value::as_u64);
            side.and_then(|side| u32::try_from(side).ok())
                .filter(|side| *side > 0)
                .ok_or(Unusable::Kind)
        };
        let (width, height) = (side("width")?, side("height")?);
        if width.max(height) > LONGEST {
            return Err(Unusable::Large);
        }
        let text = |name: &str| stream.get(name).and_then(Value::as_str).unwrap_or_default();
        let pictures: u64 = text("nb_read_packets").parse().unwrap_or_default();
        if pictures < 2 {
            return Err(Unusable::Still);
        }
        let rate = rate(text("avg_frame_rate")).clamp(1.0, FASTEST);
        let (width, height) = fit(width, height);
        let length = said.pointer("/format/duration").and_then(Value::as_str);
        let length = length.and_then(|length| length.parse().ok());
        let length = length.and_then(|length| Duration::try_from_secs_f64(length).ok());
        Ok(Self {
            path: path.to_owned(),
            kind,
            width,
            height,
            step: Duration::from_secs_f64(rate.recip()),
            length: length.filter(|length| !length.is_zero()),
        })
    }

    /// The file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The place in it after `time`, going round. Without a length that is its beginning.
    pub(crate) fn place(&self, time: Duration) -> Duration {
        let length = self.length.filter(|_| self.turns());
        length.map_or(Duration::ZERO, |length| {
            let rest = time.as_nanos() % length.as_nanos();
            Duration::from_nanos(rest.try_into().unwrap_or_default())
        })
    }

    /// Whether `ffmpeg` can begin in the middle of it and go round by itself.
    pub(crate) fn turns(&self) -> bool {
        self.kind != ANIMATED
    }
}

/// Animated `WebP`, whose reader in `ffmpeg` cannot go back. Version 9.0 is the first that has one.
const ANIMATED: &str = "webp_anim";

/// The format a file really has, whatever its name says.
fn kind(start: &[u8]) -> Result<&'static str, Unusable> {
    if start.starts_with(b"GIF8") {
        Ok("gif")
    } else if start.get(4..8) == Some(b"ftyp") {
        Ok("mov")
    } else if start.starts_with(b"\x1a\x45\xdf\xa3") {
        Ok("matroska")
    } else if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        // The extended header has a bit for "animated".
        // https://developers.google.com/speed/webp/docs/riff_container#extended_file_format
        let flags = start.get(20).copied().unwrap_or_default();
        if start.get(12..16) == Some(b"VP8X") && flags & 2 != 0 {
            Ok(ANIMATED)
        } else {
            Err(Unusable::Still)
        }
    } else {
        Err(Unusable::Kind)
    }
}

/// Whether the `ffprobe` that is installed knows a format. Of one it does not know it says so and
/// ends well all the same.
fn reads(kind: &str, stop: &Stop) -> bool {
    let done = Program::new("ffprobe")
        .args(["-v", "error", "-h", &format!("demuxer={kind}")])
        .finish(WORDS, stop);
    done.is_ok_and(|done| {
        done.output
            .starts_with(format!("Demuxer {kind}").as_bytes())
    })
}

/// The path as `ffmpeg` takes any path: without this a colon in it would name a protocol.
pub(crate) fn name(path: &Path) -> OsString {
    let mut name = OsString::from("file:");
    name.push(path);
    name
}

/// A number written as "30000/1001". What makes no sense is 0.
fn rate(text: &str) -> f64 {
    let (above, below) = text.split_once('/').unwrap_or((text, "1"));
    let number = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|number| *number > 0.0 && number.is_finite())
    };
    match (number(above), number(below)) {
        (Some(above), Some(below)) => above / below,
        _ => 0.0,
    }
}

/// The largest size of the same shape within [`SIDE`], and not larger than it is.
fn fit(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= SIDE {
        return (width, height);
    }
    let scaled = |side: u32| ((side * SIDE + longest / 2) / longest).max(1);
    (scaled(width), scaled(height))
}

/// The names of a cover beside the music, best first, after the song's own name.
const NAMES: [&str; 4] = ["cover", "folder", "front", "artwork"];
const ENDINGS: [&str; 4] = ["gif", "webp", "mp4", "webm"];
/// The most files of a folder that are looked at.
const MOST: usize = 10_000;

/// What moves beside a file of music: a film with the name of the song, or one named "cover",
/// "folder", "front" or "artwork" for all of its folder. Capitals do not matter. Blocks like
/// [`Film::read`].
pub fn beside(music: &Path, stop: &Stop) -> Option<Film> {
    let own = music.file_stem()?.to_str()?.to_lowercase();
    let place = |path: &Path| {
        let stem = path.file_stem()?.to_str()?.to_lowercase();
        let ending = path.extension()?.to_str()?.to_lowercase();
        let ending = ENDINGS.iter().position(|other| **other == ending)?;
        if stem == own {
            return Some((0, ending));
        }
        let stem = NAMES.iter().position(|other| **other == stem)?;
        Some((stem + 1, ending))
    };
    let folder = fs::read_dir(music.parent()?).ok()?;
    let mut found: Vec<_> = folder
        .take(MOST)
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            Some((place(&path)?, path))
        })
        .collect();
    found.sort();
    let mut films = found.iter().map(|(_, path)| Film::read(path, stop));
    films.find_map(Result::ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_shape() {
        for (size, shown) in [
            ((800, 800), (512, 512)),
            ((4096, 1), (512, 1)),
            ((1080, 1440), (384, 512)),
            ((300, 200), (300, 200)),
        ] {
            assert_eq!(fit(size.0, size.1), shown);
        }
    }

    #[test]
    fn what_is_no_rate_is_none() {
        for (text, want) in [("24/1", 24.0), ("30000/1001", 29.97), ("25", 25.0)] {
            assert!((rate(text) - want).abs() < 0.01, "{text}");
        }
        for text in ["0/0", "", "a/b", "1/0", "-5/1", "NaN", "24/-1"] {
            assert_eq!(rate(text).to_bits(), 0.0_f64.to_bits(), "{text}");
        }
    }
}
