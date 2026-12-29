//! What Discord is told about the song that plays, and when there is nothing to tell.

use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;
use sung_model::{Player, Snapshot, Status};

/// The kind of activity Discord shows: listening.
const LISTENING: u8 = 2;
/// The member list shows the song, and not the name of the program.
const SHOWS_DETAILS: u8 = 2;
/// The most bytes Discord takes for a line, and the least characters it takes.
const MOST: usize = 128;
const LEAST: usize = 2;
/// The most bytes Discord takes for the address of a picture.
const PICTURE: usize = 300;

/// What the desktop saw, which is enough to know what Discord should show. The track and the
/// clock are kept as the engine made them, so that a timestamp is worked out when it is sent.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ask {
    /// Whether the setting is on, the session is not private, and there is a song to show.
    pub(crate) on: bool,
    pub(crate) player: Arc<Player>,
    /// How fast songs play, in percent.
    pub(crate) speed: u16,
}

impl Ask {
    /// What a snapshot asks of Discord.
    pub(crate) fn of(now: &Snapshot) -> Self {
        let player = Arc::clone(&now.player);
        let on = now.settings.desk.discord && !player.private && player.track.is_some();
        let sounds_here = player
            .track
            .as_ref()
            .is_none_or(|track| track.sounds_here());
        let speed = if sounds_here { now.settings.speed } else { 100 };
        Self { on, player, speed }
    }

    /// Whether Discord would be told the same. A change of the volume or of the queue says
    /// nothing about the song, and does not wake the worker.
    pub(crate) fn same(&self, other: &Self) -> bool {
        let (one, two) = (&self.player, &other.player);
        self.on == other.on
            && self.speed == other.speed
            && one.private == two.private
            && one.status == two.status
            && one.clock.at == two.clock.at
            && one.clock.taken == two.clock.taken
            && one.clock.rate.to_bits() == two.clock.rate.to_bits()
            && match (&one.track, &two.track) {
                (Some(first), Some(second)) => Arc::ptr_eq(first, second) || first == second,
                (None, None) => true,
                _ => false,
            }
    }
}

/// One activity, as Discord's `SET_ACTIVITY` takes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Activity {
    #[serde(rename = "type")]
    pub(crate) kind: u8,
    pub(crate) status_display_type: u8,
    pub(crate) details: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) timestamps: Option<Times>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) assets: Option<Assets>,
}

/// The two ends of the bar under the song, in seconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Times {
    pub(crate) start: u64,
    pub(crate) end: u64,
}

/// The cover, and what its hover says. There is no tooltip without a cover.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Assets {
    pub(crate) large_image: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) large_text: Option<String>,
}

impl Activity {
    /// The activity for a song that plays at `at`, which is `unix` seconds after 1970. `None`
    /// when there is nothing to show: not a song, not playing, or no title to show.
    ///
    /// Discord moves the bar of a song by itself, a second a second. It has no way to move one
    /// faster, so a song at another speed has no bar rather than one that drifts. A song without
    /// a length has none either.
    pub(crate) fn of(ask: &Ask, at: Instant, unix: u64) -> Option<Self> {
        let player = &ask.player;
        if player.status != Status::Playing {
            return None;
        }
        let track = player.track.as_ref()?;
        let details = fit(&track.title)?;
        let state = fit(&track.artist_line());
        let timestamps = (ask.speed == 100)
            .then(|| track.duration.filter(|length| !length.is_zero()))
            .flatten()
            .map(|length| {
                let position = player.clock.position(at, Some(length));
                let start = unix.saturating_sub(position.as_secs());
                Times {
                    start,
                    end: start.saturating_add(length.as_secs()),
                }
            });
        let assets = track
            .art
            .as_ref()
            .and_then(|art| public_picture(&art.0))
            .map(|large_image| {
                let large_text = track
                    .album
                    .as_ref()
                    .and_then(|album| fit(&album.title))
                    .filter(|album| album != &details);
                Assets {
                    large_image: large_image.to_owned(),
                    large_text,
                }
            });
        Some(Self {
            kind: LISTENING,
            status_display_type: SHOWS_DETAILS,
            details,
            state,
            timestamps,
            assets,
        })
    }

    /// Whether Discord would already be showing this. The ends of the bar may move by two
    /// seconds: a song keeps the same start while it plays, and a second on the bar is nothing.
    pub(crate) fn same(&self, other: &Self) -> bool {
        let times = match (&self.timestamps, &other.timestamps) {
            (None, None) => true,
            (Some(one), Some(two)) => {
                one.start.abs_diff(two.start) <= 2 && one.end.abs_diff(two.end) <= 2
            }
            _ => false,
        };
        self.kind == other.kind
            && self.status_display_type == other.status_display_type
            && self.details == other.details
            && self.state == other.state
            && self.assets == other.assets
            && times
    }
}

/// A line Discord takes: one line of text, at least two characters and at most 128 bytes. A
/// single character would be refused, so an invisible one stands beside it. What is cut ends in
/// an ellipsis, at a whole character.
pub(crate) fn fit(words: &str) -> Option<String> {
    let clean = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return None;
    }
    if clean.chars().count() < LEAST {
        let mut padded = clean;
        padded.push('\u{200B}');
        return Some(padded);
    }
    if clean.len() <= MOST {
        return Some(clean);
    }
    let mut out = String::new();
    for letter in clean.chars() {
        if out.len() + letter.len_utf8() > MOST - '…'.len_utf8() {
            break;
        }
        out.push(letter);
    }
    out.push('…');
    Some(out)
}

/// A picture Discord may fetch: a public address of the online catalogue or Apple Music, and
/// nothing that holds a name or a token of the person's own servers or files.
fn public_picture(art: &str) -> Option<&str> {
    if art.len() > PICTURE
        || art
            .chars()
            .any(|one| one.is_whitespace() || one.is_control())
    {
        return None;
    }
    let rest = art.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() || host.contains('@') || host.contains(':') {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let public = host == "i.ytimg.com"
        || host == "img.youtube.com"
        || host.ends_with(".googleusercontent.com")
        || host.ends_with(".ggpht.com")
        || host.ends_with(".mzstatic.com");
    public.then_some(art)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sung_model::{AlbumRef, ArtistRef, Clock, Player, Source, Status, Track, TrackId};
    use sung_testkit::{State, snapshot};

    use super::*;

    fn player(status: Status, at: Duration, rate: f32) -> Player {
        let track = Track {
            id: TrackId("youtube:test".into()),
            source: Source::YouTube,
            remote: "test".into(),
            title: "A Long Song".into(),
            artists: vec![ArtistRef {
                name: "The Band".into(),
                id: None,
            }],
            album: Some(AlbumRef {
                title: "The Album".into(),
                id: None,
            }),
            duration: Some(Duration::from_secs(200)),
            art: Some(sung_model::Art(
                "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj".into(),
            )),
            explicit: false,
        };
        Player {
            track: Some(Arc::new(track)),
            status,
            clock: Clock {
                at,
                taken: Instant::now(),
                rate,
            },
            ..Player::default()
        }
    }

    fn ask(player: Player, speed: u16) -> Ask {
        Ask {
            on: true,
            player: Arc::new(player),
            speed,
        }
    }

    #[test]
    fn a_playing_song_is_listening_to_its_title_and_artist() {
        let taken = Instant::now();
        let mut player = player(Status::Playing, Duration::from_secs(30), 1.0);
        player.clock.taken = taken;
        let activity =
            Activity::of(&ask(player, 100), taken + Duration::from_secs(5), 1000).unwrap();
        let json = serde_json::to_value(&activity).unwrap();
        assert_eq!(json["type"], 2);
        assert_eq!(json["status_display_type"], 2);
        assert_eq!(json["details"], "A Long Song");
        assert_eq!(json["state"], "The Band");
        assert_eq!(json["timestamps"]["start"], 965);
        assert_eq!(json["timestamps"]["end"], 1165);
        assert_eq!(
            json["assets"]["large_image"],
            "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"
        );
        assert_eq!(json["assets"]["large_text"], "The Album");
    }

    #[test]
    fn the_bar_is_left_out_at_another_speed_or_without_a_length() {
        let taken = Instant::now();
        for speed in [50, 105, 150, 200] {
            let mut player = player(
                Status::Playing,
                Duration::from_secs(30),
                f32::from(speed) / 100.0,
            );
            player.clock.taken = taken;
            let activity = Activity::of(&ask(player, speed), taken + Duration::from_secs(1), 1000);
            assert!(activity.unwrap().timestamps.is_none(), "{speed}");
        }
        let mut player = player(Status::Playing, Duration::from_secs(30), 1.0);
        player.clock.taken = taken;
        Arc::make_mut(player.track.as_mut().unwrap()).duration = None;
        let activity = Activity::of(&ask(player, 100), taken, 1000);
        assert!(activity.unwrap().timestamps.is_none());
    }

    fn offered(now: &mut Snapshot) {
        Arc::make_mut(&mut now.settings).desk.discord = true;
    }

    #[test]
    fn a_paused_private_or_disallowed_song_asks_for_nothing() {
        let mut now = snapshot(State::Playing);
        offered(&mut now);
        let change = |now: &mut Snapshot, change: &dyn Fn(&mut Player)| {
            let mut player = (*now.player).clone();
            change(&mut player);
            now.player = Arc::new(player);
        };
        assert!(Ask::of(&now).on);
        change(&mut now, &|player| player.status = Status::Paused);
        assert!(Ask::of(&now).on, "a pause is still the same song");
        change(&mut now, &|player| player.private = true);
        assert!(!Ask::of(&now).on);
        change(&mut now, &|player| {
            player.private = false;
            let track = Arc::make_mut(player.track.as_mut().unwrap());
            track.source = Source::AppleMusic;
        });
        assert!(Ask::of(&now).on, "Apple Music counts like any other");
        let mut idle = now.clone();
        Arc::make_mut(&mut idle.settings).desk.discord = false;
        assert!(!Ask::of(&idle).on);
    }

    #[test]
    fn an_apple_music_song_is_shown_with_its_own_cover() {
        let taken = Instant::now();
        let mut player = player(Status::Playing, Duration::from_secs(30), 1.0);
        player.clock.taken = taken;
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.source = Source::AppleMusic;
        track.art = Some(sung_model::Art(
            "https://is1-ssl.mzstatic.com/image/thumb/a/b/600x600bb.jpg".into(),
        ));
        let activity =
            Activity::of(&ask(player, 100), taken + Duration::from_secs(5), 1000).unwrap();
        assert_eq!(activity.details, "A Long Song");
        assert_eq!(activity.state.as_deref(), Some("The Band"));
        assert!(activity.timestamps.is_some());
        assert_eq!(
            activity.assets.unwrap().large_image,
            "https://is1-ssl.mzstatic.com/image/thumb/a/b/600x600bb.jpg"
        );
    }

    #[test]
    fn a_line_fits_discord_and_a_short_one_is_padded() {
        assert_eq!(fit("  "), None);
        assert_eq!(fit("A").unwrap().chars().count(), 2);
        assert!(fit("A").unwrap().starts_with('A'));
        assert_eq!(fit("A\n\n B").as_deref(), Some("A B"));
        assert_eq!(fit("A Long Song").as_deref(), Some("A Long Song"));
        let long = "🎵".repeat(100);
        let cut = fit(&long).unwrap();
        assert!(cut.len() <= 128, "{}", cut.len());
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() >= 2);
        assert!(cut.chars().all(|one| one == '🎵' || one == '…'));
    }

    #[test]
    fn only_public_pictures_of_the_catalogue_are_shown() {
        for good in [
            "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj",
            "https://yt3.googleusercontent.com/abc",
            "https://yt3.ggpht.com/abc=s88",
            "https://i.ytimg.com/vi/a/hqdefault.jpg?sqp=-oay",
            "https://img.youtube.com/vi/a/0.jpg",
            "https://is1-ssl.mzstatic.com/image/thumb/a/b/600x600bb.jpg",
        ] {
            assert_eq!(public_picture(good), Some(good), "{good}");
        }
        for bad in [
            "http://lh3.googleusercontent.com/abc",
            "file:///home/me/cover.jpg",
            "own:1/home/me/cover.jpg",
            "https://127.0.0.1/cover.jpg",
            "https://music.home/cover?id=1&token=abc",
            "https://user:pw@lh3.googleusercontent.com/abc",
            "https://lh3.googleusercontent.com.example.org/abc",
            "https://lh3.googleusercontent.com/a b",
            "server:jellyfin:cover",
        ] {
            assert_eq!(public_picture(bad), None, "{bad}");
        }
        let long = format!("https://lh3.googleusercontent.com/{}", "a".repeat(300));
        assert_eq!(public_picture(&long), None);
    }

    #[test]
    fn the_album_is_not_repeated_as_a_tooltip() {
        let taken = Instant::now();
        let mut player = player(Status::Playing, Duration::ZERO, 1.0);
        Arc::make_mut(player.track.as_mut().unwrap()).album = Some(AlbumRef {
            title: "A Long Song".into(),
            id: None,
        });
        let activity = Activity::of(&ask(player.clone(), 100), taken, 1000).unwrap();
        assert_eq!(activity.assets.unwrap().large_text, None);
        Arc::make_mut(player.track.as_mut().unwrap()).album = None;
        let activity = Activity::of(&ask(player, 100), taken, 1000).unwrap();
        assert_eq!(activity.assets.unwrap().large_text, None);
    }

    #[test]
    fn a_volume_change_asks_for_nothing_but_a_seek_or_a_speed_does() {
        let mut now = snapshot(State::Playing);
        offered(&mut now);
        let first = Ask::of(&now);
        let mut same = now.clone();
        Arc::make_mut(&mut same.player).volume = 0.1;
        assert!(first.same(&Ask::of(&same)));
        let mut sought = now.clone();
        Arc::make_mut(&mut sought.player).clock.at = Duration::from_secs(1);
        assert!(!first.same(&Ask::of(&sought)));
        // The same place, taken anew: a jump back to where the snapshot was made.
        let mut again = now.clone();
        Arc::make_mut(&mut again.player).clock.taken += Duration::from_secs(5);
        assert!(!first.same(&Ask::of(&again)));
        let mut faster = now.clone();
        Arc::make_mut(&mut faster.settings).speed = 150;
        assert!(!first.same(&Ask::of(&faster)));
        let mut seen = now.clone();
        Arc::make_mut(&mut seen.settings).desk.discord = false;
        assert!(!first.same(&Ask::of(&seen)));
    }

    #[test]
    fn the_same_song_within_two_seconds_is_the_same_activity() {
        let taken = Instant::now();
        let mut player = player(Status::Playing, Duration::from_secs(30), 1.0);
        player.clock.taken = taken;
        let first = Activity::of(&ask(player.clone(), 100), taken, 1000).unwrap();
        let near = Activity::of(
            &ask(player.clone(), 100),
            taken + Duration::from_secs(1),
            1001,
        )
        .unwrap();
        assert!(first.same(&near));
        let sought = Activity::of(&ask(player, 100), taken, 1005).unwrap();
        assert!(!first.same(&sought));
    }
}
