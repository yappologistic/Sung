use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use sung_covers::{Film, Picture, Projector, Unusable, beside};
use sung_process::Stop;

use crate::{PARTS, programs, threads};

const PATIENCE: Duration = Duration::from_secs(20);

/// A film of eight steps from black to white, ten a second.
fn make(path: &Path, size: &str, more: &[&str]) {
    let source = format!("color=black:size={size}:rate=10:duration=0.8");
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", &source,
        ])
        .args(["-vf", "geq=lum='16+N*28':cb=128:cr=128"])
        .args(more)
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

fn read(path: &Path) -> Result<Film, Unusable> {
    Film::read(path, &Stop::new())
}

/// Whether the `ffmpeg` that is used is new enough for them. It may be another than the one that
/// makes the films here.
fn reads_moving_webp() -> bool {
    let all = sung_process::Program::new("ffmpeg")
        .args(["-v", "error", "-demuxers"])
        .finish(1 << 16, &Stop::new())
        .unwrap();
    String::from_utf8(all.output)
        .unwrap()
        .contains(" webp_anim ")
}

/// Looks as an interface does until `enough` pictures were different ones.
fn watch(projector: &Projector, enough: usize) -> Vec<Picture> {
    let screen = projector.screen();
    let begin = Instant::now();
    let mut seen: Vec<Picture> = Vec::new();
    while seen.len() < enough {
        assert!(begin.elapsed() < PATIENCE, "{} pictures", seen.len());
        if let Some(picture) = screen.look()
            && seen.last().is_none_or(|last| last.number != picture.number)
        {
            seen.push(picture);
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    seen
}

/// Which of the eight steps a picture is.
fn step(picture: &Picture) -> usize {
    let size = picture.width as usize * picture.height as usize * 4;
    assert_eq!(picture.pixels.len(), size);
    assert_eq!(picture.pixels[3], 255);
    let middle = (picture.height as usize / 2 * picture.width as usize + 7) * 4;
    let light = f32::from(picture.pixels[middle]);
    // The nearest one. Every step is 28 of the 219 that a picture has from black to white.
    let middles = (0_u8..8).map(|step| f32::from(step) * 32.6 + 16.3);
    middles.take_while(|end| light > *end).count()
}

#[test]
fn every_kind_moves_and_goes_round() {
    let dir = tempfile::tempdir().unwrap();
    for (name, more) in [
        ("a.gif", &[][..]),
        ("a.mp4", &["-pix_fmt", "yuv420p"]),
        ("a.webm", &["-pix_fmt", "yuv420p"]),
        ("a.webp", &["-c:v", "libwebp_anim", "-quality", "100"]),
    ] {
        // Its name says nothing.
        let path = dir.path().join(name);
        make(&path, "200x120", more);
        let path = {
            let bare = path.with_extension("");
            fs::rename(&path, &bare).unwrap();
            bare
        };
        let film = read(&path);
        if name == "a.webp" && !reads_moving_webp() {
            // Then the person is told what is missing.
            let words = film.unwrap_err().to_string();
            assert_eq!(words, "moving WebP files need FFmpeg 9.0 or newer");
            continue;
        }
        let mut projector = Projector::new();
        projector.show(Some(film.unwrap()));
        let seen = watch(&projector, 20);
        assert_eq!((seen[0].width, seen[0].height), (200, 120));
        let steps: Vec<_> = seen.iter().map(step).collect();
        assert_eq!(steps[0], 0, "{name} {steps:?}");
        // One that a busy machine did not look at is missing in the numbers, too. The colours of a
        // GIF are few, so one step may look like its neighbour.
        let is_in_order = seen.iter().zip(&steps).all(|(picture, step)| {
            let wanted = usize::try_from(picture.number - seen[0].number).unwrap() % 8;
            matches!((step + 8 - wanted) % 8, 0 | 1 | 7)
        });
        assert!(is_in_order, "{name} {steps:?}");
        assert!(
            steps.contains(&7) && steps[8..].contains(&0),
            "{name} {steps:?}"
        );
    }
}

#[test]
fn a_film_runs_at_its_own_speed_only_while_somebody_looks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.mp4");
    make(&path, "1000x500", &["-pix_fmt", "yuv420p"]);
    let mut projector = Projector::new();
    projector.show(Some(read(&path).unwrap()));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(programs(), Vec::<u32>::new(), "nobody has looked yet");
    let seen = watch(&projector, 1);
    assert_eq!((seen[0].width, seen[0].height), (512, 256));
    let begin = Instant::now();
    // It lingers for half a second, so that it is left in the middle of its second round.
    let seen = watch(&projector, 9);
    // Eight more pictures take 0.8 seconds. A busy machine takes longer, never less.
    assert!(
        begin.elapsed() > Duration::from_millis(600),
        "{:?}",
        begin.elapsed()
    );
    assert_eq!(programs().len(), 1);
    let threads = threads();
    assert!(threads <= PARTS, "{threads}");
    let last = seen.last().unwrap();
    let begin = Instant::now();
    while !programs().is_empty() {
        assert!(begin.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(20));
    }
    // It goes on where it was, from the picture that was left there.
    let again = watch(&projector, 3);
    let left = again[0].number - last.number;
    assert!(left < 12, "{left}");
    let steps: Vec<_> = again.iter().map(step).collect();
    let next = (steps[1] + 8 - steps[0]) % 8;
    assert!(next <= 2, "{steps:?}");
    projector.show(None);
    assert!(projector.screen().look().is_none());
    drop(projector);
    assert_eq!(programs(), Vec::<u32>::new());
}

#[test]
fn another_film_takes_over_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("1.gif"), dir.path().join("2.gif"));
    make(&one, "100x100", &[]);
    make(&two, "60x60", &[]);
    let mut projector = Projector::new();
    projector.show(Some(read(&one).unwrap()));
    let before = watch(&projector, 4);
    projector.show(Some(read(&one).unwrap()));
    assert!(projector.screen().look().is_some(), "the same one goes on");
    projector.show(Some(read(&two).unwrap()));
    let after = watch(&projector, 2);
    assert_eq!(after[0].width, 60);
    assert_eq!(step(&after[0]), 0);
    assert!(after[0].number > before[3].number);
}

#[test]
fn what_cannot_move_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let put = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        path
    };
    for (name, more) in [("one.gif", &[][..]), ("one.webp", &["-c:v", "libwebp"])] {
        let path = dir.path().join(name);
        make(&path, "40x40", &[&["-frames:v", "1"][..], more].concat());
        assert_eq!(read(&path), Err(Unusable::Still), "{name}");
    }
    let large = dir.path().join("large.gif");
    make(&large, "4100x16", &[]);
    assert_eq!(read(&large), Err(Unusable::Large));
    let long = put("long.gif", b"GIF89a");
    fs::File::options()
        .write(true)
        .open(&long)
        .unwrap()
        .set_len((128 << 20) + 1)
        .unwrap();
    assert_eq!(read(&long), Err(Unusable::Large));
    for (name, bytes) in [
        ("empty.gif", &b""[..]),
        ("page.mp4", b"<html>sign in first</html>"),
        // A playlist would have ffmpeg open what it names.
        ("list.mp4", b"#EXTM3U\n#EXTINF:5\nfile:///etc/passwd\n"),
        ("cut.mp4", b"\x00\x00\x00\x18ftypmp42\x00\x00"),
        ("cut.webm", b"\x1a\x45\xdf\xa3\xff\xff"),
    ] {
        assert_eq!(read(&put(name, bytes)), Err(Unusable::Kind), "{name}");
    }
    let cut = b"RIFF\x10\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x02\x00";
    // An FFmpeg before 9.0 cannot tell that it is damaged.
    let why = if reads_moving_webp() {
        Unusable::Kind
    } else {
        Unusable::Reader
    };
    assert_eq!(read(&put("cut.webp", cut)), Err(why));
    assert!(read(&put("cut.gif", b"GIF89a\x10\x00\x10")).is_err());
    assert_eq!(read(dir.path()), Err(Unusable::Gone));
    assert_eq!(read(&dir.path().join("none")), Err(Unusable::Gone));
}

#[test]
fn a_film_that_goes_away_leaves_no_program_starting_again_and_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.gif");
    make(&path, "40x40", &[]);
    let mut projector = Projector::new();
    projector.show(Some(read(&path).unwrap()));
    fs::remove_file(&path).unwrap();
    let screen = projector.screen();
    let begin = Instant::now();
    let mut started = 0;
    while begin.elapsed() < Duration::from_secs(2) {
        assert!(screen.look().is_none());
        started += programs().len();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(started < 100, "{started}");
    assert_eq!(programs(), Vec::<u32>::new());
}

#[test]
fn what_lies_beside_the_music_is_found_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("01 Song.flac");
    let film = |name: &str| -> PathBuf {
        let path = dir.path().join(name);
        make(&path, "40x40", &["-f", "gif"]);
        path
    };
    let found = || beside(&music, &Stop::new()).map(|film| film.path().to_owned());
    assert_eq!(found(), None);
    film("Other song.gif");
    fs::write(dir.path().join("cover.jpg"), "a").unwrap();
    assert_eq!(found(), None);
    let front = film("front.gif");
    assert_eq!(found(), Some(front));
    let cover = film("Cover.GIF");
    assert_eq!(found(), Some(cover.clone()));
    // One that stands still is not what is looked for.
    make(
        &dir.path().join("01 song.webp"),
        "40x40",
        &["-frames:v", "1", "-c:v", "libwebp"],
    );
    assert_eq!(found(), Some(cover));
    let own = film("01 SONG.mp4");
    assert_eq!(found(), Some(own));
}
