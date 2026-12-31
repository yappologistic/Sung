//! What a file says about itself: its tags, and what its sound is.

mod boxes;
mod bytes;
mod flac;
mod id3;
mod m4a;
mod mp3;
mod ogg;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::fs::{File, Metadata};
use std::io::{Read, Seek};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use sung_process::{Program, Stop};

pub(crate) use self::boxes::Boxes;
use crate::Error;

/// The most `ffprobe` may say. Some files carry lyrics or a log in their tags.
const MOST: usize = 4 << 20;
/// The longest it may take. A disk that has to wake up takes ten seconds. A file can be made so that
/// it is never done, and that one must not hold up all others.
const LONGEST: Duration = Duration::from_secs(60);
/// The most letters of one tag that are kept.
const LETTERS: usize = 512;

/// What a file says about itself. What is `None` it does not say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    missing_docs,
    reason = "each is named after the tag or the number it holds"
)]
pub struct About {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u16>,
    /// Its place on the disc.
    pub number: Option<u16>,
    pub disc: Option<u16>,
    pub length: Option<Duration>,
    /// In capitals, as in "FLAC".
    pub codec: Option<String>,
    /// Bits per second.
    pub bit_rate: Option<u32>,
    /// Samples per second.
    pub sample_rate: Option<u32>,
    /// Bits per sample. Codecs that lose something have none.
    pub depth: Option<u8>,
    pub channels: Option<u8>,
    /// Whether there is a picture inside.
    pub has_picture: bool,
}

impl About {
    /// Asks a file on this computer. The usual kinds are read here, which takes some hundredths of a
    /// millisecond. Whatever is not plain in them, and all others, `ffprobe` is asked about, which
    /// takes some hundredths of a second. Blocks, so call it from a worker thread; `stop` ends it
    /// from another. A file without sound is an error.
    pub fn read(path: &Path, stop: &Stop) -> Result<Self, Error> {
        match Self::plain(path) {
            Some(about) => Ok(about),
            None => Self::ask(path, stop),
        }
    }

    fn plain(path: &Path) -> Option<Self> {
        // Opening a pipe would wait for whoever writes to it.
        let size = path.metadata().ok().filter(Metadata::is_file)?.len();
        Self::from_bytes(File::open(path).ok()?, size)
    }

    fn from_bytes(mut file: impl Read + Seek, size: u64) -> Option<Self> {
        let mut begin = [0; 8];
        file.read_exact(&mut begin).ok()?;
        file.rewind().ok()?;
        let reader = bytes::Reader::new;
        match &begin {
            [b'f', b'L', b'a', b'C', ..] => flac::read(&mut reader(file, size)),
            [b'O', b'g', b'g', b'S', ..] => ogg::read(&mut reader(file, size)),
            [b'I', b'D', b'3', ..] | [0xff, ..] => mp3::read(&mut reader(file, size)),
            [.., b'f', b't', b'y', b'p'] => m4a::read(file, size),
            _ => None,
        }
    }

    fn ask(path: &Path, stop: &Stop) -> Result<Self, Error> {
        let mut name = OsString::from("file:");
        name.push(path);
        let done = Program::new("ffprobe")
            .args(["-v", "error", "-protocol_whitelist", "file,pipe"])
            .args(["-show_format", "-show_streams", "-of", "json"])
            .arg(name)
            .at_most(LONGEST)
            .finish(MOST, stop)?;
        let said = done.well.then(|| serde_json::from_slice(&done.output).ok());
        said.flatten()
            .and_then(|said: Value| Self::from_json(&said))
            .ok_or_else(|| {
                let line = done
                    .words
                    .lines()
                    .last()
                    .unwrap_or("there is no sound in it");
                Error::Decode(line.to_owned())
            })
    }

    fn from_json(said: &Value) -> Option<Self> {
        let streams = said.get("streams")?.as_array()?;
        let kind = |stream: &Value, kind: &str| {
            stream.get("codec_type").and_then(Value::as_str) == Some(kind)
        };
        // Any file can call itself one of music. Then there is a stream, with nothing known of it.
        let is_sound = |stream: &Value| {
            stream.get("channels").and_then(Value::as_u64) != Some(0) && kind(stream, "audio")
        };
        let sound = streams.iter().find(|stream| is_sound(stream))?;
        let format = said.get("format").unwrap_or(&Value::Null);
        // Ogg files keep their tags with the stream, all others with the file.
        let mut told = Told::default();
        for part in [format, sound] {
            let tags = part.get("tags").and_then(Value::as_object);
            for (name, value) in tags.into_iter().flatten() {
                told.add(name, value.as_str().unwrap_or_default());
            }
        }
        let bits = ["bits_per_raw_sample", "bits_per_sample"];
        let length = [format, sound].into_iter().find_map(|part| {
            let seconds: f64 = part.get("duration")?.as_str()?.parse().ok()?;
            Duration::try_from_secs_f64(seconds)
                .ok()
                .filter(|length| !length.is_zero())
        });
        Some(Self {
            length,
            codec: sound
                .get("codec_name")
                .and_then(Value::as_str)
                .map(str::to_uppercase),
            bit_rate: number(sound, "bit_rate").or_else(|| number(format, "bit_rate")),
            sample_rate: number(sound, "sample_rate"),
            depth: bits
                .into_iter()
                .find_map(|name| number(sound, name))
                .and_then(|bits| u8::try_from(bits).ok()),
            channels: number(sound, "channels").and_then(|count| u8::try_from(count).ok()),
            has_picture: streams.iter().any(|stream| kind(stream, "video")),
            ..told.about()
        })
    }
}

/// The tags of a file as they were found, and by what they are called.
#[derive(Default)]
struct Told {
    tags: Vec<(String, String)>,
    has_picture: bool,
}

impl Told {
    fn add(&mut self, name: &str, value: &str) {
        self.tags.push((name.to_owned(), value.to_owned()));
    }

    fn find(&mut self, name: &str) -> Option<&mut String> {
        let mut tags = self.tags.iter_mut();
        tags.find_map(|(other, value)| other.eq_ignore_ascii_case(name).then_some(value))
    }

    fn holds(&mut self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    /// Adds a tag of which the first counts.
    fn first(&mut self, name: &str, value: &str) {
        if !value.is_empty() && !self.holds(name) {
            self.add(name, value);
        }
    }

    /// Adds a tag in place of what was there.
    fn set(&mut self, name: &str, value: &str) {
        match self.find(name) {
            Some(old) => value.clone_into(old),
            None => self.add(name, value),
        }
    }

    /// Adds a tag of which all count.
    fn also(&mut self, name: &str, value: &str) {
        match self.find(name) {
            Some(all) => {
                all.push(';');
                all.push_str(value);
            }
            None => self.add(name, value),
        }
    }

    /// The value of a tag, which is gone then.
    fn take(&mut self, name: &str) -> Option<String> {
        self.find(name).map(std::mem::take)
    }

    /// The tags, with nothing known of the sound.
    fn about(self) -> About {
        let tag = |names: &[&str]| {
            names.iter().find_map(|wanted| {
                self.tags.iter().find_map(|(name, value)| {
                    let value = name.eq_ignore_ascii_case(wanted).then(|| clean(value))?;
                    (!value.is_empty()).then_some(value)
                })
            })
        };
        About {
            title: tag(&["title"]),
            artist: tag(&["artist"]),
            album: tag(&["album"]),
            album_artist: tag(&["album_artist", "albumartist", "album artist"]),
            composer: tag(&["composer"]),
            genre: tag(&["genre"]),
            year: tag(&["date", "year", "originaldate", "tdor"]).and_then(|date| year(&date)),
            number: tag(&["track", "tracknumber"]).and_then(|place| place_of(&place)),
            disc: tag(&["disc", "discnumber"]).and_then(|place| place_of(&place)),
            has_picture: self.has_picture,
            ..About::default()
        }
    }
}

/// So many samples at a rate. None are "unknown".
fn length_of(samples: u64, rate: u32) -> Option<Duration> {
    let rate = u64::from(rate);
    let part = samples.checked_rem(rate)? * 1_000_000_000 / rate;
    let length = Duration::new(samples / rate, u32::try_from(part).ok()?);
    (!length.is_zero()).then_some(length)
}

/// The bits per second of so many bytes.
fn rate_of(bytes: u64, length: Duration) -> Option<u32> {
    let rate = (u128::from(bytes) * 8_000_000_000).checked_div(length.as_nanos())?;
    u32::try_from(rate).ok().filter(|rate| *rate > 0)
}

/// Whether a picture of this kind can be drawn, going by what files call it.
fn is_drawn(kind: &[u8]) -> bool {
    let kind = kind.to_ascii_lowercase();
    let kind = kind.strip_prefix(b"image/").unwrap_or(&kind);
    [&b"jpeg"[..], b"jpg", b"png", b"webp"].contains(&kind)
}

/// A number that `ffprobe` writes as one or as text. Zero is "unknown".
fn number(part: &Value, name: &str) -> Option<u32> {
    let value = part.get(name)?;
    let number = match value.as_str() {
        Some(text) => text.parse().ok()?,
        None => value.as_u64()?,
    };
    u32::try_from(number).ok().filter(|number| *number > 0)
}

/// One line without control characters, and not endless.
fn clean(text: &str) -> String {
    let words = text.split(|letter: char| letter.is_whitespace() || letter.is_control());
    let mut line = String::new();
    for word in words.filter(|word| !word.is_empty()) {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    line.chars().take(LETTERS).collect()
}

/// The year at the start of "1998", "1998-05-01" or "1998/5".
fn year(date: &str) -> Option<u16> {
    let digits = date.get(..4)?;
    let next = date.get(4..)?.chars().next();
    let whole = !next.is_some_and(|next| next.is_ascii_digit());
    let year = digits.parse().ok().filter(|_| whole)?;
    (1000..3000).contains(&year).then_some(year)
}

/// The place in "3" or "3/12".
fn place_of(text: &str) -> Option<u16> {
    let place = text.split('/').next()?.trim().parse().ok()?;
    (place > 0).then_some(place)
}
