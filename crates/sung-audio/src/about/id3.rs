//! ID3 tags: version 2, which stands before the sound, and version 1, which is the last 128 bytes.
//! <https://id3.org/id3v2.4.0-structure>

use std::io::{Cursor, Read, Seek};

use super::Told;
use super::bytes::{Part, Reader, big};

/// The most frames that are looked at. A song has ten to thirty.
const FRAMES: usize = 4096;
/// How much of a frame with a picture is read: how it is written, what kind of picture it is, what it
/// shows, and more than nothing of it.
const PICTURE: u64 = 64;

/// The frames that are read, in the three versions, and what they are called here. Version 2.4 has
/// the names of 2.3 and some more.
const NAMES: [(&str, &str); 18] = [
    ("TIT2", "title"),
    ("TT2", "title"),
    ("TPE1", "artist"),
    ("TP1", "artist"),
    ("TALB", "album"),
    ("TAL", "album"),
    ("TPE2", "album_artist"),
    ("TP2", "album_artist"),
    ("TCOM", "composer"),
    ("TCON", "genre"),
    ("TCO", "genre"),
    ("TYER", "date"),
    ("TYE", "date"),
    ("TDRC", "date"),
    ("TDOR", "tdor"),
    ("TRCK", "track"),
    ("TRK", "track"),
    ("TPOS", "disc"),
];

/// The kinds of music by the numbers that version 1 has for them, up to those that programs do not
/// agree about.
const GENRES: &str = "Blues|Classic Rock|Country|Dance|Disco|Funk|Grunge|Hip-Hop|Jazz|Metal|New Age|\
Oldies|Other|Pop|R&B|Rap|Reggae|Rock|Techno|Industrial|Alternative|Ska|Death Metal|Pranks|Soundtrack|\
Euro-Techno|Ambient|Trip-Hop|Vocal|Jazz+Funk|Fusion|Trance|Classical|Instrumental|Acid|House|Game|\
Sound Clip|Gospel|Noise|AlternRock|Bass|Soul|Punk|Space|Meditative|Instrumental Pop|\
Instrumental Rock|Ethnic|Gothic|Darkwave|Techno-Industrial|Electronic|Pop-Folk|Eurodance|Dream|\
Southern Rock|Comedy|Cult|Gangsta|Top 40|Christian Rap|Pop/Funk|Jungle|Native American|Cabaret|\
New Wave|Psychedelic|Rave|Showtunes|Trailer|Lo-Fi|Tribal|Acid Punk|Acid Jazz|Polka|Retro|Musical|\
Rock & Roll|Hard Rock|Folk|Folk-Rock|National Folk|Swing|Fast Fusion|Bebop|Latin|Revival|Celtic|\
Bluegrass|Avantgarde|Gothic Rock|Progressive Rock|Psychedelic Rock|Symphonic Rock|Slow Rock|\
Big Band|Chorus|Easy Listening|Acoustic|Humour|Speech|Chanson|Opera|Chamber Music|Sonata|Symphony|\
Booty Bass|Primus|Porn Groove|Satire|Slow Jam|Club|Tango|Samba|Folklore|Ballad|Power Ballad|\
Rhythmic Soul|Freestyle|Duet|Punk Rock|Drum Solo|A Cappella|Euro-House|Dance Hall";

pub(super) fn genre(number: usize) -> Option<&'static str> {
    GENRES.split('|').nth(number)
}

/// Reads a tag at the start of a file and goes to its end. `None` if there is something in it that
/// is rare enough to leave to others, or no sense.
pub(super) fn read<F: Read + Seek>(file: &mut Reader<F>, told: &mut Told) -> Option<()> {
    let [b'I', b'D', b'3', version @ 2..=4, _, flags, size @ ..] = file.few::<10>()? else {
        return None;
    };
    if size.iter().any(|byte| *byte > 0x7f) {
        return None;
    }
    let size = seven(big(&size));
    let end = file.at() + u64::from(size);
    if version == 2 && flags & 0x40 != 0 {
        // Compressed, in a way that was never said.
        return None;
    }
    if version < 4 && flags & 0x80 != 0 {
        // Where it would look like sound, a zero was put into it.
        let body = plain(&file.bytes(size.into())?);
        let size = body.len() as u64;
        frames(
            &mut Reader::new(Cursor::new(body), size),
            size,
            version,
            flags,
            told,
        )?;
    } else {
        frames(file, end, version, flags, told)?;
    }
    let foot = if version == 4 && flags & 0x10 != 0 {
        10
    } else {
        0
    };
    file.go(end + foot)
}

/// A number written in four bytes of seven bits each.
fn seven(number: u32) -> u32 {
    let bits = [24, 16, 8, 0].map(|by| number >> by & 0x7f);
    bits.into_iter().fold(0, |number, bits| number << 7 | bits)
}

fn plain(bytes: &[u8]) -> Vec<u8> {
    let mut before = 0;
    let kept = bytes.iter().filter(|byte| {
        let is_filling = before == 0xff && **byte == 0;
        before = **byte;
        !is_filling
    });
    kept.copied().collect()
}

fn frames<F: Read + Seek>(
    file: &mut Reader<F>,
    end: u64,
    version: u8,
    flags: u8,
    told: &mut Told,
) -> Option<()> {
    if version > 2 && flags & 0x40 != 0 {
        let size = big(&file.few::<4>()?);
        // The later version counts these four bytes as well.
        let size = if version == 4 {
            seven(size).checked_sub(4)?
        } else {
            size
        };
        file.skip(size.into())?;
    }
    let head = if version == 2 { 6 } else { 10 };
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..FRAMES {
        if file.at() + head > end {
            return Some(());
        }
        let (name, size, how) = if version == 2 {
            let [name @ .., a, b, c] = file.few::<6>()?;
            (name.to_vec(), big(&[a, b, c]), 0)
        } else {
            let [a, b, c, d, size @ ..] = file.few::<10>()?;
            let [size @ .., _, how] = size;
            (vec![a, b, c, d], big(&size), how)
        };
        if !is_name(&name) {
            // The rest is empty.
            return Some(());
        }
        let begin = file.at();
        let size = if version == 4 {
            length(file, size, end)?
        } else {
            size
        };
        let next = begin + u64::from(size);
        if next > end {
            return Some(());
        }
        file.go(begin)?;
        let name = std::str::from_utf8(&name).ok()?;
        let ours = NAMES.iter().find(|(theirs, _)| *theirs == name);
        let is_own = matches!(name, "TXXX" | "TXX");
        let is_picture = matches!(name, "APIC" | "PIC");
        if size > 0 && (ours.is_some() || is_own || is_picture) {
            if how != 0 {
                // Compressed, encrypted, in a group, or with zeros put into it.
                return None;
            }
            if is_picture {
                let begin = file.bytes(PICTURE.min(size.into()))?;
                picture(&begin, version)?;
                told.has_picture = true;
            } else {
                let (own, text) = words(&file.bytes(size.into())?, is_own)?;
                let theirs = if is_own { &own } else { name };
                let kind = ours.map_or(&*own, |(_, name)| name);
                // Of two frames with one name the first counts, and of two that mean the same the
                // last.
                if !text.is_empty() && !seen.iter().any(|name| name.eq_ignore_ascii_case(theirs)) {
                    seen.push(theirs.to_owned());
                    let is_year = text.len() == 4 && text.bytes().all(|sign| sign.is_ascii_digit());
                    match name {
                        "TCON" | "TCO" => told.set(kind, &music(&text)?),
                        "TYER" | "TYE" if !is_year => {}
                        _ => told.set(kind, &text),
                    }
                }
            }
        }
        file.go(next)?;
    }
    None
}

fn is_name(name: &[u8]) -> bool {
    let fits = |byte: &u8| byte.is_ascii_uppercase() || byte.is_ascii_digit();
    name.iter().all(fits)
}

/// How long a frame of version 2.4 is. Some programs write it as in the version before; then what is
/// a frame after it tells which it is.
fn length<F: Read + Seek>(file: &mut Reader<F>, size: u32, end: u64) -> Option<u32> {
    let short = seven(size);
    if size < 0x80 {
        return Some(size);
    }
    let begin = file.at();
    let mut fits = |size: u32| {
        let next = begin + u64::from(size);
        if next + 10 > end {
            return next <= end;
        }
        let name = file.go(next).and_then(|()| file.few::<4>());
        name.is_some_and(|name| name == [0; 4] || is_name(&name))
    };
    if fits(short) {
        Some(short)
    } else {
        fits(size).then_some(size)
    }
}

/// Something if a picture is one that can be drawn.
fn picture(bytes: &[u8], version: u8) -> Option<()> {
    let left = bytes.get(1..)?;
    let kind = if version == 2 {
        left.get(..3)?
    } else {
        left.split(|byte| *byte == 0).next()?
    };
    super::is_drawn(kind).then_some(())
}

/// The words of a frame. One that a program made up begins with what it is called.
fn words(bytes: &[u8], is_own: bool) -> Option<(String, String)> {
    let (how, bytes) = bytes.split_first()?;
    let text = match how {
        0 => bytes.iter().copied().map(char::from).collect(),
        1 | 2 => wide(bytes, *how == 1)?,
        3 => std::str::from_utf8(bytes).ok()?.to_owned(),
        _ => return None,
    };
    let mut parts = text.split('\0');
    let own = if is_own { parts.next()? } else { "" };
    let first = parts.next().unwrap_or_default().to_owned();
    // What several are joined with is not for us to say.
    parts.all(str::is_empty).then_some((own.to_owned(), first))
}

/// Text in pairs of bytes. `is_marked` is that it says itself in which order they are, which it may
/// do again after what a frame is called.
fn wide(bytes: &[u8], is_marked: bool) -> Option<String> {
    let mut is_little = false;
    let pairs = bytes.as_chunks::<2>().0.iter();
    let units = pairs.filter_map(|pair| {
        let is_mark = is_marked && matches!(pair, [0xff, 0xfe] | [0xfe, 0xff]);
        if is_mark {
            is_little = *pair == [0xff, 0xfe];
        }
        (!is_mark).then(|| {
            if is_little {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
    });
    let units: Vec<u16> = units.collect();
    if is_marked && !matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..] | []) {
        return None;
    }
    String::from_utf16(&units).ok()
}

/// The kind of music in "Folk", "17" or "(17)Rock".
fn music(text: &str) -> Option<String> {
    let number = text.strip_prefix('(').and_then(|rest| rest.split_once(')'));
    let number = number.map_or(text, |(number, _)| number);
    let kind = match number.trim().parse() {
        Ok(number) => genre(number)?,
        Err(_) => text,
    };
    Some(kind.to_owned())
}

/// Reads the last 128 bytes of a file, if they are a tag.
pub(super) fn old<F: Read + Seek>(file: &mut Reader<F>, told: &mut Told) -> Option<()> {
    file.go(file.size().checked_sub(128)?)?;
    let bytes = file.few::<128>()?;
    let mut left = Part(bytes.strip_prefix(b"TAG")?);
    for (name, size) in [("title", 30), ("artist", 30), ("album", 30), ("date", 4)] {
        let text = left.take(size)?.split(|byte| *byte == 0).next()?;
        let text: String = text.iter().copied().map(char::from).collect();
        told.first(name, &text);
    }
    left.take(28)?;
    let [zero, number, kind] = *left.0 else {
        return None;
    };
    if zero == 0 && number > 0 {
        told.first("track", &number.to_string());
    }
    // 255 is "none".
    if kind < u8::MAX {
        told.first("genre", genre(kind.into())?);
    }
    Some(())
}
