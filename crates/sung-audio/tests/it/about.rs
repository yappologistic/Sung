//! What files say about themselves, asked of real ones made here.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use sung_audio::{About, Error, Stop};

/// Makes a second of sound with these tags.
fn make(path: &Path, format: &[&str], tags: &[&str]) {
    let mut program = Command::new("ffmpeg");
    program.args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"]);
    program
        .args(["sine=440:r=44100:d=1", "-ac", "2"])
        .args(format);
    for tag in tags {
        program.args(["-metadata", tag]);
    }
    assert!(program.arg(path).status().unwrap().success());
}

#[test]
fn tags_and_sound_of_every_kind_of_file() {
    let home = tempfile::tempdir().unwrap();
    let tags = [
        "title=A  long\nname",
        "artist=Ann",
        "album=One",
        "album_artist=Various",
        "genre=Folk",
        "composer=Bob",
        "date=1998-05-01",
        "track=3/12",
        "disc=2",
    ];
    for (name, format, codec, depth) in [
        // A name that looks like an option or a protocol is only a name.
        ("-a:b%d.flac", &["-sample_fmt", "s16"][..], "FLAC", Some(16)),
        ("b.flac", &["-sample_fmt", "s32"], "FLAC", Some(24)),
        ("c.mp3", &["-id3v2_version", "3"], "MP3", None),
        ("d.opus", &["-ar", "48000"], "OPUS", None),
        ("e.m4a", &[], "AAC", None),
        ("f.ogg", &["-c:a", "libvorbis"], "VORBIS", None),
    ] {
        let path = home.path().join(name);
        make(&path, format, &tags);
        let about = About::read(&path, &Stop::new()).unwrap();
        assert_eq!(about.title.as_deref(), Some("A long name"), "{name}");
        assert_eq!(about.artist.as_deref(), Some("Ann"), "{name}");
        assert_eq!(about.album.as_deref(), Some("One"), "{name}");
        assert_eq!(about.album_artist.as_deref(), Some("Various"), "{name}");
        assert_eq!(about.genre.as_deref(), Some("Folk"), "{name}");
        assert_eq!(about.composer.as_deref(), Some("Bob"), "{name}");
        assert_eq!(about.year, Some(1998), "{name}");
        assert_eq!((about.number, about.disc), (Some(3), Some(2)), "{name}");
        assert_eq!(about.codec.as_deref(), Some(codec), "{name}");
        assert_eq!((about.depth, about.channels), (depth, Some(2)), "{name}");
        assert!(about.bit_rate.is_some() && about.sample_rate.is_some());
        let off = about.length.unwrap().abs_diff(Duration::from_secs(1));
        assert!(off < Duration::from_millis(60), "{name}: {off:?}");
        assert!(!about.has_picture);
    }
}

#[test]
fn a_file_that_is_no_sound_is_an_error_and_asking_can_be_stopped() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("text.mp3");
    std::fs::write(&path, "no sound").unwrap();
    for path in [&path, &home.path().join("missing.mp3")] {
        let error = About::read(path, &Stop::new()).unwrap_err();
        assert!(matches!(error, Error::Decode(_)), "{error}");
    }
    // Reading this one would wait for whoever writes to it, which is nobody.
    let pipe = home.path().join("pipe.mp3");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    let stop = Stop::new();
    let guard = stop.on_drop();
    let asking = std::thread::spawn(move || About::read(&pipe, &stop));
    std::thread::park_timeout(Duration::from_millis(200));
    let begin = Instant::now();
    drop(guard);
    asking.join().unwrap().unwrap_err();
    assert!(begin.elapsed() < Duration::from_millis(500));
}
