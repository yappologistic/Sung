//! Pictures of the person's own for playlists.
//!
//! `ffmpeg` reads them, in a process of its own, because a picture from anywhere is not to be
//! trusted and it is there anyway. What is kept is a small square, so the original may go.

use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};
use sung_language::tr;
use sung_model::Crop;
use sung_process::{Program, Stop};

use crate::reading;

/// The largest file that is looked at.
const LARGEST: u64 = 32 << 20;
/// The most pixels it may have.
const PIXELS: u32 = 32_000_000;
/// The side of what is kept, which is as large as a cover is drawn.
const SIDE: u32 = 512;
/// The most bytes of that.
const RESULT: usize = 4 << 20;
/// How long decoding may compute, in seconds.
const TIME: &str = "20";
/// How long it may take in all. One that only waits does not compute.
const LONGEST: Duration = Duration::from_secs(60);

/// Cuts a square out of a picture and keeps it in `folder`. Returns where, or what is wrong in
/// words for the person. Blocks, so call it from a worker thread.
pub(crate) fn cut(
    picture: &Path,
    crop: Crop,
    folder: &Path,
    stop: &Stop,
) -> Result<PathBuf, String> {
    let said = |error: std::io::Error| tr!("The picture could not be read: {error}", error);
    let about = fs::metadata(picture).map_err(said)?;
    if !about.is_file() {
        return Err(tr!("That is not a picture.").into());
    }
    if about.len() > LARGEST {
        return Err(tr!("The picture is larger than 32 MB.").into());
    }
    let mut start = Vec::new();
    let file = reading::open(picture).map_err(said)?;
    file.take(12).read_to_end(&mut start).map_err(said)?;
    let Some(kind) = kind(&start) else {
        return Err(tr!("Only PNG, JPEG and WebP pictures can be used.").into());
    };
    let done = input(ffmpeg(), picture, kind)
        .args(["-frames:v", "1", "-vf"])
        .arg(filter(crop))
        .args(["-c:v", "mjpeg", "-q:v", "2", "-f", "image2pipe", "pipe:1"])
        .finish(RESULT, stop)
        .map_err(|error| tr!("The picture could not be read: {error}", error))?;
    if !done.well || done.output.is_empty() {
        return Err(tr!("The picture is damaged, or has more than 32 megapixels.").into());
    }
    keep(&done.output, folder).map_err(|error| tr!("The picture could not be kept: {error}", error))
}

/// Puts four pictures into a square of so many pixels a side: a JPEG. `None` if one of them is
/// none. Blocks, so call it from a worker thread.
pub(crate) fn four(pictures: &[PathBuf; 4], side: u32, stop: &Stop) -> Option<Vec<u8>> {
    let half = side / 2;
    let mut program = ffmpeg();
    let mut plan = String::new();
    for (number, picture) in pictures.iter().enumerate() {
        let mut start = Vec::new();
        let file = reading::open(picture).ok()?;
        file.take(12).read_to_end(&mut start).ok()?;
        program = input(program, picture, kind(&start)?);
        // Writing into a text cannot fail.
        let _ = write!(
            plan,
            "[{number}]scale={half}:{half}:force_original_aspect_ratio=increase:flags=lanczos,\
             crop={half}:{half},format=yuvj444p[p{number}];"
        );
    }
    plan.push_str("[p0][p1][p2][p3]xstack=inputs=4:layout=0_0|w0_0|0_h0|w0_h0");
    let done = program
        .args(["-frames:v", "1", "-filter_complex", &plan])
        .args(["-c:v", "mjpeg", "-q:v", "3", "-f", "image2pipe", "pipe:1"])
        .finish(RESULT, stop)
        .ok()?;
    (done.well && !done.output.is_empty()).then_some(done.output)
}

/// The picture in a file of the person's own, not wider or higher than so many pixels: a JPEG. The
/// file is a picture, or a song that carries one. `None` if there is none in it. Blocks, so call
/// it from a worker thread.
pub(crate) fn own(file: &Path, side: u32, stop: &Stop) -> Option<Vec<u8>> {
    let mut name = std::ffi::OsString::from("file:");
    name.push(file);
    let size = format!(
        "scale=w='min({side},iw)':h='min({side},ih)':force_original_aspect_ratio=decrease:\
         flags=lanczos,format=yuvj444p"
    );
    let done = ffmpeg()
        .args(["-protocol_whitelist", "file,pipe", "-max_pixels"])
        .arg(PIXELS.to_string())
        .arg("-i")
        .arg(name)
        .args(["-map", "0:v:0", "-frames:v", "1", "-vf", &size])
        .args(["-c:v", "mjpeg", "-q:v", "2", "-f", "image2pipe", "pipe:1"])
        .finish(RESULT, stop)
        .ok()?;
    (done.well && !done.output.is_empty()).then_some(done.output)
}

fn ffmpeg() -> Program {
    Program::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-timelimit", TIME])
        .at_most(LONGEST)
}

fn input(program: Program, picture: &Path, kind: &str) -> Program {
    let mut name = std::ffi::OsString::from("file:");
    name.push(picture);
    program
        .args(["-protocol_whitelist", "file,pipe", "-max_pixels"])
        .arg(PIXELS.to_string())
        .args(["-f", kind, "-i"])
        .arg(name)
}

/// The demuxer for what a file really is, whatever its name says.
fn kind(start: &[u8]) -> Option<&'static str> {
    if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png_pipe")
    } else if start.starts_with(b"\xff\xd8\xff") {
        Some("jpeg_pipe")
    } else if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        Some("webp_pipe")
    } else {
        None
    }
}

/// The square, not larger than it is, on black where it is transparent.
fn filter(crop: Crop) -> String {
    let within = |value: f32, least: f32, most: f32| {
        // What is no number is the middle or the whole.
        if value.is_finite() {
            value.clamp(least, most)
        } else {
            least.midpoint(most)
        }
    };
    let (x, y) = (within(crop.x, 0.0, 1.0), within(crop.y, 0.0, 1.0));
    let zoom = if crop.zoom.is_finite() {
        crop.zoom.clamp(1.0, 3.0)
    } else {
        1.0
    };
    format!(
        "format=rgba,premultiply=inplace=1,\
         crop=w='floor(min(iw,ih)/{zoom})':h='floor(min(iw,ih)/{zoom})':\
         x='clip(iw*{x}-ow/2,0,iw-ow)':y='clip(ih*{y}-oh/2,0,ih-oh)':exact=1,\
         scale=w='min({SIDE},iw)':h='min({SIDE},ih)':flags=lanczos,format=yuvj444p"
    )
}

/// Writes a picture under a name made from what it is, so that the same one is there once.
fn keep(picture: &[u8], folder: &Path) -> std::io::Result<PathBuf> {
    let mut name = String::new();
    for byte in Sha256::digest(picture).iter().take(16) {
        let _ = write!(name, "{byte:02x}");
    }
    fs::create_dir_all(folder)?;
    let path = folder.join(format!("{name}.jpg"));
    sung_store::replace_file(&path, picture)?;
    Ok(path)
}
