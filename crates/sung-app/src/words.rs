//! Numbers and faults put into words.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{HourCycle, LocalTime};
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
        0 => format!("{seconds} seconds"),
        1 => format!("1 minute {seconds}"),
        _ => format!("{minutes} minutes {seconds}"),
    }
}

/// "1 song", "24 songs".
pub fn songs(count: usize) -> String {
    if count == 1 {
        "1 song".to_owned()
    } else {
        format!("{} songs", grouped(count))
    }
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
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let month = usize::try_from(at.month).unwrap_or_default();
    let month = MONTHS.get(month.saturating_sub(1)).unwrap_or(&"");
    let clock = clock(at, rune::system_hour_cycle());
    format!("{} {month} {}, {clock}", at.day, at.year)
}

fn clock(at: LocalTime, cycle: HourCycle) -> String {
    let LocalTime { hour, minute, .. } = at;
    match cycle {
        HourCycle::H24 => format!("{hour:02}:{minute:02}"),
        HourCycle::H12 => {
            let half = if hour < 12 { "am" } else { "pm" };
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
        (0, minutes) => format!("{} min", minutes.max(1)),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    })
}

/// How long something was listened to: "38 min", "12 h 5 min", and from a hundred hours on "231 h".
pub fn listened(time: Duration) -> String {
    let minutes = time.as_secs().saturating_add(30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) if time.is_zero() => "0 min".to_owned(),
        (0, minutes) => format!("{} min", minutes.max(1)),
        (hours @ 100.., _) => format!(
            "{} h",
            grouped(usize::try_from(hours).unwrap_or(usize::MAX))
        ),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// "once", "37 times".
pub fn plays(count: u32) -> String {
    match count {
        1 => "once".to_owned(),
        count => format!("{} times", grouped(count as usize)),
    }
}

/// How long ago something was, as roughly as it is remembered.
pub fn ago(at: SystemTime, now: SystemTime) -> String {
    // A clock that was put back says it is still to come.
    let seconds = now.duration_since(at).unwrap_or_default().as_secs();
    let (count, unit) = match seconds {
        0..60 => return "just now".to_owned(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        86_400..604_800 => (seconds / 86_400, "day"),
        604_800..2_592_000 => (seconds / 604_800, "week"),
        2_592_000..31_536_000 => (seconds / 2_592_000, "month"),
        _ => (seconds / 31_536_000, "year"),
    };
    let more = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{more} ago")
}

/// So many stars.
pub(crate) fn stars(stars: u8) -> String {
    if stars == 1 {
        "1 star".to_owned()
    } else {
        format!("{stars} stars")
    }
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
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

/// A number with a comma every three digits.
pub(crate) fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What went wrong with a page: a sentence and what might help.
pub(crate) fn page_problem(problem: &Problem) -> (String, Option<String>) {
    match problem {
        Problem::Offline => (
            "No connection".to_owned(),
            Some("Your library is still here.".to_owned()),
        ),
        Problem::SignIn => ("This needs an account".to_owned(), None),
        Problem::Unavailable => ("This is not available any more".to_owned(), None),
        Problem::Missing(name) => (missing(name), None),
        Problem::Old(name) => (
            "This did not load".to_owned(),
            Some(format!("{}.", old(name))),
        ),
        Problem::Other(words) => ("This did not load".to_owned(), Some(sentence(words))),
    }
}

/// Why a song does not play, in the room of an artist's name.
pub(crate) fn song_problem(problem: &Problem) -> String {
    match problem {
        Problem::Offline => "No connection".to_owned(),
        Problem::SignIn => "Needs an account".to_owned(),
        Problem::Unavailable => "Not available".to_owned(),
        Problem::Missing(name) => missing(name),
        Problem::Old(name) => old(name),
        Problem::Other(words) => sentence(words),
    }
}

/// YouTube has changed, and this reads it.
fn old(name: &str) -> String {
    format!("{name} does not understand YouTube any more")
}

/// A Python module is told by the name it is imported by, `yt_dlp`. What there is to install has
/// hyphens in that place.
fn missing(name: &str) -> String {
    format!("{} is not installed", name.replace('_', "-"))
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
        Scan::Looking(0) => Some("Looking for music".to_owned()),
        Scan::Looking(count) => Some(format!("Looking for music, {} so far", files(count))),
        Scan::Reading { done, of } => Some(format!("Reading {done} of {}", files(of))),
    }
}

fn files(count: usize) -> String {
    if count == 1 {
        "1 file".to_owned()
    } else {
        format!("{count} files")
    }
}

/// What a group is called when it is spoken of.
pub fn kind(kind: CollectionKind) -> &'static str {
    match kind {
        CollectionKind::Album => "Album",
        CollectionKind::Artist => "Artist",
        CollectionKind::OnlinePlaylist | CollectionKind::Playlist | CollectionKind::Liked => {
            "Playlist"
        }
    }
}

/// Whether the small line of a group says already what it is, as in "Single · Rill · 2019".
fn says_kind(group: &Collection) -> bool {
    let first = group.detail.split(" · ").next().unwrap_or_default();
    first == kind(group.id.kind)
        || (group.id.kind == CollectionKind::Album && matches!(first, "Single" | "EP"))
}

/// What a group is and its small line, where it stands alone among others.
pub(crate) fn about(group: &Collection) -> String {
    let kind = kind(group.id.kind);
    if group.detail.is_empty() {
        kind.to_owned()
    } else if says_kind(group) {
        group.detail.to_string()
    } else {
        format!("{kind}, {}", group.detail)
    }
}

/// A group as a screen reader says it.
pub fn group(group: &Collection) -> String {
    let kind = kind(group.id.kind);
    if group.detail.is_empty() || &*group.detail == kind {
        format!("{}, {kind}", group.title)
    } else {
        format!("{}, {}, {kind}", group.title, group.detail)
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
