//! Any colour at all for buttons and bars: a wheel of hues, a strip from dark to light, the six
//! digits of a colour, and the last few that were chosen.
//!
//! Material has no such picker, so it is made of what Material has: the wheel and the strip are its
//! sliders with colours for a track, handle and gaps as they are (T `SliderTokens`), in a dialog.
//! The colours are those of the theme's own colour space, where hues of one tone are equally
//! light, so the wheel has no dark blue beside a glaring yellow. In the middle stands what the
//! choice comes to: the button that plays, as the theme makes it from that colour.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::LazyLock;

use rune::{Color, Drag, El, Phase, TextEdit, Tx, col, el, icon, row};
use sung_assets::{PALETTE, PLAY};
use sung_language::tr;
use sung_model::{Colour, Command, Setting, Staged};
use sung_theme::hct::{Rgb, measure, solve};
use sung_theme::{ACCENTS, Theme, metrics, shape, space};
use sung_ui::{Button, Look, TextField, dialog, scrolls, swatch, value_at};

use crate::App;
use crate::app::Overlay;
use crate::search::put;

/// The wheel: its whole width, and how wide the band of colours in it is.
const WHEEL: f32 = 176.0;
const BAND: f32 = 28.0;
/// The strip is as high as the band is wide.
const STRIP: f32 = BAND;
/// How far the handle stands over the band on either side.
const OVER: f32 = 4.0;
/// What a field takes to show "#DDDDDD" between its edges.
const DIGITS: f32 = 120.0;
/// The button in the middle of the wheel.
const SAMPLE: f32 = 64.0;
/// The tone the wheel is painted in: where all hues can have the most colour together.
const TONE: f64 = 65.0;
/// How strong a colour from the wheel is, as those in the row are.
const CHROMA: f64 = 72.0;
/// The darkest and the lightest colour there is to choose. Beyond them all are black or white.
const TONES: [f64; 2] = [15.0, 95.0];
/// A key press goes this far round the wheel, in degrees, or along the strip, in tones.
const STEPS: [f64; 2] = [6.0, 2.0];
/// The wheel's colours, one after the other. A gradient can have sixteen, and begins and ends with
/// the same.
static HUES: LazyLock<Vec<(f32, Color)>> = LazyLock::new(|| {
    (0..=15)
        .map(|at| {
            let share = f64::from(at) / 15.0;
            #[expect(clippy::cast_possible_truncation, reason = "0 to 1")]
            let place = share as f32;
            (place, painted(solve(share * 360.0, CHROMA, TONE)))
        })
        .collect()
});

/// The colour being chosen.
#[derive(Debug)]
pub(crate) struct Picking {
    hue: f64,
    chroma: f64,
    tone: f64,
    /// What is chosen, exactly as it was typed if it was.
    rgb: u32,
    hex: TextEdit,
    /// The text that was looked at last.
    read: String,
    /// Whether anything was chosen since it opened.
    chose: bool,
}

/// What the wheel and the strip set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Hue,
    Tone,
}

fn painted(rgb: Rgb) -> Color {
    Color::srgb(whole(rgb))
}

/// As `0xRRGGBB`.
fn whole(Rgb { r, g, b }: Rgb) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 to 255"
    )]
    let byte = |part: f64| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    u32::from_be_bytes([0, byte(r), byte(g), byte(b)])
}

/// A colour as people write it: six digits, with the sign before them or without. Three are not
/// taken for one, or the window would flash while six are typed.
fn typed(text: &str) -> Option<u32> {
    let digits = text.trim().trim_start_matches('#');
    let whole = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    whole
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
}

/// Whether nothing that is typed after this makes it a colour.
fn is_wrong(text: &str) -> bool {
    let digits = text.trim().trim_start_matches('#');
    digits.len() > 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit())
}

/// What people call this hue: the nearest of the colours in the row.
fn name(hue: f64) -> &'static str {
    let far = |rgb: u32| {
        let apart = (measure(Rgb::from_u32(rgb)).hue - hue).rem_euclid(360.0);
        apart.min(360.0 - apart)
    };
    let nearest = ACCENTS
        .iter()
        .min_by(|(_, one), (_, other)| far(*one).total_cmp(&far(*other)));
    nearest.map_or("", |(name, _)| tr(name))
}

impl Picking {
    fn new(rgb: u32) -> Self {
        let mut picking = Self {
            hue: 0.0,
            chroma: CHROMA,
            tone: 40.0,
            rgb,
            hex: TextEdit::default(),
            read: String::new(),
            chose: false,
        };
        picking.take(rgb);
        picking.write();
        picking
    }

    /// Has this colour from now on, and the handles go to it.
    fn take(&mut self, rgb: u32) {
        let of = measure(Rgb::from_u32(rgb));
        self.rgb = rgb;
        // A grey has no hue, and the handle stays where it was.
        if of.chroma > 4.0 {
            self.hue = of.hue;
        }
        (self.chroma, self.tone) = (of.chroma, of.tone.clamp(TONES[0], TONES[1]));
    }

    /// The digits of what is chosen, in the field.
    fn write(&mut self) {
        let text = format!("#{:06X}", self.rgb);
        put(&mut self.hex, &text, false);
        self.read = text;
    }

    /// Moves a handle to a share of its way, from 0 to 1.
    fn turn(&mut self, part: Part, share: f64) {
        match part {
            Part::Hue => {
                self.hue = share.rem_euclid(1.0) * 360.0;
                self.chroma = CHROMA;
            }
            Part::Tone => {
                self.tone = TONES[0] + (TONES[1] - TONES[0]) * share.clamp(0.0, 1.0);
            }
        }
        self.rgb = whole(solve(self.hue, self.chroma, self.tone));
        self.write();
    }

    fn share(&self, part: Part) -> f64 {
        match part {
            Part::Hue => self.hue / 360.0,
            Part::Tone => (self.tone - TONES[0]) / (TONES[1] - TONES[0]),
        }
    }
}

/// How far round a point is on the wheel, from 0 at the top to 1 there again.
fn round(x: f32, y: f32) -> f64 {
    let turn = (x - WHEEL * 0.5).atan2(WHEEL * 0.5 - y) / TAU;
    f64::from(turn.rem_euclid(1.0))
}

impl App {
    /// Opens the picker at the colour that is in use.
    pub(crate) fn pick_colour(&mut self) {
        let now = match self.now.settings.colour {
            Colour::Own(rgb) => rgb,
            Colour::Desktop => self.desktop_colour().unwrap_or(ACCENTS[5].1),
            Colour::Plain | Colour::Cover | Colour::File => ACCENTS[5].1,
        };
        self.overlay = Some(Overlay::Colour(Box::new(Picking::new(now))));
    }

    fn picking(&mut self) -> Option<&mut Picking> {
        match &mut self.overlay {
            Some(Overlay::Colour(picking)) => Some(picking),
            _ => None,
        }
    }

    /// The window takes the colour that was chosen.
    fn use_picked(&mut self) {
        if let Some(picking) = self.picking() {
            picking.chose = true;
            let rgb = picking.rgb;
            self.send(Command::Set(Setting::Colour(Colour::Own(rgb))));
        }
    }

    fn drag_colour(&mut self, part: Part, share: f64, drag: &Drag, tx: &mut Tx) {
        if let Some(picking) = self.picking() {
            picking.turn(part, share);
        }
        tx.instant();
        // The whole window has the colour once the handle is let go.
        if drag.phase == Phase::Up {
            self.use_picked();
        }
    }

    fn step_colour(&mut self, part: Part, steps: f64) {
        if let Some(picking) = self.picking() {
            let by = match part {
                Part::Hue => STEPS[0] / 360.0,
                Part::Tone => STEPS[1] / (TONES[1] - TONES[0]),
            };
            let share = picking.share(part) + by * steps;
            picking.turn(part, share);
            self.use_picked();
        }
    }

    /// Follows what is typed. Returns whether anything was.
    pub(crate) fn follow_picking(&mut self) -> bool {
        let Some(picking) = self.picking() else {
            return false;
        };
        if picking.hex.text == picking.read {
            return false;
        }
        picking.read.clone_from(&picking.hex.text);
        if let Some(rgb) = typed(&picking.read)
            && rgb != picking.rgb
        {
            picking.take(rgb);
            self.use_picked();
        }
        true
    }

    /// Closes it, and what was chosen is remembered.
    pub(crate) fn close_picker(&mut self) {
        if let Some(picking) = self.picking() {
            let (chose, rgb) = (picking.chose, picking.rgb);
            self.overlay = None;
            if chose {
                self.send(Command::Set(Setting::Stage(Staged::Recent(rgb))));
            }
        }
    }
}

/// The button among the swatches that opens it: the wheel, small.
pub(crate) fn button(t: &Theme) -> El {
    let round = shape::full(metrics::BUTTON);
    let hole = metrics::GLYPH;
    let sign = el()
        .size(metrics::BUTTON, metrics::BUTTON)
        .radius(round)
        .conic_gradient([0.5, 0.5], 0.0, &*HUES)
        .center()
        .child(
            el().size(hole, hole)
                .radius(shape::full(hole))
                .fill(t.surface_container_high)
                .center()
                .child(
                    icon(PALETTE.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL)
                        .color(t.on_surface),
                ),
        );
    let quiet = (t.surface_container_highest, t.on_surface);
    swatch(t, "colour any", tr!("Any colour"), quiet, Some(sign), false)
        .role("button")
        .on_press(|app: &mut App| app.pick_colour())
}

/// The handle of a slider with the gap around it, standing across a band.
fn handle(ground: Color, ink: Color) -> El {
    let (wide, high) = (metrics::HANDLE.0, BAND + 2.0 * OVER);
    let gap = metrics::HANDLE_GAP;
    el().size(wide + 2.0 * gap, high)
        .fill(ground)
        .center()
        .child(
            el().size(wide, high)
                .radius(wide * 0.5)
                .fill(ink)
                // Half as wide while it is held (S `Slider.kt`, `Thumb`).
                .group_press_scale_xy(0.5, 1.0),
        )
}

fn wheel(t: &Theme, picking: &Picking) -> El {
    let ground = t.surface_container_high;
    let hole = WHEEL - 2.0 * (OVER + BAND);
    let band = el()
        .absolute(OVER, OVER)
        .size(WHEEL - 2.0 * OVER, WHEEL - 2.0 * OVER)
        .radius(WHEEL * 0.5)
        .conic_gradient([0.5, 0.5], 0.0, &*HUES);
    let theme = Theme::neutral(t.dark, t.high_contrast).with_accent(Rgb::from_u32(picking.rgb));
    let sample = el()
        .size(SAMPLE, SAMPLE)
        .radius(shape::LARGE)
        .fill(theme.primary)
        .center()
        .child(icon(PLAY.at(metrics::GLYPH_LARGE), metrics::GLYPH_LARGE).color(theme.on_primary));
    #[expect(clippy::cast_possible_truncation, reason = "once round")]
    let turn = picking.share(Part::Hue) as f32 * TAU;
    let hand = el()
        .absolute(0.0, 0.0)
        .size(WHEEL, WHEEL)
        .rotate(turn)
        .rotate_motion(rune::Anim::INSTANT)
        .child(handle(ground, t.on_surface).absolute(
            WHEEL * 0.5 - metrics::HANDLE.0 * 0.5 - metrics::HANDLE_GAP,
            0.0,
        ));
    let wheel = el()
        .size(WHEEL, WHEEL)
        .shrink_by(0.0)
        .key("hue")
        .role("slider")
        .label(tr!("Hue"))
        .a11y_value(tr!(
            "{colour}, {degrees} degrees",
            colour = name(picking.hue),
            degrees = format!("{:.0}", picking.hue)
        ))
        .range_value(picking.hue, 0.0, 360.0)
        .range_step(STEPS[0])
        .focusable(true)
        .radius(WHEEL * 0.5)
        .press_group()
        .child(band)
        .child(
            el().absolute(OVER + BAND, OVER + BAND)
                .size(hole, hole)
                .radius(hole * 0.5)
                .fill(ground),
        )
        .child(hand)
        .child(
            col()
                .absolute(0.0, 0.0)
                .size(WHEEL, WHEEL)
                .center()
                .a11y_hidden()
                .child(sample),
        );
    sung_ui::ring(t, wheel)
        .on_drag(|app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            app.drag_colour(Part::Hue, round(drag.x, drag.y), drag, tx);
        })
        .on_step(|app: &mut App, steps, _: &mut Tx| app.step_colour(Part::Hue, f64::from(steps)))
        .on_set_value(|app: &mut App, degrees, _: &mut Tx| {
            if let Some(picking) = app.picking() {
                picking.turn(Part::Hue, degrees / 360.0);
            }
            app.use_picked();
        })
}

fn strip(t: &Theme, picking: &Picking, width: f32) -> El {
    let stops: Vec<_> = (0..=7_u8)
        .map(|at| {
            let share = f32::from(at) / 7.0;
            let tone = TONES[0] + (TONES[1] - TONES[0]) * f64::from(share);
            (share, painted(solve(picking.hue, picking.chroma, tone)))
        })
        .collect();
    let high = STRIP + 2.0 * OVER;
    let top = (metrics::TARGET - STRIP) * 0.5;
    #[expect(clippy::cast_possible_truncation, reason = "0 to 1")]
    let left = picking.share(Part::Tone) as f32 * (width - metrics::HANDLE.0);
    let strip = el()
        .size(width, metrics::TARGET)
        .key("tone")
        .role("slider")
        .label(tr!("Brightness"))
        .a11y_value(tr!(
            "{percent} percent",
            percent = format!("{:.0}", picking.tone)
        ))
        .range_value(picking.tone, TONES[0], TONES[1])
        .range_step(STEPS[1])
        .focusable(true)
        .radius(shape::SMALL)
        .press_group()
        .child(
            el().absolute(0.0, top)
                .size(width, STRIP)
                .radius(shape::SMALL)
                .linear_gradient(FRAC_PI_2, stops),
        )
        .child(
            el().absolute(0.0, 0.0)
                .size(width, metrics::TARGET)
                .clip_x()
                .child(
                    handle(t.surface_container_high, t.on_surface)
                        .absolute(left - metrics::HANDLE_GAP, (metrics::TARGET - high) * 0.5),
                ),
        );
    sung_ui::ring(t, strip)
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            let share = f64::from(value_at(drag, width));
            app.drag_colour(Part::Tone, share, drag, tx);
        })
        .on_step(|app: &mut App, steps, _: &mut Tx| app.step_colour(Part::Tone, f64::from(steps)))
        .on_set_value(|app: &mut App, tone, _: &mut Tx| {
            if let Some(picking) = app.picking() {
                picking.turn(Part::Tone, (tone - TONES[0]) / (TONES[1] - TONES[0]));
            }
            app.use_picked();
        })
}

/// The dialog.
pub(crate) fn dialog_of(app: &App, picking: &Picking) -> El {
    let t = &app.theme();
    let width = crate::tuning::room(app);
    let field = TextField::new(t, "hex", tr!("Six digits"), &picking.hex).wired(|input| {
        input
            .on_edit_opt(|app: &mut App| app.picking().map(|picking| &mut picking.hex))
            .on_submit(|app: &mut App, _: &mut Tx| app.close_picker())
    });
    let field = if is_wrong(&picking.hex.text) {
        field.wrong(tr!("0 to 9 and A to F"))
    } else {
        field
    };
    let plain = Theme::neutral(t.dark, t.high_contrast);
    let last = app.now.settings.stage.recent_colours.iter().map(|rgb| {
        let rgb = *rgb;
        let ink = plain.with_accent(Rgb::from_u32(rgb));
        let name = format!("#{rgb:06X}");
        let key = format!("last {rgb:06x}");
        swatch(
            t,
            &key,
            &name,
            (ink.primary, ink.on_primary),
            None,
            rgb == picking.rgb,
        )
        .on_press(move |app: &mut App| {
            if let Some(picking) = app.picking() {
                picking.take(rgb);
                picking.write();
            }
            app.use_picked();
        })
    });
    // The discs stand on the margin, not their targets.
    let last = row()
        .key("last colours")
        .flex_wrap()
        .mx((metrics::BUTTON - metrics::TARGET) * 0.5)
        .role("radiogroup")
        .label(tr!("Last chosen"))
        .focus_group()
        .children(last);
    let digits = col()
        .min_w(0.0)
        .gap(space::M)
        .child(field.build())
        .child(last);
    // Where there is no room beside the wheel for all of the digits they stand under it.
    let stacked = width < WHEEL + space::L + DIGITS;
    let choice = if stacked {
        col()
            .w_full()
            .items_center()
            .gap(space::L)
            .child(wheel(t, picking))
            .child(digits.w_full())
    } else {
        row()
            .w_full()
            .gap(space::L)
            .center_y()
            .child(wheel(t, picking))
            .child(digits.grow(1.0))
    };
    let body = col()
        .w_full()
        .gap(space::L)
        .child(choice)
        .child(strip(t, picking, width));
    // One over the other they are higher than a low window.
    let body = if stacked {
        let room = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
        scrolls(body.max_h(room))
    } else {
        body
    };
    let done = Button::new(t, "done", tr!("Done"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.close_picker());
    dialog(t, "dialog", tr!("Any colour"), body, vec![done])
        .modal(true, |app: &mut App| app.close_picker())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_as_people_write_it() {
        for (text, wanted) in [
            ("#7A2F3B", Some(0x7a_2f3b)),
            (" 7a2f3b ", Some(0x7a_2f3b)),
            ("#abc", None),
            ("", None),
            ("#7A2F3", None),
            ("+A2F3B", None),
            ("red", None),
            ("#7A2F3B0", None),
        ] {
            assert_eq!(typed(text), wanted, "{text}");
        }
        assert!(!is_wrong("#7A2") && !is_wrong(""));
        assert!(is_wrong("#7G") && is_wrong("#1234567"));
    }

    /// What was typed is what is used, not the nearest the wheel can say.
    #[test]
    fn the_digits_are_kept_and_the_handles_go_to_them() {
        for rgb in [0x7a_2f3b, 0x00_0000, 0xff_ffff, 0x80_8080, 0x12_ab34] {
            let picking = Picking::new(rgb);
            assert_eq!(picking.rgb, rgb);
            assert_eq!(picking.hex.text, format!("#{rgb:06X}"));
            for part in [Part::Hue, Part::Tone] {
                assert!((0.0..=1.0).contains(&picking.share(part)), "{rgb:06x}");
            }
        }
    }

    /// Whatever the two handles say is a colour with that hue and that tone.
    #[test]
    fn the_wheel_and_the_strip_give_the_colour_they_show() {
        let mut picking = Picking::new(ACCENTS[0].1);
        for hue in 0..24_u8 {
            for tone in 1..8_u8 {
                picking.turn(Part::Hue, f64::from(hue) / 24.0);
                picking.turn(Part::Tone, f64::from(tone) / 8.0);
                let got = measure(Rgb::from_u32(picking.rgb));
                let apart = (got.hue - picking.hue).rem_euclid(360.0);
                assert!(
                    apart.min(360.0 - apart) < 4.0,
                    "{got:?} for {}",
                    picking.hue
                );
                assert!((got.tone - picking.tone).abs() < 1.0, "{got:?}");
            }
        }
    }

    #[test]
    fn the_wheel_begins_at_the_top_and_goes_with_the_clock() {
        let half = WHEEL * 0.5;
        for (x, y, share) in [
            (half, 0.0, 0.0),
            (WHEEL, half, 0.25),
            (half, WHEEL, 0.5),
            (0.0, half, 0.75),
        ] {
            assert!((round(x, y) - share).abs() < 1e-3, "{x} {y}");
        }
    }

    #[test]
    fn a_hue_has_the_name_people_give_it() {
        for (word, rgb) in ACCENTS {
            assert_eq!(name(measure(Rgb::from_u32(rgb)).hue), word);
        }
    }
}
