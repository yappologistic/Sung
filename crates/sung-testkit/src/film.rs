//! A film without sound whose every picture says which one it is, as the site of videos keeps them:
//! an MP4 in pieces of two seconds, with an index.

#![expect(
    clippy::unwrap_used,
    reason = "only tests ask for it, and a failure should stop them"
)]

use std::ops::RangeInclusive;
use std::process::Command;
use std::sync::OnceLock;

/// The film.
#[derive(Debug)]
pub struct Film {
    /// All of the file.
    pub bytes: Vec<u8>,
    /// Those that say how it is made.
    pub head: RangeInclusive<u64>,
    /// Those of the index.
    pub index: RangeInclusive<u64>,
}

impl Film {
    /// In pixels.
    pub const WIDTH: u32 = 200;
    /// In pixels.
    pub const HEIGHT: u32 = 40;
    /// Pictures a second.
    pub const RATE: u32 = 25;
    /// How many there are: twenty seconds.
    pub const COUNT: u32 = 500;
}

/// The one film there is. It is made by `ffmpeg` when it is asked for first.
///
/// Each picture has its number in it, a bit for every twenty columns, light or dark, and so much
/// noise that a piece is larger than what a pipe holds.
pub fn film() -> &'static Film {
    static FILM: OnceLock<Film> = OnceLock::new();
    FILM.get_or_init(|| {
        let bits = "geq=lum='if(mod(floor(N/pow(2,floor(X/20))),2),200,50)':cb=128:cr=128,\
                    noise=alls=60:allf=t";
        let path = std::env::temp_dir().join(format!("sung-film-{}.mp4", std::process::id()));
        let done = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("color=black:size=200x40:rate=25:duration=20")
            .args(["-vf", bits, "-c:v", "libx264", "-preset", "veryfast"])
            .args(["-crf", "4", "-g", "50", "-pix_fmt", "yuv420p", "-movflags"])
            .arg("+dash+frag_keyframe+empty_moov+default_base_moof+global_sidx")
            .arg(&path)
            .status()
            .unwrap();
        assert!(done.success(), "ffmpeg makes the film");
        let mut bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let name = bytes.windows(4).position(|four| four == b"sidx").unwrap();
        let four = |at: usize| {
            u32::from_be_bytes(*bytes.get(at..).and_then(|rest| rest.first_chunk()).unwrap())
        };
        // Pictures that lean on later ones are kept two before their time, so that the first is on
        // after two of them. Some versions of ffmpeg write a 0 into the index for that.
        let first = u64::from(four(name + 12) / Film::RATE * 2);
        let place = bytes.get_mut(name + 16..name + 24).unwrap();
        place.copy_from_slice(&first.to_be_bytes());
        let (_, from) = bytes.split_at(name - 4);
        let long = u32::from_be_bytes(*from.first_chunk().unwrap());
        let start = u64::try_from(name).unwrap() - 4;
        Film {
            head: 0..=start - 1,
            index: start..=start + u64::from(long) - 1,
            bytes,
        }
    })
}

/// Which picture of the film this is, of its red, green, blue and alpha.
pub fn number_in_film(pixels: &[u8]) -> u32 {
    let wide = Film::WIDTH as usize;
    assert_eq!(pixels.len(), wide * Film::HEIGHT as usize * 4, "its size");
    // The middle of each block, in which the noise is nothing.
    let is_light = |bit: usize| {
        let points = (5..35).flat_map(|row| (4..16).map(move |x| row * wide + bit * 20 + x));
        let light = points.filter_map(|at| pixels.get(at * 4));
        light.map(|light| usize::from(*light)).sum::<usize>() > 128 * 30 * 12
    };
    let bits = (0..10).filter(|bit| is_light(*bit));
    bits.map(|bit| 1 << bit).sum()
}
