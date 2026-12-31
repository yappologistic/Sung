//! MP4 files with nothing but a song in them: AAC or Apple's lossless codec, and the tags that iTunes
//! began with.

use std::io::{Read, Seek};
use std::ops::Range;

use super::bytes::{Part, big};
use super::{About, Boxes, Told, id3, length_of, rate_of};

/// The boxes with words that are read, and what they are called here.
const NAMES: [(&[u8; 4], &str); 7] = [
    (b"\xa9nam", "title"),
    (b"\xa9ART", "artist"),
    (b"\xa9alb", "album"),
    (b"aART", "album_artist"),
    (b"\xa9wrt", "composer"),
    (b"\xa9gen", "genre"),
    (b"\xa9day", "date"),
];
/// Samples in a second, by the numbers that AAC has for them. Slower ones may be half of what they
/// say, which only shows when they are decoded.
const RATES: [u32; 6] = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000];

/// What the sound is.
#[derive(Default)]
struct Sound {
    codec: &'static str,
    rate: u32,
    channels: u8,
    depth: Option<u8>,
}

pub(super) fn read<F: Read + Seek>(file: F, size: u64) -> Option<About> {
    let boxes = &mut Boxes::new(file, size);
    let movie = boxes.find(0..size, *b"moov")?;
    let (mut song, mut told) = (None, Told::default());
    let mut left = movie;
    while !left.is_empty() {
        match boxes.next(&mut left)? {
            (name, track) if name == *b"trak" => {
                // A second one is a film, a picture or chapters.
                if song.is_some() || !boxes.is_sound(track.clone())? {
                    return None;
                }
                song = Some(track);
            }
            (name, inside) if name == *b"udta" => tags(boxes, inside, &mut told)?,
            (name, _) if name == *b"meta" => return None,
            _ => {}
        }
    }
    let song = song?;
    let media = boxes.find(song.clone(), *b"mdia")?;
    let length = if boxes.find(song.clone(), *b"edts").is_some() {
        boxes.told(song)?
    } else {
        let head = boxes.find(media.clone(), *b"mdhd")?.start;
        let [0, ..] = boxes.read::<4>(head)? else {
            return None;
        };
        let units = boxes.number(head + 16)?;
        length_of(units.into(), boxes.number(head + 12)?)?
    };
    let table = boxes.find(media, *b"minf")?;
    let table = boxes.find(table, *b"stbl")?;
    let sound = boxes.find(table.clone(), *b"stsd")?;
    let sound = sound_of(boxes, sound)?;
    let sizes = boxes.find(table, *b"stsz")?;
    let sizes = boxes.bytes(sizes)?;
    let mut sizes = Part(&sizes);
    sizes.take(4)?;
    let (each, count) = (sizes.be(4)?, sizes.be(4)?);
    let bytes: u64 = if each > 0 {
        u64::from(each) * u64::from(count)
    } else {
        let sizes = sizes.0.as_chunks::<4>().0.iter();
        sizes.map(|size| u64::from(big(size))).sum()
    };
    Some(About {
        length: Some(length),
        codec: Some(sound.codec.to_owned()),
        bit_rate: Some(rate_of(bytes, length)?),
        sample_rate: Some(sound.rate),
        depth: sound.depth,
        channels: Some(sound.channels),
        ..told.about()
    })
}

fn sound_of<F: Read + Seek>(boxes: &mut Boxes<F>, place: Range<u64>) -> Option<Sound> {
    if boxes.number(place.start + 4)? != 1 {
        return None;
    }
    let (codec, inside) = boxes.next(&mut (place.start + 8..place.end))?;
    // The version, which QuickTime made longer.
    if boxes.read(inside.start + 8)? != [0, 0] {
        return None;
    }
    let inside = inside.start + 28..inside.end;
    match &codec {
        b"alac" => {
            let about = boxes.find(inside, *b"alac")?;
            let about = boxes.bytes(about)?;
            let [
                _,
                _,
                _,
                _,
                _,
                _,
                _,
                _,
                _,
                depth,
                _,
                _,
                _,
                channels,
                _,
                _,
                ..,
            ] = *about
            else {
                return None;
            };
            Some(Sound {
                codec: "ALAC",
                rate: big(about.get(24..28)?),
                channels,
                depth: Some(depth),
            })
        }
        b"mp4a" => {
            let about = boxes.find(inside, *b"esds")?;
            let [kind, how @ ..] = decoder(&boxes.bytes(about)?)?;
            let [first, second] = how;
            // The plain kind of AAC, and one or two channels.
            let rate = RATES.get(usize::from((first & 7) << 1 | second >> 7))?;
            let channels = second >> 3 & 15;
            (kind == 0x40 && first >> 3 == 2 && matches!(channels, 1 | 2)).then_some(Sound {
                codec: "AAC",
                rate: *rate,
                channels,
                depth: None,
            })
        }
        _ => None,
    }
}

/// The kind of codec, and the two bytes that say how it is used, if there is no more to it
/// (ISO/IEC 14496-1).
fn decoder(bytes: &[u8]) -> Option<[u8; 3]> {
    let mut left = Part(bytes.get(4..)?);
    // The length of a part has seven bits in each byte, and no other one is needed here.
    let part = |left: &mut Part<'_>, wanted: u32| {
        let is_it = left.be(1)? == wanted;
        while left.be(1)? & 0x80 != 0 {}
        is_it.then_some(())
    };
    part(&mut left, 3)?;
    let [_, _, 0] = *left.take(3)? else {
        return None;
    };
    part(&mut left, 4)?;
    let [kind, ..] = *left.take(13)? else {
        return None;
    };
    if left.be(1)? != 5 {
        return None;
    }
    let mut size = left.be(1)?;
    while size & 0x80 != 0 {
        size = left.be(1)?;
    }
    let how = left.take(usize::try_from(size).ok()?)?;
    match *how {
        // The rest says that there is nothing of the later kind in it.
        [first, second] | [first, second, 0x56, 0xe5, 0] => Some([kind, first, second]),
        _ => None,
    }
}

fn tags<F: Read + Seek>(boxes: &mut Boxes<F>, place: Range<u64>, told: &mut Told) -> Option<()> {
    let mut left = place;
    while left.end.saturating_sub(left.start) >= 8 {
        let (name, inside) = boxes.next(&mut left)?;
        match &name {
            // As in films of QuickTime.
            [0xa9, ..] => return None,
            b"meta" => {
                let Some(list) = boxes.find(inside.start + 4..inside.end, *b"ilst") else {
                    continue;
                };
                items(boxes, list, told)?;
            }
            _ => {}
        }
    }
    Some(())
}

fn items<F: Read + Seek>(
    boxes: &mut Boxes<F>,
    mut left: Range<u64>,
    told: &mut Told,
) -> Option<()> {
    while !left.is_empty() {
        let (name, mut inside) = boxes.next(&mut left)?;
        let ours = NAMES.iter().find(|(theirs, _)| **theirs == name);
        let mut kind = ours.map_or("", |(_, name)| *name).to_owned();
        if name == *b"----" {
            // One that a program made up: whose it is, its name, and then as the others.
            boxes
                .next(&mut inside)
                .filter(|(name, _)| name == b"mean")?;
            let (_, own) = boxes
                .next(&mut inside)
                .filter(|(name, _)| name == b"name")?;
            let own = boxes.bytes(own.start + 4..own.end)?;
            kind = String::from_utf8(own).ok()?;
        }
        let is_read = !kind.is_empty() || matches!(&name, b"trkn" | b"disk" | b"gnre" | b"covr");
        if !is_read || inside.is_empty() {
            continue;
        }
        let (_, data) = boxes
            .next(&mut inside)
            .filter(|(name, _)| name == b"data")?;
        let form = boxes.number(data.start)?;
        let value = data.start + 8..data.end;
        if name == *b"covr" {
            // JPEG and PNG.
            told.has_picture = matches!(form, 13 | 14).then_some(true)?;
            continue;
        }
        if !inside.is_empty() {
            return None;
        }
        match &name {
            b"trkn" | b"disk" => {
                let [_, _, place @ ..] = boxes.read::<4>(value.start)?;
                let kind = if name == *b"trkn" { "track" } else { "disc" };
                told.set(kind, &big(&place).to_string());
            }
            b"gnre" => {
                let number = usize::try_from(big(&boxes.read::<2>(value.start)?)).ok()?;
                told.set("genre", id3::genre(number.checked_sub(1)?)?);
            }
            _ if form == 1 => told.set(&kind, std::str::from_utf8(&boxes.bytes(value)?).ok()?),
            // Numbers and the like, in what a program made up.
            _ if name == *b"----" => {}
            _ => return None,
        }
    }
    Some(())
}
