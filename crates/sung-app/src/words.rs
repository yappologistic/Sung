//! Numbers and faults put into words.

use std::borrow::Cow;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{HourCycle, LocalTime};
pub(crate) use sung_language::grouped;
use sung_language::{Language, decimal, mark, tr, trn};
use sung_model::{Collection, CollectionKind, Problem, Scan, Track};

/// A time as a player shows it: "3:48", or "1:02:09" from an hour.
pub fn time(at: Duration) -> String {
    let seconds = at.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A length that may not be known.
pub fn length(duration: Option<Duration>) -> String {
    duration.map_or_else(|| "--:--".to_owned(), time)
}

/// A time as it is said: "1 minute 25".
pub fn spoken(at: Duration) -> String {
    let seconds = at.as_secs();
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    match minutes {
        0 => tr!("{seconds} seconds", seconds),
        1 => tr!("1 minute {seconds}", seconds),
        _ => tr!("{minutes} minutes {seconds}", minutes, seconds),
    }
}

/// "1 song", "24 songs".
pub fn songs(count: usize) -> String {
    trn!(count, "1 song", "{count} songs", count = grouped(count))
}

/// The time of day after some time, as the clocks of this computer show it.
pub(crate) fn clock_in(left: Duration) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let at = now.unwrap_or_default().saturating_add(left);
    let at = i64::try_from(at.as_millis()).unwrap_or(i64::MAX);
    clock(LocalTime::at(at), rune::system_hour_cycle())
}

/// "24 December 2026, 21:04", by the clocks of this computer.
pub(crate) fn day_and_time(at: LocalTime) -> String {
    const MONTHS: [&str; 12] = [
        mark!("January"),
        mark!("February"),
        mark!("March"),
        mark!("April"),
        mark!("May"),
        mark!("June"),
        mark!("July"),
        mark!("August"),
        mark!("September"),
        mark!("October"),
        mark!("November"),
        mark!("December"),
    ];
    let month = usize::try_from(at.month).unwrap_or_default();
    let month = MONTHS.get(month.saturating_sub(1)).unwrap_or(&"");
    tr!(
        "{day} {month} {year}, {time}",
        day = at.day,
        month = tr(month),
        year = at.year,
        time = clock(at, rune::system_hour_cycle())
    )
}

fn clock(at: LocalTime, cycle: HourCycle) -> String {
    let LocalTime { hour, minute, .. } = at;
    match cycle {
        HourCycle::H24 => format!("{hour:02}:{minute:02}"),
        HourCycle::H12 => {
            let half = if hour < 12 { tr!("am") } else { tr!("pm") };
            format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
        }
    }
}

/// How long all the songs are together, "1 h 38 min". `None` if one of them is unknown, because
/// a sum that leaves it out is wrong.
pub fn total<'a>(tracks: impl IntoIterator<Item = &'a Track>) -> Option<String> {
    let sum: Duration = tracks
        .into_iter()
        .map(|track| track.duration)
        .sum::<Option<Duration>>()?;
    let minutes = (sum.as_secs() + 30) / 60;
    Some(match (minutes / 60, minutes % 60) {
        (0, minutes) => tr!("{minutes} min", minutes = minutes.max(1)),
        (hours, 0) => tr!("{hours} h", hours),
        (hours, minutes) => tr!("{hours} h {minutes} min", hours, minutes),
    })
}

/// How long something was listened to: "38 min", "12 h 5 min", and from a hundred hours on "231 h".
pub fn listened(time: Duration) -> String {
    let minutes = time.as_secs().saturating_add(30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) if time.is_zero() => tr!("{minutes} min", minutes = 0),
        (0, minutes) => tr!("{minutes} min", minutes = minutes.max(1)),
        (hours @ 100.., _) => tr!(
            "{hours} h",
            hours = grouped(usize::try_from(hours).unwrap_or(usize::MAX))
        ),
        (hours, 0) => tr!("{hours} h", hours),
        (hours, minutes) => tr!("{hours} h {minutes} min", hours, minutes),
    }
}

/// "once", "37 times".
pub fn plays(count: u32) -> String {
    trn!(
        count,
        "once",
        "{count} times",
        count = grouped(count as usize)
    )
}

/// How long ago something was, as roughly as it is remembered.
pub fn ago(at: SystemTime, now: SystemTime) -> String {
    // A clock that was put back says it is still to come.
    let seconds = now.duration_since(at).unwrap_or_default().as_secs();
    match seconds {
        0..60 => tr!("just now").to_owned(),
        60..3_600 => trn!(seconds / 60, "1 minute ago", "{count} minutes ago"),
        3_600..86_400 => trn!(seconds / 3_600, "1 hour ago", "{count} hours ago"),
        86_400..604_800 => trn!(seconds / 86_400, "1 day ago", "{count} days ago"),
        604_800..2_592_000 => trn!(seconds / 604_800, "1 week ago", "{count} weeks ago"),
        2_592_000..31_536_000 => {
            trn!(seconds / 2_592_000, "1 month ago", "{count} months ago")
        }
        _ => trn!(seconds / 31_536_000, "1 year ago", "{count} years ago"),
    }
}

/// So many stars.
pub(crate) fn stars(stars: u8) -> String {
    trn!(stars, "1 star", "{count} stars")
}

/// So many bytes: "812 MB", "4.0 MB", "1.2 GB".
pub fn size(bytes: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "rounded to a tenth")]
    let bytes = bytes as f64;
    // The limits are where the number would round to a thousand or to 10.0.
    let (value, unit) = if bytes >= 999.5e6 {
        (bytes / 1e9, "GB")
    } else if bytes >= 999.5e3 {
        (bytes / 1e6, "MB")
    } else {
        (bytes / 1e3, "kB")
    };
    if value < 9.95 {
        format!("{} {unit}", decimal(value, 1))
    } else {
        format!("{value:.0} {unit}")
    }
}

/// What went wrong with a page: a sentence and what might help.
pub(crate) fn page_problem(problem: &Problem) -> (String, Option<String>) {
    match problem {
        Problem::Offline => (
            tr!("No connection").to_owned(),
            Some(tr!("Your library is still here.").to_owned()),
        ),
        Problem::SignIn => (tr!("This needs an account").to_owned(), None),
        Problem::Unavailable => (tr!("This is not available any more").to_owned(), None),
        Problem::Missing(name) => (missing(name), None),
        Problem::Old(name) => (
            tr!("This did not load").to_owned(),
            Some(format!("{}.", old(name))),
        ),
        Problem::Other(words) => (tr!("This did not load").to_owned(), Some(sentence(words))),
    }
}

/// Why a song does not play, in the room of an artist's name.
pub(crate) fn song_problem(problem: &Problem) -> String {
    match problem {
        Problem::Offline => tr!("No connection").to_owned(),
        Problem::SignIn => tr!("Needs an account").to_owned(),
        Problem::Unavailable => tr!("Not available").to_owned(),
        Problem::Missing(name) => missing(name),
        Problem::Old(name) => old(name),
        Problem::Other(words) => sentence(words),
    }
}

/// YouTube has changed, and this reads it.
fn old(name: &str) -> String {
    tr!("{name} does not understand YouTube any more", name)
}

/// A Python module is told by the name it is imported by, `yt_dlp`. What there is to install has
/// hyphens in that place.
fn missing(name: &str) -> String {
    tr!("{name} is not installed", name = name.replace('_', "-"))
}

/// The words of whatever failed begin small, because they also stand after a colon. Here they
/// stand alone.
fn sentence(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// How a look through the music folders is doing. `None` while there is none.
pub fn scan(scan: Scan) -> Option<String> {
    match scan {
        Scan::Idle => None,
        Scan::Looking(0) => Some(tr!("Looking for music").to_owned()),
        Scan::Looking(count) => Some(tr!(
            "Looking for music, {files} so far",
            files = files(count)
        )),
        Scan::Reading { done, of } => {
            Some(tr!("Reading {done} of {files}", done, files = files(of)))
        }
    }
}

fn files(count: usize) -> String {
    trn!(count, "1 file", "{count} files")
}

/// What a group is called when it is spoken of, in English. That is also what its small line says of it.
fn kind(kind: CollectionKind) -> &'static str {
    match kind {
        CollectionKind::Album => mark!("Album"),
        CollectionKind::Artist => mark!("Artist"),
        CollectionKind::OnlinePlaylist | CollectionKind::Playlist | CollectionKind::Liked => {
            mark!("Playlist")
        }
    }
}

/// The same as it is shown.
pub fn kind_name(of: CollectionKind) -> &'static str {
    tr(kind(of))
}

/// What the small line of a group begins with, if that says what the group is, as in
/// "Single · Rill · 2019", and the rest of it.
fn said_kind(group: &Collection) -> Option<(&'static str, &str)> {
    let detail = &*group.detail;
    let first = detail.split(DOT).next().unwrap_or_default();
    let known = match group.id.kind {
        CollectionKind::Album => &[mark!("Album"), mark!("Single"), mark!("EP")][..],
        CollectionKind::Artist => &["Artist"],
        _ => &["Playlist", mark!("Podcast")],
    };
    let kind = known.iter().copied().find(|kind| *kind == first)?;
    Some((kind, detail.get(first.len()..).unwrap_or_default()))
}

/// The name of a group. Only what Sung itself put together has one that is translated.
pub(crate) fn title(group: &Collection) -> &str {
    if group.id.kind == CollectionKind::Liked {
        return tr!("Liked songs");
    }
    if group.id.is_mix() {
        return tr(&group.title);
    }
    &group.title
}

/// The small line of a group. It is what somebody or a server wrote, beside what the group is and how
/// many songs are in it, which the engine writes in English.
pub(crate) fn detail(group: &Collection) -> Cow<'_, str> {
    let detail = &*group.detail;
    if sung_language::now() == Language::English {
        return Cow::Borrowed(detail);
    }
    if let Some((kind, rest)) = said_kind(group) {
        return Cow::Owned(format!("{}{rest}", tr(kind)));
    }
    // Whose list it is may stand before the number.
    let before = detail.rfind(DOT).map_or(0, |at| at + DOT.len());
    let (before, last) = detail.split_at(before);
    match counted(last) {
        Some(count) => Cow::Owned(format!("{before}{count}")),
        None => Cow::Borrowed(detail),
    }
}

/// Between the parts of a small line.
const DOT: &str = " \u{b7} ";

/// The same of a line that says nothing but how many there are: "1 song", "1200 songs", "3 albums".
fn counted(line: &str) -> Option<String> {
    let (number, what) = line.split_once(' ')?;
    let count = number.parse().ok()?;
    match what {
        "song" | "songs" => Some(songs(count)),
        "album" | "albums" => Some(trn!(
            count,
            "1 album",
            "{count} albums",
            count = grouped(count)
        )),
        _ => None,
    }
}

/// With one digit after the point, or without the point where that would be a zero.
pub(crate) fn tenths(value: f32) -> String {
    let words = format!("{value:.1}");
    match words.strip_suffix(".0") {
        Some(whole) => whole.to_owned(),
        None => decimal(value.into(), 1),
    }
}

/// The name of a shelf. The site names its own, and those stay as they are.
pub(crate) fn shelf(title: &str) -> &str {
    const OWN: [&str; 11] = [
        mark!("Albums"),
        mark!("Singles and EPs"),
        mark!("Featured on"),
        mark!("Playlists by them"),
        mark!("Similar artists"),
        mark!("Songs"),
        mark!("Podcasts"),
        mark!("Playlists"),
        mark!("Artists"),
        mark!("New albums and singles"),
        mark!("New videos"),
    ];
    let own = OWN.contains(&title) || crate::home::SHELVES.contains(&title);
    if own || title == crate::about::VERSIONS {
        tr(title)
    } else {
        title
    }
}

/// What a group is and its small line, where it stands alone among others.
pub(crate) fn about(group: &Collection) -> String {
    let detail = detail(group);
    let kind = kind_name(group.id.kind);
    if detail.is_empty() {
        kind.to_owned()
    } else if says_kind(group) {
        detail.into_owned()
    } else {
        format!("{kind}, {detail}")
    }
}

/// Whether the small line of a group says already what it is.
fn says_kind(group: &Collection) -> bool {
    said_kind(group).is_some_and(|(said, _)| {
        said == kind(group.id.kind) || group.id.kind == CollectionKind::Album
    })
}

/// A group as a screen reader says it.
pub fn group(group: &Collection) -> String {
    let (title, detail) = (title(group), detail(group));
    let kind = kind_name(group.id.kind);
    if detail.is_empty() || detail == kind {
        format!("{title}, {kind}")
    } else {
        format!("{title}, {detail}, {kind}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_group_is_is_said_once() {
        for (kind, detail, words) in [
            (CollectionKind::Artist, "Artist", "Artist"),
            (CollectionKind::Artist, "", "Artist"),
            (
                CollectionKind::Album,
                "Album · Rill · 2019",
                "Album · Rill · 2019",
            ),
            (CollectionKind::Album, "Single · Rill", "Single · Rill"),
            (CollectionKind::Album, "Rill", "Album, Rill"),
            (CollectionKind::OnlinePlaylist, "Playlist", "Playlist"),
            (CollectionKind::OnlinePlaylist, "Rill", "Playlist, Rill"),
            // Somebody may be called so.
            (CollectionKind::OnlinePlaylist, "EP", "Playlist, EP"),
        ] {
            let mut group = sung_testkit::collection(kind, 0);
            group.detail = detail.into();
            assert_eq!(about(&group), words);
        }
    }

    #[test]
    fn listened_rounds_to_minutes_and_drops_them_from_a_hundred_hours_on() {
        for (seconds, words) in [
            (0, "0 min"),
            (4, "1 min"),
            (89, "1 min"),
            (90, "2 min"),
            (3_570, "1 h"),
            (43_500, "12 h 5 min"),
            (359_969, "99 h 59 min"),
            (359_970, "100 h"),
            (4_000_000, "1,111 h"),
        ] {
            assert_eq!(listened(Duration::from_secs(seconds)), words, "{seconds} s");
        }
        listened(Duration::MAX);
    }

    #[test]
    fn a_problem_that_stands_alone_is_a_sentence() {
        for (words, said) in [
            (
                "the file is not there any more",
                "The file is not there any more",
            ),
            ("\u{e9}t\u{e9}", "\u{c9}t\u{e9}"),
            ("404 not found", "404 not found"),
            ("", ""),
        ] {
            let problem = Problem::Other(words.into());
            assert_eq!(song_problem(&problem), said);
            assert_eq!(page_problem(&problem).1.as_deref(), Some(said));
        }
    }

    #[test]
    fn what_is_missing_has_the_name_it_is_installed_by() {
        for (name, said) in [("yt_dlp", "yt-dlp"), ("ffmpeg", "ffmpeg")] {
            let problem = Problem::Missing(name.into());
            let said = format!("{said} is not installed");
            assert_eq!(song_problem(&problem), said);
            assert_eq!(page_problem(&problem).0, said);
        }
    }

    #[test]
    fn ago_names_one_unit_and_never_the_future() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
        for (seconds, words) in [
            (0, "just now"),
            (59, "just now"),
            (60, "1 minute ago"),
            (7_199, "1 hour ago"),
            (172_800, "2 days ago"),
            (604_800, "1 week ago"),
            (2_592_000, "1 month ago"),
            (31_535_999, "12 months ago"),
            (63_072_000, "2 years ago"),
        ] {
            let at = now - Duration::from_secs(seconds);
            assert_eq!(ago(at, now), words, "{seconds} s");
        }
        assert_eq!(ago(now + Duration::from_secs(90), now), "just now");
    }

    #[test]
    fn size_never_says_a_thousand_of_a_unit() {
        for (bytes, words) in [
            (0, "0.0 kB"),
            (9_949, "9.9 kB"),
            (9_950, "10 kB"),
            (999_499, "999 kB"),
            (999_500, "1.0 MB"),
            (812_000_000, "812 MB"),
            (999_500_000, "1.0 GB"),
            (1_240_000_000, "1.2 GB"),
        ] {
            assert_eq!(size(bytes), words, "{bytes}");
        }
    }

    #[test]
    fn plays_reads_as_words() {
        assert_eq!(plays(0), "0 times");
        assert_eq!(plays(1), "once");
        assert_eq!(plays(12_037), "12,037 times");
    }
}
