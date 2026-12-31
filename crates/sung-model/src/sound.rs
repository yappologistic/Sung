//! What a person has done to the sound, and the change that does it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sung_language::mark;

use crate::Settings;

/// How many bands the tone has: the octaves from 32 Hz to 16 kHz.
pub const TONES: usize = 10;

/// The level of each band, in half decibels from -24 to 24.
pub type Tone = [i8; TONES];

/// The room the music plays in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Room {
    /// None: the sound as it is.
    #[default]
    None,
    /// A concert hall.
    Hall,
    /// The wide echo that slowed songs have.
    Wide,
    /// The other side of a wall.
    NextDoor,
    /// A small old radio.
    Radio,
}

/// How much of each loudspeaker the other ear hears in headphones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Crossfeed {
    /// Nothing.
    #[default]
    Off,
    /// A little.
    Light,
    /// As much as from a pair of loudspeakers.
    Wide,
}

/// How loud songs are when all are to be equally loud.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loudness {
    /// -18 LUFS, which leaves nearly every peak as it is.
    Quiet,
    /// -14 LUFS, as the large services have it.
    #[default]
    Usual,
    /// -11 LUFS. Peaks that would not fit are turned down for their moment.
    Loud,
}

impl Loudness {
    /// The level in LUFS.
    pub fn target(self) -> f32 {
        match self {
            Self::Quiet => -18.0,
            Self::Usual => -14.0,
            Self::Loud => -11.0,
        }
    }
}

/// What songs are played as, in one press: a speed with the pitch that goes with it, and an echo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// As they are.
    AsIs,
    /// Slower and lower.
    Slowed,
    /// The same with a wide echo.
    SlowedWide,
    /// Faster and higher.
    SpedUp,
}

impl Edit {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::AsIs, Self::Slowed, Self::SlowedWide, Self::SpedUp];

    /// The speed in percent.
    fn speed(self) -> u16 {
        match self {
            Self::AsIs => 100,
            // Two and three quarters of a semitone down, and nearly four up.
            Self::Slowed | Self::SlowedWide => 85,
            Self::SpedUp => 125,
        }
    }
}

/// A curve that a person gave a name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnTone {
    /// Its name.
    pub name: Arc<str>,
    /// The levels.
    pub tone: Tone,
}

/// What was chosen for one output, because headphones want something else than loudspeakers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fitted {
    /// The tone.
    pub tone: Tone,
    /// Headphones like loudspeakers.
    pub crossfeed: Crossfeed,
}

/// Everything about how the music sounds. By itself it sounds as it was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shaping {
    /// What was chosen for each output, by [`Outlet::key`](crate::Outlet::key). At most
    /// [`Shaping::OUTLETS`], and none where nothing is changed.
    pub outlets: Arc<BTreeMap<Arc<str>, Fitted>>,
    /// The curves with a name. At most [`Shaping::OWN`].
    pub own: Arc<[OwnTone]>,
    /// The room it plays in.
    pub room: Room,
    /// How much of a room it is, in percent, in steps of 5.
    pub room_depth: u8,
    /// Lower what is in the middle, where the singer is.
    pub singer: bool,
    /// By how much, in percent, in steps of 5.
    pub singer_depth: u8,
    /// Choose the join of two songs from the songs, in place of
    /// [`Settings::crossfade`](crate::Settings::crossfade).
    pub by_ear: bool,
    /// How loud songs are with [`Settings::even_loudness`](crate::Settings::even_loudness).
    pub loudness: Loudness,
    /// The most the volume can be turned up, in percent: 10 to 100 in steps of 5.
    pub highest: u8,
    /// Say what the sound is and what is done to it, where the song is shown large.
    pub facts: bool,
}

impl Default for Shaping {
    fn default() -> Self {
        Self {
            outlets: Arc::default(),
            own: Arc::default(),
            room: Room::None,
            room_depth: 50,
            singer: false,
            singer_depth: 70,
            by_ear: false,
            loudness: Loudness::Usual,
            highest: 100,
            facts: false,
        }
    }
}

/// One choice about the sound being made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The tone of an output, by its key.
    Tone(Arc<str>, Tone),
    /// The same for [`Fitted::crossfeed`].
    Crossfeed(Arc<str>, Crossfeed),
    /// Keeps a curve under a name, in place of another one with that name.
    Keep(Arc<str>, Tone),
    /// Gives a kept curve another name, which no other has.
    Rename(Arc<str>, Arc<str>),
    /// Forgets the curve with this name.
    Forget(Arc<str>),
    /// Plays songs as this: sets the speed, the pitch and the wide echo.
    Edit(Edit),
    /// See [`Shaping::room`].
    Room(Room),
    /// See [`Shaping::room_depth`].
    RoomDepth(u8),
    /// See [`Shaping::singer`].
    Singer(bool),
    /// See [`Shaping::singer_depth`].
    SingerDepth(u8),
    /// See [`Shaping::by_ear`].
    ByEar(bool),
    /// See [`Shaping::loudness`].
    Loudness(Loudness),
    /// See [`Shaping::highest`].
    Highest(u8),
    /// See [`Shaping::facts`].
    Facts(bool),
}

impl Shaping {
    /// The most outputs whose tone is remembered.
    pub const OUTLETS: usize = 32;
    /// The most curves with a name.
    pub const OWN: usize = 24;
    /// The most letters in one.
    pub const NAME: usize = 40;
    /// The farthest a band goes each way, in half decibels.
    pub const FARTHEST: i8 = 24;
    /// The curves everybody has. The first is the sound as it is.
    ///
    /// Tried against what they are for: "Small speakers" takes away what a small speaker only
    /// rattles with and raises the octave above, from which the ear makes up the bass; "Quiet
    /// evenings" raises both ends, which the ear hears less of at a low volume (ISO 226).
    pub const PRESETS: [(&str, Tone); 8] = [
        (mark!("Flat"), [0; TONES]),
        (mark!("Bass"), [12, 11, 8, 3, 0, 0, 0, 0, 0, 0]),
        (mark!("Warm"), [4, 6, 6, 4, 2, 0, -1, -3, -4, -5]),
        (mark!("Voice"), [-8, -6, -3, 0, 3, 6, 7, 5, 1, -1]),
        (mark!("Bright"), [-2, -1, 0, 0, 0, 1, 3, 6, 8, 9]),
        (mark!("Quiet evenings"), [11, 9, 5, 1, -1, 0, 0, 2, 5, 8]),
        (mark!("Small speakers"), [-18, -8, 6, 7, 3, 0, 1, 3, 4, 3]),
        (mark!("Lively"), [8, 7, 3, -1, -3, -2, 1, 4, 6, 7]),
    ];

    /// What was chosen for an output.
    pub fn fitted(&self, outlet: &str) -> Fitted {
        self.outlets.get(outlet).copied().unwrap_or_default()
    }

    /// The most the volume can be, 0 to 1.
    pub fn most(&self) -> f32 {
        f32::from(self.highest) / 100.0
    }

    /// The name a curve would be kept under. `None` if nothing or a preset is called that.
    pub fn name_of(words: &str) -> Option<Arc<str>> {
        proper(words)
    }

    /// Brings every number within its limits.
    pub(crate) fn bounded(mut self) -> Self {
        let level_one = |fitted: &Fitted| fitted.tone == level(fitted.tone);
        if self.outlets.len() > Self::OUTLETS || !self.outlets.values().all(level_one) {
            let first = self.outlets.iter().take(Self::OUTLETS);
            let first = first.map(|(key, fitted)| {
                let tone = level(fitted.tone);
                (Arc::clone(key), Fitted { tone, ..*fitted })
            });
            self.outlets = Arc::new(first.collect());
        }
        let mut own: Vec<OwnTone> = Vec::new();
        for OwnTone { name, tone } in self.own.iter() {
            if let Some(name) = proper(name)
                && own.len() < Self::OWN
                && !own.iter().any(|other| other.name == name)
            {
                let tone = level(*tone);
                own.push(OwnTone { name, tone });
            }
        }
        if *own != *self.own {
            self.own = own.into();
        }
        self.room_depth = share(self.room_depth);
        self.singer_depth = share(self.singer_depth);
        self.highest = share(self.highest).max(10);
        self
    }

    /// Changes what is chosen for an output. One without a choice is forgotten.
    fn fit(&mut self, outlet: Arc<str>, change: impl FnOnce(&mut Fitted)) {
        let mut fitted = self.fitted(&outlet);
        change(&mut fitted);
        let outlets = Arc::make_mut(&mut self.outlets);
        if fitted == Fitted::default() {
            outlets.remove(&outlet);
            return;
        }
        if outlets.len() >= Self::OUTLETS && !outlets.contains_key(&outlet) {
            outlets.pop_first();
        }
        outlets.insert(outlet, fitted);
    }

    /// Keeps a curve. Without room for another one nothing changes.
    fn keep(&mut self, name: &str, tone: Tone) {
        let Some(name) = proper(name) else {
            return;
        };
        let tone = level(tone);
        let mut own = self.own.to_vec();
        if let Some(same) = own.iter_mut().find(|other| other.name == name) {
            same.tone = tone;
        } else if own.len() < Self::OWN {
            own.push(OwnTone { name, tone });
        }
        self.own = own.into();
    }

    fn rename(&mut self, from: &str, to: &str) {
        let Some(to) = proper(to) else {
            return;
        };
        if self.own.iter().any(|other| other.name == to) {
            return;
        }
        let mut own = self.own.to_vec();
        if let Some(it) = own.iter_mut().find(|other| *other.name == *from) {
            it.name = to;
            self.own = own.into();
        }
    }
}

impl Settings {
    /// Makes one choice about the sound.
    pub(crate) fn shape(&mut self, shape: Shape) {
        let sound = &mut self.sound;
        match shape {
            Shape::Tone(outlet, tone) => sound.fit(outlet, |fitted| fitted.tone = level(tone)),
            Shape::Crossfeed(outlet, value) => {
                sound.fit(outlet, |fitted| fitted.crossfeed = value);
            }
            Shape::Keep(name, tone) => sound.keep(&name, tone),
            Shape::Rename(from, to) => sound.rename(&from, &to),
            Shape::Forget(name) => {
                let others = sound.own.iter().filter(|own| own.name != name);
                sound.own = others.cloned().collect();
            }
            Shape::Edit(edit) => {
                // The echo goes with the edit it came with. Another room is a choice of its own.
                if edit == Edit::SlowedWide {
                    sound.room = Room::Wide;
                } else if sound.room == Room::Wide {
                    sound.room = Room::None;
                }
                self.speed = edit.speed();
                self.keep_pitch = edit == Edit::AsIs;
            }
            Shape::Room(value) => sound.room = value,
            Shape::RoomDepth(value) => sound.room_depth = share(value),
            Shape::Singer(value) => sound.singer = value,
            Shape::SingerDepth(value) => sound.singer_depth = share(value),
            Shape::ByEar(value) => sound.by_ear = value,
            Shape::Loudness(value) => sound.loudness = value,
            Shape::Highest(value) => sound.highest = share(value).max(10),
            Shape::Facts(value) => sound.facts = value,
        }
    }

    /// What songs are played as, if it is one of those that take one press.
    pub fn edit(&self) -> Option<Edit> {
        let wide = self.sound.room == Room::Wide;
        Edit::ALL.into_iter().find(|edit| {
            let plain = *edit == Edit::AsIs;
            // At its own speed a song has its pitch either way.
            self.speed == edit.speed()
                && (plain || !self.keep_pitch)
                && wide == (*edit == Edit::SlowedWide)
        })
    }
}

/// A share in percent, in steps of 5.
fn share(value: u8) -> u8 {
    (value.min(100) + 2) / 5 * 5
}

/// A tone with every band within its limits.
fn level(tone: Tone) -> Tone {
    tone.map(|band| band.clamp(-Shaping::FARTHEST, Shaping::FARTHEST))
}

/// A name as it is kept, if it is one, and none of those everybody has.
fn proper(name: &str) -> Option<Arc<str>> {
    let name: String = name.trim().chars().take(Shaping::NAME).collect();
    let name = name.trim_end();
    let taken = |(other, _): &(&str, Tone)| other.eq_ignore_ascii_case(name);
    (!name.is_empty() && !Shaping::PRESETS.iter().any(taken)).then(|| name.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Setting;

    fn choose(settings: &mut Settings, shape: Shape) {
        settings.apply(Setting::Sound(shape));
    }

    #[test]
    fn each_output_keeps_its_own_tone() {
        let mut settings = Settings::default();
        let (bass, voice) = (Shaping::PRESETS[1].1, Shaping::PRESETS[3].1);
        choose(&mut settings, Shape::Tone("speakers".into(), bass));
        choose(&mut settings, Shape::Tone("headphones".into(), voice));
        assert_eq!(settings.sound.fitted("speakers").tone, bass);
        assert_eq!(settings.sound.fitted("headphones").tone, voice);
        assert_eq!(settings.sound.fitted("another").tone, [0; TONES]);
        choose(&mut settings, Shape::Tone("speakers".into(), [0; TONES]));
        // The tone is level again, and something else is still chosen for it.
        let wide = Shape::Crossfeed("headphones".into(), Crossfeed::Wide);
        choose(&mut settings, wide);
        choose(&mut settings, Shape::Tone("headphones".into(), [0; TONES]));
        assert_eq!(
            settings.sound.fitted("headphones").crossfeed,
            Crossfeed::Wide
        );
        assert_eq!(settings.sound.outlets.len(), 1);
        for n in 0..100 {
            choose(
                &mut settings,
                Shape::Tone(format!("{n}").into(), [99; TONES]),
            );
        }
        assert_eq!(settings.sound.outlets.len(), Shaping::OUTLETS);
        assert_eq!(settings.sound.fitted("99").tone, [Shaping::FARTHEST; TONES]);
    }

    #[test]
    fn curves_with_a_name_are_kept_renamed_and_forgotten() {
        let mut settings = Settings::default();
        let names = |settings: &Settings| {
            let own = settings.sound.own.iter();
            own.map(|own| own.name.to_string()).collect::<Vec<_>>()
        };
        choose(&mut settings, Shape::Keep("  Kitchen ".into(), [1; TONES]));
        choose(&mut settings, Shape::Keep("Car".into(), [2; TONES]));
        choose(&mut settings, Shape::Keep("Kitchen".into(), [3; TONES]));
        assert_eq!(names(&settings), ["Kitchen", "Car"]);
        assert_eq!(settings.sound.own[0].tone, [3; TONES]);
        // No name, one that everybody has, and one that another has.
        choose(&mut settings, Shape::Keep(" ".into(), [1; TONES]));
        choose(&mut settings, Shape::Keep("bass".into(), [1; TONES]));
        choose(&mut settings, Shape::Rename("Car".into(), "Kitchen".into()));
        assert_eq!(names(&settings), ["Kitchen", "Car"]);
        choose(&mut settings, Shape::Rename("Car".into(), "Bus".into()));
        choose(&mut settings, Shape::Forget("Kitchen".into()));
        assert_eq!(names(&settings), ["Bus"]);
        for n in 0..100 {
            choose(
                &mut settings,
                Shape::Keep(format!("n{n}").into(), [1; TONES]),
            );
        }
        assert_eq!(settings.sound.own.len(), Shaping::OWN);
        let long = "a".repeat(200);
        choose(&mut settings, Shape::Rename("Bus".into(), long.into()));
        assert_eq!(settings.sound.own[0].name.len(), Shaping::NAME);
    }

    #[test]
    fn slowed_and_sped_up_are_a_speed_a_pitch_and_an_echo() {
        let mut settings = Settings::default();
        assert_eq!(settings.edit(), Some(Edit::AsIs));
        for edit in Edit::ALL.into_iter().rev() {
            choose(&mut settings, Shape::Edit(edit));
            assert_eq!(settings.edit(), Some(edit));
            assert_eq!(settings.keep_pitch, edit == Edit::AsIs);
        }
        assert_eq!(settings, Settings::default());
        // A room somebody chose stays when the speed changes.
        choose(&mut settings, Shape::Room(Room::Hall));
        choose(&mut settings, Shape::Edit(Edit::Slowed));
        assert_eq!(settings.sound.room, Room::Hall);
        settings.apply(Setting::Speed(90));
        assert_eq!(settings.edit(), None);
    }

    /// A file that was edited by hand is brought into its limits, and what comes from choices is in
    /// them already.
    #[test]
    fn whatever_is_read_is_within_its_limits() {
        for value in 0..=u8::MAX {
            let mut chosen = Settings::default();
            choose(&mut chosen, Shape::RoomDepth(value));
            choose(&mut chosen, Shape::SingerDepth(value));
            choose(&mut chosen, Shape::Highest(value));
            let read = Shaping {
                room_depth: value,
                singer_depth: value,
                highest: value,
                ..Shaping::default()
            };
            assert_eq!(read.bounded(), chosen.sound);
            assert!((10..=100).contains(&chosen.sound.highest));
        }
        let own = |name: &str| OwnTone {
            name: name.into(),
            tone: [i8::MIN; TONES],
        };
        let read = Shaping {
            own: [own("a"), own(""), own("a"), own("b")].into(),
            outlets: Arc::new(BTreeMap::from([(
                "x".into(),
                Fitted {
                    tone: [i8::MAX; TONES],
                    crossfeed: Crossfeed::Wide,
                },
            )])),
            ..Shaping::default()
        };
        let read = read.bounded();
        assert_eq!(read.own.len(), 2);
        assert_eq!(read.own[0].tone, [-Shaping::FARTHEST; TONES]);
        assert_eq!(read.fitted("x").tone, [Shaping::FARTHEST; TONES]);
    }
}
