//! What is read here is what `ffprobe` says, or is left to it. Nothing that a file holds may do any
//! harm.

use std::fs;
use std::io::Cursor;
use std::process::Command as Program;

use sung_testkit::Dice;

use super::*;

#[test]
fn years_and_places_as_people_write_them() {
    for (text, wanted) in [
        ("1998", Some(1998)),
        ("1998-05-01", Some(1998)),
        ("1998/5", Some(1998)),
        ("0000", None),
        ("19985", None),
        ("98", None),
        ("žluť", None),
        ("May 1998", None),
    ] {
        assert_eq!(year(text), wanted, "{text}");
    }
    for (text, wanted) in [
        ("3", Some(3)),
        ("03/12", Some(3)),
        ("0/9", None),
        ("A1", None),
    ] {
        assert_eq!(place_of(text), wanted, "{text}");
    }
    assert_eq!(clean("  a\n\u{0}b\tc "), "a b c");
    assert_eq!(clean(&"é".repeat(9_000)).chars().count(), LETTERS);
}

/// The bytes of a file with a short sound, made with these choices.
fn made(ending: &str, choices: &[&str]) -> Vec<u8> {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(ending);
    let mut program = Program::new("ffmpeg");
    program.args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"]);
    program.args(["sine=440:r=44100:d=2"]);
    if choices.contains(&"attached_pic") {
        program.args(["-f", "lavfi", "-i", "color=red:s=32x32:r=1:d=1"]);
        program.args(["-map", "0", "-map", "1"]);
    }
    let done = program.args(choices).arg(&path).status().unwrap();
    assert!(done.success(), "{ending} {choices:?}");
    fs::read(path).unwrap()
}

fn plain(bytes: &[u8]) -> Option<About> {
    About::from_bytes(Cursor::new(bytes), bytes.len() as u64)
}

/// Both answers have to be the same but for the numbers that the versions of `ffprobe` do not agree
/// about themselves.
fn assert_same(bytes: &[u8], what: &str) {
    let Some(mut ours) = plain(bytes) else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("file");
    fs::write(&path, bytes).unwrap();
    let theirs = About::ask(&path, &Stop::new()).unwrap();
    let off = |one: Option<Duration>, other: Option<Duration>| {
        one.unwrap_or_default().abs_diff(other.unwrap_or_default())
    };
    assert!(
        off(ours.length, theirs.length) < Duration::from_millis(60),
        "{what}: {ours:?} {theirs:?}"
    );
    let rates = [ours.bit_rate, theirs.bit_rate].map(Option::unwrap_or_default);
    assert!(
        rates[0].abs_diff(rates[1]) <= rates[1] / 20,
        "{what}: {rates:?}"
    );
    (ours.length, ours.bit_rate) = (theirs.length, theirs.bit_rate);
    if ours
        .genre
        .as_ref()
        .is_some_and(|genre| genre.starts_with(|sign: char| sign.is_ascii_digit()))
    {
        // It takes "80s" for the kind of music with the number 80, which is Folk.
        ours.genre.clone_from(&theirs.genre);
    }
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(400)]);
    assert_eq!(ours, theirs, "{what}: {start:?}");
}

const TAGS: [&str; 18] = [
    "-metadata",
    "title=A  long\nname, žluť 音",
    "-metadata",
    "artist=Ann",
    "-metadata",
    "album=One",
    "-metadata",
    "album_artist=Various",
    "-metadata",
    "genre=Folk",
    "-metadata",
    "composer=Bob",
    "-metadata",
    "date=1998-05-01",
    "-metadata",
    "track=3/12",
    "-metadata",
    "disc=2",
];

/// Files as programs make them, by what they end with and how they are made.
const KINDS: [(&str, &[&str]); 25] = [
    ("a.flac", &["-sample_fmt", "s16"]),
    (
        "a.flac",
        &["-sample_fmt", "s32", "-ac", "2", "-ar", "96000"],
    ),
    ("a.flac", &["-c:v", "png", "-disposition:v", "attached_pic"]),
    ("a.mp3", &["-b:a", "192k"]),
    ("a.mp3", &["-q:a", "3", "-ac", "2"]),
    ("a.mp3", &["-b:a", "128k", "-write_xing", "0"]),
    ("a.mp3", &["-id3v2_version", "3", "-write_id3v1", "1"]),
    ("a.mp3", &["-id3v2_version", "0", "-write_id3v1", "1"]),
    ("a.mp3", &["-ar", "22050", "-ac", "2"]),
    ("a.mp3", &["-ar", "8000", "-write_xing", "0"]),
    ("a.mp3", &["-c:v", "png", "-disposition:v", "attached_pic"]),
    (
        "a.mp3",
        &[
            "-c:v",
            "mjpeg",
            "-id3v2_version",
            "3",
            "-disposition:v",
            "attached_pic",
        ],
    ),
    ("a.ogg", &["-c:a", "libvorbis", "-ac", "2"]),
    ("a.ogg", &["-c:a", "libvorbis", "-ar", "22050"]),
    ("a.opus", &["-c:a", "libopus", "-ac", "2"]),
    ("a.opus", &["-c:a", "libopus", "-b:a", "24k"]),
    ("a.m4a", &[]),
    (
        "a.m4a",
        &["-ac", "2", "-movflags", "+faststart", "-b:a", "256k"],
    ),
    ("a.m4a", &["-c:a", "alac", "-ar", "48000"]),
    (
        "a.m4a",
        &["-c:a", "alac", "-sample_fmt", "s32p", "-ac", "2"],
    ),
    ("a.m4a", &["-c:v", "png", "-disposition:v", "attached_pic"]),
    // What few have is left to others.
    ("a.m4a", &["-ar", "22050"]),
    ("a.oga", &["-c:a", "flac"]),
    ("a.wav", &[]),
    ("a.aiff", &[]),
];

#[test]
fn files_of_all_kinds_are_read_as_ffprobe_reads_them() {
    for (ending, choices) in KINDS {
        let file = made(ending, &[&TAGS[..], choices].concat());
        let is_rare = ["a.oga", "a.wav", "a.aiff"].contains(&ending)
            || ending == "a.m4a" && choices.contains(&"22050");
        assert_eq!(plain(&file).is_none(), is_rare, "{ending} {choices:?}");
        assert_same(&file, &format!("{ending} {choices:?}"));
    }
}

/// Whatever a damaged file holds, it is read or not, soon and without more memory than it has.
#[test]
fn damaged_files_are_only_not_read() {
    let mut dice = Dice(1);
    let mut read = 0;
    for (ending, choices) in KINDS {
        let file = made(ending, &[&TAGS[..], choices].concat());
        for round in 0..400 {
            // Most of what is read is at the start.
            let near = if round % 2 == 0 { 600 } else { file.len() };
            let (start, end) = file.split_at(near.min(file.len()));
            let damaged = [&dice.damage(start)[..], end].concat();
            read += usize::from(plain(&damaged).is_some());
        }
    }
    // Or this tries nothing.
    assert!(read > 500, "{read}");
}

/// A number in four bytes of seven bits.
fn seven(number: usize) -> [u8; 4] {
    [21, 14, 7, 0].map(|by| u8::try_from(number >> by & 0x7f).unwrap())
}

fn four(number: usize) -> [u8; 4] {
    u32::try_from(number).unwrap().to_be_bytes()
}

/// Something that a program may write into a tag.
fn words(dice: &mut Dice) -> &'static str {
    dice.one(&[
        "Ann",
        "Žluť 音 🎵",
        "é",
        "",
        " ",
        "17",
        "(17)",
        "(17)Rock",
        "(4)(17)",
        "Rock; Pop",
        "Rock\0Pop",
        "1998",
        "1998-05-01T10:00",
        "3/12",
        "03",
        "A\nB",
        "=",
    ])
}

/// A tag of version 2 with frames by chance.
fn tag(dice: &mut Dice) -> Vec<u8> {
    let version = *dice.one(&[2_u8, 3, 3, 4, 4]);
    let names: &[&str] = if version == 2 {
        &[
            "TT2", "TP1", "TAL", "TP2", "TCM", "TCO", "TYE", "TRK", "TPA", "TXX", "COM", "PIC",
            "ULT",
        ]
    } else {
        &[
            "TIT2", "TPE1", "TALB", "TPE2", "TCOM", "TCON", "TYER", "TDRC", "TDOR", "TRCK", "TPOS",
            "TXXX", "COMM", "APIC", "PRIV", "TSSE", "TIT2",
        ]
    };
    let mut frames = Vec::new();
    for _ in 0..dice.below(9) {
        let name = *dice.one(names);
        let text = words(dice);
        let mut said = Vec::new();
        if name.starts_with('T') {
            let own = ["date", "ALBUM ARTIST", "YEAR", "TITLE", "x"];
            let own = format!("{}\0{text}", dice.one(&own));
            let text = if name.starts_with("TX") { &own } else { text };
            let how = dice.below(4);
            said.push(u8::try_from(how).unwrap());
            match how {
                0 => said.extend(
                    text.chars()
                        .map(|letter| u8::try_from(letter).unwrap_or(b'?')),
                ),
                1 => {
                    let is_little = dice.below(2) == 0;
                    // The mark comes again after the name of what a program made up.
                    for (at, part) in text.splitn(2, '\0').enumerate() {
                        let part: String = if at > 0 {
                            format!("\0\u{feff}{part}")
                        } else {
                            format!("\u{feff}{part}")
                        };
                        for unit in part.encode_utf16() {
                            said.extend(if is_little {
                                unit.to_le_bytes()
                            } else {
                                unit.to_be_bytes()
                            });
                        }
                    }
                }
                2 => said.extend(text.encode_utf16().flat_map(u16::to_be_bytes)),
                _ => said.extend(text.as_bytes()),
            }
            if dice.below(3) == 0 {
                said.extend(if matches!(how, 1 | 2) {
                    &[0, 0][..]
                } else {
                    &[0]
                });
            }
        } else if name.ends_with("PIC") || name == "APIC" {
            // This only has to look like a picture.
            let kind: &[u8] = if version == 2 { b"PNG" } else { b"image/png\0" };
            let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90wS\xde";
            said = [&[0], kind, &[3, 0], &png[..], &[7; 200]].concat();
        } else {
            said = vec![b'x'; dice.below(300) + 5];
        }
        frames.extend(name.as_bytes());
        match version {
            2 => frames.extend(&four(said.len())[1..]),
            3 => frames.extend(four(said.len())),
            _ => frames.extend(seven(said.len())),
        }
        if version > 2 {
            frames.extend([0, 0]);
        }
        frames.extend(said);
    }
    frames.extend(vec![0; dice.below(3) * 50]);
    [&b"ID3"[..], &[version, 0, 0], &seven(frames.len()), &frames].concat()
}

#[test]
fn tags_that_nobody_would_write_are_read_as_ffprobe_reads_them() {
    let mut dice = Dice(7);
    let whole = made("a.mp3", &["-id3v2_version", "0", "-map_metadata", "-1"]);
    let mut read = 0;
    for round in 0..80 {
        let file = [&tag(&mut dice)[..], &whole].concat();
        read += usize::from(plain(&file).is_some());
        assert_same(&file, &format!("round {round}"));
    }
    assert!(read > 30, "{read}");
}

#[test]
fn comments_that_nobody_would_write_are_read_as_ffprobe_reads_them() {
    let mut dice = Dice(3);
    let names = [
        "title",
        "TITLE",
        "Artist",
        "ALBUMARTIST",
        "album_artist",
        "ALBUM ARTIST",
        "TRACKNUMBER",
        "DATE",
        "YEAR",
        "ORIGINALDATE",
        "DISCNUMBER",
        "GENRE",
        "genre",
        "COMPOSER",
        "LYRICS",
    ];
    for round in 0..40 {
        let mut said = Vec::new();
        for _ in 0..dice.below(9) {
            let text = format!(
                "{}={}",
                dice.one(&names),
                words(&mut dice).replace('\0', "")
            );
            said.extend(["-metadata".to_owned(), text]);
        }
        let ending = *dice.one(&["a.flac", "a.ogg", "a.opus", "a.m4a"]);
        let said: Vec<&str> = said.iter().map(String::as_str).collect();
        let file = made(ending, &said);
        assert!(plain(&file).is_some(), "{ending} {said:?}");
        assert_same(&file, &format!("round {round}, {ending} {said:?}"));
    }
}
