//! The sliders in Settings for what is not tried while it is chosen: how long one song fades into
//! the next, which is minutes away, and how large the words are, for they would all wrap anew at
//! every step. The engine is told once, when the handle is let go.

use rune::{Drag, Phase, Tx, row};
use sung_model::{Command, Setting, Settings};
use sung_theme::{metrics, space};
use sung_ui::Slider;

use crate::App;
use crate::dial::Dial;
use crate::level::reading;
use crate::settings::{Entry, entry, entry_over};

/// What such a slider sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slid {
    /// For how many seconds one song fades into the next.
    Crossfade,
    /// How large the words are.
    LyricsSize,
}

impl Slid {
    const ALL: [Self; 2] = [Self::Crossfade, Self::LyricsSize];

    /// The name of the setting.
    fn name(self) -> &'static str {
        match self {
            Self::Crossfade => "Crossfade",
            Self::LyricsSize => "Text size",
        }
    }

    /// What the engine says it is.
    fn set(self, settings: &Settings) -> f32 {
        f32::from(match self {
            Self::Crossfade => settings.crossfade,
            Self::LyricsSize => settings.lyrics_size,
        })
    }

    fn setting(self, value: f32) -> Setting {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0 to 32"
        )]
        let value = value.round() as u8;
        match self {
            Self::Crossfade => Setting::Crossfade(value),
            Self::LyricsSize => Setting::LyricsSize(value),
        }
    }
}

/// The dials behind them.
#[derive(Debug)]
pub(crate) struct Sliders {
    crossfade: Dial,
    lyrics: Dial,
}

impl Default for Sliders {
    fn default() -> Self {
        Self {
            crossfade: Dial::new([0.0, 12.0], 1.0, |seconds| {
                if seconds < 0.5 {
                    "Off".to_owned()
                } else {
                    format!("{seconds:.0} s")
                }
            }),
            lyrics: Dial::new([20.0, 32.0], 1.0, |size| {
                format!("{:.0}%", size / crate::lyrics::USUAL * 100.0)
            }),
        }
    }
}

impl Sliders {
    fn dial(&self, slid: Slid) -> &Dial {
        match slid {
            Slid::Crossfade => &self.crossfade,
            Slid::LyricsSize => &self.lyrics,
        }
    }

    fn turn(&mut self, slid: Slid) -> &mut Dial {
        match slid {
            Slid::Crossfade => &mut self.crossfade,
            Slid::LyricsSize => &mut self.lyrics,
        }
    }

    /// Takes what the engine says of all that are not as they were.
    pub(crate) fn settle(&mut self, new: &Settings, old: Option<&Settings>) {
        for slid in Slid::ALL {
            let set = slid.set(new);
            let same = |old: &Settings| slid.set(old).to_bits() == set.to_bits();
            if !old.is_some_and(same) {
                self.turn(slid).settle(set);
            }
        }
    }
}

impl App {
    fn drag_slider(&mut self, slid: Slid, drag: &Drag, width: f32, tx: &mut Tx) {
        let set = slid.set(&self.now.settings);
        let dial = self.sliders.turn(slid);
        let value = dial.drag(drag, width, set);
        if drag.phase == Phase::Up {
            self.choose_slid(slid, value, tx);
        } else {
            dial.ask(value, set);
            tx.instant();
            // The handle and the words move by themselves.
            tx.live_only();
        }
    }

    fn choose_slid(&mut self, slid: Slid, value: f32, tx: &mut Tx) {
        let set = slid.set(&self.now.settings);
        self.sliders.turn(slid).ask(value, set);
        // They go in whole steps.
        if (value - set).abs() > 0.5 {
            self.send(Command::Set(slid.setting(value)));
        }
        tx.instant();
    }
}

/// The row in Settings. `room` is the width of the group it stands in.
pub(crate) fn row_of(app: &App, slid: Slid, room: f32) -> Entry {
    let t = &app.theme();
    let name = slid.name();
    let over = app.layout.get().compact();
    let width = if over {
        room - 2.0 * space::L - metrics::LEVEL_WORDS
    } else {
        metrics::LEVEL
    };
    let dial = app.sliders.dial(slid);
    let said = dial.say(dial.value(slid.set(&app.now.settings)));
    let handle = Slider::new(t, format!("set {name}"), name, width)
        .spoken(said.clone())
        .build(&dial.place)
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            app.drag_slider(slid, drag, width, tx);
        })
        .on_step(move |app: &mut App, steps, tx: &mut Tx| {
            let dial = app.sliders.dial(slid);
            let now = dial.value(slid.set(&app.now.settings));
            app.choose_slid(slid, dial.steps(now, steps), tx);
        })
        .on_step_limit(move |app: &mut App, last, tx: &mut Tx| {
            let to = app.sliders.dial(slid).at(if last { 1.0 } else { 0.0 });
            app.choose_slid(slid, to, tx);
        })
        .on_set_value(move |app: &mut App, share, tx: &mut Tx| {
            #[expect(clippy::cast_possible_truncation, reason = "a share")]
            let to = app.sliders.dial(slid).at(share as f32);
            app.choose_slid(slid, to, tx);
        });
    let control = row().center_y().child(handle).child(reading(t, dial, said));
    if over {
        entry_over(t, name, None, control)
    } else {
        entry(t, name, None, control)
    }
}
