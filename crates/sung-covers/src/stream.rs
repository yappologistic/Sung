//! Playlists of HTTP Live Streaming, as far as a cover needs them: which stream to take, and the
//! one file behind it. <https://www.rfc-editor.org/rfc/rfc8216>

use std::collections::HashSet;

/// The most lines of a playlist that belongs to one cover.
const LINES: usize = 512;
/// The longest film, in seconds, and the most parts.
const SECONDS: f64 = 60.0;
const PARTS: usize = 64;
/// The largest file. A cover of 800 pixels a side at 3 Mbit/s and 30 seconds has 11 MB.
pub(crate) const LARGEST: u64 = 16 << 20;
/// The sides of a film that is taken, in pixels, and the one that would be best: what is shown.
const SIDES: std::ops::RangeInclusive<u32> = 128..=800;
const BEST: u32 = 512;
/// Bits and pictures a second.
const BITS: u64 = 3_000_000;
const PICTURES: f64 = 30.0;

/// A value of an attribute list, as in `#EXT-X-MAP:URI="a.mp4",BYTERANGE="800@0"`.
fn attribute<'a>(line: &'a str, wanted: &str) -> Option<&'a str> {
    let (_, mut rest) = line.split_once(':')?;
    loop {
        let (name, after) = rest.split_once('=')?;
        let (value, next) = if let Some(quoted) = after.strip_prefix('"') {
            let (value, next) = quoted.split_once('"')?;
            (value, next.strip_prefix(',').unwrap_or(next))
        } else {
            after.split_once(',').unwrap_or((after, ""))
        };
        if name.trim() == wanted {
            return Some(value);
        }
        rest = next;
    }
}

/// Where a line of a playlist leads. The caller checks whether it may go there.
fn join(base: &str, to: &str) -> Option<String> {
    if to.contains("://") {
        return Some(to.to_owned());
    }
    let base = base.split(['?', '#']).next()?;
    let host = base.find("://")? + 3;
    if to.starts_with('/') {
        let end = base.get(host..)?.find('/')? + host;
        return Some(format!("{}{to}", base.get(..end)?));
    }
    let (folder, _) = base.rsplit_once('/').filter(|(at, _)| at.len() >= host)?;
    Some(format!("{folder}/{to}"))
}

/// The streams that are square, small and of a kind that every machine reads, best first.
pub(crate) fn choices(playlist: &str, base: &str) -> Vec<String> {
    let mut lines = playlist.lines().peekable();
    let mut found = Vec::new();
    while let Some(line) = lines.next() {
        if !line.starts_with("#EXT-X-STREAM-INF:") {
            continue;
        }
        let Some(place) = lines.peek().filter(|next| !next.starts_with('#')) else {
            continue;
        };
        if let Some(side) = side(line)
            && let Some(url) = join(base, place.trim())
        {
            found.push((side.abs_diff(BEST), url));
        }
    }
    found.sort_by_key(|(far, _)| *far);
    found.into_iter().map(|(_, url)| url).collect()
}

/// The side of a stream that can be taken.
fn side(line: &str) -> Option<u32> {
    let (width, height) = attribute(line, "RESOLUTION")?.split_once('x')?;
    let side: u32 = width.parse().ok()?;
    let is_square = height.parse() == Ok(side) && SIDES.contains(&side);
    let is_h264 = attribute(line, "CODECS")?.starts_with("avc1");
    let is_plain = attribute(line, "VIDEO-RANGE").is_none_or(|range| range == "SDR");
    let rate = attribute(line, "FRAME-RATE").map_or(Ok(PICTURES), str::parse);
    let bits: u64 = attribute(line, "BANDWIDTH")?.parse().ok()?;
    let is_small = rate.is_ok_and(|rate: f64| rate <= PICTURES) && bits <= BITS;
    (is_square && is_h264 && is_plain && is_small).then_some(side)
}

/// The one file of a stream. `None` if it has several, is locked, has no end or is too large.
pub(crate) fn file(playlist: &str, base: &str) -> Option<String> {
    let mut files = HashSet::new();
    let (mut seconds, mut parts, mut bytes, mut is_whole) = (0.0, 0, 0_u64, false);
    for (number, line) in playlist.lines().enumerate() {
        if number == LINES {
            return None;
        }
        if line == "#EXT-X-ENDLIST" {
            is_whole = true;
        } else if line.starts_with("#EXT-X-KEY:") {
            if attribute(line, "METHOD") != Some("NONE") {
                return None;
            }
        } else if let Some(range) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            bytes = bytes.checked_add(length(range)?)?;
        } else if line.starts_with("#EXT-X-MAP:") {
            if let Some(range) = attribute(line, "BYTERANGE") {
                bytes = bytes.checked_add(length(range)?)?;
            }
            files.insert(join(base, attribute(line, "URI")?)?);
        } else if let Some(part) = line.strip_prefix("#EXTINF:") {
            let time: f64 = part.split(',').next()?.trim().parse().ok()?;
            seconds += time;
            parts += 1;
        } else if !line.is_empty() && !line.starts_with('#') {
            files.insert(join(base, line.trim())?);
        }
    }
    let fits = seconds > 0.0 && seconds <= SECONDS && (1..=PARTS).contains(&parts);
    let mut files = files.into_iter();
    let (file, others) = (files.next()?, files.next());
    let path = file.split(['?', '#']).next()?;
    let is_film = others.is_none() && path.to_ascii_lowercase().ends_with(".mp4");
    (is_whole && fits && bytes <= LARGEST && is_film).then_some(file)
}

/// The length in a range written as `800@0`.
fn length(range: &str) -> Option<u64> {
    range.split('@').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://films.test/a/master.m3u8?x=/y";

    #[test]
    fn a_place_is_found_from_where_it_is_written() {
        for (to, want) in [
            ("b.mp4", "https://films.test/a/b.mp4"),
            ("/b.mp4", "https://films.test/b.mp4"),
            ("https://other.test/b", "https://other.test/b"),
        ] {
            assert_eq!(join(BASE, to).as_deref(), Some(want));
        }
        assert_eq!(join("https://films.test", "b"), None);
    }

    #[test]
    fn the_stream_nearest_to_what_is_shown_is_taken() {
        let stream = |width: u32, height: u32, more: &str, name: &str| {
            format!(
                "#EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION={width}x{height},{more}\n{name}\n"
            )
        };
        let good = "CODECS=\"avc1.64001f,mp4a.40.2\",FRAME-RATE=30.000,VIDEO-RANGE=SDR";
        let list = [
            "#EXTM3U\n".to_owned(),
            stream(800, 800, good, "far.m3u8"),
            stream(486, 486, good, "near.m3u8"),
            stream(512, 512, "CODECS=\"hvc1.1\"", "other codec"),
            stream(512, 512, &good.replace("SDR", "PQ"), "too bright"),
            stream(512, 512, &good.replace("30.000", "60"), "too fast"),
            stream(512, 683, good, "tall"),
            stream(1080, 1080, good, "too large"),
            stream(512, 512, good, "#EXT-X-ENDLIST"),
        ]
        .concat();
        assert_eq!(
            choices(&list, BASE),
            [
                "https://films.test/a/near.m3u8",
                "https://films.test/a/far.m3u8"
            ]
        );
    }

    #[test]
    fn only_a_short_open_film_in_one_file_is_taken() {
        let good = "#EXTM3U\n#EXT-X-MAP:URI=\"f.mp4\",BYTERANGE=\"800@0\"\n#EXTINF:5.0,\n\
                    #EXT-X-BYTERANGE:900@800\nf.mp4\n#EXTINF:5,\n#EXT-X-BYTERANGE:900\nf.mp4\n\
                    #EXT-X-ENDLIST\n";
        let found = Some("https://films.test/a/f.mp4".to_owned());
        assert_eq!(file(good, BASE), found);
        for (from, to) in [
            ("#EXT-X-ENDLIST\n", ""),
            ("5.0", "56"),
            ("5.0", "NaN"),
            ("5.0", "-9"),
            ("900\n", "18446744073709551615\n"),
            ("900\n", "16777216\n"),
            ("f.mp4\n#EXTINF", "g.mp4\n#EXTINF"),
            ("#EXTM3U\n", "#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n"),
            ("#EXTM3U\n", &"#\n".repeat(600)),
        ] {
            assert_eq!(file(&good.replacen(from, to, 1), BASE), None, "{from} {to}");
        }
        assert_eq!(file(&good.replace(".mp4", ".ts"), BASE), None);
        assert_eq!(file("", BASE), None);
    }
}
