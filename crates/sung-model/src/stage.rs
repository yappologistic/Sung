//! How the page of what plays is set up, and what else there is to look at beside the music.
//!
//! All of it is a choice of the person's: with [`Staging::default`] everything looks as it does
//! by itself. A file written by another version may lack any of it, and what this version does not
//! know in it is taken for the first choice.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize};
use sung_language::mark;

/// Defines a set of choices with their names in the file and on the screen. The first is the one
/// that holds by itself, also in place of a name that nobody knows.
macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $($(#[$note:meta])* $choice:ident = $word:literal, $said:expr;)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
        pub enum $name {
            $($(#[$note])* #[serde(rename = $word)] $choice),+
        }

        impl $name {
            /// All of them, in the order they are shown in.
            pub const ALL: &'static [Self] = &[$(Self::$choice),+];

            /// What it is called on the screen, in English.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$choice => $said),+
                }
            }

            /// The one after it, and after the last the first.
            #[must_use]
            pub fn next(self) -> Self {
                let at = Self::ALL.iter().position(|one| *one == self).unwrap_or(0);
                Self::ALL.get(at + 1).copied().unwrap_or_default()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::ALL.first().copied().unwrap_or($name::FIRST)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let word = std::borrow::Cow::<str>::deserialize(deserializer)?;
                Ok(match &*word {
                    $($word => Self::$choice,)+
                    _ => Self::default(),
                })
            }
        }
    };
}

choices! {
    /// How the page of what plays is set up.
    Scene {
        /// The cover with the controls on it, and the words or the queue beside it.
        Cover = "cover", mark!("Cover");
        /// The cover and the words over its own colours, which flow.
        Flow = "flow", mark!("Flow");
        /// The queue as records in their sleeves.
        Records = "records", mark!("Records");
        /// The line that is sung, as large as fits.
        Words = "words", mark!("Words");
        /// The sound as a landscape.
        Horizon = "horizon", mark!("Horizon");
        /// The cover from edge to edge.
        Wide = "wide", mark!("Wide");
        /// The video of the song, for one that has it, and else the cover with the controls.
        Film = "film", mark!("Video");
    }
}

impl Scene {
    const FIRST: Self = Self::Cover;
}

choices! {
    /// What lies behind the page of what plays.
    Backdrop {
        /// The colours of the cover, at rest.
        Quiet = "quiet", mark!("Quiet");
        /// Large soft fields of them that wander.
        Drift = "drift", mark!("Drift");
        /// The cover, very large and very soft.
        Cover = "cover", mark!("Cover");
        /// A picture of the person's own.
        Picture = "picture", mark!("Picture");
        /// Nothing.
        Black = "black", mark!("Black");
    }
}

impl Backdrop {
    const FIRST: Self = Self::Quiet;

    /// Whether it is made of the colours of the cover, more or less of them.
    pub fn is_of_cover(self) -> bool {
        matches!(self, Self::Drift | Self::Cover)
    }
}

choices! {
    /// A little weather in the window.
    Season {
        /// None.
        Off = "off", mark!("Off");
        /// Whatever belongs to the time of the year.
        Calendar = "calendar", mark!("By season");
        /// Snow.
        Snow = "snow", mark!("Snow");
        /// Petals of blossom.
        Petals = "petals", mark!("Petals");
        /// Fireflies.
        Fireflies = "fireflies", mark!("Fireflies");
        /// Leaves.
        Leaves = "leaves", mark!("Leaves");
    }
}

impl Season {
    const FIRST: Self = Self::Off;

    /// What falls in this month, 1 being January, where it is winter in January if `north`.
    /// Never [`Season::Off`] or [`Season::Calendar`].
    #[must_use]
    pub const fn in_month(month: u8, north: bool) -> Self {
        // Half a year apart, the two halves of the world have the same weather.
        let month = if north { month } else { month + 6 };
        match month % 12 {
            0..=2 => Self::Snow,
            3..=5 => Self::Petals,
            6..=8 => Self::Fireflies,
            _ => Self::Leaves,
        }
    }
}

choices! {
    /// What the mini player looks like.
    MiniShape {
        /// The cover, the words beside it and the controls.
        Card = "card", mark!("Card");
        /// The cover alone, with the controls on it for the pointer.
        Square = "square", mark!("Square");
        /// One low line.
        Strip = "strip", mark!("Strip");
        /// The line that is sung.
        Words = "words", mark!("Words");
    }
}

impl MiniShape {
    const FIRST: Self = Self::Card;
}

/// Everything there is to choose here.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches, each one row in Settings"
)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Staging {
    /// How the page of what plays is set up.
    pub scene: Scene,
    /// What lies behind it.
    pub backdrop: Backdrop,
    /// The file for [`Backdrop::Picture`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Arc<str>>,
    /// How dark that picture is made, in percent. Where words could not be read on it, it is made
    /// darker still.
    pub shade: u8,
    /// How soft it is made, in percent. 0 is as it is.
    pub softness: u8,
    /// How strong the colours of [`Backdrop::Drift`] and [`Backdrop::Cover`] are, in percent, from
    /// soft to vivid.
    pub strength: u8,
    /// These colours lie behind every page and not only behind that of what plays.
    pub everywhere: bool,
    /// The weather.
    pub season: Season,
    /// What the mini player looks like.
    pub mini: MiniShape,
    /// How large each shape of it is drawn, in percent, in the order of [`MiniShape::ALL`]: one of
    /// [`Settings::SIZES`](crate::Settings::SIZES), or 0 for the size of the interface.
    pub mini_sizes: [u8; 4],
    /// A cover that moves does so in the mini player too. Reading its film takes a fifth of one core,
    /// and the small window is what is open while something else is worked at, so it is asked for.
    pub mini_moves: bool,
    /// The wave of the seek bar is as high as the music is loud.
    pub lively_wave: bool,
    /// A soft light in the colour of the cover behind it, on the page of what plays.
    pub glow: bool,
    /// A song that is liked or queued sends its cover there.
    pub flights: bool,
    /// The page of what plays has the window fill the screen when it opens.
    pub fill: bool,
    /// Every text a step bolder.
    pub bold_text: bool,
    /// Show where the keyboard is after a click as well.
    pub focus_ring: bool,
    /// The colours the person chose last, as `0xRRGGBB`, the newest first. At most
    /// [`Staging::RECENT`].
    pub recent_colours: Arc<[u32]>,
}

impl Default for Staging {
    fn default() -> Self {
        Self {
            scene: Scene::default(),
            backdrop: Backdrop::default(),
            picture: None,
            shade: 50,
            softness: 0,
            strength: 50,
            everywhere: false,
            season: Season::default(),
            mini: MiniShape::default(),
            mini_sizes: [0; 4],
            lively_wave: false,
            mini_moves: false,
            glow: false,
            flights: true,
            fill: false,
            bold_text: false,
            focus_ring: false,
            recent_colours: Arc::default(),
        }
    }
}

/// One of them being chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Staged {
    /// See [`Staging::scene`].
    Scene(Scene),
    /// See [`Staging::backdrop`].
    Backdrop(Backdrop),
    /// See [`Staging::picture`]. A file that is chosen is shown too, and without one the backdrop
    /// is the first.
    Picture(Option<Arc<str>>),
    /// See [`Staging::shade`]. More than 100 is 100.
    Shade(u8),
    /// See [`Staging::softness`]. More than 100 is 100.
    Softness(u8),
    /// See [`Staging::strength`]. More than 100 is 100.
    Strength(u8),
    /// See [`Staging::everywhere`].
    Everywhere(bool),
    /// See [`Staging::season`].
    Season(Season),
    /// See [`Staging::mini`].
    Mini(MiniShape),
    /// See [`Staging::mini_sizes`].
    MiniSize(MiniShape, u8),
    /// See [`Staging::mini_moves`].
    MiniMoves(bool),
    /// See [`Staging::lively_wave`].
    LivelyWave(bool),
    /// See [`Staging::glow`].
    Glow(bool),
    /// See [`Staging::flights`].
    Flights(bool),
    /// See [`Staging::fill`].
    Fill(bool),
    /// See [`Staging::bold_text`].
    BoldText(bool),
    /// See [`Staging::focus_ring`].
    FocusRing(bool),
    /// Remembers a colour in [`Staging::recent_colours`].
    Recent(u32),
}

impl Staging {
    /// How many colours are remembered.
    pub const RECENT: usize = 5;

    /// Brings every number within its limits.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        self.shade = self.shade.min(100);
        self.softness = self.softness.min(100);
        self.strength = self.strength.min(100);
        self.mini_sizes = self.mini_sizes.map(size);
        self.recent_colours = recent(self.recent_colours.iter().copied());
        if self.picture.as_ref().is_some_and(|file| file.is_empty()) {
            self.picture = None;
        }
        if self.picture.is_none() && self.backdrop == Backdrop::Picture {
            self.backdrop = Backdrop::default();
        }
        self
    }

    /// Makes one choice.
    pub fn apply(&mut self, choice: Staged) {
        match choice {
            Staged::Scene(value) => self.scene = value,
            // Without a picture there would be nothing to show.
            Staged::Backdrop(Backdrop::Picture) if self.picture.is_none() => {}
            Staged::Backdrop(value) => self.backdrop = value,
            Staged::Picture(file) => {
                self.picture = file.filter(|file| !file.is_empty());
                if self.picture.is_some() {
                    self.backdrop = Backdrop::Picture;
                } else if self.backdrop == Backdrop::Picture {
                    self.backdrop = Backdrop::default();
                }
            }
            Staged::Shade(value) => self.shade = value.min(100),
            Staged::Softness(value) => self.softness = value.min(100),
            Staged::Strength(value) => self.strength = value.min(100),
            Staged::Everywhere(value) => self.everywhere = value,
            Staged::Season(value) => self.season = value,
            Staged::Mini(value) => self.mini = value,
            Staged::MiniSize(shape, value) => {
                let at = MiniShape::ALL.iter().position(|one| *one == shape);
                if let Some(kept) = at.and_then(|at| self.mini_sizes.get_mut(at)) {
                    *kept = size(value);
                }
            }
            Staged::LivelyWave(value) => self.lively_wave = value,
            Staged::MiniMoves(value) => self.mini_moves = value,
            Staged::Glow(value) => self.glow = value,
            Staged::Flights(value) => self.flights = value,
            Staged::Fill(value) => self.fill = value,
            Staged::BoldText(value) => self.bold_text = value,
            Staged::FocusRing(value) => self.focus_ring = value,
            Staged::Recent(colour) => {
                let others = self.recent_colours.iter().copied();
                self.recent_colours = recent(std::iter::once(colour).chain(others));
            }
        }
    }

    /// How large this shape of the mini player is drawn, in percent, if that was chosen.
    pub fn mini_size(&self, shape: MiniShape) -> Option<u8> {
        let mut all = MiniShape::ALL.iter().zip(self.mini_sizes);
        let (_, size) = all.find(|(one, _)| **one == shape)?;
        (size != 0).then_some(size)
    }
}

/// One of the sizes the interface can have, or 0.
fn size(percent: u8) -> u8 {
    let sizes = crate::Settings::SIZES.into_iter();
    let nearest = sizes.min_by_key(|other| percent.abs_diff(*other));
    if percent == 0 {
        0
    } else {
        nearest.unwrap_or(percent)
    }
}

/// Each once, as a colour, and no more than are remembered.
fn recent(all: impl Iterator<Item = u32>) -> Arc<[u32]> {
    let mut kept = Vec::with_capacity(Staging::RECENT);
    for colour in all.map(|colour| colour & 0xff_ffff) {
        if kept.len() < Staging::RECENT && !kept.contains(&colour) {
            kept.push(colour);
        }
    }
    kept.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Setting, Settings};

    #[test]
    fn a_file_from_before_and_one_from_later_can_be_read() {
        let old: Staging = serde_json::from_str("{}").unwrap();
        assert_eq!(old, Staging::default());
        let text = r#"{"scene":"cinema","backdrop":"drift","mini_sizes":[1,0,250,100],
            "shade":250,"softness":170,"strength":101,"recent_colours":[1,2,1,4278190085,3,4,5,6]}"#;
        let read = serde_json::from_str::<Staging>(text).unwrap().bounded();
        assert_eq!(read.scene, Scene::Cover, "nobody knows a cinema");
        assert_eq!(read.backdrop, Backdrop::Drift);
        assert_eq!(read.mini_sizes, [90, 0, 200, 100]);
        assert_eq!([read.shade, read.softness, read.strength], [100; 3]);
        assert_eq!(*read.recent_colours, [1, 2, 5, 3, 4]);
    }

    #[test]
    fn what_was_chosen_is_written_and_read_again() {
        let mut settings = Settings::default();
        for scene in Scene::ALL {
            for choice in [
                Staged::Scene(*scene),
                Staged::Picture(Some("/a/b.png".into())),
                Staged::MiniSize(MiniShape::Strip, 126),
                Staged::Recent(0x12_34_56),
                Staged::Flights(false),
            ] {
                settings.apply(Setting::Stage(choice));
            }
            assert_eq!(settings.stage.mini_size(MiniShape::Strip), Some(125));
            assert_eq!(settings.stage.mini_size(MiniShape::Card), None);
            let text = serde_json::to_string(&settings).unwrap();
            let read: Settings = serde_json::from_str(&text).unwrap();
            assert_eq!(read.bounded().stage, settings.stage);
            assert_eq!(settings.stage.scene, *scene);
        }
    }

    /// A backdrop of nothing would be a white page that says it is a picture.
    #[test]
    fn a_picture_is_only_shown_where_there_is_one() {
        let mut stage = Staging::default();
        stage.apply(Staged::Backdrop(Backdrop::Picture));
        assert_eq!(stage.backdrop, Backdrop::Quiet);
        stage.apply(Staged::Picture(Some("/a.png".into())));
        assert_eq!(stage.backdrop, Backdrop::Picture);
        stage.apply(Staged::Backdrop(Backdrop::Black));
        stage.apply(Staged::Backdrop(Backdrop::Picture));
        assert_eq!(stage.backdrop, Backdrop::Picture);
        stage.apply(Staged::Picture(None));
        assert_eq!(stage.backdrop, Backdrop::Quiet);
        let edited = Staging {
            backdrop: Backdrop::Picture,
            ..Staging::default()
        };
        assert_eq!(edited.bounded().backdrop, Backdrop::Quiet);
    }

    #[test]
    fn every_choice_comes_round() {
        let mut scene = Scene::default();
        for _ in Scene::ALL {
            scene = scene.next();
        }
        assert_eq!(scene, Scene::default());
        assert_eq!(Scene::Cover.next(), Scene::Records);
    }

    #[test]
    fn the_seasons_follow_the_year_on_both_halves_of_the_world() {
        let at = Season::in_month;
        assert_eq!([12, 1, 2].map(|month| at(month, true)), [Season::Snow; 3]);
        assert_eq!([3, 5].map(|month| at(month, true)), [Season::Petals; 2]);
        assert_eq!([6, 8].map(|month| at(month, true)), [Season::Fireflies; 2]);
        assert_eq!([9, 11].map(|month| at(month, true)), [Season::Leaves; 2]);
        for month in 1..=12 {
            assert_eq!(at(month, false), at((month + 5) % 12 + 1, true), "{month}");
        }
    }
}
