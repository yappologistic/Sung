//! When the music is to stop, for whoever wants another time than those in the menu.

use rune::{El, TextEdit, Tx};
use sung_language::{tr, trn};
use sung_model::{Command, SleepAfter};
use sung_ui::{Button, Look, TextField, dialog};

use crate::App;
use crate::app::Overlay;

/// A day, in minutes.
const DAY: u16 = 24 * 60;

/// What "45", "23:30" or "11:30 pm" means: so many minutes, or a time of day.
fn time(typed: &str) -> Option<SleepAfter> {
    let typed = typed.trim().to_lowercase();
    let half = typed
        .strip_suffix("am")
        .map(|rest| (rest, 0))
        .or_else(|| typed.strip_suffix("pm").map(|rest| (rest, 12)));
    let (clock, half) = half.map_or((&*typed, None), |(rest, half)| (rest.trim(), Some(half)));
    let number = |digits: &str, most: u16| {
        let is_number =
            (1..=4).contains(&digits.len()) && digits.bytes().all(|digit| digit.is_ascii_digit());
        let number = digits.parse().ok().filter(|_| is_number);
        number.filter(|number| *number <= most)
    };
    let (hour, minute) = match clock.split_once(':') {
        Some((hour, minute)) if minute.len() == 2 => (number(hour, 23)?, number(minute, 59)?),
        Some(_) => return None,
        None if half.is_some() => (number(clock, 12)?, 0),
        None => {
            let minutes = number(clock, DAY)?;
            return (minutes > 0).then_some(SleepAfter::Minutes(minutes));
        }
    };
    let hour = match half {
        None => hour,
        // Twelve is the first hour of either half.
        Some(half) if (1..=12).contains(&hour) => hour % 12 + half,
        Some(_) => return None,
    };
    Some(SleepAfter::Clock(hour * 60 + minute))
}

/// The dialog that asks for it.
pub(crate) fn draw(app: &App, edit: &TextEdit) -> El {
    let t = &app.theme();
    let when = time(&edit.text);
    let field = TextField::new(t, "sleep at", tr!("Minutes, or a time of day"), edit).first();
    let field = field.wired(|input| {
        input
            .max_len(12)
            .on_edit_opt(|app: &mut App| match &mut app.overlay {
                Some(Overlay::Resting(edit)) => Some(&mut **edit),
                _ => None,
            })
            .on_submit(|app: &mut App, _: &mut Tx| app.rest_then())
    });
    let help = match when {
        Some(SleepAfter::Clock(at)) => {
            let time = format!("{}:{:02}", at / 60, at % 60);
            tr!("The music stops at {time}", time)
        }
        Some(SleepAfter::Minutes(left)) => trn!(
            left,
            "The music stops in 1 minute",
            "The music stops in {count} minutes"
        ),
        _ => tr!("As in 45 or 23:30").to_owned(),
    };
    let set = Button::new(t, "set sleep", tr!("Set"), Look::Filled)
        .enabled(when.is_some())
        .build();
    let set = if when.is_some() {
        set.on_press(App::rest_then)
    } else {
        set
    };
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(
        t,
        "dialog",
        tr!("Sleep timer"),
        field.help(&help).build(),
        vec![cancel, set],
    )
    .modal(true, |app: &mut App| app.overlay = None)
}

impl App {
    /// Sets the timer to what was typed. What makes no sense leaves the dialog open.
    fn rest_then(&mut self) {
        if let Some(Overlay::Resting(edit)) = &self.overlay
            && let Some(after) = time(&edit.text)
        {
            self.overlay = None;
            self.send(Command::Sleep(after));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_and_times_of_day_are_told_apart() {
        for (typed, minutes) in [("45", 45), (" 1 ", 1), ("1440", 1440), ("0090", 90)] {
            assert_eq!(time(typed), Some(SleepAfter::Minutes(minutes)), "{typed}");
        }
        for (typed, hour, minute) in [
            ("23:30", 23, 30),
            ("0:05", 0, 5),
            ("07:00", 7, 0),
            ("11:30 pm", 23, 30),
            ("11:30PM", 23, 30),
            ("12 am", 0, 0),
            ("12:15 pm", 12, 15),
            ("7am", 7, 0),
        ] {
            let at = SleepAfter::Clock(hour * 60 + minute);
            assert_eq!(time(typed), Some(at), "{typed}");
        }
        for wrong in [
            "", "0", "1441", "24:00", "7:60", "7:5", ":30", "7:", "13 pm", "0 am", "-5", "+5",
            "soon", "pm", "1:2:3", "٣", "99999",
        ] {
            assert_eq!(time(wrong), None, "{wrong}");
        }
    }

    /// Every time as a clock writes it comes back as itself.
    #[test]
    fn every_minute_of_the_day_can_be_said() {
        for at in 0..DAY {
            let (hour, minute) = (at / 60, at % 60);
            let half = if hour < 12 { "am" } else { "pm" };
            let twelve = (hour + 11) % 12 + 1;
            for typed in [
                format!("{hour}:{minute:02}"),
                format!("{twelve}:{minute:02} {half}"),
            ] {
                assert_eq!(time(&typed), Some(SleepAfter::Clock(at)), "{typed}");
            }
        }
    }
}
