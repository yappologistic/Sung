//! The volume as a number, at the end of its slider. A press on it turns it into a field, for who
//! wants a volume no step of the keys or the wheel comes to.

use rune::{Align, El, Key, KeyEvent, TextEdit, Tx, row, text, text_input};
use sung_language::tr;
use sung_theme::{Theme, metrics, shape, state, type_scale};
use sung_ui::{ring, weighed};

use crate::App;
use crate::search::put;

/// The number, and the field in its place.
const NUMBER: &str = "bar volume number";
const FIELD: &str = "bar volume words";
/// More than anybody types: three digits, a sign and a few by mistake.
const LONGEST: usize = 8;

/// A volume from 0 to 1 as people read it.
pub(crate) fn words(volume: f32) -> String {
    format!("{:.0}%", volume * 100.0)
}

/// What was typed as a volume from 0 to 1. More than all is all.
fn read(typed: &str) -> Option<f32> {
    let digits = typed.trim();
    let digits = digits.strip_suffix('%').unwrap_or(digits).trim_end();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // So many digits that they are no number are more than all as well.
    let percent = digits.parse::<u16>().unwrap_or(u16::MAX).min(100);
    Some(f32::from(percent) / 100.0)
}

/// The number, or the field while it is typed in.
pub(crate) fn number(app: &App, t: &Theme) -> El {
    let style = type_scale::tabular(type_scale::LABEL_LARGE);
    let place = row().size(metrics::TARGET, metrics::TARGET).center_y();
    if let Some(edit) = &app.volume_words {
        let input = text_input(edit, style)
            .key(FIELD)
            .single_line()
            .max_len(LONGEST)
            .w_full()
            .h_full()
            .align_y(Align::Center)
            .align(Align::Center)
            .color(t.on_surface)
            .caret(t.on_surface, t.tertiary_container)
            .label(tr!("Volume in percent"))
            .on_edit_opt(|app: &mut App| app.volume_words.as_mut())
            .on_submit(|app: &mut App, tx: &mut Tx| {
                app.take_volume();
                tx.focus_when_shown(NUMBER, tx.by_keys());
            })
            .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| {
                let leaves = key.key == Key::Escape;
                if leaves {
                    app.volume_words = None;
                    tx.focus_when_shown(NUMBER, tx.by_keys());
                }
                leaves
            })
            // Who presses elsewhere has said what they want too.
            .on_focus_change(|app: &mut App, on, _: &mut Tx| {
                if !on {
                    app.take_volume();
                }
            });
        return place
            .radius(shape::SMALL)
            .focus_within_ring(metrics::RING_OUTER, -metrics::RING_OUTER, t.on_surface)
            .child(input);
    }
    let now = words(app.transport.volume.value());
    let number = place
        .key(NUMBER)
        .radius(shape::SMALL)
        .role("button")
        .label(tr!("Volume {now}, type another", now))
        .focusable(true)
        .hover_fill(t.on_surface.alpha(state::HOVER))
        .press_fill(t.on_surface.alpha(state::PRESS))
        .child(
            text(now)
                .font(weighed(style))
                .color(t.on_surface)
                .align(Align::Center)
                .w_full()
                .a11y_hidden()
                .live_text(&app.transport.loudness),
        )
        .on_press(|app: &mut App, tx: &mut Tx| {
            let mut edit = TextEdit::default();
            let now = app.transport.volume.value() * 100.0;
            put(&mut edit, &format!("{now:.0}"), true);
            app.volume_words = Some(edit);
            tx.focus_when_shown(FIELD, tx.by_keys());
        });
    ring(t, number)
}

impl App {
    /// Sets the volume that was typed, and shows the number again. What is no number changes
    /// nothing.
    fn take_volume(&mut self) {
        let typed = self.volume_words.take();
        if let Some(to) = typed.and_then(|edit| read(&edit.text)) {
            self.turn_to(to);
        }
    }

    /// The field goes with the control it stands in. Returns whether that changes anything.
    pub(crate) fn follow_volume(&mut self) -> bool {
        !self.volume_open && self.volume_words.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_is_typed_with_or_without_its_sign() {
        for (typed, volume) in [
            ("37", Some(0.37)),
            (" 37 % ", Some(0.37)),
            ("0", Some(0.0)),
            ("007", Some(0.07)),
            ("250", Some(1.0)),
            ("99999999", Some(1.0)),
            ("", None),
            ("%", None),
            ("-5", None),
            ("3.5", None),
            ("half", None),
        ] {
            assert_eq!(read(typed), volume, "{typed:?}");
        }
    }

    /// Whatever number is shown, typing it changes nothing.
    #[test]
    fn what_is_shown_is_what_is_typed() {
        for percent in 0..=100_u8 {
            let volume = f32::from(percent) / 100.0;
            assert_eq!(read(&words(volume)), Some(volume));
        }
    }
}
