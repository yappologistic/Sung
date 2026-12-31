//! The page for how the music sounds, and the ways to it: the tone, the room it plays in, songs
//! that are slowed or sped up, headphones, the singer, and how loud it all is.

use std::sync::Arc;

use rune::{Align, Drag, El, Tx, col, row};
use sung_language::{mark, tr};
use sung_model::{
    Command, Crossfeed, Fact, Loudness, Question, Room, Setting, Settings, Shape, Shaping,
    SongEdit, Tone, Track,
};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Item, Look, Slider, chip, group, line, paragraph};

use crate::App;
use crate::app::Naming;
use crate::dial::Dial;
use crate::level::reading;
use crate::nav::Page;
use crate::overlays::Act;
use crate::parts::page as frame;
use crate::settings::{Entry, choice, entry, entry_over, toggle};
use crate::{details, tone};

/// What the row in Settings is found by beside its name.
const FOUND_BY: [&str; 16] = [
    mark!("Tone"),
    mark!("Equaliser"),
    mark!("Bass"),
    mark!("Treble"),
    mark!("Room"),
    mark!("Hall"),
    mark!("Radio"),
    mark!("Slowed"),
    mark!("Sped up"),
    mark!("Headphones like speakers"),
    mark!("Quieter singer"),
    mark!("Karaoke"),
    mark!("How loud"),
    mark!("Highest volume"),
    mark!("Codec"),
    mark!("Bit rate"),
];

const ROOMS: [(Room, &str); 5] = [
    (Room::None, mark!("As it is")),
    (Room::Hall, mark!("Hall")),
    (Room::Wide, mark!("Wide echo")),
    (Room::NextDoor, mark!("Next door")),
    (Room::Radio, mark!("Old radio")),
];
const FEEDS: [Crossfeed; 3] = [Crossfeed::Off, Crossfeed::Light, Crossfeed::Wide];
const LOUD: [(Loudness, &str); 3] = [
    (Loudness::Quiet, mark!("Quiet")),
    (Loudness::Usual, mark!("Usual")),
    (Loudness::Loud, mark!("Loud")),
];

/// The letters that fit under the buttons of a window 360 wide.
const LINE: usize = 48;

/// What one of the sliders sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Much {
    /// How much of the room.
    Room,
    /// How much quieter the singer.
    Singer,
    /// The highest volume.
    Highest,
}

impl Much {
    const ALL: [Self; 3] = [Self::Room, Self::Singer, Self::Highest];

    fn name(self) -> &'static str {
        match self {
            Self::Room => mark!("How much of the room"),
            Self::Singer => mark!("How much quieter"),
            Self::Highest => mark!("Highest volume"),
        }
    }

    fn set(self, sound: &Shaping) -> f32 {
        f32::from(match self {
            Self::Room => sound.room_depth,
            Self::Singer => sound.singer_depth,
            Self::Highest => sound.highest,
        })
    }

    fn shape(self, percent: f32) -> Shape {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a percentage"
        )]
        let percent = percent.round() as u8;
        match self {
            Self::Room => Shape::RoomDepth(percent),
            Self::Singer => Shape::SingerDepth(percent),
            Self::Highest => Shape::Highest(percent),
        }
    }
}

/// The dials behind them.
#[derive(Debug)]
pub(crate) struct Sounding {
    room: Dial,
    singer: Dial,
    highest: Dial,
}

impl Default for Sounding {
    fn default() -> Self {
        let words = |percent: f32| format!("{percent:.0}%");
        Self {
            room: Dial::new([5.0, 100.0], 5.0, words),
            singer: Dial::new([5.0, 100.0], 5.0, words),
            highest: Dial::new([10.0, 100.0], 5.0, words),
        }
    }
}

impl Sounding {
    fn dial(&self, much: Much) -> &Dial {
        match much {
            Much::Room => &self.room,
            Much::Singer => &self.singer,
            Much::Highest => &self.highest,
        }
    }

    fn turn(&mut self, much: Much) -> &mut Dial {
        match much {
            Much::Room => &mut self.room,
            Much::Singer => &mut self.singer,
            Much::Highest => &mut self.highest,
        }
    }
}

/// The command for a choice about the sound.
pub(crate) fn set(shape: Shape) -> Command {
    Command::Set(Setting::Sound(shape))
}

/// Whether a name will do for what it is asked for. Only curves have rules: none is called as one
/// that everybody has, and none takes the name of another when it is renamed.
pub(crate) fn may_be_named(app: &App, what: &Naming, words: &str) -> bool {
    match what {
        Naming::Tone(_) => Shaping::name_of(words).is_some(),
        Naming::RenameTone(before) => Shaping::name_of(words).is_some_and(|name| {
            let own = &app.now.settings.sound.own;
            name == *before || !own.iter().any(|own| own.name == name)
        }),
        _ => true,
    }
}

impl App {
    /// Takes what the engine says the sliders are at.
    pub(crate) fn settle_sounds(&mut self) {
        let settings = Arc::clone(&self.now.settings);
        for much in Much::ALL {
            self.sounding.turn(much).settle(much.set(&settings.sound));
        }
    }

    /// The song whose sound is told of, if that was asked for and is to be seen.
    pub(crate) fn told(&self) -> Option<&Arc<Track>> {
        let asked = self.now.settings.sound.facts && self.full.is_some();
        let track = self.now.player.track.as_ref().filter(|_| asked)?;
        track.sounds_here().then_some(track)
    }

    /// Sets one for as long as its slider moves, so that it is heard while it is chosen.
    fn sound_out(&mut self, much: Much, value: f32, tx: &mut Tx) {
        let set_to = much.set(&self.now.settings.sound);
        if self.sounding.turn(much).ask(value, set_to) {
            self.send(set(much.shape(value)));
        }
        tx.instant();
    }
}

/// A slider with its value, `room` wide with that.
fn slider(app: &App, much: Much, room: f32) -> El {
    let t = &app.theme();
    let width = room - metrics::LEVEL_WORDS;
    let dial = app.sounding.dial(much);
    let said = dial.say(dial.value(much.set(&app.now.settings.sound)));
    let handle = Slider::new(t, format!("set {}", much.name()), tr(much.name()), width)
        .spoken(said.clone())
        .build(&dial.place)
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            let set = much.set(&app.now.settings.sound);
            let value = app.sounding.turn(much).drag(drag, width, set);
            app.sound_out(much, value, tx);
        })
        .on_step(move |app: &mut App, steps, tx: &mut Tx| {
            let dial = app.sounding.dial(much);
            let now = dial.value(much.set(&app.now.settings.sound));
            app.sound_out(much, dial.steps(now, steps), tx);
        })
        .on_step_limit(move |app: &mut App, last, tx: &mut Tx| {
            let to = app.sounding.dial(much).at(if last { 1.0 } else { 0.0 });
            app.sound_out(much, to, tx);
        })
        .on_set_value(move |app: &mut App, share, tx: &mut Tx| {
            #[expect(clippy::cast_possible_truncation, reason = "a share")]
            let to = app.sounding.dial(much).at(share as f32);
            app.sound_out(much, to, tx);
        });
    row().center_y().child(handle).child(reading(t, dial, said))
}

/// Choices as chips, on as many lines as they need: there are too many for one line of buttons. All
/// names are the English ones, for the keys.
fn chips<T: Copy + PartialEq + 'static>(
    app: &App,
    name: &str,
    all: &[(T, &str)],
    now: Option<T>,
    to: fn(T) -> Shape,
) -> El {
    let t = &app.theme();
    let chips = all.iter().map(|(value, words)| {
        let value = *value;
        chip(t, &format!("{name} {words}"), tr(words), now == Some(value))
            .on_press(move |app: &mut App| app.send(set(to(value))))
    });
    row()
        .key(format!("set {name}"))
        .w_full()
        .flex_wrap()
        .gap(space::S)
        .role("radiogroup")
        .label(tr(name))
        .focus_group()
        .children(chips.collect::<Vec<_>>())
}

/// Songs slowed or sped up in one press, for the page and for the dialog of the speed.
pub(crate) fn edits(app: &App) -> El {
    let all = SongEdit::ALL.map(|edit| (edit, edit_name(edit)));
    chips(
        app,
        mark!("Slowed or sped up"),
        &all,
        app.now.settings.edit(),
        Shape::Edit,
    )
}

fn edit_name(edit: SongEdit) -> &'static str {
    match edit {
        SongEdit::AsIs => mark!("As they are"),
        SongEdit::Slowed => mark!("Slowed"),
        SongEdit::SlowedWide => mark!("Slowed and wide"),
        SongEdit::SpedUp => mark!("Sped up"),
    }
}

/// Whether the song that is on is one whose sound another program makes.
fn is_afar(app: &App) -> bool {
    let track = app.now.player.track.as_ref();
    track.is_some_and(|track| !track.sounds_here())
}

/// The page.
pub(crate) fn page(app: &App) -> El {
    let t = &app.theme();
    let layout = app.layout.get();
    let margin = layout.class.margin();
    let room = (layout.main.width - 2.0 * margin).min(metrics::SETTINGS_MAX);
    let inner = room - 2.0 * space::L;
    let els = |rows: Vec<Entry>| rows.into_iter().map(|row| row.el).collect::<Vec<_>>();
    let far = is_afar(app).then(|| {
        paragraph(
            tr!("This song is played outside Sung. What is chosen here is for all others."),
            type_scale::BODY_MEDIUM,
            t.on_surface_variant,
        )
        .key("sound afar")
        .w(room)
        .px(space::L)
    });
    let content = col()
        .w_full()
        .px(margin)
        .pt(space::S)
        .gap(space::XXL)
        .items_center()
        .children(far)
        .child(group(t, tr!("Tone"), vec![tone_card(app, inner)]).key("sound tone"))
        .child(group(t, tr!("Song"), els(song(app, inner))).key("sound song"))
        .child(group(t, tr!("Loudness"), els(loudness(app, inner))).key("sound loudness"))
        .child(group(t, tr!("Now playing"), els(vec![facts(app)])).key("sound facts"));
    frame(app, content)
}

/// The curve with what belongs to it.
fn tone_card(app: &App, inner: f32) -> El {
    col()
        .w_full()
        .px(space::L)
        .py(space::M)
        .gap(space::S)
        .child(tone::over(app))
        .child(tone::curve(app, inner))
        .child(tone::presets(app, inner))
        .child(tone::deeds(app))
}

/// What is done to a song.
fn song(app: &App, inner: f32) -> Vec<Entry> {
    let t = &app.theme();
    let sound = &app.now.settings.sound;
    let rooms = chips(app, mark!("Room"), &ROOMS, Some(sound.room), Shape::Room);
    let rooms = if sound.room == Room::None {
        rooms
    } else {
        let much = slider(app, Much::Room, inner);
        col().w_full().child(rooms).child(much)
    };
    let outlet = Arc::clone(&app.now.player.outlet.key);
    let fitted = sound.fitted(&outlet);
    let names = [tr!("Off"), tr!("Light"; "of an effect"), tr!("Wide")];
    let feed = FEEDS.iter().position(|feed| *feed == fitted.crossfeed);
    let mut rows = vec![
        entry_over(t, mark!("Room"), None, rooms),
        entry_over(t, mark!("Slowed or sped up"), None, edits(app)),
        choice(
            app,
            mark!("Headphones like speakers"),
            &names,
            feed.unwrap_or_default(),
            move |i| {
                let feed = FEEDS.get(i).copied().unwrap_or_default();
                Setting::Sound(Shape::Crossfeed(Arc::clone(&outlet), feed))
            },
        ),
        toggle(
            app,
            mark!("Quieter singer"),
            app.now
                .player
                .mono
                .then_some(tr!("Not with this song, which is in mono")),
            sound.singer,
            |on| Setting::Sound(Shape::Singer(on)),
        ),
    ];
    if sound.singer {
        let much = slider(app, Much::Singer, inner);
        rows.push(entry_over(t, Much::Singer.name(), None, much));
    }
    rows
}

/// How loud it all is.
fn loudness(app: &App, inner: f32) -> Vec<Entry> {
    let t = &app.theme();
    let settings = &app.now.settings;
    let names = LOUD.map(|(_, name)| tr(name));
    let now = settings.sound.loudness;
    let at = LOUD.iter().position(|(loud, _)| *loud == now);
    let mut rows = vec![toggle(
        app,
        mark!("Even loudness"),
        Some(tr!("Quiet and loud songs play about equally loud")),
        settings.even_loudness,
        Setting::EvenLoudness,
    )];
    if settings.even_loudness {
        rows.push(choice(
            app,
            mark!("How loud"),
            &names,
            at.unwrap_or(1),
            |i| {
                let loud = LOUD.get(i).map_or(Loudness::Usual, |(loud, _)| *loud);
                Setting::Sound(Shape::Loudness(loud))
            },
        ));
    }
    let highest = slider(app, Much::Highest, inner);
    rows.push(entry_over(t, Much::Highest.name(), None, highest));
    rows
}

fn facts(app: &App) -> Entry {
    toggle(
        app,
        mark!("Say what the sound is"),
        Some(tr!("Its codec, its bit rate and what is done to it")),
        app.now.settings.sound.facts,
        |on| Setting::Sound(Shape::Facts(on)),
    )
}

/// The row in Settings that leads to the page, with what is chosen there.
pub(crate) fn row_of(app: &App) -> Entry {
    let t = &app.theme();
    let title = mark!("Sound");
    let done = done(app);
    let detail = if done.is_empty() {
        tr!("Tone, rooms, headphones and more").to_owned()
    } else {
        done.join(", ")
    };
    let open = Button::new(t, "set Sound", tr!("Open"), Look::Tonal)
        .build()
        .label(tr!("Open Sound"))
        .on_press(|app: &mut App, tx: &mut Tx| app.open(Page::Sound, tx));
    entry(t, title, Some(&detail), open).with(&FOUND_BY.map(tr))
}

/// The setting under Crossfade that takes its place.
pub(crate) fn by_ear(app: &App) -> Entry {
    toggle(
        app,
        mark!("Blend by ear"),
        Some(tr!(
            "Two songs overlap for as long as the one fades and the other begins"
        )),
        app.now.settings.sound.by_ear,
        |on| Setting::Sound(Shape::ByEar(on)),
    )
}

/// The line of a menu that opens the page.
pub(crate) fn way(words: &str) -> (Item, Act) {
    let item = Item::new("menu sound page", &sung_assets::TUNE, words).apart();
    (item, Act::Open(Page::Sound))
}

/// The line for the singer among those for the words, for whoever wants to sing.
pub(crate) fn singer_line(app: &App, track: &Track) -> (Item, Act) {
    let on = app.now.settings.sound.singer;
    let mut line = Item::new("words singer", &sung_assets::VOLUME, tr!("Quieter singer")).apart();
    let there = track.sounds_here() && !app.now.player.mono;
    if !track.sounds_here() {
        line = line.now(tr!("Not for this song"));
    } else if app.now.player.mono {
        line = line.now(tr!("Not in mono"));
    } else {
        line = line.now(if on { tr!("On") } else { tr!("Off") });
    }
    (line.enabled(there), Act::Send(set(Shape::Singer(!on))))
}

/// The page among the quick actions, by the names of what is on it.
pub(crate) fn actions() -> Vec<(Item, Act)> {
    let one = |name: &str| {
        let shown = tr(name);
        let item = Item::new(format!("act sound {name}"), &sung_assets::TUNE, shown);
        // The longest has no room beside it in the narrowest window, and says enough.
        let item = if shown.chars().count() > 20 {
            item
        } else {
            item.now(tr!("Sound"))
        };
        (item, Act::Open(Page::Sound))
    };
    [
        mark!("Tone"),
        mark!("Room"),
        mark!("Slowed or sped up"),
        mark!("Headphones like speakers"),
        mark!("Quieter singer"),
        mark!("How loud"),
        mark!("Highest volume"),
        mark!("Say what the sound is"),
    ]
    .map(one)
    .to_vec()
}

/// What the sound of the current song is and what is done to it, in one quiet line for the end of
/// the now playing page: "Opus, 128 kbps, 48 kHz, Tone". With its gap it is 20 high, which is
/// less than the page leaves under its buttons, and it is there before the answer is, so that
/// nothing moves then. `None` while nobody asked for it, while nothing plays, and for a song whose
/// sound another program makes.
pub(crate) fn told(app: &App) -> Option<El> {
    let t = &app.theme();
    let track = app.told()?;
    let known = match app.fact(&Question::Details(track.id.clone())) {
        Some(Fact::Details(known)) => details::sound_words(&known.sound),
        _ => Vec::new(),
    };
    let words = summed(&known, &done(app));
    let words = line(words, type_scale::LABEL_MEDIUM, t.on_surface_variant);
    let words = words.key("page sound").w_full().align(Align::Center);
    Some(col().w_full().pt(space::XS).child(words))
}

/// All of it in one line, or the first of what is done and how much more there is: a line that does
/// not fit in the narrowest window would be cut where nobody can read on.
fn summed(known: &[String], done: &[String]) -> String {
    let whole = [known, done].concat().join(", ");
    match done {
        [first, more @ ..] if !more.is_empty() && whole.chars().count() > LINE => {
            let short = tr!("{first} and {count} more", first, count = more.len());
            [known, &[short]].concat().join(", ")
        }
        _ => whole,
    }
}

/// What is done to the sound of the songs that Sung plays itself, in a word each.
pub(crate) fn done(app: &App) -> Vec<String> {
    let settings: &Settings = &app.now.settings;
    let sound = &settings.sound;
    let fitted = sound.fitted(&app.now.player.outlet.key);
    let mut done = Vec::new();
    if fitted.tone != Tone::default() {
        done.push(tr!("Tone").to_owned());
    }
    let edit = settings.edit();
    match edit {
        Some(SongEdit::AsIs) => {}
        Some(edit) => done.push(tr(edit_name(edit)).to_owned()),
        None if settings.speed != 100 => {
            done.push(crate::tuning::speed_words(f32::from(settings.speed)));
        }
        None => {}
    }
    if edit != Some(SongEdit::SlowedWide) && sound.room != Room::None {
        let name = ROOMS.iter().find(|(room, _)| *room == sound.room);
        done.extend(name.map(|(_, name)| tr(name).to_owned()));
    }
    if fitted.crossfeed != Crossfeed::Off {
        done.push(tr!("Like speakers").to_owned());
    }
    if sound.singer && !app.now.player.mono {
        done.push(tr!("Quieter singer").to_owned());
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_done_is_told_whole_or_counted() {
        let words = |all: &[&str]| all.iter().map(ToString::to_string).collect::<Vec<_>>();
        let known = words(&["Opus", "141 kbps", "48 kHz"]);
        let two = summed(&known, &words(&["Tone", "Old radio"]));
        assert_eq!(two, "Opus, 141 kbps, 48 kHz, Tone, Old radio");
        let many = words(&["Tone", "Slowed", "Hall", "Like speakers", "Quieter singer"]);
        assert_eq!(
            summed(&known, &many),
            "Opus, 141 kbps, 48 kHz, Tone and 4 more"
        );
        assert_eq!(summed(&known, &[]), "Opus, 141 kbps, 48 kHz");
        assert_eq!(summed(&[], &[]), "");
        let one = words(&["Something with quite a long name of its own here"]);
        assert!(summed(&known, &one).ends_with("here"));
    }
}
