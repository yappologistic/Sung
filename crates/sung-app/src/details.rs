//! Everything known about a song, in a dialog.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use rune::{El, col, row, text};
use sung_model::{Details, Fact, Question, Sound, Source, Track};
use sung_theme::{Theme, metrics, motion, space, type_scale};
use sung_ui::{Button, Look, dialog, line, scrolls, weighed};

use crate::App;
use crate::{tuning, words};

/// Lines that belong together. What is not known is left out, and a group of nothing with it.
type Group = Vec<(&'static str, String)>;

/// What the track itself says is there at once; the rest comes with the answer.
fn groups(track: &Track, known: Option<&Details>, now: SystemTime) -> Vec<Group> {
    let tags = known.map_or_else(Default::default, |known| known.tags.clone());
    let said = |words: Option<&Arc<str>>| words.map(ToString::to_string);
    let artist = track.artist_line();
    // Only where it is somebody else.
    let whose = said(tags.album_artist.as_ref()).filter(|whose| *whose != artist);
    let number = tags.number.map(|number| match tags.disc {
        Some(disc) => format!("{number}, disc {disc}"),
        None => number.to_string(),
    });
    let music = [
        ("Title", Some(track.title.to_string())),
        ("Artist", Some(artist).filter(|artist| !artist.is_empty())),
        (
            "Album",
            track.album.as_ref().map(|album| album.title.to_string()),
        ),
        ("Album artist", whose),
        ("Composer", said(tags.composer.as_ref())),
        ("Genre", said(tags.genre.as_ref())),
        ("Year", tags.year.map(|year| year.to_string())),
        ("Track", number),
        ("Length", track.duration.map(words::time)),
        ("Source", Some(source(track.source).to_owned())),
    ];
    let sound = known.map(|known| {
        let sound = &known.sound;
        [
            ("Codec", said(sound.codec.as_ref())),
            ("Bit rate", sound.bit_rate.map(kilobits)),
            ("Sample rate", sound.sample_rate.map(kilohertz)),
            ("Depth", sound.depth.map(|bits| format!("{bits} bit"))),
            ("Channels", sound.channels.map(channels)),
            ("Loudness", known.loudness.map(loudness)),
            (
                "Song volume",
                (known.trim != 0.0).then(|| tuning::trim_words(known.trim)),
            ),
        ]
    });
    let rest = known.map(|known| {
        let plays = (known.plays > 0).then(|| {
            let times = words::plays(known.plays);
            match known.last_played.map(|at| words::ago(at, now)) {
                Some(last) => format!("{times}, last {last}"),
                None => times,
            }
        });
        [
            ("Played", plays),
            ("Size", known.size.map(words::size)),
            ("File", known.file.as_deref().map(file)),
        ]
    });
    let there = |lines: Vec<(&'static str, Option<String>)>| -> Group {
        let known = lines.into_iter();
        known
            .filter_map(|(name, value)| Some((name, value?)))
            .collect()
    };
    [
        there(music.into()),
        there(sound.into_iter().flatten().collect()),
        there(rest.into_iter().flatten().collect()),
    ]
    .into_iter()
    .filter(|group| !group.is_empty())
    .collect()
}

fn source(source: Source) -> &'static str {
    match source {
        Source::YouTube => "YouTube Music",
        Source::Local => "This computer",
        Source::Subsonic => "Subsonic",
        Source::Jellyfin => "Jellyfin",
        Source::AppleMusic => "Apple Music",
    }
}

/// The same about the sound in one line: "Opus", "128 kbps", "48 kHz".
pub(crate) fn sound_words(sound: &Sound) -> Vec<String> {
    let codec = sound.codec.as_ref().map(ToString::to_string);
    let rates = [
        sound.bit_rate.map(kilobits),
        sound.sample_rate.map(kilohertz),
    ];
    codec
        .into_iter()
        .chain(rates.into_iter().flatten())
        .collect()
}

fn kilobits(rate: u32) -> String {
    format!("{} kbps", (rate + 500) / 1000)
}

/// "48 kHz", "44.1 kHz".
fn kilohertz(rate: u32) -> String {
    let words = format!("{:.1}", f64::from(rate) / 1000.0);
    format!("{} kHz", words.trim_end_matches(".0"))
}

fn channels(count: u8) -> String {
    match count {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        count => count.to_string(),
    }
}

/// "−9.4 LUFS". It is always below nothing.
fn loudness(level: f32) -> String {
    let sign = if level < 0.0 { "−" } else { "" };
    format!("{sign}{:.1} LUFS", level.abs())
}

fn file(path: &Path) -> String {
    path.display().to_string()
}

/// One line: what it is, and what it is for this song, which can be selected and copied.
fn fact(t: &Theme, name: &str, value: &str) -> El {
    row()
        .w_full()
        .gap(space::L)
        .role("listitem")
        .label(format!("{name}, {value}"))
        .child(line(name, type_scale::BODY_MEDIUM, t.on_surface_variant).w(metrics::FACT_NAME))
        .child(
            text(value)
                .font(weighed(type_scale::BODY_MEDIUM))
                .color(t.on_surface)
                .wrap()
                .selectable(true)
                .grow(1.0)
                .min_w(0.0),
        )
}

/// The dialog.
pub(crate) fn details(app: &App, track: &Arc<Track>) -> El {
    let t = &app.theme();
    let known = match app.fact(&Question::Details(track.id.clone())) {
        Some(Fact::Details(known)) => Some(&**known),
        _ => None,
    };
    let groups = groups(track, known, SystemTime::now());
    let groups = groups.into_iter().map(|group| {
        let facts = group.iter().map(|(name, value)| fact(t, name, value));
        // The later groups come with the answer.
        col()
            .key(format!(
                "facts {}",
                group.first().map_or("", |first| first.0)
            ))
            .w_full()
            .gap(space::S)
            .transition(motion::fade())
            .children(facts)
    });
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let list = col().w_full().max_h(most).child(
        col()
            .w_full()
            .gap(space::L)
            .role("list")
            .label("Details")
            .children(groups),
    );
    let close = Button::new(t, "close details", "Close", Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", "Details", scrolls(list), vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_said_as_people_say_them() {
        assert_eq!(kilohertz(44_100), "44.1 kHz");
        assert_eq!(kilohertz(48_000), "48 kHz");
        assert_eq!(channels(2), "Stereo");
        assert_eq!(channels(6), "6");
        assert_eq!(loudness(-9.4), "−9.4 LUFS");
    }

    /// A song nobody knows more about has one group, and no line without a value.
    #[test]
    fn what_is_not_known_is_not_there() {
        let track = Track {
            album: None,
            duration: None,
            ..(*sung_testkit::track(0)).clone()
        };
        let all = groups(&track, None, SystemTime::UNIX_EPOCH);
        let names: Vec<_> = all.iter().flatten().map(|(name, _)| *name).collect();
        assert_eq!(names, ["Title", "Artist", "Source"]);
    }
}
