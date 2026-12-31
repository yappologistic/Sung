//! How the music plays: its speed, how loud one song is, and when it stops by itself.

use std::sync::Arc;
use std::time::Instant;

use rune::{Drag, El, HasPopup, Tx, col, text};
use sung_language::{decimal, mark, tr};
use sung_model::{Command, Repeat, Setting, Sleep, SleepAfter, Status, Track};
use sung_theme::{metrics, shape, space, type_scale};
use sung_ui::{Button, Item, Look, Slider, dialog, paragraph, segmented, switch, weighed};

use crate::App;
use crate::app::Overlay;
use crate::dial::Dial;
use crate::overlays::Act;
use crate::settings::{Entry, choice, entry, toggle};
use crate::verses;
use crate::words;

/// The speeds one press away, in percent.
const SPEEDS: [u16; 3] = [75, 100, 150];
/// The steps the volume can go in, in percent.
const VOLUME_STEPS: [u8; 4] = [1, 2, 5, 10];
/// The minutes the sleep timer offers.
const MINUTES: [u16; 4] = [15, 30, 60, 90];

/// The farthest words can be moved, in seconds: [`sung_model::Lyrics::SHIFT`].
const FARTHEST: f32 = 10.0;

/// What a dialog with one slider sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tune {
    /// How fast everything plays.
    Speed,
    /// How much louder this song plays than it is.
    Trim(Arc<Track>),
    /// How much later the words of this song come than their source says.
    Shift(Arc<Track>),
}

/// The dials behind them.
#[derive(Debug)]
pub(crate) struct Tuning {
    speed: Dial,
    trim: Dial,
    shift: Dial,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            speed: Dial::new([50.0, 200.0], 5.0, speed_words),
            trim: Dial::new([-12.0, 12.0], 0.5, trim_words),
            shift: Dial::new([-FARTHEST, FARTHEST], 0.1, shift_words),
        }
    }
}

/// A speed in percent as people say it: 1.25×.
pub(crate) fn speed_words(percent: f32) -> String {
    let words = format!("{:.2}", percent / 100.0);
    let words = words.trim_end_matches('0').trim_end_matches('.');
    // As many digits as are left of it.
    let digits = words.split_once('.').map_or(0, |(_, part)| part.len());
    format!("{}×", decimal(f64::from(percent / 100.0), digits))
}

/// How much louder or quieter, with a real minus.
pub(crate) fn trim_words(decibels: f32) -> String {
    if decibels.abs() < 0.05 {
        return "0 dB".to_owned();
    }
    let sign = if decibels < 0.0 { '−' } else { '+' };
    format!("{sign}{} dB", words::tenths(decibels.abs()))
}

/// By how much words were moved, in seconds, and which way.
pub(crate) fn shift_words(seconds: f32) -> String {
    if seconds.abs() < 0.05 {
        return "0 s".to_owned();
    }
    let far = words::tenths(seconds.abs());
    if seconds < 0.0 {
        tr!("{seconds} s earlier", seconds = far)
    } else {
        tr!("{seconds} s later", seconds = far)
    }
}

/// When the music stops, in the few words a menu has room for.
fn sleep_words(sleep: Sleep, now: Instant) -> Option<String> {
    Some(match sleep {
        Sleep::Off => return None,
        Sleep::At(at) => {
            let left = at.saturating_duration_since(now).as_secs().div_ceil(60);
            tr!("{minutes} min", minutes = left)
        }
        Sleep::Song => tr!("End of song").to_owned(),
        Sleep::Queue => tr!("End of queue").to_owned(),
    })
}

/// What the menu of the playing song says of how it plays: a glyph is only given where one is
/// known for it.
pub(crate) struct Lines {
    pub speed: Item,
    pub trim: Item,
    pub sleep: Item,
}

/// The lines for them.
pub(crate) fn lines(app: &App, track: &Track) -> Lines {
    let settings = &app.now.settings;
    let player = &app.now.player;
    // Cider makes its own sound, and there is no reaching into it.
    let ours = track.sounds_here();
    let mut speed = Item::new("menu speed", &sung_assets::SPEED, tr!("Speed")).enabled(ours);
    if ours {
        speed = speed.now(speed_words(f32::from(settings.speed)));
    }
    let mut trim = Item::new("menu trim", &sung_assets::VOLUME, tr!("Song volume")).enabled(ours);
    if ours && player.trim != 0.0 {
        trim = trim.now(trim_words(player.trim));
    }
    let mut sleep = Item::new("menu sleep", &sung_assets::MOON, tr!("Sleep timer"));
    if let Some(words) = sleep_words(player.sleep, Instant::now()) {
        sleep = sleep.now(words);
    }
    Lines { speed, trim, sleep }
}

/// What the sleep timer can be set to.
pub(crate) fn sleep_lines(app: &App) -> Vec<(Item, Command)> {
    let player = &app.now.player;
    let line = |key: &str, label: String, on: bool, after: SleepAfter| {
        let mut item = Item::new(format!("sleep {key}"), &sung_assets::CHECK, label);
        if !on {
            item.glyph = None;
        }
        item.checked = on;
        (item, Command::Sleep(after))
    };
    let runs = matches!(player.sleep, Sleep::At(_));
    let (mut off, never) = if runs {
        line("off", tr!("Turn off").to_owned(), false, SleepAfter::Off)
    } else {
        let off = player.sleep == Sleep::Off;
        line("off", tr!("Off").to_owned(), off, SleepAfter::Off)
    };
    if runs && let Some(words) = sleep_words(player.sleep, Instant::now()) {
        off = off.now(words);
    }
    let mut lines = vec![(off, never)];
    lines.extend(MINUTES.map(|minutes| {
        let label = tr!("{minutes} minutes", minutes);
        let after = SleepAfter::Minutes(minutes);
        line(&minutes.to_string(), label, false, after)
    }));
    let song = player.sleep == Sleep::Song;
    let (item, act) = line(
        "song",
        tr!("End of song").to_owned(),
        song,
        SleepAfter::Song,
    );
    let there = player.track.is_some() && player.status != Status::Idle;
    lines.push((item.apart().enabled(there), act));
    let queue = player.sleep == Sleep::Queue;
    let (item, act) = line(
        "queue",
        tr!("End of queue").to_owned(),
        queue,
        SleepAfter::Queue,
    );
    // A queue that repeats has no end.
    let ends = there && player.repeat == Repeat::Off;
    lines.push((item.enabled(ends), act));
    lines
}

/// The line for any other time.
pub(crate) fn other_time() -> (Item, Act) {
    let item = Item::bare("sleep other", tr!("Another time")).leads();
    (item, Act::Rest)
}

/// The dialog with the slider.
pub(crate) fn dial(app: &App, tune: &Tune) -> El {
    let t = &app.theme();
    let set = app.tuned(tune);
    let (title, dial) = match tune {
        Tune::Speed => (tr!("Speed"), &app.tuning.speed),
        Tune::Trim(_) => (tr!("Song volume"), &app.tuning.trim),
        Tune::Shift(_) => (tr!("Timing"), &app.tuning.shift),
    };
    let value = dial.value(set);
    let said = dial.say(value);
    let width = room(app);
    let slider = Slider::new(t, "tune", title, width).spoken(said.clone());
    let slider = match tune {
        Tune::Speed => slider,
        Tune::Trim(_) | Tune::Shift(_) => slider.centred(),
    };
    let (dragged, stepped, limited, given) =
        (tune.clone(), tune.clone(), tune.clone(), tune.clone());
    let slider = slider
        .build(&dial.place)
        .autofocus()
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            let set = app.tuned(&dragged);
            let value = app.dial(&dragged).drag(drag, width, set);
            app.tune(&dragged, value, tx);
        })
        .on_step(move |app: &mut App, steps, tx: &mut Tx| {
            let set = app.tuned(&stepped);
            let dial = app.dial(&stepped);
            let value = dial.steps(dial.value(set), steps);
            app.tune(&stepped, value, tx);
        })
        .on_step_limit(move |app: &mut App, last, tx: &mut Tx| {
            let value = app.dial(&limited).at(if last { 1.0 } else { 0.0 });
            app.tune(&limited, value, tx);
        })
        .on_set_value(move |app: &mut App, share, tx: &mut Tx| {
            #[expect(clippy::cast_possible_truncation, reason = "a share")]
            let value = app.dial(&given).at(share as f32);
            app.tune(&given, value, tx);
        });
    let reading = text(said)
        .font(weighed(type_scale::tabular(type_scale::HEADLINE_MEDIUM)))
        .color(t.on_surface)
        .align(rune::Align::Center)
        .w_full()
        .a11y_hidden()
        .live_text(&dial.words);
    let body = col().w_full().gap(space::S);
    let body = match tune {
        Tune::Speed => {
            let chosen = SPEEDS
                .iter()
                .position(|speed| (f32::from(*speed) - value).abs() < 0.5);
            let names = SPEEDS.map(|speed| speed_words(f32::from(speed)));
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let quick = segmented(
                t,
                "speeds",
                tr!("Speeds"),
                &names,
                chosen.unwrap_or(usize::MAX),
                |el, i| {
                    let speed = SPEEDS.get(i).copied().unwrap_or(100);
                    el.on_press(move |app: &mut App, tx: &mut Tx| {
                        app.tune(&Tune::Speed, f32::from(speed), tx);
                    })
                },
            );
            let keep = app.now.settings.keep_pitch;
            body.child(reading)
                .child(slider)
                .child(quick.mt(space::S))
                .child(crate::sounds::edits(app))
                .child(
                    in_dialog(
                        app,
                        switch(t, "keep pitch", tr!("Keep the pitch"), None, keep),
                    )
                    .on_press(move |app: &mut App| {
                        app.send(Command::Set(Setting::KeepPitch(!keep)));
                    }),
                )
        }
        Tune::Trim(track) | Tune::Shift(track) => body
            .child(paragraph(
                &track.title,
                type_scale::BODY_MEDIUM,
                t.on_surface_variant,
            ))
            .child(reading)
            .child(slider),
    };
    let mut buttons = Vec::new();
    if let Tune::Trim(_) | Tune::Shift(_) = tune {
        let there = value.abs() > 0.05;
        let tune = tune.clone();
        let reset = Button::new(t, "reset", tr!("Reset"), Look::Text)
            .enabled(there)
            .build();
        buttons.push(if there {
            reset.on_press(move |app: &mut App, tx: &mut Tx| app.tune(&tune, 0.0, tx))
        } else {
            reset
        });
    }
    buttons.push(
        Button::new(t, "done", tr!("Done"), Look::Text)
            .build()
            .on_press(|app: &mut App| app.overlay = None),
    );
    dialog(t, "dialog", title, body, buttons).modal(true, |app: &mut App| app.overlay = None)
}

/// How wide what stands in a dialog is.
pub(crate) fn room(app: &App) -> f32 {
    let window = app.layout.get().width - 2.0 * space::L;
    window.min(metrics::DIALOG) - 2.0 * space::XL
}

/// A switch in a dialog. Its words line up with the others there, and what shows the pointer is
/// around them.
pub(crate) fn in_dialog(app: &App, switch: El) -> El {
    switch
        .w(room(app) + 2.0 * space::L)
        .mx(-space::L)
        .radius(shape::LARGE)
}

/// The rows in Settings.
pub(crate) fn rows(app: &App) -> Vec<Entry> {
    let t = &app.theme();
    let now = &app.now.settings;
    let speed = Button::new(
        t,
        "set Speed",
        speed_words(f32::from(now.speed)),
        Look::Tonal,
    )
    .build()
    .label(tr!(
        "Speed, {speed}",
        speed = speed_words(f32::from(now.speed))
    ))
    .has_popup(HasPopup::Dialog)
    .on_press(|app: &mut App| app.overlay = Some(Overlay::Tune(Tune::Speed)));
    let step = VOLUME_STEPS
        .iter()
        .position(|step| *step == now.volume_step);
    let names = VOLUME_STEPS.map(|step| format!("{step}%"));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    vec![
        entry(t, mark!("Speed"), None, speed),
        choice(
            app,
            mark!("Volume step"),
            &names,
            step.unwrap_or(usize::MAX),
            |i| Setting::VolumeStep(VOLUME_STEPS.get(i).copied().unwrap_or(5)),
        ),
        toggle(
            app,
            mark!("Fade out before sleep"),
            Some(tr!("The last 30 seconds of the sleep timer")),
            now.sleep_fade,
            Setting::SleepFade,
        ),
        toggle(
            app,
            mark!("Pause when the output disconnects"),
            Some(tr!("When headphones are pulled out, for example")),
            now.pause_on_disconnect,
            Setting::PauseOnDisconnect,
        ),
    ]
}

impl App {
    fn dial(&mut self, tune: &Tune) -> &mut Dial {
        match tune {
            Tune::Speed => &mut self.tuning.speed,
            Tune::Trim(_) => &mut self.tuning.trim,
            Tune::Shift(_) => &mut self.tuning.shift,
        }
    }

    /// What the engine says it is.
    fn tuned(&self, tune: &Tune) -> f32 {
        match tune {
            Tune::Speed => f32::from(self.now.settings.speed),
            Tune::Trim(_) => self.now.player.trim,
            Tune::Shift(_) => verses::words(self).map_or(0.0, |words| verses::seconds(words.shift)),
        }
    }

    /// Sets it, for as long as the slider moves, so that it is heard while it is chosen.
    fn tune(&mut self, tune: &Tune, value: f32, tx: &mut Tx) {
        let set = self.tuned(tune);
        if self.dial(tune).ask(value, set) {
            self.send(match tune {
                Tune::Speed => {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "50 to 200"
                    )]
                    let percent = value.round() as u16;
                    Command::Set(Setting::Speed(percent))
                }
                Tune::Trim(track) => Command::Trim(track.id.clone(), value),
                Tune::Shift(track) => {
                    #[expect(clippy::cast_possible_truncation, reason = "at most ten thousand")]
                    let shift = (value * 1000.0).round() as i32;
                    Command::ShiftLyrics(track.id.clone(), shift)
                }
            });
        }
        tx.instant();
    }

    /// Takes what the engine says of them. `other` is whether another song is on.
    pub(crate) fn settle_tuning(&mut self, other: bool) {
        // It was about the song that was on.
        let about = matches!(
            self.overlay,
            Some(
                Overlay::Tune(Tune::Trim(_) | Tune::Shift(_))
                    | Overlay::Part { .. }
                    | Overlay::Verses { .. }
                    | Overlay::FindLine(_)
            )
        ) || matches!(&self.overlay, Some(Overlay::Finds(asks)) if asks.is_of_song());
        if other && about {
            self.overlay = None;
        }
        let (speed, trim) = (self.now.settings.speed, self.now.player.trim);
        let shift = verses::words(self).map_or(0.0, |words| verses::seconds(words.shift));
        self.tuning.speed.settle(f32::from(speed));
        if other {
            self.tuning.trim.drop(trim);
            self.tuning.shift.drop(shift);
        } else {
            self.tuning.trim.settle(trim);
            self.tuning.shift.settle(shift);
        }
    }

    /// Opens the times for the sleep timer where the menu was that led there.
    pub(crate) fn sleep_menu(&mut self, from: Option<Overlay>) {
        self.overlay = Some(Overlay::Sleep(crate::menus::instead_of(from)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_is_said_without_empty_places() {
        for (percent, words) in [
            (100.0, "1×"),
            (75.0, "0.75×"),
            (150.0, "1.5×"),
            (50.0, "0.5×"),
        ] {
            assert_eq!(speed_words(percent), words);
        }
    }

    #[test]
    fn words_are_moved_no_farther_than_the_engine_moves_them() {
        assert_eq!(verses::seconds(sung_model::Lyrics::SHIFT), FARTHEST);
        for (shift, words) in [
            (0, "0 s"),
            (1_500, "1.5 s later"),
            (-300, "0.3 s earlier"),
            (10_000, "10 s later"),
        ] {
            assert_eq!(shift_words(verses::seconds(shift)), words);
        }
    }

    #[test]
    fn louder_and_quieter_have_their_signs() {
        for (value, words) in [
            (0.0, "0 dB"),
            (3.0, "+3 dB"),
            (-4.5, "−4.5 dB"),
            (-12.0, "−12 dB"),
        ] {
            assert_eq!(trim_words(value), words);
        }
    }
}
