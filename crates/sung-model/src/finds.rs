//! What the online catalogue has for everybody: what is new, what most people listen to, and
//! music by mood and kind.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sung_language::mark;

use crate::{Collection, CollectionId, CollectionKind, Shelf, Source, Track, TrackId};

/// A page about what the catalogue has, answered with [`Explored`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Explore {
    /// The beginning of everything new, and the moods and kinds there are.
    Front,
    /// What most people listen to in a country of [`COUNTRIES`], by its two letters.
    Charts(Arc<str>),
    /// All new albums and singles.
    Albums,
    /// All new videos.
    Videos,
    /// The playlists for a mood or a kind of music, by [`Mood::id`].
    Mood(Arc<str>),
}

/// The content of such a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Explored {
    /// For [`Explore::Front`].
    Front(Arc<Front>),
    /// For [`Explore::Charts`].
    Charts(Arc<Charts>),
    /// For [`Explore::Albums`] and [`Explore::Mood`].
    Shelves(Arc<[Shelf]>),
    /// For [`Explore::Videos`].
    Songs(Arc<[Arc<Track>]>),
}

impl Explored {
    /// The songs or videos on it.
    pub fn songs(&self) -> Arc<[Arc<Track>]> {
        match self {
            Self::Front(front) => Arc::clone(&front.videos),
            Self::Songs(songs) => Arc::clone(songs),
            Self::Charts(charts) => Arc::clone(&charts.songs),
            Self::Shelves(_) => Arc::default(),
        }
    }

    /// Every run of groups on it.
    pub fn groups(&self) -> impl Iterator<Item = &[Collection]> {
        let (one, shelves): (&[Collection], &[Shelf]) = match self {
            Self::Front(front) => (&front.albums, &[]),
            Self::Charts(charts) => (&charts.lists, &[]),
            Self::Shelves(shelves) => (&[], shelves),
            Self::Songs(_) => (&[], &[]),
        };
        std::iter::once(one).chain(shelves.iter().map(|shelf| &*shelf.items))
    }
}

/// The first page of what there is to discover. Any of its lists may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Front {
    /// New albums and singles.
    pub albums: Arc<[Collection]>,
    /// New videos.
    pub videos: Arc<[Arc<Track>]>,
    /// Moods and moments, and then kinds of music.
    pub moods: Arc<[Mood]>,
}

impl Front {
    /// Whether there is nothing at all.
    pub fn is_empty(&self) -> bool {
        self.albums.is_empty() && self.videos.is_empty() && self.moods.is_empty()
    }
}

/// A mood or a kind of music with a page of playlists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mood {
    /// Its name.
    pub name: Arc<str>,
    /// The colour the catalogue gives it, as `0xRRGGBB`.
    pub colour: u32,
    /// Names it in [`Explore::Mood`].
    pub id: Arc<str>,
}

/// Where somebody in a chart goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trend {
    /// It stays, or nobody says.
    #[default]
    Same,
    /// Up since the last chart.
    Up,
    /// Down since the last chart.
    Down,
}

/// An artist in a chart. The rank is the place in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ranked {
    /// Who.
    pub artist: Collection,
    /// Where it goes.
    pub trend: Trend,
}

/// What most people in a country listen to. Any of its lists may be empty: the catalogue has no
/// songs for some countries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Charts {
    /// The charts as playlists, the one that [`Self::songs`] is the beginning of first.
    pub lists: Arc<[Collection]>,
    /// The songs heard most.
    pub songs: Arc<[Arc<Track>]>,
    /// Where each of them goes.
    pub trends: Arc<[Trend]>,
    /// The artists heard most.
    pub artists: Arc<[Ranked]>,
}

/// The whole world, as a country of [`COUNTRIES`].
pub const EVERYWHERE: &str = "ZZ";

/// The countries the catalogue has charts for, by its two letters and by name. The whole world is
/// the first.
pub const COUNTRIES: [(&str, &str); 69] = [
    (EVERYWHERE, mark!("Worldwide")),
    ("AR", mark!("Argentina")),
    ("AU", mark!("Australia")),
    ("AT", mark!("Austria")),
    ("BE", mark!("Belgium")),
    ("BO", mark!("Bolivia")),
    ("BR", mark!("Brazil")),
    ("CA", mark!("Canada")),
    ("CL", mark!("Chile")),
    ("CO", mark!("Colombia")),
    ("CR", mark!("Costa Rica")),
    ("CZ", mark!("Czechia")),
    ("DK", mark!("Denmark")),
    ("DO", mark!("Dominican Republic")),
    ("EC", mark!("Ecuador")),
    ("EG", mark!("Egypt")),
    ("SV", mark!("El Salvador")),
    ("EE", mark!("Estonia")),
    ("FI", mark!("Finland")),
    ("FR", mark!("France")),
    ("DE", mark!("Germany")),
    ("GT", mark!("Guatemala")),
    ("HN", mark!("Honduras")),
    ("HK", mark!("Hong Kong")),
    ("HU", mark!("Hungary")),
    ("IS", mark!("Iceland")),
    ("IN", mark!("India")),
    ("ID", mark!("Indonesia")),
    ("IE", mark!("Ireland")),
    ("IL", mark!("Israel")),
    ("IT", mark!("Italy")),
    ("JP", mark!("Japan")),
    ("KE", mark!("Kenya")),
    ("LU", mark!("Luxembourg")),
    ("MY", mark!("Malaysia")),
    ("MX", mark!("Mexico")),
    ("NL", mark!("Netherlands")),
    ("NZ", mark!("New Zealand")),
    ("NI", mark!("Nicaragua")),
    ("NG", mark!("Nigeria")),
    ("NO", mark!("Norway")),
    ("PA", mark!("Panama")),
    ("PY", mark!("Paraguay")),
    ("PE", mark!("Peru")),
    ("PH", mark!("Philippines")),
    ("PL", mark!("Poland")),
    ("PT", mark!("Portugal")),
    ("RO", mark!("Romania")),
    ("RU", mark!("Russia")),
    ("SA", mark!("Saudi Arabia")),
    ("RS", mark!("Serbia")),
    ("SG", mark!("Singapore")),
    ("ZA", mark!("South Africa")),
    ("KR", mark!("South Korea")),
    ("ES", mark!("Spain")),
    ("SE", mark!("Sweden")),
    ("CH", mark!("Switzerland")),
    ("TW", mark!("Taiwan")),
    ("TZ", mark!("Tanzania")),
    ("TH", mark!("Thailand")),
    ("TR", mark!("Turkey")),
    ("UG", mark!("Uganda")),
    ("UA", mark!("Ukraine")),
    ("AE", mark!("United Arab Emirates")),
    ("GB", mark!("United Kingdom")),
    ("US", mark!("United States")),
    ("UY", mark!("Uruguay")),
    ("VN", mark!("Vietnam")),
    ("ZW", mark!("Zimbabwe")),
];

/// The name of a country of [`COUNTRIES`].
pub fn country(code: &str) -> Option<&'static str> {
    let found = COUNTRIES.iter().find(|(other, _)| *other == code);
    found.map(|(_, name)| *name)
}

/// What a source says of an artist or an album beyond their songs. Any of it may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extra {
    /// About them, in as many words as the source has.
    pub about: Arc<str>,
    /// How many people listen, as the source writes it: "214M monthly audience".
    pub audience: Arc<str>,
    /// How often each song was played, as the source writes it: "2.4B plays".
    pub plays: Arc<HashMap<TrackId, Arc<str>>>,
    /// Their videos.
    pub videos: Arc<[Arc<Track>]>,
    /// Other versions of the album.
    pub versions: Arc<[Collection]>,
}

/// What a person chose about the pages here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finds {
    /// Whose charts are shown, by a code of [`COUNTRIES`].
    pub country: Arc<str>,
    /// How the words of a song look.
    pub looks: Looks,
    /// Whether pages show how often a song was played, where the source says so.
    pub plays: bool,
    /// Whether covers grow a little under the pointer.
    pub lift: bool,
}

/// How the words of a song look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch of its own, and any of them go together"
)]
pub struct Looks {
    /// How the line that is sung is lit.
    pub light_up: LightUp,
    /// Whether lines stand in the middle and not at the left.
    pub centred: bool,
    /// Whether lines are fainter the farther they are from the one being sung.
    pub fade: bool,
    /// Whether the line under the pointer says when it is sung.
    pub times: bool,
    /// Whether lines in other letters have Latin ones beneath.
    pub latin: bool,
    /// Whether words in round brackets are set as those of a second voice.
    pub voices: bool,
    /// Whether lines follow one another to their next place.
    pub follow: bool,
    /// Whether a soft light in the cover's colour lies behind the line that is sung.
    pub light: bool,
    /// Whether the word that is sung lifts a little where words have times of their own.
    pub rise: bool,
    /// The space between lines.
    pub space: LineSpace,
}

/// How the line that is sung is lit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightUp {
    /// A light runs through each of its letters while it is sung.
    #[default]
    Letters,
    /// One word after the other, where they have times of their own.
    Words,
    /// All of it at once.
    Lines,
}

impl LightUp {
    /// All there are, the finest first.
    pub const ALL: [Self; 3] = [Self::Letters, Self::Words, Self::Lines];
}

/// The space between the lines of words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSpace {
    /// As it always was.
    #[default]
    Normal,
    /// More.
    Wide,
    /// A lot.
    Wider,
}

impl LineSpace {
    /// All there are, the smallest first.
    pub const ALL: [Self; 3] = [Self::Normal, Self::Wide, Self::Wider];
}

/// One choice of [`Finds`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Find {
    /// See [`Finds::country`]. One that is not among them is the whole world.
    Country(Arc<str>),
    /// See [`Finds::plays`].
    Plays(bool),
    /// See [`Finds::lift`].
    Lift(bool),
    /// See [`Looks::light_up`].
    LightUp(LightUp),
    /// See [`Looks::centred`].
    Centred(bool),
    /// See [`Looks::fade`].
    Fade(bool),
    /// See [`Looks::times`].
    Times(bool),
    /// See [`Looks::latin`].
    Latin(bool),
    /// See [`Looks::voices`].
    Voices(bool),
    /// See [`Looks::follow`].
    Follow(bool),
    /// See [`Looks::light`].
    Light(bool),
    /// See [`Looks::rise`].
    Rise(bool),
    /// See [`Looks::space`].
    Space(LineSpace),
}

impl Default for Finds {
    fn default() -> Self {
        Self {
            country: EVERYWHERE.into(),
            looks: Looks::default(),
            plays: false,
            lift: false,
        }
    }
}

impl Finds {
    /// The same with everything in its range.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        if country(&self.country).is_none() {
            self.country = EVERYWHERE.into();
        }
        self
    }

    /// Makes one choice.
    pub fn apply(&mut self, choice: Find) {
        match choice {
            Find::Country(code) => self.country = code,
            Find::Plays(on) => self.plays = on,
            Find::Lift(on) => self.lift = on,
            Find::LightUp(how) => self.looks.light_up = how,
            Find::Centred(on) => self.looks.centred = on,
            Find::Fade(on) => self.looks.fade = on,
            Find::Times(on) => self.looks.times = on,
            Find::Latin(on) => self.looks.latin = on,
            Find::Voices(on) => self.looks.voices = on,
            Find::Follow(on) => self.looks.follow = on,
            Find::Light(on) => self.looks.light = on,
            Find::Rise(on) => self.looks.rise = on,
            Find::Space(space) => self.looks.space = space,
        }
        *self = std::mem::take(self).bounded();
    }
}

/// How much of a long recording was heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listened {
    /// Until there, where it goes on.
    Until(Duration),
    /// All of it.
    Whole,
}

/// The artists and podcasts that the person follows, and what came of them lately.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Follows {
    /// Whom they follow, the last one they chose first.
    pub groups: Arc<[Collection]>,
    /// The newest episode of each podcast that has one: under its own title and picture, it leads
    /// to the podcast.
    pub episodes: Arc<[Collection]>,
    /// New albums and singles.
    pub releases: Arc<[Collection]>,
    /// What was heard of long recordings, episodes among them.
    pub heard: Arc<HashMap<TrackId, Listened>>,
}

impl Follows {
    /// Whether the person follows it.
    pub fn has(&self, id: &CollectionId) -> bool {
        self.groups.iter().any(|group| group.id == *id)
    }
}

impl CollectionId {
    /// Whether it can be followed: an artist or a podcast of the catalogue.
    pub fn can_be_followed(&self) -> bool {
        let artist = self.kind == CollectionKind::Artist && Source::of(&self.id) == Source::YouTube;
        artist || self.is_show()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_country_is_there_once_and_by_name() {
        let (first, others) = COUNTRIES.split_first().unwrap();
        assert_eq!(first.0, EVERYWHERE);
        assert!(others.iter().map(|(_, name)| name).is_sorted());
        for (at, (code, name)) in COUNTRIES.iter().enumerate() {
            assert!(code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase()));
            assert_eq!(country(code), Some(*name));
            let place = COUNTRIES.iter().position(|(other, _)| other == code);
            assert_eq!(place, Some(at), "{code} is there twice");
        }
    }

    #[test]
    fn a_country_without_charts_is_the_whole_world() {
        let mut finds = Finds::default();
        finds.apply(Find::Country("SE".into()));
        assert_eq!(&*finds.country, "SE");
        for wrong in ["", "se", "Sweden", "XX"] {
            finds.apply(Find::Country(wrong.into()));
            assert_eq!(&*finds.country, EVERYWHERE);
            let read = Finds {
                country: wrong.into(),
                ..Finds::default()
            };
            assert_eq!(read.bounded(), Finds::default());
        }
    }

    /// Light runs through the line that is sung. All else is as it always was until somebody asks
    /// for it.
    #[test]
    fn words_look_as_they_always_did_until_that_is_changed() {
        let looks = Finds::default().looks;
        assert_eq!(looks.light_up, LightUp::Letters);
        assert!(!(looks.centred || looks.fade || looks.times));
        assert!(!(looks.latin || looks.voices || Finds::default().lift));
        assert!(!(looks.follow || looks.light || looks.rise));
        assert_eq!(looks.space, LineSpace::Normal);
        let mut finds = Finds::default();
        for choice in [
            Find::LightUp(LightUp::Lines),
            Find::Centred(true),
            Find::Fade(true),
            Find::Times(true),
            Find::Latin(true),
            Find::Voices(true),
            Find::Lift(true),
            Find::Follow(true),
            Find::Light(true),
            Find::Rise(true),
            Find::Space(LineSpace::Wide),
        ] {
            let before = finds.clone();
            finds.apply(choice);
            assert_ne!(finds, before);
        }
        let all = Looks {
            light_up: LightUp::Lines,
            centred: true,
            fade: true,
            times: true,
            latin: true,
            voices: true,
            follow: true,
            light: true,
            rise: true,
            space: LineSpace::Wide,
        };
        assert_eq!(finds.looks, all);
    }
}
