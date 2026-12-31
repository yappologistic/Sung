//! How much glass there is: the slider in Settings and what it shows.
//!
//! While the slider is held the glass follows it from here, and the engine is told once, when it
//! is let go: a drag is one choice, and `settings.toml` is written once for it.

use rune::{Drag, El, Phase, Tx, el, icon, row};
use rusty_glass::Env;
use sung_assets::{Glyph, NEXT, PAUSE, PREVIOUS};
use sung_language::{mark, tr};
use sung_model::{Art, Command, Setting};
use sung_theme::{Theme, metrics, shape, space, state, type_scale};
use sung_ui::{Slider, weighed};

use crate::App;
use crate::dial::Dial;
use crate::parts::picture;
use crate::player;
use crate::settings::{Entry, entry, entry_over};

/// One press of an arrow key, in percents.
const STEP: i32 = 5;

/// The dial for it, in percents.
pub(crate) fn dial() -> Dial {
    Dial::new([0.0, 100.0], 1.0, |percent| format!("{percent:.0}%"))
}

impl App {
    /// How much glass there is, from 0 to 1.
    pub(crate) fn strength(&self) -> f32 {
        self.level.value(f32::from(self.now.settings.glass)) / 100.0
    }

    fn drag_level(&mut self, drag: &Drag, width: f32, tx: &mut Tx) {
        let percent = self
            .level
            .drag(drag, width, f32::from(self.now.settings.glass));
        if drag.phase == Phase::Up {
            self.choose_level(percent, tx);
        } else {
            self.try_level(percent, tx);
        }
    }

    /// Shows a strength without keeping it.
    fn try_level(&mut self, percent: f32, tx: &mut Tx) {
        self.level.ask(percent, f32::from(self.now.settings.glass));
        self.follow_level(tx);
    }

    fn choose_level(&mut self, percent: f32, tx: &mut Tx) {
        self.try_level(percent, tx);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a percentage"
        )]
        let glass = percent.round() as u8;
        if glass != self.now.settings.glass {
            self.send(Command::Set(Setting::Glass(glass)));
        }
    }

    /// Hands the strength to the glass. The view is built again only if the quiet ink on the
    /// glass has to be another one.
    fn follow_level(&self, tx: &mut Tx) {
        let before = self.glass.env();
        let env = Env {
            strength: self.strength(),
            ..before
        };
        let (glass, _) = player::glass(self);
        self.glass.set_env(env);
        tx.instant();
        if player::quiet_ink(&before, &glass) == player::quiet_ink(&env, &glass) {
            tx.live_only();
        }
    }
}

/// The row in Settings. `room` is the width of the group it stands in.
pub(crate) fn row_of(app: &App, room: f32) -> Entry {
    let t = &app.theme();
    let env = app.glass.env();
    // Then the glass is solid whatever is chosen here. The slider is off, and the row says why.
    let wishes = app.wishes.get();
    let why = if wishes.less_transparency {
        Some(tr!("Solid, as the system asks"))
    } else if env.increased_contrast {
        Some(tr!("Solid while the contrast is high"))
    } else {
        None
    };
    let room = room - 2.0 * space::L;
    let over = room < metrics::LEVEL_BESIDE;
    let slider = if over {
        room - metrics::SAMPLE.0 - space::L - metrics::LEVEL_WORDS
    } else {
        metrics::LEVEL
    };
    let percent = app.level.value(f32::from(app.now.settings.glass));
    let said = app.level.say(percent);
    let handle = Slider::new(t, "set Liquid glass", tr!("Liquid glass"), slider)
        .spoken(said.clone())
        .build(&app.level.place);
    let handle = if why.is_some() {
        handle.disabled(true).opacity(state::DISABLED)
    } else {
        handle
            .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
                app.drag_level(drag, slider, tx);
            })
            .on_step(|app: &mut App, steps, tx: &mut Tx| {
                let now = app.level.value(f32::from(app.now.settings.glass));
                app.choose_level(app.level.steps(now, steps * STEP), tx);
            })
            .on_set_value(|app: &mut App, share, tx: &mut Tx| {
                #[expect(clippy::cast_possible_truncation, reason = "a share")]
                app.choose_level(app.level.at(share as f32), tx);
            })
    };
    let words = reading(t, &app.level, said);
    let control = row()
        .center_y()
        .child(handle)
        .child(words)
        .child(el().w(space::L))
        .child(sample(app));
    if over {
        entry_over(t, mark!("Liquid glass"), why, control)
    } else {
        entry(t, mark!("Liquid glass"), why, control)
    }
}

/// The value beside a slider. It follows the handle by itself.
pub(crate) fn reading(t: &Theme, dial: &Dial, said: String) -> El {
    rune::text(said)
        .font(weighed(type_scale::tabular(type_scale::LABEL_LARGE)))
        .color(t.on_surface_variant)
        .align(rune::Align::End)
        .w(metrics::LEVEL_WORDS)
        .a11y_hidden()
        .live_text(&dial.words)
}

/// A piece of glass over a cover, so that the choice can be seen where nothing else on the page
/// is made of it.
fn sample(app: &App) -> El {
    let (wide, high) = metrics::SAMPLE;
    let (across, tall) = metrics::SAMPLE_GLASS;
    let (glass, t) = player::glass(app);
    let sign = |glyph: &'static Glyph| {
        icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(t.on_surface)
    };
    let mut group = app.glass.group("sample");
    let piece = group
        .piece("sample glass", glass)
        .size(across, tall)
        .pill()
        .child(
            row()
                .gap(space::S)
                .center_y()
                .children([&PREVIOUS, &PAUSE, &NEXT].map(sign)),
        )
        .el();
    el().size(wide, high)
        .radius(shape::SMALL)
        .clip_rounded(shape::SMALL)
        .a11y_hidden()
        .child(
            picture(app, art(app).as_ref(), wide)
                .radius(0.0)
                .build()
                .absolute(0.0, (high - wide) * 0.5),
        )
        .child(
            group
                .el(el()
                    .w_full()
                    .h_full()
                    .child(piece.absolute((wide - across) * 0.5, (high - tall) * 0.5)))
                .absolute(0.0, 0.0)
                .size(wide, high),
        )
}

/// A cover there is: the song's that is on, or one from the library.
fn art(app: &App) -> Option<Art> {
    let library = &app.now.library;
    let playing = app.now.player.track.iter().map(|track| &track.art);
    let liked = library.liked.iter().map(|track| &track.art);
    let lists = library.playlists.iter().map(|list| &list.art);
    playing.chain(liked).chain(lists).flatten().next().cloned()
}
